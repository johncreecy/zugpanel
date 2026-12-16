use zugpanel_data::CurrentValueSource;
use zugpanel_postgres::PostgresSource;

// nothing listens on port 1, so this fails at once
const NOBODY_LISTENING: &str = "postgres://reader@127.0.0.1:1/db";

fn source_at(url: &str, password: Option<&str>) -> Result<PostgresSource, String> {
    PostgresSource::new(url, password, "select 1", None, "label", None)
}

#[test]
fn a_good_url_is_accepted_without_connecting() {
    assert!(source_at(NOBODY_LISTENING, None).is_ok());
}

#[test]
fn a_password_can_be_given_apart_from_the_url() {
    assert!(source_at(NOBODY_LISTENING, Some("secret")).is_ok());
}

#[test]
fn a_url_with_a_host_port_and_database_is_accepted() {
    assert!(source_at("postgres://panel@db.example:5433/metrics", None).is_ok());
}

#[test]
fn a_url_without_a_user_is_rejected() {
    let message = match source_at("postgres://db.example/metrics", None) {
        Ok(_) => panic!("expected an error"),
        Err(message) => message,
    };

    assert!(message.contains("needs a user"), "got: {message}");
}

#[test]
fn text_that_is_not_a_url_is_rejected() {
    let message = match source_at("not a url at all", None) {
        Ok(_) => panic!("expected an error"),
        Err(message) => message,
    };

    assert!(message.contains("invalid postgres url"), "got: {message}");
}

#[test]
fn a_value_with_nobody_listening_is_an_error_not_a_hang() {
    let source = match source_at(NOBODY_LISTENING, None) {
        Ok(source) => source,
        Err(message) => panic!("{message}"),
    };

    let message = match source.current_value() {
        Ok(_) => panic!("expected an error"),
        Err(message) => message,
    };

    assert!(message.contains("could not connect"), "got: {message}");
}

#[test]
fn history_without_a_history_query_is_an_error() {
    let source = match source_at(NOBODY_LISTENING, None) {
        Ok(source) => source,
        Err(message) => panic!("{message}"),
    };
    let request = zugpanel_data::HistoryRequest {
        range: std::time::Duration::from_secs(60),
        step: std::time::Duration::from_secs(1),
    };

    let message = match source.history(request) {
        Ok(_) => panic!("expected an error"),
        Err(message) => message,
    };

    assert!(message.contains("no history_query"), "got: {message}");
}
