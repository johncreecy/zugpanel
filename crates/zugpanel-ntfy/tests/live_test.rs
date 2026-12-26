// Tests against the test ntfy servers
// Start them with dev/scripts/ntfy-up.sh, dev/scripts/test-ntfy.sh does that and runs these
//
// Every test publishes to a topic of its own, so the tests do not see each other's messages

use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zugpanel_data::{CurrentValueSource, DEFAULT_NOTICE_PRIORITY, Notice};
use zugpanel_ntfy::NtfySource;

// anyone can read and publish
const OPEN_URL: &str = "http://127.0.0.1:18090";

// asks for a login, the token is the one in dev/ntfy/login-server.yml
const LOGIN_URL: &str = "http://127.0.0.1:18091";
const LOGIN_TOKEN: &str = "tk_zugpaneltestonlytoken00000000";

// messages sent in the same second have no order that can be told apart, so a test that looks at
// the order waits this long between two messages
const NEXT_SECOND: Duration = Duration::from_millis(1100);

fn seconds_since_1970() -> u64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since) => since.as_secs(),
        Err(error) => panic!("the clock is before 1970: {error}"),
    }
}

// A topic no other test uses, the servers keep their messages while they run
fn topic_for(test_name: &str) -> String {
    let nanoseconds = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since) => since.as_nanos(),
        Err(error) => panic!("the clock is before 1970: {error}"),
    };

    format!("live-{test_name}-{nanoseconds}")
}

fn publish(
    base_url: &str,
    topic: &str,
    title: Option<&str>,
    priority: Option<u8>,
    message: &str,
    token: Option<&str>,
) {
    let mut request = ureq::post(format!("{base_url}/{topic}"));

    if let Some(title) = title {
        request = request.header("Title", title);
    }
    if let Some(priority) = priority {
        request = request.header("Priority", priority.to_string());
    }
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }

    if let Err(error) = request.send(message) {
        panic!("could not publish to {topic}: {error}");
    }
}

fn source_of(base_url: &str, topics: &[&str], token: Option<&str>) -> NtfySource {
    let topic_names: Vec<String> = topics.iter().map(|topic| topic.to_string()).collect();

    match NtfySource::new(base_url, &topic_names, token) {
        Ok(source) => source,
        Err(message) => panic!("{message}"),
    }
}

fn notices_of(source: &NtfySource) -> Vec<Notice> {
    match source.notices() {
        Some(Ok(notices)) => notices,
        Some(Err(message)) => panic!("expected notices, got the error: {message}"),
        None => panic!("an ntfy source should give notices"),
    }
}

fn error_of(source: &NtfySource) -> String {
    match source.notices() {
        Some(Ok(notices)) => panic!("expected an error, got {} notices", notices.len()),
        Some(Err(message)) => message,
        None => panic!("an ntfy source should give notices"),
    }
}

fn messages_of(notices: &[Notice]) -> Vec<&str> {
    notices
        .iter()
        .map(|notice| notice.message.as_str())
        .collect()
}

// ---------------------------------------------------------------------------
// what a message looks like once it is read
// ---------------------------------------------------------------------------

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn a_message_is_read_back_with_its_title_message_and_priority() {
    let topic = topic_for("fields");
    publish(
        OPEN_URL,
        &topic,
        Some("Disk full"),
        Some(5),
        "backup volume is at 98%",
        None,
    );

    let notices = notices_of(&source_of(OPEN_URL, &[&topic], None));

    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].title, "Disk full");
    assert_eq!(notices[0].message, "backup volume is at 98%");
    assert_eq!(notices[0].priority, 5);
    assert!(!notices[0].id.is_empty());
}

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn a_message_is_stamped_with_the_time_it_was_sent() {
    let topic = topic_for("time");
    let before = seconds_since_1970();
    publish(OPEN_URL, &topic, None, None, "now", None);
    let after = seconds_since_1970();

    let notices = notices_of(&source_of(OPEN_URL, &[&topic], None));

    // a second of slack, the server and this test do not round the clock in the same place
    let sent_at = notices[0].sent_at;
    assert!(
        sent_at >= before as i64 - 1 && sent_at <= after as i64 + 1,
        "sent_at {sent_at} is not between {before} and {after}"
    );
}

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn a_message_with_no_title_and_no_priority_gets_an_empty_title_and_the_default_priority() {
    let topic = topic_for("plain");
    publish(OPEN_URL, &topic, None, None, "just a message", None);

    let notices = notices_of(&source_of(OPEN_URL, &[&topic], None));

    assert_eq!(notices[0].title, "");
    assert_eq!(notices[0].message, "just a message");
    assert_eq!(notices[0].priority, DEFAULT_NOTICE_PRIORITY);
}

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn every_priority_from_1_to_5_is_read_back() {
    let topic = topic_for("priorities");
    for priority in 1..=5u8 {
        publish(
            OPEN_URL,
            &topic,
            None,
            Some(priority),
            &format!("priority {priority}"),
            None,
        );
    }

    let notices = notices_of(&source_of(OPEN_URL, &[&topic], None));

    assert_eq!(notices.len(), 5);
    for notice in &notices {
        let expected = format!("priority {}", notice.priority);
        assert_eq!(notice.message, expected);
    }
}

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn a_message_of_several_lines_keeps_its_line_breaks() {
    let topic = topic_for("lines");
    publish(
        OPEN_URL,
        &topic,
        None,
        None,
        "first line\nsecond line",
        None,
    );

    let notices = notices_of(&source_of(OPEN_URL, &[&topic], None));

    assert_eq!(notices[0].message, "first line\nsecond line");
}

// ---------------------------------------------------------------------------
// asking again and again, the way the panel does
// ---------------------------------------------------------------------------

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn a_topic_with_no_messages_reads_as_no_notices() {
    let topic = topic_for("empty");

    let notices = notices_of(&source_of(OPEN_URL, &[&topic], None));

    assert!(notices.is_empty());
}

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn asking_again_gives_the_new_messages_newest_first_and_no_message_twice() {
    let topic = topic_for("again");
    let source = source_of(OPEN_URL, &[&topic], None);

    publish(OPEN_URL, &topic, None, None, "first", None);
    assert_eq!(messages_of(&notices_of(&source)), vec!["first"]);

    // nothing new, the server sends the overlap again and it is not kept twice
    assert_eq!(messages_of(&notices_of(&source)), vec!["first"]);

    sleep(NEXT_SECOND);
    publish(OPEN_URL, &topic, None, None, "second", None);
    assert_eq!(messages_of(&notices_of(&source)), vec!["second", "first"]);

    sleep(NEXT_SECOND);
    publish(OPEN_URL, &topic, None, None, "third", None);
    assert_eq!(
        messages_of(&notices_of(&source)),
        vec!["third", "second", "first"]
    );
}

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn the_messages_of_two_topics_are_read_together() {
    let first_topic = topic_for("first-topic");
    let second_topic = topic_for("second-topic");
    publish(OPEN_URL, &first_topic, None, None, "from the first", None);
    sleep(NEXT_SECOND);
    publish(OPEN_URL, &second_topic, None, None, "from the second", None);

    let notices = notices_of(&source_of(OPEN_URL, &[&first_topic, &second_topic], None));

    assert_eq!(
        messages_of(&notices),
        vec!["from the second", "from the first"]
    );
}

// ---------------------------------------------------------------------------
// a server that asks for a login
// ---------------------------------------------------------------------------

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn a_server_that_asks_for_a_login_says_forbidden_when_there_is_no_token() {
    let topic = topic_for("no-token");

    let message = error_of(&source_of(LOGIN_URL, &[&topic], None));

    assert!(message.contains("forbidden"), "got: {message}");
    assert!(message.contains("403"), "got: {message}");
}

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn a_wrong_token_is_unauthorized() {
    let topic = topic_for("wrong-token");

    let message = error_of(&source_of(
        LOGIN_URL,
        &[&topic],
        Some("tk_wrongwrongwrongwrongwrongwrong0"),
    ));

    assert!(message.contains("unauthorized"), "got: {message}");
    assert!(message.contains("401"), "got: {message}");
}

#[test]
#[ignore = "needs the test ntfy, run dev/scripts/test-ntfy.sh"]
fn the_right_token_reads_what_was_published_with_it() {
    let topic = topic_for("right-token");
    publish(
        LOGIN_URL,
        &topic,
        Some("Login works"),
        Some(4),
        "read with a token",
        Some(LOGIN_TOKEN),
    );

    let notices = notices_of(&source_of(LOGIN_URL, &[&topic], Some(LOGIN_TOKEN)));

    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].title, "Login works");
    assert_eq!(notices[0].message, "read with a token");
    assert_eq!(notices[0].priority, 4);
}
