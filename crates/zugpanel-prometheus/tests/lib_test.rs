use std::time::Duration;

use zugpanel_data::{HistoryPoint, Reading};
use zugpanel_prometheus::{history_from_range_json, reading_from_query_json};

fn points_from(json_text: &str, end_seconds: f64) -> Vec<HistoryPoint> {
    match history_from_range_json("test", json_text, end_seconds) {
        Ok(points) => points,
        Err(message) => panic!("expected history points, got error: {message}"),
    }
}

fn history_error_from(json_text: &str) -> String {
    match history_from_range_json("test", json_text, 1000.0) {
        Ok(_) => panic!("expected an error, but the history was accepted"),
        Err(message) => message,
    }
}

fn reading_from(json_text: &str, unit: Option<&str>) -> Reading {
    match reading_from_query_json("test", unit, json_text) {
        Ok(reading) => reading,
        Err(message) => panic!("expected a reading, got error: {message}"),
    }
}

fn reading_error_from(json_text: &str) -> String {
    match reading_from_query_json("test", None, json_text) {
        Ok(_) => panic!("expected an error, but the reading was accepted"),
        Err(message) => message,
    }
}

const MATRIX_THREE_VALUES: &str = r#"{
    "status": "success",
    "data": {
        "resultType": "matrix",
        "result": [
            { "metric": {}, "values": [[940, "10.5"], [970, "11.5"], [1000, "12.5"]] }
        ]
    }
}"#;

#[test]
fn history_ages_are_measured_back_from_the_end_of_the_range() {
    let points = points_from(MATRIX_THREE_VALUES, 1000.0);

    assert_eq!(
        points,
        vec![
            HistoryPoint {
                age: Duration::from_secs(60),
                value: 10.5
            },
            HistoryPoint {
                age: Duration::from_secs(30),
                value: 11.5
            },
            HistoryPoint {
                age: Duration::from_secs(0),
                value: 12.5
            },
        ]
    );
}

#[test]
fn history_values_stay_oldest_first() {
    let points = points_from(MATRIX_THREE_VALUES, 1000.0);

    let values: Vec<f64> = points.iter().map(|point| point.value).collect();
    assert_eq!(values, vec![10.5, 11.5, 12.5]);
}

#[test]
fn history_leaves_out_values_that_are_not_numbers() {
    let json_text = r#"{
        "status": "success",
        "data": {
            "resultType": "matrix",
            "result": [
                { "metric": {}, "values": [[940, "1"], [950, "NaN"], [960, "+Inf"], [970, "2"]] }
            ]
        }
    }"#;

    let points = points_from(json_text, 1000.0);

    let values: Vec<f64> = points.iter().map(|point| point.value).collect();
    assert_eq!(values, vec![1.0, 2.0]);
}

#[test]
fn history_from_after_the_end_gets_an_age_of_zero() {
    let json_text = r#"{
        "status": "success",
        "data": { "resultType": "matrix", "result": [ { "metric": {}, "values": [[1005, "3"]] } ] }
    }"#;

    let points = points_from(json_text, 1000.0);

    assert_eq!(points[0].age, Duration::from_secs(0));
}

#[test]
fn history_error_from_prometheus_carries_its_message() {
    let json_text = r#"{ "status": "error", "errorType": "bad_data", "error": "parse error" }"#;

    let message = history_error_from(json_text);

    assert!(message.contains("parse error"), "got: {message}");
}

#[test]
fn history_rejects_an_instant_vector() {
    let json_text = r#"{ "status": "success", "data": { "resultType": "vector", "result": [] } }"#;

    let message = history_error_from(json_text);

    assert!(message.contains("range of values"), "got: {message}");
}

#[test]
fn history_with_no_series_says_there_is_no_data() {
    let json_text = r#"{ "status": "success", "data": { "resultType": "matrix", "result": [] } }"#;

    let message = history_error_from(json_text);

    assert!(message.contains("no data"), "got: {message}");
}

#[test]
fn history_with_several_series_is_rejected() {
    let json_text = r#"{
        "status": "success",
        "data": {
            "resultType": "matrix",
            "result": [
                { "metric": {}, "values": [[1, "1"]] },
                { "metric": {}, "values": [[1, "2"]] }
            ]
        }
    }"#;

    let message = history_error_from(json_text);

    assert!(message.contains("2 series"), "got: {message}");
}

#[test]
fn history_that_is_not_json_is_rejected() {
    let message = history_error_from("<html>bad gateway</html>");

    assert!(message.contains("invalid json"), "got: {message}");
}

#[test]
fn reading_uses_the_unit_label_from_the_series() {
    let json_text = r#"{
        "status": "success",
        "data": {
            "resultType": "vector",
            "result": [ { "metric": { "unit": "°C" }, "value": [1000, "42.5"] } ]
        }
    }"#;

    let reading = reading_from(json_text, None);

    assert_eq!(reading.value, 42.5);
    assert_eq!(reading.unit.as_deref(), Some("°C"));
}

#[test]
fn reading_prefers_the_configured_unit() {
    let json_text = r#"{
        "status": "success",
        "data": {
            "resultType": "vector",
            "result": [ { "metric": { "unit": "°C" }, "value": [1000, "42.5"] } ]
        }
    }"#;

    let reading = reading_from(json_text, Some("psi"));

    assert_eq!(reading.unit.as_deref(), Some("psi"));
}

#[test]
fn reading_that_is_not_a_finite_number_is_rejected() {
    let json_text = r#"{
        "status": "success",
        "data": { "resultType": "vector", "result": [ { "metric": {}, "value": [1000, "NaN"] } ] }
    }"#;

    let message = reading_error_from(json_text);

    assert!(message.contains("NaN"), "got: {message}");
}
