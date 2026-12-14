use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use zugpanel_data::ToggleAction;
use zugpanel_homeassistant::{HomeAssistantToggle, reading_from_state_json};

fn value_of(state_json: &str) -> f64 {
    match reading_from_state_json("test", state_json) {
        Ok(reading) => reading.value,
        Err(message) => panic!("expected a reading, got error: {message}"),
    }
}

fn error_of(state_json: &str) -> String {
    match reading_from_state_json("test", state_json) {
        Ok(_) => panic!("expected an error, but the state was accepted"),
        Err(message) => message,
    }
}

#[test]
fn a_number_state_is_used_as_it_is() {
    assert_eq!(value_of(r#"{"state": "47.8"}"#), 47.8);
}

#[test]
fn on_is_one_and_off_is_zero() {
    assert_eq!(value_of(r#"{"state": "on"}"#), 1.0);
    assert_eq!(value_of(r#"{"state": "off"}"#), 0.0);
}

#[test]
fn states_that_are_not_a_number_or_on_off_are_errors() {
    let message = error_of(r#"{"state": "unavailable"}"#);

    assert!(message.contains("unavailable"), "got: {message}");
}

#[test]
fn a_nan_state_is_an_error() {
    let message = error_of(r#"{"state": "NaN"}"#);

    assert!(message.contains("NaN"), "got: {message}");
}

#[test]
fn the_unit_comes_from_the_attributes() {
    let reading = match reading_from_state_json(
        "test",
        r#"{"state": "3", "attributes": {"unit_of_measurement": "psi"}}"#,
    ) {
        Ok(reading) => reading,
        Err(message) => panic!("expected a reading, got error: {message}"),
    };

    assert_eq!(reading.unit.as_deref(), Some("psi"));
}

#[test]
fn a_null_unit_means_no_unit() {
    let reading = match reading_from_state_json(
        "test",
        r#"{"state": "on", "attributes": {"unit_of_measurement": null}}"#,
    ) {
        Ok(reading) => reading,
        Err(message) => panic!("expected a reading, got error: {message}"),
    };

    assert!(reading.unit.is_none());
}

#[test]
fn a_response_with_no_state_is_an_error() {
    let message = error_of(r#"{"attributes": {}}"#);

    assert!(message.contains("no state"), "got: {message}");
}

// Answers one http request with `status_line` and an empty list, and returns what was asked as text
fn answer_one_request(status_line: &'static str) -> (String, thread::JoinHandle<String>) {
    answer_one_request_with_body(status_line, "[]")
}

// Like answer_one_request, but the answer carries `response_body`
fn answer_one_request_with_body(
    status_line: &'static str,
    response_body: &'static str,
) -> (String, thread::JoinHandle<String>) {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(error) => panic!("could not start the fake home assistant: {error}"),
    };
    let address = match listener.local_addr() {
        Ok(address) => address.to_string(),
        Err(error) => panic!("could not read the fake server address: {error}"),
    };

    let handle = thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return String::new();
        };

        // read until the headers end and the whole body has arrived
        let mut request = Vec::new();
        let mut buffer = [0u8; 1024];
        while let Ok(count) = stream.read(&mut buffer) {
            if count == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..count]);

            let text = String::from_utf8_lossy(&request).to_string();
            if let Some((headers, body)) = text.split_once("\r\n\r\n") {
                let length = headers
                    .lines()
                    .find_map(|line| {
                        line.to_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|value| value.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                if body.len() >= length {
                    break;
                }
            }
        }

        let response = format!(
            "{status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_body}",
            response_body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        String::from_utf8_lossy(&request).to_string()
    });

    (format!("http://{address}"), handle)
}

fn request_text_from(handle: thread::JoinHandle<String>) -> String {
    match handle.join() {
        Ok(text) => text,
        Err(_) => panic!("the fake home assistant stopped"),
    }
}

#[test]
fn toggling_calls_the_toggle_service_for_the_entity() {
    let (base_url, handle) = answer_one_request("HTTP/1.1 200 OK");
    let toggle = HomeAssistantToggle::new(&base_url, "test-token", "light.example");

    let result = toggle.toggle();
    let request = request_text_from(handle);

    assert_eq!(result, Ok(None));
    assert!(
        request.starts_with("POST /api/services/homeassistant/toggle HTTP/1.1"),
        "got: {request}"
    );
    assert!(
        request.contains(r#""entity_id":"light.example""#),
        "got: {request}"
    );
}

#[test]
fn toggling_sends_the_token_as_a_bearer_header() {
    let (base_url, handle) = answer_one_request("HTTP/1.1 200 OK");
    let toggle = HomeAssistantToggle::new(&base_url, "test-token", "light.example");

    let _ = toggle.toggle();
    let request = request_text_from(handle).to_lowercase();

    assert!(
        request.contains("authorization: bearer test-token"),
        "got: {request}"
    );
}

#[test]
fn toggling_works_when_the_url_has_a_trailing_slash() {
    let (base_url, handle) = answer_one_request("HTTP/1.1 200 OK");
    let toggle = HomeAssistantToggle::new(&format!("{base_url}/"), "test-token", "light.example");

    let _ = toggle.toggle();
    let request = request_text_from(handle);

    assert!(
        request.starts_with("POST /api/services/homeassistant/toggle HTTP/1.1"),
        "got: {request}"
    );
}

#[test]
fn a_rejected_toggle_is_an_error() {
    let (base_url, handle) = answer_one_request("HTTP/1.1 401 Unauthorized");
    let toggle = HomeAssistantToggle::new(&base_url, "wrong-token", "light.example");

    let result = toggle.toggle();
    let _ = request_text_from(handle);

    let Err(message) = result else {
        panic!("expected an error for a 401");
    };
    assert!(message.contains("401"), "got: {message}");
}

#[test]
fn a_toggle_with_nobody_listening_is_an_error() {
    // port 1 is not served by anything on a normal machine
    let toggle = HomeAssistantToggle::new("http://127.0.0.1:1", "test-token", "light.example");

    assert!(toggle.toggle().is_err());
}

#[test]
fn toggling_gives_back_the_new_state_when_the_reply_lists_it() {
    let (base_url, handle) = answer_one_request_with_body(
        "HTTP/1.1 200 OK",
        r#"[{"entity_id": "light.example", "state": "on"}]"#,
    );
    let toggle = HomeAssistantToggle::new(&base_url, "test-token", "light.example");

    let result = toggle.toggle();
    request_text_from(handle);

    assert_eq!(result, Ok(Some(1.0)));
}

#[test]
fn toggling_gives_zero_when_the_light_went_off() {
    let (base_url, handle) = answer_one_request_with_body(
        "HTTP/1.1 200 OK",
        r#"[{"entity_id": "light.example", "state": "off"}]"#,
    );
    let toggle = HomeAssistantToggle::new(&base_url, "test-token", "light.example");

    let result = toggle.toggle();
    request_text_from(handle);

    assert_eq!(result, Ok(Some(0.0)));
}

#[test]
fn toggling_ignores_other_entities_in_the_reply() {
    let (base_url, handle) = answer_one_request_with_body(
        "HTTP/1.1 200 OK",
        r#"[{"entity_id": "light.other", "state": "on"}]"#,
    );
    let toggle = HomeAssistantToggle::new(&base_url, "test-token", "light.example");

    let result = toggle.toggle();
    request_text_from(handle);

    assert_eq!(result, Ok(None));
}

#[test]
fn toggling_works_when_the_reply_cannot_be_understood() {
    let (base_url, handle) = answer_one_request_with_body("HTTP/1.1 200 OK", "not json");
    let toggle = HomeAssistantToggle::new(&base_url, "test-token", "light.example");

    let result = toggle.toggle();
    request_text_from(handle);

    assert_eq!(result, Ok(None));
}

#[test]
fn toggling_does_not_use_a_state_that_is_not_on_or_off() {
    let (base_url, handle) = answer_one_request_with_body(
        "HTTP/1.1 200 OK",
        r#"[{"entity_id": "light.example", "state": "unavailable"}]"#,
    );
    let toggle = HomeAssistantToggle::new(&base_url, "test-token", "light.example");

    let result = toggle.toggle();
    request_text_from(handle);

    assert_eq!(result, Ok(None));
}
