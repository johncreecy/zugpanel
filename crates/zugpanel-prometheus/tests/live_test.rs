// Tests against the test Prometheus, which has TLS in front of it
// Start it with dev/scripts/tls-up.sh, dev/scripts/test-tls.sh does that and runs these

use zugpanel_data::{CurrentValueSource, HistoryPoint, HistoryRequest};
use zugpanel_prometheus::PrometheusSource;

const TLS_URL: &str = "https://localhost:19443";

fn certificate_path(name: &str) -> String {
    format!("{}/../../dev/tls/certs/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn source(url: &str, query: &str, ca_name: Option<&str>) -> PrometheusSource {
    let source = PrometheusSource::new(url, query, "a label", Some("x"));

    match ca_name {
        Some(name) => match source.with_ca_cert(&certificate_path(name)) {
            Ok(source) => source,
            Err(message) => panic!("{message}"),
        },
        None => source,
    }
}

fn error_of(ca_name: Option<&str>) -> String {
    match source(TLS_URL, "up", ca_name).current_value() {
        Ok(reading) => panic!("expected an error, got {}", reading.value),
        Err(message) => message,
    }
}

#[test]
#[ignore = "needs the test prometheus, run dev/scripts/test-tls.sh"]
fn a_query_is_answered_over_tls_with_the_ca_cert() {
    // the test prometheus scrapes itself, so it is up
    let reading = match source(TLS_URL, "up", Some("ca.crt")).current_value() {
        Ok(reading) => reading,
        Err(message) => panic!("{message}"),
    };

    assert_eq!(reading.value, 1.0);
    assert_eq!(reading.label, "a label");
}

#[test]
#[ignore = "needs the test prometheus, run dev/scripts/test-tls.sh"]
fn the_address_of_the_server_matches_the_certificate_as_well_as_its_name() {
    let reading = source("https://127.0.0.1:19443", "up", Some("ca.crt")).current_value();

    assert_eq!(reading.map(|reading| reading.value), Ok(1.0));
}

#[test]
#[ignore = "needs the test prometheus, run dev/scripts/test-tls.sh"]
fn history_comes_over_tls_too() {
    // the test prometheus has only just started, so the range has few points, but it has some
    let request = HistoryRequest {
        range: std::time::Duration::from_secs(60),
        step: std::time::Duration::from_secs(1),
    };

    let points: Vec<HistoryPoint> = match source(TLS_URL, "up", Some("ca.crt")).history(request) {
        Ok(points) => points,
        Err(message) => panic!("{message}"),
    };

    assert!(!points.is_empty());
}

#[test]
#[ignore = "needs the test prometheus, run dev/scripts/test-tls.sh"]
fn a_certificate_of_a_private_authority_is_refused_without_the_ca_cert() {
    let message = error_of(None);

    assert!(message.contains("request failed"), "got: {message}");
    assert!(
        message.to_lowercase().contains("certificate") || message.contains("UnknownIssuer"),
        "got: {message}"
    );
}

#[test]
#[ignore = "needs the test prometheus, run dev/scripts/test-tls.sh"]
fn a_certificate_signed_by_another_authority_is_refused() {
    let message = error_of(Some("other-ca.crt"));

    assert!(message.contains("request failed"), "got: {message}");
    assert!(
        message.to_lowercase().contains("certificate") || message.contains("UnknownIssuer"),
        "got: {message}"
    );
}

#[test]
#[ignore = "needs the test prometheus, run dev/scripts/test-tls.sh"]
fn plain_http_to_the_tls_port_is_an_error() {
    let message = match source("http://localhost:19443", "up", None).current_value() {
        Ok(reading) => panic!("expected an error, got {}", reading.value),
        Err(message) => message,
    };

    assert!(message.contains("prometheus"), "got: {message}");
}
