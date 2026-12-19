use std::time::Duration;

use zugpanel_metrics::{FetchKind, Metrics};

fn metrics() -> Metrics {
    Metrics::new("kitchen", "Test Board", "159b61f", "2026-12-18 08:16 EST")
}

#[test]
fn every_metric_has_the_device_label() {
    let text = metrics().encode();

    assert!(
        text.contains(r#"zugpanel_build_info{device="kitchen""#),
        "got: {text}"
    );
    assert!(
        text.contains(r#"zugpanel_start_time_seconds{device="kitchen"}"#),
        "got: {text}"
    );
}

#[test]
fn build_info_has_the_version_system_and_model() {
    let text = metrics().encode();

    assert!(text.contains(r#"model="Test Board""#), "got: {text}");
    assert!(text.contains(r#"os=""#), "got: {text}");
    assert!(text.contains(r#"arch=""#), "got: {text}");
    assert!(text.contains(r#"version=""#), "got: {text}");
}

#[test]
fn build_info_says_which_build_this_is_and_when_it_was_made() {
    let text = metrics().encode();

    assert!(text.contains(r#"build="159b61f""#), "got: {text}");
    assert!(
        text.contains(r#"built="2026-12-18 08:16 EST""#),
        "got: {text}"
    );
}

#[test]
fn rendering_counts_frames_and_times_them() {
    let metrics = metrics();

    metrics.record_render(Duration::from_millis(12));
    metrics.record_render(Duration::from_millis(8));
    let text = metrics.encode();

    assert!(
        text.contains(r#"zugpanel_frames_total{device="kitchen"} 2"#),
        "got: {text}"
    );
    assert!(
        text.contains(r#"zugpanel_render_seconds_count{device="kitchen"} 2"#),
        "got: {text}"
    );
}

#[test]
fn frame_write_time_is_recorded() {
    let metrics = metrics();

    metrics.record_frame_write(Duration::from_millis(30));
    let text = metrics.encode();

    assert!(
        text.contains(r#"zugpanel_frame_write_seconds_count{device="kitchen"} 1"#),
        "got: {text}"
    );
}

#[test]
fn the_parts_of_a_frame_write_are_recorded() {
    let metrics = metrics();

    metrics.record_frame_write_parts(Duration::from_millis(20), Duration::from_millis(10));
    let text = metrics.encode();

    assert!(
        text.contains(r#"zugpanel_frame_convert_seconds_count{device="kitchen"} 1"#),
        "got: {text}"
    );
    assert!(
        text.contains(r#"zugpanel_device_write_seconds_count{device="kitchen"} 1"#),
        "got: {text}"
    );
}

#[test]
fn display_size_is_recorded() {
    let metrics = metrics();

    metrics.set_display_size(1024, 600);
    let text = metrics.encode();

    assert!(
        text.contains(r#"zugpanel_display_width_pixels{device="kitchen"} 1024"#),
        "got: {text}"
    );
    assert!(
        text.contains(r#"zugpanel_display_height_pixels{device="kitchen"} 600"#),
        "got: {text}"
    );
}

#[test]
fn a_good_fetch_is_timed_and_marks_the_last_success() {
    let metrics = metrics();

    metrics.record_fetch(
        "cpu temp",
        FetchKind::Value,
        Duration::from_millis(120),
        true,
    );
    let text = metrics.encode();

    assert!(
        text.contains(r#"zugpanel_source_fetch_seconds_count{device="kitchen",source="cpu temp",kind="value"} 1"#),
        "got: {text}"
    );
    assert!(
        text.contains(r#"zugpanel_source_last_success_seconds{device="kitchen",source="cpu temp",kind="value"}"#),
        "got: {text}"
    );
    assert!(
        !text.contains("zugpanel_source_fetch_errors_total{"),
        "got: {text}"
    );
}

#[test]
fn a_failed_fetch_counts_an_error_and_not_a_success() {
    let metrics = metrics();

    metrics.record_fetch(
        "cpu temp",
        FetchKind::History,
        Duration::from_secs(5),
        false,
    );
    let text = metrics.encode();

    assert!(
        text.contains(r#"zugpanel_source_fetch_errors_total{device="kitchen",source="cpu temp",kind="history"} 1"#),
        "got: {text}"
    );
    assert!(
        !text.contains("zugpanel_source_last_success_seconds{"),
        "got: {text}"
    );
}

#[test]
fn value_and_history_fetches_are_kept_apart() {
    let metrics = metrics();

    metrics.record_fetch("graph", FetchKind::Value, Duration::from_millis(10), true);
    metrics.record_fetch("graph", FetchKind::History, Duration::from_millis(10), true);
    let text = metrics.encode();

    assert!(
        text.contains(r#"source="graph",kind="value""#),
        "got: {text}"
    );
    assert!(
        text.contains(r#"source="graph",kind="history""#),
        "got: {text}"
    );
}

#[test]
fn the_endpoint_answers_metrics_and_nothing_else() {
    let metrics = metrics();
    metrics.record_render(Duration::from_millis(5));

    // a fixed high port so the test knows the address to ask
    let address = "127.0.0.1:39517";
    match metrics.serve(address) {
        Ok(()) => {}
        Err(message) => panic!("could not start the endpoint: {message}"),
    }

    let metrics_response = match http_get(address, "/metrics") {
        Ok(response) => response,
        Err(message) => panic!("metrics request failed: {message}"),
    };
    assert!(
        metrics_response.starts_with("HTTP/1.1 200"),
        "got: {metrics_response}"
    );
    assert!(
        metrics_response.contains("zugpanel_frames_total"),
        "got: {metrics_response}"
    );

    let other_response = match http_get(address, "/other") {
        Ok(response) => response,
        Err(message) => panic!("other request failed: {message}"),
    };
    assert!(
        other_response.starts_with("HTTP/1.1 404"),
        "got: {other_response}"
    );
}

#[test]
fn serving_on_an_address_that_is_taken_is_an_error() {
    let first = metrics();
    let second = metrics();
    let address = "127.0.0.1:39518";

    if let Err(message) = first.serve(address) {
        panic!("first server should start: {message}");
    }

    let message = match second.serve(address) {
        Ok(()) => panic!("second server should not start on a taken address"),
        Err(message) => message,
    };
    assert!(message.contains(address), "got: {message}");
}

// a plain http request over a socket, so the test needs no http client crate
fn http_get(address: &str, path: &str) -> Result<String, String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    let mut stream = TcpStream::connect(address).map_err(|error| error.to_string())?;
    let request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|error| error.to_string())?;

    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .map_err(|error| error.to_string())?;
    Ok(response)
}

#[test]
fn the_loaded_config_is_named_by_its_fingerprint() {
    let metrics = metrics();
    metrics.set_config_loaded("af63dc4c8601ec8c");

    let text = metrics.encode();

    assert!(
        text.contains(
            r#"zugpanel_config_loaded{device="kitchen",fingerprint="af63dc4c8601ec8c"} 1"#
        ),
        "got: {text}"
    );
}

#[test]
fn a_failed_reload_shows_as_one_and_goes_back_to_zero() {
    let metrics = metrics();

    metrics.set_config_reload_failed(true);
    assert!(
        metrics
            .encode()
            .contains(r#"zugpanel_config_reload_failed{device="kitchen"} 1"#)
    );

    metrics.set_config_reload_failed(false);
    assert!(
        metrics
            .encode()
            .contains(r#"zugpanel_config_reload_failed{device="kitchen"} 0"#)
    );
}

#[test]
fn a_panel_that_never_reloaded_says_no_reload_failed() {
    let text = metrics().encode();

    assert!(
        text.contains(r#"zugpanel_config_reload_failed{device="kitchen"} 0"#),
        "got: {text}"
    );
}
