use zugpanel_config::{Config, parse_config};

const TOKEN: Option<&str> = Some("test-token");

const VALID_CONFIG: &str = r#"
layout:
  columns: 3

sources:
  home:
    kind: homeassistant
    url: http://home.example
  metrics:
    kind: prometheus
    url: http://metrics.example

tiles:
  - label: water pressure
    source: home
    entity: sensor.water_pressure

  - label: cpu temp
    source: metrics
    query: cpu_temperature
    unit: "°C"
"#;

// Parses a config that should be valid, fails the test with the error if not
fn config_from(yaml_text: &str, token: Option<&str>) -> Config {
    match parse_config(yaml_text, token) {
        Ok(config) => config,
        Err(message) => panic!("expected a valid config, got error: {message}"),
    }
}

// Parses a config that should be rejected, returns the error message
fn error_from(yaml_text: &str, token: Option<&str>) -> String {
    match parse_config(yaml_text, token) {
        Ok(_) => panic!("expected an error, but the config was accepted"),
        Err(message) => message,
    }
}

// A config with one tile, where the tile and sources are filled in by the test
fn config_with(sources: &str, tile: &str) -> String {
    format!("sources:\n{sources}\ntiles:\n{tile}\n")
}

const HOME_SOURCE: &str = "  home:\n    kind: homeassistant\n    url: http://home.example";
const METRICS_SOURCE: &str = "  metrics:\n    kind: prometheus\n    url: http://metrics.example";

#[test]
fn valid_config_builds_one_source_per_tile() {
    let config = config_from(VALID_CONFIG, TOKEN);

    assert_eq!(config.columns, 3);
    assert_eq!(config.sources.len(), 2);
}

#[test]
fn columns_default_to_two_when_layout_is_left_out() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: cpu\n    source: metrics\n    query: cpu_temperature",
    );

    let config = config_from(&yaml_text, None);

    assert_eq!(config.columns, 2);
}

#[test]
fn zero_columns_is_rejected() {
    let tiles_and_sources = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q",
    );
    let yaml_text = format!("layout:\n  columns: 0\n{tiles_and_sources}");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("columns"), "got: {message}");
}

#[test]
fn no_tiles_is_rejected() {
    let yaml_text = format!("sources:\n{METRICS_SOURCE}\ntiles: []\n");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("no tiles"), "got: {message}");
}

#[test]
fn unknown_source_lists_the_defined_sources() {
    let yaml_text = format!(
        "sources:\n{HOME_SOURCE}\n{METRICS_SOURCE}\ntiles:\n  - label: x\n    source: nope\n    query: q\n"
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("tile 1 (x)"), "got: {message}");
    assert!(
        message.contains("\"nope\" is not defined"),
        "got: {message}"
    );
    assert!(message.contains("home, metrics"), "got: {message}");
}

#[test]
fn error_names_the_tile_number_and_label() {
    let yaml_text = format!(
        "sources:\n{METRICS_SOURCE}\ntiles:\n  - label: fine\n    source: metrics\n    query: q\n  - label: broken\n    source: metrics\n"
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("tile 2 (broken)"), "got: {message}");
}

#[test]
fn home_assistant_tile_needs_an_entity() {
    let yaml_text = config_with(HOME_SOURCE, "  - label: x\n    source: home");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("no entity"), "got: {message}");
}

#[test]
fn home_assistant_tile_rejects_a_query() {
    let yaml_text = config_with(
        HOME_SOURCE,
        "  - label: x\n    source: home\n    entity: sensor.a\n    query: q",
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("query"), "got: {message}");
}

#[test]
fn home_assistant_tile_rejects_a_unit() {
    let yaml_text = config_with(
        HOME_SOURCE,
        "  - label: x\n    source: home\n    entity: sensor.a\n    unit: psi",
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("unit"), "got: {message}");
}

#[test]
fn home_assistant_tile_needs_the_token() {
    let yaml_text = config_with(
        HOME_SOURCE,
        "  - label: x\n    source: home\n    entity: sensor.a",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("HA_TOKEN"), "got: {message}");
}

#[test]
fn prometheus_tile_needs_a_query() {
    let yaml_text = config_with(METRICS_SOURCE, "  - label: x\n    source: metrics");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("needs a query"), "got: {message}");
}

#[test]
fn prometheus_tile_rejects_an_entity() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q\n    entity: sensor.a",
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("entity"), "got: {message}");
}

#[test]
fn prometheus_tile_works_without_the_token() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q",
    );

    let config = config_from(&yaml_text, None);

    assert_eq!(config.sources.len(), 1);
}

#[test]
fn prometheus_tile_accepts_a_unit() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q\n    unit: \"°C\"",
    );

    let config = config_from(&yaml_text, None);

    assert_eq!(config.sources.len(), 1);
}

#[test]
fn misspelled_field_is_rejected() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    qeury: q",
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("qeury"), "got: {message}");
}

#[test]
fn unknown_source_kind_is_rejected() {
    let yaml_text = "sources:\n  g:\n    kind: grafana\n    url: http://g\ntiles:\n  - label: x\n    source: g\n    query: q\n";

    let message = error_from(yaml_text, TOKEN);

    assert!(message.contains("grafana"), "got: {message}");
}

#[test]
fn text_that_is_not_yaml_is_rejected() {
    let message = error_from("this is: [not, valid", TOKEN);

    assert!(message.contains("invalid yaml"), "got: {message}");
}
