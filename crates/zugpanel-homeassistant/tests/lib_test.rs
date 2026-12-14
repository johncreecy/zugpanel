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

#[test]
fn a_toggle_with_nobody_listening_is_an_error() {
    // port 1 is not served by anything on a normal machine
    let toggle = HomeAssistantToggle::new("http://127.0.0.1:1", "test-token", "light.example");

    assert!(toggle.toggle().is_err());
}
