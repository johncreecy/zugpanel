// Tests against the test postgres, start it with dev/scripts/test-pg.sh
// They only read, the test database has a role that can only read

use std::time::Duration;

use zugpanel_data::{CurrentValueSource, HistoryPoint, HistoryRequest};
use zugpanel_postgres::PostgresSource;

const IGNORE_REASON: &str = "needs the test postgres, run dev/scripts/test-pg.sh";

fn url() -> String {
    std::env::var("PG_TEST_URL")
        .unwrap_or_else(|_| String::from("postgres://zugpanel_reader@127.0.0.1:15432/zugpanel"))
}

const PASSWORD: &str = "zugpanel-test-password";

// A certificate that dev/scripts/pg-up.sh made, the test server has one signed by its own authority
fn certificate_path(name: &str) -> String {
    format!(
        "{}/../../dev/postgres/tls/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn source(query: &str, history_query: Option<&str>) -> PostgresSource {
    let result = PostgresSource::new(
        &url(),
        Some(PASSWORD),
        query,
        history_query,
        "a label",
        Some("psi"),
    );

    match result {
        Ok(source) => trusting_the_test_authority(source),
        Err(message) => panic!("{message}"),
    }
}

// the connection is encrypted, and the server has a certificate of its own authority
fn trusting_the_test_authority(source: PostgresSource) -> PostgresSource {
    match source.with_ca_cert(&certificate_path("ca.crt")) {
        Ok(source) => source,
        Err(message) => panic!("{message}"),
    }
}

fn value_of(query: &str) -> Result<f64, String> {
    source(query, None)
        .current_value()
        .map(|reading| reading.value)
}

fn error_of(query: &str) -> String {
    match value_of(query) {
        Ok(value) => panic!("expected an error, got {value}"),
        Err(message) => message,
    }
}

fn history_of(query: &str, range_seconds: u64) -> Result<Vec<HistoryPoint>, String> {
    let request = HistoryRequest {
        range: Duration::from_secs(range_seconds),
        step: Duration::from_secs(60),
    };

    source("select 1::float8", Some(query)).history(request)
}

fn history_error_of(query: &str) -> String {
    match history_of(query, 600) {
        Ok(points) => panic!("expected an error, got {} points", points.len()),
        Err(message) => message,
    }
}

// ---------------------------------------------------------------------------
// the current value
// ---------------------------------------------------------------------------

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_query_gives_its_number_with_the_label_and_unit() {
    let reading = match source("select 42.5::float8", None).current_value() {
        Ok(reading) => reading,
        Err(message) => panic!("{message}"),
    };

    assert_eq!(reading.value, 42.5);
    assert_eq!(reading.label, "a label");
    assert_eq!(reading.unit.as_deref(), Some("psi"));
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn the_whole_number_types_and_floats_are_accepted() {
    assert_eq!(value_of("select 7::int2"), Ok(7.0));
    assert_eq!(value_of("select 70000::int4"), Ok(70000.0));
    assert_eq!(value_of("select 5000000000::int8"), Ok(5_000_000_000.0));
    assert_eq!(value_of("select 1.5::float4"), Ok(1.5));
    assert_eq!(value_of("select -0.25::float8"), Ok(-0.25));
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn the_latest_reading_in_a_table_can_be_read() {
    let query =
        "select value from readings where name = 'temperature' order by recorded_at desc limit 1";

    let value = match value_of(query) {
        Ok(value) => value,
        Err(message) => panic!("{message}"),
    };

    assert!((15.0..30.0).contains(&value), "got {value}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn numeric_is_refused_with_a_hint_to_cast_it() {
    let message = error_of("select 1.5::numeric");

    assert!(message.contains("numeric"), "got: {message}");
    assert!(message.contains("::float8"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn text_is_refused() {
    let message = error_of("select 'hello'::text");

    assert!(message.contains("::float8"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn null_is_an_error_not_zero() {
    let message = error_of("select null::float8");

    assert!(message.contains("null"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_number_that_is_not_finite_is_an_error() {
    let message = error_of("select 'NaN'::float8");

    assert!(message.contains("not finite"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn no_rows_says_there_is_no_data() {
    let message = error_of("select value from readings where name = 'nothing like this'");

    assert!(message.contains("no data"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn more_than_one_row_is_an_error_that_suggests_limit() {
    let message = error_of("select value from readings where name = 'temperature'");

    assert!(message.contains("more than one row"), "got: {message}");
    assert!(message.contains("LIMIT 1"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn more_than_one_column_is_an_error() {
    let message = error_of("select 1::float8, 2::float8");

    assert!(message.contains("2 columns"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_mistake_in_the_query_gives_the_message_of_the_database() {
    let message = error_of("select value from a_table_that_is_not_there");

    assert!(message.contains("does not exist"), "got: {message}");
}

// ---------------------------------------------------------------------------
// the connection
// ---------------------------------------------------------------------------

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_wrong_password_is_an_error() {
    let source = match PostgresSource::new(
        &url(),
        Some("not the password"),
        "select 1",
        None,
        "x",
        None,
    ) {
        Ok(source) => trusting_the_test_authority(source),
        Err(message) => panic!("{message}"),
    };

    let message = match source.current_value() {
        Ok(_) => panic!("expected an error"),
        Err(message) => message,
    };

    assert!(message.contains("could not connect"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn the_connection_cannot_write() {
    let message =
        error_of("insert into readings (name, value) values ('sneaky', 1) returning value");

    assert!(message.contains("read-only"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_query_cannot_switch_off_the_read_only_transaction_to_write() {
    // tries to turn read only off, and then to write in the same statement
    let message = error_of(
        "with attempt as (select set_config('transaction_read_only', 'off', true)) insert into readings (name, value) select 'sneaky', 1 from attempt returning value",
    );

    assert!(message.contains("read-only"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn nothing_was_written_by_the_refused_queries() {
    let query = "select count(*)::int4 from readings where name = 'sneaky'";

    assert_eq!(value_of(query), Ok(0.0));
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_slow_query_is_stopped() {
    let started = std::time::Instant::now();

    let message = error_of("select 1::float8 from pg_sleep(30)");

    assert!(message.contains("statement timeout"), "got: {message}");
    assert!(started.elapsed() < Duration::from_secs(15));
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_lost_connection_is_opened_again() {
    let victim = source("select 42::float8", None);
    assert!(victim.current_value().is_ok());

    // another connection ends the one the first source is using
    let killer = source(
        "select count(pg_terminate_backend(pid))::int4 from pg_stat_activity where usename = 'zugpanel_reader' and pid <> pg_backend_pid()",
        None,
    );
    assert!(killer.current_value().is_ok());

    // the first call after that may fail, the next one connects again
    let mut results = Vec::new();
    for _ in 0..3 {
        results.push(victim.current_value().map(|reading| reading.value));
    }

    assert_eq!(results.last(), Some(&Ok(42.0)), "got {results:?}");
    let failures = results.iter().filter(|result| result.is_err()).count();
    assert!(failures <= 1, "got {results:?}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_connection_is_reused_between_reads() {
    let source = source(
        "select count(*)::int4 from pg_stat_activity where usename = 'zugpanel_reader'",
        None,
    );

    let first = source.current_value().map(|reading| reading.value);
    let second = source.current_value().map(|reading| reading.value);

    // the same connection both times, so the number of connections did not grow
    assert_eq!(first, second);
}

// ---------------------------------------------------------------------------
// history
// ---------------------------------------------------------------------------

const WAVE: &str = "select t, 50 + 40 * sin(extract(epoch from t) / 60) from generate_series($1::timestamptz, now(), ($2::float8 * interval '1 second')) as t";

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_uses_the_start_time_and_the_step() {
    let points = match history_of(WAVE, 600) {
        Ok(points) => points,
        Err(message) => panic!("{message}"),
    };

    // ten minutes a minute apart, 10 or 11 points depending on where the second is
    assert!((10..=11).contains(&points.len()), "got {}", points.len());

    // the oldest first, and none older than the range
    assert!(points.windows(2).all(|pair| pair[0].age >= pair[1].age));
    assert!(
        points
            .iter()
            .all(|point| point.age <= Duration::from_secs(601))
    );
    assert!(
        points
            .iter()
            .all(|point| (10.0..=90.0).contains(&point.value))
    );
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_can_come_from_a_table_with_only_the_start_time() {
    let query = "select recorded_at, value from readings where name = 'temperature' and recorded_at > $1 order by recorded_at";

    let points = match history_of(query, 3600) {
        Ok(points) => points,
        Err(message) => panic!("{message}"),
    };

    // one reading a minute for an hour, give or take
    assert!(points.len() >= 55, "got {}", points.len());
    assert!(
        points
            .iter()
            .all(|point| point.age <= Duration::from_secs(3601))
    );
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_needs_no_parameters() {
    let query =
        "select now() - interval '2 minutes', 1.0::float8 union all select now(), 3.0::float8";

    let points = match history_of(query, 600) {
        Ok(points) => points,
        Err(message) => panic!("{message}"),
    };

    assert_eq!(points.len(), 2);
    assert_eq!(points[0].value, 1.0);
    assert_eq!(points[1].value, 3.0);
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_is_oldest_first_whatever_order_the_query_gives() {
    let query = "select now(), 3.0::float8 union all select now() - interval '2 minutes', 1.0::float8 union all select now() - interval '1 minute', 2.0::float8";

    let points = match history_of(query, 600) {
        Ok(points) => points,
        Err(message) => panic!("{message}"),
    };

    let values: Vec<f64> = points.iter().map(|point| point.value).collect();
    assert_eq!(values, vec![1.0, 2.0, 3.0]);
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_skips_rows_with_no_number() {
    let query =
        "select now() - interval '1 minute', null::float8 union all select now(), 5.0::float8";

    let points = match history_of(query, 600) {
        Ok(points) => points,
        Err(message) => panic!("{message}"),
    };

    assert_eq!(points.len(), 1);
    assert_eq!(points[0].value, 5.0);
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_with_no_rows_is_empty_not_an_error() {
    let points = history_of("select now(), 1.0::float8 where false", 600);

    assert_eq!(points, Ok(Vec::new()));
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_needs_two_columns() {
    let message = history_error_of("select now()");

    assert!(message.contains("two columns"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_needs_a_time_in_the_first_column() {
    let message = history_error_of("select 1.0::float8, 2.0::float8");

    assert!(message.contains("first column"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_refuses_a_numeric_column_with_a_hint() {
    let message = history_error_of("select now(), 1.5::numeric");

    assert!(message.contains("::float8"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_with_a_parameter_of_the_wrong_type_says_how_to_cast() {
    let message = history_error_of("select now(), 1.0::float8 where $1 = 'x'");

    assert!(message.contains("$1"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_cannot_write_either() {
    let message = history_error_of(
        "insert into readings (name, value) values ('sneaky', 1) returning recorded_at, value",
    );

    assert!(message.contains("read-only"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn history_and_the_current_value_share_one_connection() {
    let source = source("select 42::float8", Some("select now(), 1.0::float8"));
    let request = HistoryRequest {
        range: Duration::from_secs(60),
        step: Duration::from_secs(1),
    };

    assert!(source.current_value().is_ok());
    assert!(source.history(request).is_ok());
    assert!(source.current_value().is_ok());
}

#[allow(dead_code)]
fn reason() -> &'static str {
    IGNORE_REASON
}

// ---------------------------------------------------------------------------
// tls
// ---------------------------------------------------------------------------

// A source for the url and the certificate authority given, `None` trusts only the public ones
fn source_for(url: &str, ca_cert: Option<&str>, query: &str) -> PostgresSource {
    let source = match PostgresSource::new(url, Some(PASSWORD), query, None, "x", None) {
        Ok(source) => source,
        Err(message) => panic!("{message}"),
    };

    match ca_cert {
        Some(path) => match source.with_ca_cert(path) {
            Ok(source) => source,
            Err(message) => panic!("{message}"),
        },
        None => source,
    }
}

// 1 when the connection that runs the query is encrypted, 0 when it is not
const IS_ENCRYPTED: &str =
    "select coalesce((select ssl::int from pg_stat_ssl where pid = pg_backend_pid()), 0)::float8";

fn encrypted(url: &str, ca_cert: Option<&str>) -> Result<bool, String> {
    source_for(url, ca_cert, IS_ENCRYPTED)
        .current_value()
        .map(|reading| reading.value == 1.0)
}

fn error_of_connecting(url: &str, ca_cert: Option<&str>) -> String {
    match encrypted(url, ca_cert) {
        Ok(is_encrypted) => {
            panic!("expected an error, the connection worked, encrypted: {is_encrypted}")
        }
        Err(message) => message,
    }
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_connection_is_encrypted_unless_the_url_says_otherwise() {
    let ca = certificate_path("ca.crt");

    assert_eq!(encrypted(&url(), Some(&ca)), Ok(true));
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn sslmode_disable_connects_without_encryption() {
    let ca = certificate_path("ca.crt");

    assert_eq!(
        encrypted(&format!("{}?sslmode=disable", url()), Some(&ca)),
        Ok(false)
    );
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn sslmode_prefer_encrypts_when_the_server_can() {
    let ca = certificate_path("ca.crt");

    assert_eq!(
        encrypted(&format!("{}?sslmode=prefer", url()), Some(&ca)),
        Ok(true)
    );
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn the_host_name_localhost_matches_the_certificate() {
    let ca = certificate_path("ca.crt");
    let by_name = url().replace("127.0.0.1", "localhost");

    assert_eq!(encrypted(&by_name, Some(&ca)), Ok(true));
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_certificate_no_public_authority_signed_is_refused_and_ca_cert_is_the_hint() {
    let message = error_of_connecting(&url(), None);

    assert!(message.contains("could not connect"), "got: {message}");
    assert!(message.contains("ca_cert"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_certificate_signed_by_another_authority_is_refused() {
    let other = certificate_path("other-ca.crt");

    let message = error_of_connecting(&url(), Some(&other));

    assert!(message.contains("could not connect"), "got: {message}");
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_certificate_for_another_host_name_is_refused() {
    let ca = certificate_path("ca.crt");
    // the name in the url is checked against the certificate, the address is where the connection goes
    let other_name =
        "postgres://zugpanel_reader@not-the-name.example:15432/zugpanel?hostaddr=127.0.0.1";

    let message = error_of_connecting(other_name, Some(&ca));

    assert!(message.contains("could not connect"), "got: {message}");
    assert!(
        message.contains("NotValidForName") || message.contains("not valid for"),
        "got: {message}"
    );
}

#[test]
#[ignore = "needs the test postgres, run dev/scripts/test-pg.sh"]
fn a_ca_cert_file_that_is_missing_is_an_error_when_the_source_is_made() {
    let source = match PostgresSource::new(&url(), Some(PASSWORD), "select 1", None, "x", None) {
        Ok(source) => source,
        Err(message) => panic!("{message}"),
    };

    let message = match source.with_ca_cert("/no/such/folder/ca.crt") {
        Ok(_) => panic!("expected an error"),
        Err(message) => message,
    };

    assert!(message.contains("could not read ca_cert"), "got: {message}");
}
