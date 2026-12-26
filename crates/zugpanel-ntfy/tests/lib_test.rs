use std::error::Error;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use zugpanel_data::{CurrentValueSource, DEFAULT_NOTICE_PRIORITY, Notice};
use zugpanel_ntfy::{
    NOTICES_KEPT, NtfySource, check_topics, keep_notices, notices_from_json_lines, since_parameter,
};

const WAIT_FOR_REQUEST: Duration = Duration::from_secs(5);

fn notice(id: &str, sent_at: i64) -> Notice {
    Notice {
        id: id.to_string(),
        sent_at,
        title: String::new(),
        message: format!("message {id}"),
        priority: DEFAULT_NOTICE_PRIORITY,
    }
}

fn ids(notices: &[Notice]) -> Vec<&str> {
    notices.iter().map(|notice| notice.id.as_str()).collect()
}

fn topics(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn parsed(body: &str) -> Vec<Notice> {
    match notices_from_json_lines(body) {
        Ok(notices) => notices,
        Err(message) => panic!("expected notices, got error: {message}"),
    }
}

// ---------------------------------------------------------------------------
// the answer of the server
// ---------------------------------------------------------------------------

#[test]
fn a_message_has_its_id_time_title_text_and_priority() {
    let body = r#"{"id":"abc123","time":1700000000,"event":"message","topic":"homelab","title":"Disk full","message":"/var is at 98%","priority":4,"tags":["warning"]}"#;

    assert_eq!(
        parsed(body),
        vec![Notice {
            id: String::from("abc123"),
            sent_at: 1_700_000_000,
            title: String::from("Disk full"),
            message: String::from("/var is at 98%"),
            priority: 4,
        }]
    );
}

#[test]
fn a_message_with_no_title_or_priority_has_no_title_and_the_usual_priority() {
    let body = r#"{"id":"a","time":5,"event":"message","topic":"homelab","message":"hello"}"#;

    let notices = parsed(body);

    assert_eq!(notices[0].title, "");
    assert_eq!(notices[0].priority, DEFAULT_NOTICE_PRIORITY);
}

#[test]
fn a_priority_outside_one_to_five_is_the_usual_one() {
    let body = concat!(
        r#"{"id":"a","time":5,"event":"message","message":"x","priority":0}"#,
        "\n",
        r#"{"id":"b","time":6,"event":"message","message":"x","priority":9}"#,
        "\n",
        r#"{"id":"c","time":7,"event":"message","message":"x","priority":"high"}"#,
    );

    let priorities: Vec<u8> = parsed(body).iter().map(|notice| notice.priority).collect();

    assert_eq!(priorities, vec![3, 3, 3]);
}

#[test]
fn lines_that_are_not_messages_are_skipped() {
    let body = concat!(
        r#"{"id":"o","time":1,"event":"open","topic":"homelab"}"#,
        "\n",
        r#"{"id":"k","time":2,"event":"keepalive","topic":"homelab"}"#,
        "\n",
        r#"{"id":"m","time":3,"event":"message","message":"hello"}"#,
        "\n",
        r#"{"id":"d","time":4,"event":"message_delete","message":"gone"}"#,
        "\n",
    );

    assert_eq!(ids(&parsed(body)), vec!["m"]);
}

#[test]
fn a_message_with_no_id_or_no_time_is_skipped() {
    let body = concat!(
        r#"{"time":3,"event":"message","message":"no id"}"#,
        "\n",
        r#"{"id":"x","event":"message","message":"no time"}"#,
        "\n",
        r#"{"id":"ok","time":3,"event":"message","message":"fine"}"#,
    );

    assert_eq!(ids(&parsed(body)), vec!["ok"]);
}

#[test]
fn an_empty_answer_has_no_notices() {
    assert!(parsed("").is_empty());
    assert!(parsed("\n\n").is_empty());
}

#[test]
fn the_notices_stay_in_the_order_the_server_sent_them() {
    let body = concat!(
        r#"{"id":"first","time":1,"event":"message","message":"a"}"#,
        "\n",
        r#"{"id":"second","time":2,"event":"message","message":"b"}"#,
    );

    assert_eq!(ids(&parsed(body)), vec!["first", "second"]);
}

#[test]
fn an_answer_that_is_not_json_is_an_error() {
    let result = notices_from_json_lines("<html>502 bad gateway</html>");

    match result {
        Ok(_) => panic!("expected an error"),
        Err(message) => assert!(message.starts_with("ntfy sent invalid json"), "{message}"),
    }
}

// ---------------------------------------------------------------------------
// keeping notices
// ---------------------------------------------------------------------------

#[test]
fn the_newest_notice_is_first() {
    let mut kept = Vec::new();

    keep_notices(&mut kept, vec![notice("old", 10), notice("new", 30)]);

    assert_eq!(ids(&kept), vec!["new", "old"]);
}

#[test]
fn a_notice_that_is_kept_already_is_not_added_again() {
    let mut kept = vec![notice("b", 20), notice("a", 10)];

    keep_notices(
        &mut kept,
        vec![notice("a", 10), notice("b", 20), notice("c", 30)],
    );

    assert_eq!(ids(&kept), vec!["c", "b", "a"]);
}

#[test]
fn the_same_notice_twice_in_one_answer_is_kept_once() {
    let mut kept = Vec::new();

    keep_notices(&mut kept, vec![notice("a", 10), notice("a", 10)]);

    assert_eq!(ids(&kept), vec!["a"]);
}

#[test]
fn of_two_with_the_same_time_the_one_later_in_the_answer_is_first() {
    let mut kept = Vec::new();

    keep_notices(&mut kept, vec![notice("earlier", 10), notice("later", 10)]);

    assert_eq!(ids(&kept), vec!["later", "earlier"]);
}

#[test]
fn only_the_newest_notices_are_kept() {
    let mut kept = Vec::new();
    let fetched: Vec<Notice> = (0..(NOTICES_KEPT as i64 + 10))
        .map(|number| notice(&format!("n{number}"), number))
        .collect();

    keep_notices(&mut kept, fetched);

    assert_eq!(kept.len(), NOTICES_KEPT);
    assert_eq!(kept[0].sent_at, NOTICES_KEPT as i64 + 9);
    assert_eq!(kept[NOTICES_KEPT - 1].sent_at, 10);
}

// ---------------------------------------------------------------------------
// what is asked for
// ---------------------------------------------------------------------------

#[test]
fn with_nothing_kept_the_server_is_asked_for_everything() {
    assert_eq!(since_parameter(&[]), "all");
}

#[test]
fn with_notices_kept_the_server_is_asked_from_a_little_before_the_newest() {
    let kept = vec![notice("new", 1_000), notice("old", 500)];

    assert_eq!(since_parameter(&kept), "880");
}

#[test]
fn the_start_is_never_before_1970() {
    assert_eq!(since_parameter(&[notice("early", 30)]), "0");
}

#[test]
fn topic_names_are_letters_digits_dashes_and_underscores() {
    assert!(check_topics(&topics(&["homelab", "home-2", "Alerts_3"])).is_ok());
}

#[test]
fn no_topics_is_an_error() {
    assert!(check_topics(&[]).is_err());
}

#[test]
fn a_topic_that_would_change_the_address_is_an_error() {
    for bad in ["", "a b", "a/b", "a,b", "a?b", "a#b", "ä", &"x".repeat(65)] {
        assert!(
            check_topics(&topics(&[bad])).is_err(),
            "{bad:?} was accepted"
        );
    }
}

// ---------------------------------------------------------------------------
// the source, against a server in this test
// ---------------------------------------------------------------------------

// A server on this machine that gives each request the next answer, and tells what the request was
struct FakeNtfy {
    url: String,
    requests: Receiver<String>,
}

impl FakeNtfy {
    // `answers` are a status and a body for each request, in order
    fn start(answers: Vec<(u16, String)>) -> Result<FakeNtfy, Box<dyn Error>> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}", listener.local_addr()?);
        let (request_sender, requests) = mpsc::channel();

        thread::spawn(move || {
            for (status, body) in answers {
                let Ok((mut connection, _)) = listener.accept() else {
                    return;
                };

                // the request ends at the empty line after its headers
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    match connection.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(count) => request.extend_from_slice(&chunk[..count]),
                    }
                }
                let _ = request_sender.send(String::from_utf8_lossy(&request).to_string());

                let reason = if status == 200 { "OK" } else { "Error" };
                let answer = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = connection.write_all(answer.as_bytes());
            }
        });

        Ok(FakeNtfy { url, requests })
    }

    fn next_request(&self) -> Result<String, Box<dyn Error>> {
        Ok(self.requests.recv_timeout(WAIT_FOR_REQUEST)?)
    }
}

fn message_line(id: &str, time: i64, message: &str) -> String {
    format!(
        r#"{{"id":"{id}","time":{time},"event":"message","topic":"homelab","message":"{message}"}}"#
    )
}

fn notices_of(source: &NtfySource) -> Result<Vec<Notice>, Box<dyn Error>> {
    match source.notices() {
        Some(result) => Ok(result?),
        None => Err("the source has no notices".into()),
    }
}

#[test]
fn the_first_ask_is_for_everything_of_all_the_topics() -> Result<(), Box<dyn Error>> {
    let server = FakeNtfy::start(vec![(200, String::new())])?;
    let source = NtfySource::new(&server.url, &topics(&["homelab", "home"]), None)?;

    notices_of(&source)?;

    let request = server.next_request()?;
    let first_line = request.lines().next().unwrap_or_default();
    assert_eq!(
        first_line,
        "GET /homelab,home/json?poll=1&since=all HTTP/1.1"
    );
    Ok(())
}

#[test]
fn the_next_ask_starts_before_the_newest_notice_and_skips_what_is_kept()
-> Result<(), Box<dyn Error>> {
    let first_answer = format!(
        "{}\n{}",
        message_line("a", 1_000, "one"),
        message_line("b", 2_000, "two")
    );
    let second_answer = format!(
        "{}\n{}",
        message_line("b", 2_000, "two"),
        message_line("c", 3_000, "three")
    );
    let server = FakeNtfy::start(vec![(200, first_answer), (200, second_answer)])?;
    let source = NtfySource::new(&server.url, &topics(&["homelab"]), None)?;

    let first = notices_of(&source)?;
    let second = notices_of(&source)?;

    assert_eq!(ids(&first), vec!["b", "a"]);
    assert_eq!(ids(&second), vec!["c", "b", "a"]);

    server.next_request()?;
    let second_request = server.next_request()?;
    let first_line = second_request.lines().next().unwrap_or_default();
    assert_eq!(first_line, "GET /homelab/json?poll=1&since=1880 HTTP/1.1");
    Ok(())
}

#[test]
fn a_token_is_sent_as_a_bearer_token() -> Result<(), Box<dyn Error>> {
    let server = FakeNtfy::start(vec![(200, String::new())])?;
    let source = NtfySource::new(&server.url, &topics(&["homelab"]), Some("tk_testtoken"))?;

    notices_of(&source)?;

    let request = server.next_request()?.to_lowercase();
    assert!(
        request.contains("authorization: bearer tk_testtoken"),
        "{request}"
    );
    Ok(())
}

#[test]
fn with_no_token_nothing_is_sent_to_authorize() -> Result<(), Box<dyn Error>> {
    let server = FakeNtfy::start(vec![(200, String::new())])?;
    let source = NtfySource::new(&server.url, &topics(&["homelab"]), None)?;

    notices_of(&source)?;

    let request = server.next_request()?.to_lowercase();
    assert!(!request.contains("authorization"), "{request}");
    Ok(())
}

#[test]
fn a_refused_token_gives_the_reason_of_the_server() -> Result<(), Box<dyn Error>> {
    let refusal = String::from(r#"{"code":40101,"http":401,"error":"unauthorized"}"#);
    let server = FakeNtfy::start(vec![(401, refusal)])?;
    let source = NtfySource::new(&server.url, &topics(&["homelab"]), Some("tk_wrong"))?;

    let result = source.notices();

    assert_eq!(
        result,
        Some(Err(String::from("ntfy said unauthorized (http 401)")))
    );
    Ok(())
}

#[test]
fn an_error_with_no_reason_still_gives_the_status() -> Result<(), Box<dyn Error>> {
    let server = FakeNtfy::start(vec![(502, String::from("<html>bad gateway</html>"))])?;
    let source = NtfySource::new(&server.url, &topics(&["homelab"]), None)?;

    let result = source.notices();

    assert_eq!(
        result,
        Some(Err(String::from("ntfy answered with http 502")))
    );
    Ok(())
}

#[test]
fn a_failed_ask_keeps_the_notices_that_were_found_before() -> Result<(), Box<dyn Error>> {
    let server = FakeNtfy::start(vec![
        (200, message_line("a", 1_000, "one")),
        (500, String::new()),
        (200, String::new()),
    ])?;
    let source = NtfySource::new(&server.url, &topics(&["homelab"]), None)?;

    notices_of(&source)?;
    assert!(matches!(source.notices(), Some(Err(_))));
    let after = notices_of(&source)?;

    assert_eq!(ids(&after), vec!["a"]);
    Ok(())
}

#[test]
fn a_server_that_cannot_be_reached_is_an_error() -> Result<(), Box<dyn Error>> {
    // a port that nothing listens on, the listener is dropped before the ask
    let url = {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        format!("http://{}", listener.local_addr()?)
    };
    let source = NtfySource::new(&url, &topics(&["homelab"]), None)?;

    match source.notices() {
        Some(Err(message)) => assert!(message.starts_with("ntfy request failed"), "{message}"),
        other => panic!("expected an error, got {other:?}"),
    }
    Ok(())
}

#[test]
fn a_source_of_notices_has_no_value() -> Result<(), Box<dyn Error>> {
    let source = NtfySource::new("http://127.0.0.1:1", &topics(&["homelab"]), None)?;

    assert!(source.current_value().is_err());
    Ok(())
}

#[test]
fn a_source_with_no_topic_cannot_be_made() {
    assert!(NtfySource::new("http://127.0.0.1:1", &[], None).is_err());
}

#[test]
fn a_trailing_slash_of_the_url_does_not_double() -> Result<(), Box<dyn Error>> {
    let server = FakeNtfy::start(vec![(200, String::new())])?;
    let source = NtfySource::new(&format!("{}/", server.url), &topics(&["homelab"]), None)?;

    notices_of(&source)?;

    let request = server.next_request()?;
    assert!(request.starts_with("GET /homelab/json?"), "{request}");
    Ok(())
}
