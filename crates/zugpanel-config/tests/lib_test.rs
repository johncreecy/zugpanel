use std::fs;
use std::sync::OnceLock;
use std::time::Duration;

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair};
use zugpanel_config::{
    CheckSummary, Config, Secrets, check_file, fingerprint, metrics_device_name, parse_config,
};

use zugpanel_engine::{GraphOptions, History, Widget};

const TOKEN: Option<&str> = Some("test-token");

const SYSTEM_TILE: &str = "  - label: machine\n    widget: system";
const VALID_CONFIG: &str = r#"
version: "1"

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

// The secrets of a test, the home assistant token and no postgres password
fn secrets_with_token(token: Option<&str>) -> Secrets {
    Secrets {
        home_assistant_token: token.map(String::from),
        postgres_password: None,
        ntfy_token: None,
    }
}

// Most tests are not about the version, which every file must have, so they get one
fn with_version(yaml_text: &str) -> String {
    let has_version = yaml_text.lines().any(|line| line.starts_with("version:"));

    if has_version {
        yaml_text.to_string()
    } else {
        format!("version: \"1\"\n{yaml_text}")
    }
}

// Parses a config that should be valid, fails the test with the error if not
fn config_from(yaml_text: &str, token: Option<&str>) -> Config {
    match parse_config(&with_version(yaml_text), &secrets_with_token(token)) {
        Ok(config) => config,
        Err(message) => panic!("expected a valid config, got error: {message}"),
    }
}

// Parses a config that should be rejected, returns the error message
fn error_from(yaml_text: &str, token: Option<&str>) -> String {
    match parse_config(&with_version(yaml_text), &secrets_with_token(token)) {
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

    assert_eq!(config.columns, Some(3));
    assert_eq!(config.sources.len(), 2);
}

#[test]
fn columns_and_rows_are_left_to_the_screen_when_layout_is_left_out() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: cpu\n    source: metrics\n    query: cpu_temperature",
    );

    let config = config_from(&yaml_text, None);

    assert_eq!(config.columns, None);
    assert_eq!(config.rows, None);
}

#[test]
fn rows_are_read_next_to_columns() {
    let tiles_and_sources = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q",
    );
    let yaml_text = format!("layout:\n  columns: 3\n  rows: 2\n{tiles_and_sources}");

    let config = config_from(&yaml_text, None);

    assert_eq!((config.columns, config.rows), (Some(3), Some(2)));
}

#[test]
fn rows_can_be_given_without_columns() {
    let tiles_and_sources = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q",
    );
    let yaml_text = format!("layout:\n  rows: 3\n{tiles_and_sources}");

    let config = config_from(&yaml_text, None);

    assert_eq!((config.columns, config.rows), (None, Some(3)));
}

#[test]
fn an_empty_layout_leaves_both_to_the_screen() {
    let tiles_and_sources = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q",
    );
    let yaml_text = format!("layout: {{}}\n{tiles_and_sources}");

    let config = config_from(&yaml_text, None);

    assert_eq!((config.columns, config.rows), (None, None));
}

#[test]
fn zero_rows_is_rejected() {
    let tiles_and_sources = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q",
    );
    let yaml_text = format!("layout:\n  rows: 0\n{tiles_and_sources}");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("rows"), "got: {message}");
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

#[test]
fn widget_defaults_to_value() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q",
    );

    let config = config_from(&yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::Value]);
}

#[test]
fn graph_widget_is_accepted() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: local",
    );

    let config = config_from(&yaml_text, None);

    assert_eq!(
        config.widgets,
        vec![Widget::LineGraph(GraphOptions::default())]
    );
}

#[test]
fn unknown_widget_is_rejected() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: gauge\n    query: q",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("gauge"), "got: {message}");
}

#[test]
fn graph_options_are_read_from_the_tile() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: local\n      range: 30m\n      min: 20\n      max: 90\n      scale: linear",
    );

    let config = config_from(&yaml_text, None);

    let expected = GraphOptions {
        range: Duration::from_secs(30 * 60),
        min: Some(20.0),
        max: Some(90.0),
        ..GraphOptions::default()
    };
    assert_eq!(config.widgets, vec![Widget::LineGraph(expected)]);
}

#[test]
fn graph_range_understands_seconds_minutes_and_hours() {
    for (text, seconds) in [("45s", 45), ("15m", 900), ("2h", 7200)] {
        let yaml_text = config_with(
            METRICS_SOURCE,
            &format!(
                "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: local\n      range: {text}"
            ),
        );

        let config = config_from(&yaml_text, None);

        let expected = GraphOptions {
            range: Duration::from_secs(seconds),
            ..GraphOptions::default()
        };
        assert_eq!(config.widgets, vec![Widget::LineGraph(expected)], "{text}");
    }
}

#[test]
fn bad_graph_range_is_rejected() {
    for text in ["15", "0m", "abc", "1.5h", "m"] {
        let yaml_text = config_with(
            METRICS_SOURCE,
            &format!(
                "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: local\n      range: \"{text}\""
            ),
        );

        let message = error_from(&yaml_text, None);

        assert!(message.contains("graph range"), "{text}, got: {message}");
    }
}

#[test]
fn graph_min_must_be_less_than_max() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: local\n      min: 50\n      max: 50",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("less than max"), "got: {message}");
}

#[test]
fn unknown_graph_scale_is_rejected() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: local\n      scale: log",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("log"), "got: {message}");
}

#[test]
fn misspelled_graph_option_is_rejected() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: local\n      rnage: 5m",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("rnage"), "got: {message}");
}

#[test]
fn graph_options_on_a_value_tile_are_rejected() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q\n    graph:\n      history: local\n      range: 5m",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("widget: graph"), "got: {message}");
}

#[test]
fn graph_range_too_large_is_rejected_not_a_panic() {
    for text in ["18446744073709551615h", "999999999999999999m"] {
        let yaml_text = config_with(
            METRICS_SOURCE,
            &format!(
                "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: local\n      range: {text}"
            ),
        );

        let message = error_from(&yaml_text, None);

        assert!(message.contains("too large"), "{text}, got: {message}");
    }
}

#[test]
fn graph_tile_without_graph_options_is_rejected() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("a history"), "got: {message}");
}

#[test]
fn graph_without_a_history_is_rejected() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      range: 5m",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("needs a history"), "got: {message}");
}

#[test]
fn queried_history_is_accepted_for_a_prometheus_tile() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: query",
    );

    let config = config_from(&yaml_text, None);

    let expected = GraphOptions {
        history: History::Query,
        ..GraphOptions::default()
    };
    assert_eq!(config.widgets, vec![Widget::LineGraph(expected)]);
}

#[test]
fn a_queried_tile_asks_for_history_and_a_local_one_does_not() {
    let queried = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: query\n      range: 15m",
    );
    let local = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: local",
    );

    let queried_request = config_from(&queried, None).widgets[0].history_request();
    let local_request = config_from(&local, None).widgets[0].history_request();

    let request = queried_request.map(|request| request.range);
    assert_eq!(request, Some(Duration::from_secs(15 * 60)));
    assert!(local_request.is_none());
}

#[test]
fn queried_history_is_rejected_for_a_home_assistant_tile() {
    let yaml_text = config_with(
        HOME_SOURCE,
        "  - label: x\n    source: home\n    widget: graph\n    entity: sensor.a\n    graph:\n      history: query",
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("prometheus source"), "got: {message}");
}

#[test]
fn unknown_history_is_rejected() {
    let yaml_text = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    widget: graph\n    query: q\n    graph:\n      history: remote",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("remote"), "got: {message}");
}

const METRICS_TILES: &str = "  - label: x\n    source: home\n    entity: sensor.a";

fn config_with_metrics(metrics_block: &str) -> String {
    format!("{metrics_block}\nsources:\n{HOME_SOURCE}\ntiles:\n{METRICS_TILES}\n")
}

#[test]
fn a_config_with_no_metrics_block_has_no_metrics() {
    let config = config_from(VALID_CONFIG, TOKEN);

    assert!(config.metrics.is_none());
}

#[test]
fn metrics_reads_the_address_and_device_name() {
    let yaml_text = config_with_metrics("metrics:\n  listen: 0.0.0.0:8082\n  device: kitchen");

    let config = config_from(&yaml_text, TOKEN);

    let Some(metrics) = config.metrics else {
        panic!("expected metrics settings");
    };
    assert_eq!(metrics.listen, "0.0.0.0:8082");
    assert_eq!(metrics.device, Some(String::from("kitchen")));
}

#[test]
fn metrics_device_is_not_set_when_the_config_has_no_name() {
    let yaml_text = config_with_metrics("metrics:\n  listen: 0.0.0.0:8082");

    let config = config_from(&yaml_text, TOKEN);

    let Some(metrics) = config.metrics else {
        panic!("expected metrics settings");
    };
    assert_eq!(metrics.device, None);
}

#[test]
fn a_device_name_in_the_config_is_used() {
    assert_eq!(
        metrics_device_name(Some("kitchen"), Some("zugpanel3")),
        "kitchen"
    );
}

#[test]
fn with_no_name_in_the_config_the_panel_is_named_after_its_machine() {
    assert_eq!(metrics_device_name(None, Some("zugpanel3")), "zugpanel3");
}

#[test]
fn with_no_name_at_all_the_panel_is_called_zugpanel() {
    assert_eq!(metrics_device_name(None, None), "zugpanel");
}

#[test]
fn metrics_needs_an_address() {
    let yaml_text = config_with_metrics("metrics:\n  listen: \"\"");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("address to listen on"), "got: {message}");
}

#[test]
fn metrics_rejects_an_empty_device_name() {
    let yaml_text = config_with_metrics("metrics:\n  listen: 0.0.0.0:8082\n  device: \"\"");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("device name"), "got: {message}");
}

#[test]
fn metrics_rejects_unknown_options() {
    let yaml_text = config_with_metrics("metrics:\n  listen: 0.0.0.0:8082\n  colour: red");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("colour"), "got: {message}");
}

#[test]
fn tile_labels_follow_the_tile_order() {
    let config = config_from(VALID_CONFIG, TOKEN);

    assert_eq!(config.tile_labels, vec!["water pressure", "cpu temp"]);
}

const TOGGLE_TILE: &str =
    "  - label: lamp\n    source: home\n    widget: toggle\n    entity: light.example";

#[test]
fn a_toggle_tile_gets_a_toggle_widget_and_an_action() {
    let yaml_text = config_with(HOME_SOURCE, TOGGLE_TILE);

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.widgets, vec![Widget::Toggle]);
    assert_eq!(config.actions.len(), 1);
    assert!(config.actions[0].is_some());
}

#[test]
fn tiles_that_are_not_toggles_have_no_action() {
    let config = config_from(VALID_CONFIG, TOKEN);

    assert_eq!(config.actions.len(), 2);
    assert!(config.actions.iter().all(Option::is_none));
}

#[test]
fn actions_follow_the_tile_order() {
    let tiles = format!(
        "  - label: pressure\n    source: home\n    entity: sensor.a\n{TOGGLE_TILE}\n  - label: more\n    source: home\n    entity: sensor.b"
    );
    let yaml_text = config_with(HOME_SOURCE, &tiles);

    let config = config_from(&yaml_text, TOKEN);

    let has_action: Vec<bool> = config.actions.iter().map(Option::is_some).collect();
    assert_eq!(has_action, vec![false, true, false]);
}

#[test]
fn a_toggle_needs_a_home_assistant_source() {
    let tile = "  - label: lamp\n    source: metrics\n    widget: toggle\n    query: some_metric";
    let yaml_text = config_with(METRICS_SOURCE, tile);

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("home assistant source"), "got: {message}");
}

#[test]
fn a_toggle_needs_an_entity() {
    let tile = "  - label: lamp\n    source: home\n    widget: toggle";
    let yaml_text = config_with(HOME_SOURCE, tile);

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("no entity"), "got: {message}");
}

#[test]
fn a_toggle_needs_the_home_assistant_token() {
    let yaml_text = config_with(HOME_SOURCE, TOGGLE_TILE);

    let message = error_from(&yaml_text, None);

    assert!(message.contains("HA_TOKEN"), "got: {message}");
}

#[test]
fn a_toggle_rejects_graph_options() {
    let tile = format!("{TOGGLE_TILE}\n    graph:\n      history: local");
    let yaml_text = config_with(HOME_SOURCE, &tile);

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("widget: graph"), "got: {message}");
}

const LOCK_TILE: &str =
    "  - label: door\n    source: home\n    widget: lock\n    entity: lock.example";

#[test]
fn a_lock_tile_gets_a_lock_widget_and_an_action() {
    let yaml_text = config_with(HOME_SOURCE, LOCK_TILE);

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.widgets, vec![Widget::Lock]);
    assert_eq!(config.actions.len(), 1);
    assert!(config.actions[0].is_some());
}

#[test]
fn a_lock_needs_a_home_assistant_source() {
    let tile = "  - label: door\n    source: metrics\n    widget: lock\n    query: some_metric";
    let yaml_text = config_with(METRICS_SOURCE, tile);

    let message = error_from(&yaml_text, TOKEN);

    assert!(
        message.contains("a lock needs a home assistant source"),
        "got: {message}"
    );
}

#[test]
fn a_lock_needs_an_entity() {
    let tile = "  - label: door\n    source: home\n    widget: lock";
    let yaml_text = config_with(HOME_SOURCE, tile);

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("no entity"), "got: {message}");
}

#[test]
fn a_lock_needs_a_lock_entity() {
    let tile = "  - label: door\n    source: home\n    widget: lock\n    entity: light.example";
    let yaml_text = config_with(HOME_SOURCE, tile);

    let message = error_from(&yaml_text, TOKEN);

    assert!(
        message.contains("a lock needs a lock. entity"),
        "got: {message}"
    );
}

#[test]
fn a_lock_needs_the_home_assistant_token() {
    let yaml_text = config_with(HOME_SOURCE, LOCK_TILE);

    let message = error_from(&yaml_text, None);

    assert!(message.contains("HA_TOKEN"), "got: {message}");
}

#[test]
fn a_lock_rejects_graph_options() {
    let tile = format!("{LOCK_TILE}\n    graph:\n      history: local");
    let yaml_text = config_with(HOME_SOURCE, &tile);

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("widget: graph"), "got: {message}");
}

// ---------------------------------------------------------------------------
// pages
// ---------------------------------------------------------------------------

// A config that has a pages block after the home assistant source
fn config_with_pages(pages_block: &str) -> String {
    format!("sources:\n{HOME_SOURCE}\n{pages_block}\n")
}

const SENSOR_TILE: &str =
    "      - label: {label}\n        source: home\n        entity: sensor.example";

// A tile for a page, with its label filled in
fn sensor_tile(label: &str) -> String {
    SENSOR_TILE.replace("{label}", label)
}

#[test]
fn a_plain_tiles_list_has_no_pages_and_every_tile_is_on_page_zero() {
    let config = config_from(VALID_CONFIG, TOKEN);

    assert_eq!(config.pages, None);
    assert_eq!(config.tile_pages, vec![0, 0]);
}

#[test]
fn pages_give_their_names_in_order() {
    let yaml_text = config_with_pages(&format!(
        "pages:\n  - name: Lights\n    tiles:\n{}\n  - name: Metrics\n    tiles:\n{}",
        sensor_tile("a"),
        sensor_tile("b"),
    ));

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(
        config.pages,
        Some(vec![String::from("Lights"), String::from("Metrics")])
    );
}

#[test]
fn the_tiles_of_all_pages_are_in_one_list_with_their_page() {
    let yaml_text = config_with_pages(&format!(
        "pages:\n  - name: One\n    tiles:\n{}\n{}\n  - name: Two\n    tiles:\n{}\n  - name: Three\n    tiles:\n{}\n{}",
        sensor_tile("a"),
        sensor_tile("b"),
        sensor_tile("c"),
        sensor_tile("d"),
        sensor_tile("e"),
    ));

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.tile_labels, vec!["a", "b", "c", "d", "e"]);
    assert_eq!(config.tile_pages, vec![0, 0, 1, 2, 2]);
    assert_eq!(config.widgets.len(), 5);
    assert_eq!(config.sources.len(), 5);
    assert_eq!(config.actions.len(), 5);
}

#[test]
fn actions_line_up_with_tiles_across_pages() {
    let toggle = "      - label: lamp\n        source: home\n        widget: toggle\n        entity: light.example";
    let yaml_text = config_with_pages(&format!(
        "pages:\n  - name: One\n    tiles:\n{}\n  - name: Two\n    tiles:\n{}\n{}",
        sensor_tile("a"),
        toggle,
        sensor_tile("b"),
    ));

    let config = config_from(&yaml_text, TOKEN);

    let has_action: Vec<bool> = config.actions.iter().map(Option::is_some).collect();
    assert_eq!(has_action, vec![false, true, false]);
}

#[test]
fn a_single_page_still_has_a_nav_bar() {
    let yaml_text = config_with_pages(&format!(
        "pages:\n  - name: Home\n    tiles:\n{}",
        sensor_tile("a")
    ));

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.pages, Some(vec![String::from("Home")]));
}

#[test]
fn page_names_are_trimmed() {
    let yaml_text = config_with_pages(&format!(
        "pages:\n  - name: \"  Home  \"\n    tiles:\n{}",
        sensor_tile("a")
    ));

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.pages, Some(vec![String::from("Home")]));
}

#[test]
fn tiles_and_pages_together_are_rejected() {
    let yaml_text = config_with_pages(&format!(
        "tiles:\n  - label: a\n    source: home\n    entity: sensor.example\npages:\n  - name: Home\n    tiles:\n{}",
        sensor_tile("b")
    ));

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("either tiles or pages"), "got: {message}");
}

#[test]
fn a_config_with_neither_tiles_nor_pages_is_rejected() {
    let message = error_from(&format!("sources:\n{HOME_SOURCE}\n"), TOKEN);

    assert!(message.contains("no tiles"), "got: {message}");
}

#[test]
fn an_empty_pages_list_is_rejected() {
    let message = error_from(&config_with_pages("pages: []"), TOKEN);

    assert!(message.contains("no pages"), "got: {message}");
}

#[test]
fn a_page_with_no_tiles_is_rejected_by_name() {
    let yaml_text = config_with_pages(&format!(
        "pages:\n  - name: One\n    tiles:\n{}\n  - name: Empty\n    tiles: []",
        sensor_tile("a")
    ));

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("page 2 (Empty)"), "got: {message}");
    assert!(message.contains("no tiles"), "got: {message}");
}

#[test]
fn a_page_with_a_blank_name_is_rejected() {
    let yaml_text = config_with_pages(&format!(
        "pages:\n  - name: \"   \"\n    tiles:\n{}",
        sensor_tile("a")
    ));

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("page 1 needs a name"), "got: {message}");
}

#[test]
fn two_pages_with_the_same_name_are_rejected() {
    let yaml_text = config_with_pages(&format!(
        "pages:\n  - name: Home\n    tiles:\n{}\n  - name: Home\n    tiles:\n{}",
        sensor_tile("a"),
        sensor_tile("b"),
    ));

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("page 2"), "got: {message}");
    assert!(
        message.contains("already a page named Home"),
        "got: {message}"
    );
}

#[test]
fn a_misspelled_page_option_is_rejected() {
    let yaml_text = config_with_pages(&format!(
        "pages:\n  - name: Home\n    tile:\n{}",
        sensor_tile("a")
    ));

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("tile"), "got: {message}");
}

#[test]
fn tile_errors_count_tiles_across_pages() {
    let bad_tile = "      - label: broken\n        source: home";
    let yaml_text = config_with_pages(&format!(
        "pages:\n  - name: One\n    tiles:\n{}\n{}\n  - name: Two\n    tiles:\n{}",
        sensor_tile("a"),
        sensor_tile("b"),
        bad_tile,
    ));

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("tile 3 (broken)"), "got: {message}");
}

// ---------------------------------------------------------------------------
// postgres
// ---------------------------------------------------------------------------

const DATABASE_SOURCE: &str =
    "  database:\n    kind: postgres\n    url: postgres://panel@db.example:5432/readings";

// A config with the database source and the tiles given
fn database_config(tiles: &str) -> String {
    format!("sources:\n{DATABASE_SOURCE}\n{HOME_SOURCE}\n{METRICS_SOURCE}\ntiles:\n{tiles}\n")
}

#[test]
fn a_postgres_tile_with_a_query_is_accepted() {
    let yaml_text = database_config(
        "  - label: temperature\n    source: database\n    query: select value from readings limit 1\n    unit: C",
    );

    let config = config_from(&yaml_text, None);

    assert_eq!(config.sources.len(), 1);
    assert_eq!(config.widgets, vec![Widget::Value]);
}

#[test]
fn a_postgres_source_needs_no_token_but_can_take_a_password() {
    let yaml_text = database_config("  - label: t\n    source: database\n    query: select 1");
    let secrets = Secrets {
        home_assistant_token: None,
        postgres_password: Some(String::from("a password")),
        ntfy_token: None,
    };

    assert!(parse_config(&with_version(&yaml_text), &secrets).is_ok());
}

// ca_cert, the certificate authority of a source with a certificate of its own

// A throwaway certificate authority, made when the tests run, so there is a file to read
// It signs nothing and its key is dropped as soon as it is made
fn test_ca_path() -> String {
    static PATH: OnceLock<String> = OnceLock::new();

    PATH.get_or_init(|| {
        let mut parameters = match CertificateParams::new(Vec::<String>::new()) {
            Ok(parameters) => parameters,
            Err(error) => panic!("could not set up a certificate: {error}"),
        };
        parameters.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        parameters
            .distinguished_name
            .push(DnType::CommonName, "zugpanel test only");

        let key = match KeyPair::generate() {
            Ok(key) => key,
            Err(error) => panic!("could not make a key: {error}"),
        };
        let certificate = match parameters.self_signed(&key) {
            Ok(certificate) => certificate,
            Err(error) => panic!("could not make a certificate: {error}"),
        };

        // cargo gives the tests a folder of their own inside target
        let path = format!("{}/test-ca.pem", env!("CARGO_TARGET_TMPDIR"));
        if let Err(error) = fs::write(&path, certificate.pem()) {
            panic!("could not write {path}: {error}");
        }

        path
    })
    .clone()
}

// A config with one source of this kind, with the ca_cert line given, and a tile that uses it
fn config_with_ca_cert(source_kind: &str, ca_cert_line: &str) -> String {
    let (url, tile) = match source_kind {
        "homeassistant" => (
            "https://home.example:8123",
            "  - label: t\n    source: s\n    entity: sensor.a",
        ),
        "prometheus" => (
            "https://metrics.example:9090",
            "  - label: t\n    source: s\n    query: up",
        ),
        _ => (
            "postgres://panel@db.example:5432/readings",
            "  - label: t\n    source: s\n    query: select 1",
        ),
    };

    format!(
        "sources:\n  s:\n    kind: {source_kind}\n    url: {url}\n{ca_cert_line}\ntiles:\n{tile}\n"
    )
}

const SOURCE_KINDS: [&str; 3] = ["homeassistant", "prometheus", "postgres"];

#[test]
fn every_kind_of_source_can_name_a_ca_cert_file() {
    for kind in SOURCE_KINDS {
        let line = format!("    ca_cert: {}", test_ca_path());
        let yaml_text = config_with_ca_cert(kind, &line);

        let result = parse_config(&with_version(&yaml_text), &secrets_with_token(TOKEN));

        assert!(result.is_ok(), "{kind}: {:?}", result.err());
    }
}

#[test]
fn a_toggle_and_a_thermostat_and_a_dimmer_use_the_ca_cert_too() {
    for widget in ["toggle", "climate", "dimmer"] {
        let yaml_text = format!(
            "sources:\n  s:\n    kind: homeassistant\n    url: https://home.example:8123\n    ca_cert: {}\ntiles:\n  - label: t\n    source: s\n    entity: light.a\n    widget: {widget}\n",
            test_ca_path()
        );

        let result = parse_config(&with_version(&yaml_text), &secrets_with_token(TOKEN));

        assert!(result.is_ok(), "{widget}: {:?}", result.err());
    }
}

#[test]
fn a_ca_cert_file_that_is_missing_names_the_tile_and_the_path() {
    for kind in SOURCE_KINDS {
        let yaml_text = config_with_ca_cert(kind, "    ca_cert: /no/such/folder/ca.pem");

        let message = error_from(&yaml_text, TOKEN);

        assert!(message.contains("tile 1 (t)"), "{kind}: {message}");
        assert!(
            message.contains("/no/such/folder/ca.pem"),
            "{kind}: {message}"
        );
    }
}

#[test]
fn a_ca_cert_with_nothing_in_it_is_rejected() {
    for kind in SOURCE_KINDS {
        let yaml_text = config_with_ca_cert(kind, "    ca_cert: \"  \"");

        let message = error_from(&yaml_text, TOKEN);

        assert!(message.contains("ca_cert"), "{kind}: {message}");
        assert!(message.contains("empty"), "{kind}: {message}");
    }
}

#[test]
fn a_source_with_no_ca_cert_trusts_the_public_authorities() {
    for kind in SOURCE_KINDS {
        let yaml_text = config_with_ca_cert(kind, "");

        let result = parse_config(&with_version(&yaml_text), &secrets_with_token(TOKEN));

        assert!(result.is_ok(), "{kind}: {:?}", result.err());
    }
}

#[test]
fn a_postgres_tile_needs_a_query() {
    let message = error_from(&database_config("  - label: t\n    source: database"), None);

    assert!(message.contains("needs a query"), "got: {message}");
    assert!(message.contains("tile 1 (t)"), "got: {message}");
}

#[test]
fn a_postgres_tile_with_an_empty_query_is_rejected() {
    let yaml_text = database_config("  - label: t\n    source: database\n    query: \"  \"");

    let message = error_from(&yaml_text, None);

    assert!(message.contains("query is empty"), "got: {message}");
}

#[test]
fn a_postgres_tile_has_no_entity() {
    let yaml_text = database_config(
        "  - label: t\n    source: database\n    query: select 1\n    entity: sensor.example",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("no entity"), "got: {message}");
}

#[test]
fn a_postgres_url_with_no_user_is_rejected_naming_the_tile() {
    let yaml_text = "sources:\n  database:\n    kind: postgres\n    url: postgres://db.example/readings\ntiles:\n  - label: t\n    source: database\n    query: select 1\n";

    let message = error_from(yaml_text, None);

    assert!(message.contains("tile 1 (t)"), "got: {message}");
    assert!(message.contains("needs a user"), "got: {message}");
}

#[test]
fn a_graph_of_postgres_history_needs_a_history_query() {
    let yaml_text = database_config(
        "  - label: t\n    source: database\n    query: select 1\n    widget: graph\n    graph:\n      history: query",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("history_query"), "got: {message}");
}

#[test]
fn a_graph_of_postgres_history_with_a_history_query_asks_for_history() {
    let yaml_text = database_config(
        "  - label: t\n    source: database\n    query: select 1\n    history_query: select now(), 1.0::float8\n    widget: graph\n    graph:\n      history: query\n      range: 30m",
    );

    let config = config_from(&yaml_text, None);

    let request = config.widgets[0].history_request();
    assert_eq!(
        request.map(|request| request.range),
        Some(Duration::from_secs(30 * 60))
    );
}

#[test]
fn a_postgres_graph_can_still_keep_its_own_history() {
    let yaml_text = database_config(
        "  - label: t\n    source: database\n    query: select 1\n    widget: graph\n    graph:\n      history: local",
    );

    let config = config_from(&yaml_text, None);

    assert_eq!(config.widgets[0].history_request(), None);
}

#[test]
fn a_history_query_nothing_uses_is_rejected() {
    let on_a_value = database_config(
        "  - label: t\n    source: database\n    query: select 1\n    history_query: select now(), 1.0::float8",
    );
    let on_a_local_graph = database_config(
        "  - label: t\n    source: database\n    query: select 1\n    history_query: select now(), 1.0::float8\n    widget: graph\n    graph:\n      history: local",
    );

    for yaml_text in [on_a_value, on_a_local_graph] {
        let message = error_from(&yaml_text, None);

        assert!(
            message.contains("history_query is only used"),
            "got: {message}"
        );
    }
}

#[test]
fn an_empty_history_query_is_rejected() {
    let yaml_text = database_config(
        "  - label: t\n    source: database\n    query: select 1\n    history_query: \"\"\n    widget: graph\n    graph:\n      history: query",
    );

    let message = error_from(&yaml_text, None);

    assert!(message.contains("history_query is empty"), "got: {message}");
}

#[test]
fn a_history_query_on_other_sources_is_rejected() {
    let on_home_assistant = database_config(
        "  - label: t\n    source: home\n    entity: sensor.example\n    history_query: select 1",
    );
    let on_prometheus = database_config(
        "  - label: t\n    source: metrics\n    query: up\n    history_query: select 1",
    );

    for yaml_text in [on_home_assistant, on_prometheus] {
        let message = error_from(&yaml_text, TOKEN);

        assert!(
            message.contains("history_query is for a postgres"),
            "got: {message}"
        );
    }
}

#[test]
fn a_postgres_tile_cannot_be_a_toggle() {
    let yaml_text = database_config(
        "  - label: t\n    source: database\n    query: select 1\n    widget: toggle",
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("home assistant source"), "got: {message}");
}

// ---------------------------------------------------------------------------
// thermostats
// ---------------------------------------------------------------------------

const THERMOSTAT_TILE: &str =
    "  - label: living room\n    source: home\n    widget: climate\n    entity: climate.example";

#[test]
fn a_climate_tile_is_a_thermostat_with_a_target_action() {
    let yaml_text = config_with(HOME_SOURCE, THERMOSTAT_TILE);

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.widgets, vec![Widget::Climate]);
    assert!(config.target_actions[0].is_some());
    // it is not a toggle
    assert!(config.actions[0].is_none());
}

#[test]
fn only_a_climate_tile_has_a_target_action() {
    let yaml_text = config_with(
        HOME_SOURCE,
        &format!(
            "{THERMOSTAT_TILE}\n{TOGGLE_TILE}\n  - label: plain\n    source: home\n    entity: sensor.example"
        ),
    );

    let config = config_from(&yaml_text, TOKEN);

    let has_target: Vec<bool> = config.target_actions.iter().map(Option::is_some).collect();
    let has_toggle: Vec<bool> = config.actions.iter().map(Option::is_some).collect();
    assert_eq!(has_target, vec![true, false, false]);
    assert_eq!(has_toggle, vec![false, true, false]);
}

#[test]
fn a_climate_tile_may_name_the_unit_for_a_thermostat_that_does_not_report_one() {
    let tile = format!("{THERMOSTAT_TILE}\n    unit: F");

    let config = config_from(&config_with(HOME_SOURCE, &tile), TOKEN);

    assert_eq!(config.widgets, vec![Widget::Climate]);
}

#[test]
fn another_home_assistant_tile_still_may_not_name_a_unit() {
    let tile = "  - label: t\n    source: home\n    entity: sensor.example\n    unit: F";

    let message = error_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert!(message.contains("remove unit"), "got: {message}");
}

#[test]
fn a_climate_tile_needs_an_entity() {
    let tile = "  - label: t\n    source: home\n    widget: climate";

    let message = error_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert!(message.contains("no entity"), "got: {message}");
}

#[test]
fn a_climate_tile_needs_the_home_assistant_token() {
    let message = error_from(&config_with(HOME_SOURCE, THERMOSTAT_TILE), None);

    assert!(message.contains("HA_TOKEN"), "got: {message}");
}

#[test]
fn a_climate_tile_needs_a_home_assistant_source() {
    let tile = "  - label: t\n    source: metrics\n    widget: climate\n    query: up";

    let message = error_from(&config_with(METRICS_SOURCE, tile), TOKEN);

    assert!(message.contains("home assistant source"), "got: {message}");
}

#[test]
fn a_climate_tile_rejects_a_query() {
    let tile = format!("{THERMOSTAT_TILE}\n    query: up");

    let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

    assert!(message.contains("no query"), "got: {message}");
}

#[test]
fn a_climate_tile_rejects_graph_options() {
    let tile = format!("{THERMOSTAT_TILE}\n    graph:\n      history: local");

    let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

    assert!(
        message.contains("graph options need widget: graph"),
        "got: {message}"
    );
}

#[test]
fn thermostats_on_pages_line_up_with_their_tiles() {
    let yaml_text = format!(
        "sources:\n{HOME_SOURCE}\npages:\n  - name: One\n    tiles:\n      - label: a\n        source: home\n        entity: sensor.example\n  - name: Two\n    tiles:\n      - label: b\n        source: home\n        widget: climate\n        entity: climate.example\n"
    );

    let config = config_from(&yaml_text, TOKEN);

    let has_target: Vec<bool> = config.target_actions.iter().map(Option::is_some).collect();
    assert_eq!(has_target, vec![false, true]);
    assert_eq!(config.tile_pages, vec![0, 1]);
}

// ---------------------------------------------------------------------------
// display
// ---------------------------------------------------------------------------

fn config_with_display(display_block: &str) -> String {
    format!("{display_block}\nsources:\n{HOME_SOURCE}\ntiles:\n{METRICS_TILES}\n")
}

#[test]
fn a_config_with_no_display_block_uses_the_default_framebuffer() {
    let config = config_from(VALID_CONFIG, TOKEN);

    assert_eq!(config.display.framebuffer, None);
}

#[test]
fn a_display_block_names_the_framebuffer() {
    let yaml_text = config_with_display("display:\n  framebuffer: /dev/fb1");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.display.framebuffer.as_deref(), Some("/dev/fb1"));
}

#[test]
fn a_display_block_without_a_framebuffer_uses_the_default() {
    let yaml_text = config_with_display("display: {}");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.display.framebuffer, None);
}

#[test]
fn spaces_around_the_framebuffer_are_dropped() {
    let yaml_text = config_with_display("display:\n  framebuffer: \"  /dev/fb2 \"");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.display.framebuffer.as_deref(), Some("/dev/fb2"));
}

#[test]
fn an_empty_framebuffer_is_rejected() {
    for empty in ["\"\"", "\"   \""] {
        let yaml_text = config_with_display(&format!("display:\n  framebuffer: {empty}"));

        let message = error_from(&yaml_text, TOKEN);

        assert!(
            message.contains("framebuffer must not be empty"),
            "got: {message}"
        );
    }
}

#[test]
fn an_unknown_display_setting_is_rejected() {
    let yaml_text = config_with_display("display:\n  framebufer: /dev/fb1");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("framebufer"), "got: {message}");
}

// ---------------------------------------------------------------------------
// zugpanel info
// ---------------------------------------------------------------------------

const ZUGPANEL_INFO_TILE: &str = "  - label: panel\n    widget: zugpanel_info";

#[test]
fn a_zugpanel_info_tile_needs_no_source() {
    let config = config_from(&config_with(HOME_SOURCE, ZUGPANEL_INFO_TILE), TOKEN);

    assert_eq!(config.widgets, vec![Widget::ZugpanelInfo]);
    assert_eq!(config.tile_labels, vec![String::from("panel")]);
}

#[test]
fn a_config_of_only_zugpanel_info_tiles_needs_no_sources_at_all() {
    let yaml_text = format!("tiles:\n{ZUGPANEL_INFO_TILE}\n");

    let config = config_from(&yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::ZugpanelInfo]);
    assert_eq!(config.sources.len(), 1);
}

#[test]
fn a_zugpanel_info_tile_has_nothing_to_tap_and_no_thermostat() {
    let config = config_from(&config_with(HOME_SOURCE, ZUGPANEL_INFO_TILE), TOKEN);

    assert!(config.actions[0].is_none());
    assert!(config.target_actions[0].is_none());
}

#[test]
fn the_source_of_a_zugpanel_info_tile_answers_with_its_label() {
    let config = config_from(&config_with(HOME_SOURCE, ZUGPANEL_INFO_TILE), TOKEN);

    let reading = match config.sources[0].current_value() {
        Ok(reading) => reading,
        Err(message) => panic!("expected an answer, got: {message}"),
    };

    assert_eq!(reading.label, "panel");
}

#[test]
fn a_zugpanel_info_tile_sits_among_other_tiles() {
    let tiles = format!("{ZUGPANEL_INFO_TILE}\n{SENSOR_FOR_ZUGPANEL_INFO_TESTS}");

    let config = config_from(&config_with(HOME_SOURCE, &tiles), TOKEN);

    assert_eq!(config.widgets, vec![Widget::ZugpanelInfo, Widget::Value]);
    assert_eq!(config.sources.len(), 2);
}

const SENSOR_FOR_ZUGPANEL_INFO_TESTS: &str =
    "  - label: sensor\n    source: home\n    entity: sensor.example";

#[test]
fn a_zugpanel_info_tile_may_be_on_a_page() {
    let yaml_text = config_with_pages(
        "pages:\n  - name: One\n    tiles:\n      - label: panel\n        widget: zugpanel_info\n",
    );

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.widgets, vec![Widget::ZugpanelInfo]);
}

#[test]
fn a_zugpanel_info_tile_refuses_the_settings_it_cannot_use() {
    for (setting, line) in [
        ("source", "    source: home"),
        ("entity", "    entity: sensor.example"),
        ("query", "    query: up"),
        ("history_query", "    history_query: select 1"),
        ("unit", "    unit: ms"),
    ] {
        let tile = format!("{ZUGPANEL_INFO_TILE}\n{line}");

        let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

        assert!(
            message.contains(&format!("a zugpanel_info tile has no {setting}")),
            "{setting}: got: {message}"
        );
    }
}

#[test]
fn a_zugpanel_info_tile_refuses_graph_options() {
    let tile = format!("{ZUGPANEL_INFO_TILE}\n    graph:\n      history: local");

    let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

    assert!(
        message.contains("graph options need widget: graph"),
        "got: {message}"
    );
}

// ---------------------------------------------------------------------------
// clock
// ---------------------------------------------------------------------------

const CLOCK_TILE: &str = "  - label: time\n    widget: clock";

#[test]
fn a_clock_tile_needs_no_source() {
    let config = config_from(&config_with(HOME_SOURCE, CLOCK_TILE), TOKEN);

    assert_eq!(config.widgets, vec![Widget::Clock]);
    assert_eq!(config.tile_labels, vec![String::from("time")]);
}

#[test]
fn a_clock_tile_is_a_24_hour_clock_when_the_config_says_nothing() {
    let config = config_from(&config_with(HOME_SOURCE, CLOCK_TILE), TOKEN);

    assert_eq!(config.tile_twelve_hour_clocks, vec![false]);
}

#[test]
fn a_clock_tile_with_hours_12_is_a_12_hour_clock() {
    let tile = "  - label: time\n    widget: clock\n    hours: 12";

    let config = config_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert_eq!(config.tile_twelve_hour_clocks, vec![true]);
}

#[test]
fn a_clock_tile_with_hours_24_is_a_24_hour_clock() {
    let tile = "  - label: time\n    widget: clock\n    hours: 24";

    let config = config_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert_eq!(config.tile_twelve_hour_clocks, vec![false]);
}

#[test]
fn each_clock_tile_has_its_own_hours() {
    let tiles = "  - label: one\n    widget: clock\n    hours: 12\n  - label: two\n    widget: clock\n  - label: three\n    widget: clock\n    hours: 24";

    let config = config_from(&config_with(HOME_SOURCE, tiles), TOKEN);

    assert_eq!(config.tile_twelve_hour_clocks, vec![true, false, false]);
}

#[test]
fn hours_other_than_12_and_24_are_an_error() {
    for bad in ["0", "1", "11", "13", "25", "48"] {
        let tile = format!("  - label: time\n    widget: clock\n    hours: {bad}");

        let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

        assert!(
            message.contains("hours is") && message.contains("use 12 or 24"),
            "{bad}: {message}"
        );
    }
}

#[test]
fn hours_that_is_not_a_whole_number_is_an_error() {
    for bad in ["twelve", "12.5", "-12", "\"12h\""] {
        let tile = format!("  - label: time\n    widget: clock\n    hours: {bad}");

        let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

        assert!(message.contains("hours"), "{bad}: {message}");
    }
}

#[test]
fn hours_on_a_tile_that_is_not_a_clock_is_an_error() {
    let tile = "  - label: sys\n    widget: system\n    hours: 12";

    let message = error_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert!(message.contains("hours is for a clock tile"), "{message}");
    assert!(message.contains("needs widget: clock"), "{message}");
}

#[test]
fn other_tiles_are_never_a_12_hour_clock() {
    let tiles =
        "  - label: time\n    widget: clock\n    hours: 12\n  - label: sys\n    widget: system";

    let config = config_from(&config_with(HOME_SOURCE, tiles), TOKEN);

    assert_eq!(config.tile_twelve_hour_clocks, vec![true, false]);
}

#[test]
fn a_config_of_only_clock_tiles_needs_no_sources_at_all() {
    let yaml_text = format!("tiles:\n{CLOCK_TILE}\n");

    let config = config_from(&yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::Clock]);
}

#[test]
fn a_clock_tile_has_nothing_to_tap_and_no_thermostat() {
    let config = config_from(&config_with(HOME_SOURCE, CLOCK_TILE), TOKEN);

    assert!(config.actions[0].is_none());
    assert!(config.target_actions[0].is_none());
}

#[test]
fn the_source_of_a_clock_tile_answers_with_its_label() {
    let config = config_from(&config_with(HOME_SOURCE, CLOCK_TILE), TOKEN);

    let reading = match config.sources[0].current_value() {
        Ok(reading) => reading,
        Err(message) => panic!("expected an answer, got: {message}"),
    };

    assert_eq!(reading.label, "time");
}

#[test]
fn a_clock_tile_may_be_on_a_page() {
    let yaml_text = config_with_pages(
        "pages:\n  - name: One\n    tiles:\n      - label: time\n        widget: clock\n",
    );

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.widgets, vec![Widget::Clock]);
}

#[test]
fn a_clock_tile_refuses_the_settings_it_cannot_use() {
    for (setting, line) in [
        ("source", "    source: home"),
        ("entity", "    entity: sensor.example"),
        ("query", "    query: up"),
        ("history_query", "    history_query: select 1"),
        ("unit", "    unit: ms"),
    ] {
        let tile = format!("{CLOCK_TILE}\n{line}");

        let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

        assert!(
            message.contains(&format!("a clock tile has no {setting}")),
            "{setting}: got: {message}"
        );
    }
}

#[test]
fn a_clock_tile_refuses_graph_options() {
    let tile = format!("{CLOCK_TILE}\n    graph:\n      history: local");

    let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

    assert!(
        message.contains("graph options need widget: graph"),
        "got: {message}"
    );
}

#[test]
fn a_clock_tile_is_asked_like_any_other_tile_with_no_rate_of_its_own() {
    let tiles = format!("{CLOCK_TILE}\n{POLLED_TILE}");
    let yaml_text = format!(
        "poll_interval: 30s\n{}",
        config_with(METRICS_SOURCE, &tiles)
    );

    let config = config_from(&yaml_text, TOKEN);

    // the clock follows the interval of the whole file, like the tile next to it
    assert_eq!(config.poll_intervals, vec![seconds(30), seconds(30)]);
}

// ---------------------------------------------------------------------------
// events, the notices of an ntfy source
// ---------------------------------------------------------------------------

const NTFY_SOURCE: &str =
    "  alerts:\n    kind: ntfy\n    url: http://ntfy.example\n    topics: [homelab, home]";
const EVENTS_TILE: &str = "  - label: Events\n    source: alerts\n    widget: events";

#[test]
fn an_events_tile_with_an_ntfy_source_is_valid() {
    let config = config_from(&config_with(NTFY_SOURCE, EVENTS_TILE), None);

    assert_eq!(config.widgets, vec![Widget::Events]);
    assert_eq!(config.tile_labels, vec![String::from("Events")]);
    assert!(config.actions[0].is_none());
    assert!(config.target_actions[0].is_none());
}

#[test]
fn an_ntfy_source_works_with_a_token_and_without_one() {
    let yaml_text = config_with(NTFY_SOURCE, EVENTS_TILE);
    let with_token = Secrets {
        ntfy_token: Some(String::from("tk_example")),
        ..Secrets::default()
    };

    assert!(parse_config(&with_version(&yaml_text), &with_token).is_ok());
    assert!(parse_config(&with_version(&yaml_text), &Secrets::default()).is_ok());
}

#[test]
fn an_ntfy_source_needs_topics() {
    let source = "  alerts:\n    kind: ntfy\n    url: http://ntfy.example";

    let message = error_from(&config_with(source, EVENTS_TILE), None);

    assert!(message.contains("topics"), "got: {message}");
}

#[test]
fn an_ntfy_source_with_an_empty_list_of_topics_is_refused() {
    let source = "  alerts:\n    kind: ntfy\n    url: http://ntfy.example\n    topics: []";

    let message = error_from(&config_with(source, EVENTS_TILE), None);

    assert!(message.contains("at least one topic"), "got: {message}");
    assert!(message.contains("Events"), "got: {message}");
}

#[test]
fn a_topic_that_is_not_a_name_is_refused() {
    let source =
        "  alerts:\n    kind: ntfy\n    url: http://ntfy.example\n    topics: [\"home/lab\"]";

    let message = error_from(&config_with(source, EVENTS_TILE), None);

    assert!(message.contains("home/lab"), "got: {message}");
    assert!(
        message.contains("not the name of an ntfy topic"),
        "got: {message}"
    );
}

#[test]
fn an_events_tile_needs_an_ntfy_source() {
    let tile = "  - label: Events\n    source: home\n    widget: events";

    let message = error_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert!(
        message.contains("an events tile needs an ntfy source"),
        "got: {message}"
    );
}

#[test]
fn an_events_tile_with_no_source_asks_for_one() {
    let tile = "  - label: Events\n    widget: events";

    let message = error_from(&config_with(NTFY_SOURCE, tile), None);

    assert!(message.contains("needs a source"), "got: {message}");
}

#[test]
fn an_ntfy_source_is_only_for_events_tiles() {
    let tile = "  - label: x\n    source: alerts\n    query: up";

    let message = error_from(&config_with(NTFY_SOURCE, tile), None);

    assert!(
        message.contains("an ntfy source is for widget: events"),
        "got: {message}"
    );
}

#[test]
fn an_events_tile_refuses_the_settings_it_cannot_use() {
    for (setting, line) in [
        ("entity", "    entity: sensor.example"),
        ("query", "    query: up"),
        ("history_query", "    history_query: select 1"),
        ("unit", "    unit: ms"),
    ] {
        let tile = format!("{EVENTS_TILE}\n{line}");

        let message = error_from(&config_with(NTFY_SOURCE, &tile), None);

        assert!(
            message.contains(&format!("an events tile has no {setting}")),
            "{setting}: got: {message}"
        );
    }
}

#[test]
fn an_events_tile_refuses_graph_options() {
    let tile = format!("{EVENTS_TILE}\n    graph:\n      history: local");

    let message = error_from(&config_with(NTFY_SOURCE, &tile), None);

    assert!(
        message.contains("graph options need widget: graph"),
        "got: {message}"
    );
}

#[test]
fn an_ntfy_source_with_a_setting_nobody_knows_is_refused() {
    let source = format!("{NTFY_SOURCE}\n    token: tk_in_the_yaml");

    let message = error_from(&config_with(&source, EVENTS_TILE), None);

    // a token never goes in the file, it comes from NTFY_TOKEN
    assert!(message.contains("token"), "got: {message}");
}

#[test]
fn an_events_tile_may_be_on_a_page() {
    let yaml_text = format!(
        "sources:\n{NTFY_SOURCE}\npages:\n  - name: Alerts\n    tiles:\n      - label: Events\n        source: alerts\n        widget: events\n"
    );

    let config = config_from(&yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::Events]);
    assert_eq!(config.pages, Some(vec![String::from("Alerts")]));
}

#[test]
fn an_events_tile_is_asked_at_the_interval_of_its_source() {
    let source = format!("{NTFY_SOURCE}\n    poll_interval: 15s");

    let config = config_from(&config_with(&source, EVENTS_TILE), None);

    assert_eq!(config.poll_intervals, vec![seconds(15)]);
}

#[test]
fn an_events_tile_with_no_interval_of_its_own_follows_the_whole_file() {
    let yaml_text = format!(
        "poll_interval: 30s\n{}",
        config_with(NTFY_SOURCE, EVENTS_TILE)
    );

    let config = config_from(&yaml_text, None);

    assert_eq!(config.poll_intervals, vec![seconds(30)]);
}

#[test]
fn an_ntfy_source_with_a_ca_cert_that_is_not_there_is_refused() {
    let source = format!("{NTFY_SOURCE}\n    ca_cert: /definitely/not/here.pem");

    let message = error_from(&config_with(&source, EVENTS_TILE), None);

    assert!(message.contains("could not read ca_cert"), "got: {message}");
}

#[test]
fn tiles_after_an_events_tile_have_no_room_and_the_check_says_so() {
    let yaml_text = format!(
        "version: \"1\"\nlayout:\n  columns: 2\n  rows: 3\nsources:\n{NTFY_SOURCE}\npages:\n  - name: Alerts\n    tiles:\n      - label: Events\n        source: alerts\n        widget: events\n      - label: Late\n        widget: clock\n"
    );
    let path = write_temporary_config("events-and-more.yaml", &yaml_text);

    let summary = summary_from(&path);

    assert_eq!(summary.warnings.len(), 1, "{:?}", summary.warnings);
    assert!(
        summary.warnings[0].contains("\"Late\""),
        "{:?}",
        summary.warnings
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn an_events_tile_alone_on_its_page_gives_no_warning() {
    let yaml_text = format!(
        "version: \"1\"\nlayout:\n  columns: 2\n  rows: 3\nsources:\n{NTFY_SOURCE}\npages:\n  - name: Alerts\n    tiles:\n      - label: Events\n        source: alerts\n        widget: events\n"
    );
    let path = write_temporary_config("events-alone.yaml", &yaml_text);

    let summary = summary_from(&path);

    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);
    let _ = std::fs::remove_file(path);
}

// ---------------------------------------------------------------------------
// network
// ---------------------------------------------------------------------------

const NETWORK_TILE: &str = "  - label: network\n    widget: network";

#[test]
fn a_network_tile_needs_no_source() {
    let config = config_from(&config_with(HOME_SOURCE, NETWORK_TILE), TOKEN);

    assert_eq!(config.widgets, vec![Widget::Network]);
    assert_eq!(config.tile_labels, vec![String::from("network")]);
}

#[test]
fn a_config_of_only_network_tiles_needs_no_sources_at_all() {
    let yaml_text = format!("tiles:\n{NETWORK_TILE}\n");

    let config = config_from(&yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::Network]);
    assert_eq!(config.sources.len(), 1);
}

#[test]
fn a_network_tile_has_nothing_to_tap_and_no_thermostat() {
    let config = config_from(&config_with(HOME_SOURCE, NETWORK_TILE), TOKEN);

    assert!(config.actions[0].is_none());
    assert!(config.target_actions[0].is_none());
}

#[test]
fn the_source_of_a_network_tile_answers_with_its_label() {
    let config = config_from(&config_with(HOME_SOURCE, NETWORK_TILE), TOKEN);

    let reading = match config.sources[0].current_value() {
        Ok(reading) => reading,
        Err(message) => panic!("expected an answer, got: {message}"),
    };

    assert_eq!(reading.label, "network");
}

#[test]
fn a_network_tile_may_be_on_a_page() {
    let yaml_text = config_with_pages(
        "pages:\n  - name: One\n    tiles:\n      - label: network\n        widget: network\n",
    );

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.widgets, vec![Widget::Network]);
}

#[test]
fn a_network_tile_refuses_the_settings_it_cannot_use() {
    for (setting, line) in [
        ("source", "    source: home"),
        ("entity", "    entity: sensor.example"),
        ("query", "    query: up"),
        ("history_query", "    history_query: select 1"),
        ("unit", "    unit: ms"),
    ] {
        let tile = format!("{NETWORK_TILE}\n{line}");

        let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

        assert!(
            message.contains(&format!("a network tile has no {setting}")),
            "{setting}: got: {message}"
        );
    }
}

#[test]
fn a_network_tile_refuses_graph_options() {
    let tile = format!("{NETWORK_TILE}\n    graph:\n      history: local");

    let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

    assert!(
        message.contains("graph options need widget: graph"),
        "got: {message}"
    );
}

// ---------------------------------------------------------------------------
// log
// ---------------------------------------------------------------------------

const LOG_TILE: &str = "  - label: errors\n    widget: log";

#[test]
fn a_log_tile_needs_no_source() {
    let config = config_from(&config_with(HOME_SOURCE, LOG_TILE), TOKEN);

    assert_eq!(config.widgets, vec![Widget::Log]);
    assert_eq!(config.tile_labels, vec![String::from("errors")]);
}

#[test]
fn a_config_of_only_a_log_tile_needs_no_sources_at_all() {
    let yaml_text = format!("tiles:\n{LOG_TILE}\n");

    let config = config_from(&yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::Log]);
    assert_eq!(config.sources.len(), 1);
}

#[test]
fn a_log_tile_has_nothing_to_tap_and_no_thermostat() {
    let config = config_from(&config_with(HOME_SOURCE, LOG_TILE), TOKEN);

    assert!(config.actions[0].is_none());
    assert!(config.target_actions[0].is_none());
}

#[test]
fn the_source_of_a_log_tile_answers_with_its_label() {
    let config = config_from(&config_with(HOME_SOURCE, LOG_TILE), TOKEN);

    let reading = match config.sources[0].current_value() {
        Ok(reading) => reading,
        Err(message) => panic!("expected an answer, got: {message}"),
    };

    assert_eq!(reading.label, "errors");
}

#[test]
fn a_log_tile_may_be_on_a_page() {
    let yaml_text = config_with_pages(
        "pages:\n  - name: One\n    tiles:\n      - label: errors\n        widget: log\n",
    );

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.widgets, vec![Widget::Log]);
}

#[test]
fn a_log_tile_refuses_the_settings_it_cannot_use() {
    for (setting, line) in [
        ("source", "    source: home"),
        ("entity", "    entity: sensor.example"),
        ("query", "    query: up"),
        ("history_query", "    history_query: select 1"),
        ("unit", "    unit: ms"),
    ] {
        let tile = format!("{LOG_TILE}\n{line}");

        let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

        assert!(
            message.contains(&format!("a log tile has no {setting}")),
            "{setting}: got: {message}"
        );
    }
}

#[test]
fn a_log_tile_refuses_graph_options() {
    let tile = format!("{LOG_TILE}\n    graph:\n      history: local");

    let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

    assert!(
        message.contains("graph options need widget: graph"),
        "got: {message}"
    );
}

// ---------------------------------------------------------------------------
// hardware
// ---------------------------------------------------------------------------

const HARDWARE_TILE: &str = "  - label: board\n    widget: hardware";

#[test]
fn a_hardware_tile_needs_no_source() {
    let config = config_from(&config_with(HOME_SOURCE, HARDWARE_TILE), TOKEN);

    assert_eq!(config.widgets, vec![Widget::Hardware]);
    assert_eq!(config.tile_labels, vec![String::from("board")]);
}

#[test]
fn a_config_of_only_hardware_tiles_needs_no_sources_at_all() {
    let yaml_text = format!("tiles:\n{HARDWARE_TILE}\n");

    let config = config_from(&yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::Hardware]);
    assert_eq!(config.sources.len(), 1);
}

#[test]
fn a_hardware_tile_has_nothing_to_tap_and_no_thermostat() {
    let config = config_from(&config_with(HOME_SOURCE, HARDWARE_TILE), TOKEN);

    assert!(config.actions[0].is_none());
    assert!(config.target_actions[0].is_none());
}

#[test]
fn the_source_of_a_hardware_tile_answers_with_its_label() {
    let config = config_from(&config_with(HOME_SOURCE, HARDWARE_TILE), TOKEN);

    let reading = match config.sources[0].current_value() {
        Ok(reading) => reading,
        Err(message) => panic!("expected an answer, got: {message}"),
    };

    assert_eq!(reading.label, "board");
}

#[test]
fn a_hardware_tile_may_be_on_a_page() {
    let yaml_text = config_with_pages(
        "pages:\n  - name: One\n    tiles:\n      - label: board\n        widget: hardware\n",
    );

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.widgets, vec![Widget::Hardware]);
}

#[test]
fn a_hardware_tile_refuses_the_settings_it_cannot_use() {
    for (setting, line) in [
        ("source", "    source: home"),
        ("entity", "    entity: sensor.example"),
        ("query", "    query: up"),
        ("history_query", "    history_query: select 1"),
        ("unit", "    unit: ms"),
    ] {
        let tile = format!("{HARDWARE_TILE}\n{line}");

        let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

        assert!(
            message.contains(&format!("a hardware tile has no {setting}")),
            "{setting}: got: {message}"
        );
    }
}

#[test]
fn a_hardware_tile_refuses_graph_options() {
    let tile = format!("{HARDWARE_TILE}\n    graph:\n      history: local");

    let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

    assert!(
        message.contains("graph options need widget: graph"),
        "got: {message}"
    );
}

#[test]
fn another_tile_with_no_source_is_told_to_name_one() {
    let tile = "  - label: t\n    entity: sensor.example";

    let message = error_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert!(message.contains("needs a source"), "got: {message}");
    assert!(message.contains("home"), "got: {message}");
}

#[test]
fn a_system_tile_needs_no_source() {
    let config = config_from(&config_with(HOME_SOURCE, SYSTEM_TILE), TOKEN);

    assert_eq!(config.widgets, vec![Widget::System]);
    assert_eq!(config.tile_labels, vec![String::from("machine")]);
}

#[test]
fn a_config_of_only_system_tiles_needs_no_sources_at_all() {
    let yaml_text = format!("tiles:\n{SYSTEM_TILE}\n");

    let config = config_from(&yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::System]);
    assert_eq!(config.sources.len(), 1);
}

#[test]
fn a_system_tile_refuses_the_settings_it_cannot_use() {
    for (setting, line) in [
        ("source", "    source: home"),
        ("entity", "    entity: sensor.example"),
        ("query", "    query: up"),
        ("history_query", "    history_query: select 1"),
        ("unit", "    unit: ms"),
    ] {
        let tile = format!("{SYSTEM_TILE}\n{line}");

        let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

        assert!(
            message.contains(&format!("a system tile has no {setting}")),
            "{setting}: got: {message}"
        );
    }
}

// ---------------------------------------------------------------------------
// rotating the pages
// ---------------------------------------------------------------------------

// Two pages, with the layout block in front of them
fn config_with_layout_and_two_pages(layout_block: &str) -> String {
    let first = sensor_tile("first");
    let second = sensor_tile("second");

    format!(
        "{layout_block}sources:\n{HOME_SOURCE}\npages:\n  - name: One\n    tiles:\n{first}\n  - name: Two\n    tiles:\n{second}\n"
    )
}

#[test]
fn pages_do_not_rotate_unless_asked() {
    let config = config_from(&config_with_layout_and_two_pages(""), TOKEN);

    assert_eq!(config.rotate_every, None);
}

#[test]
fn rotate_seconds_is_how_long_each_page_is_shown() {
    let layout = "layout:\n  rotate_seconds: 20\n";

    let config = config_from(&config_with_layout_and_two_pages(layout), TOKEN);

    assert_eq!(
        config.rotate_every,
        Some(std::time::Duration::from_secs(20))
    );
}

#[test]
fn rotate_seconds_goes_with_the_columns_and_rows() {
    let layout = "layout:\n  columns: 3\n  rows: 2\n  rotate_seconds: 8\n";

    let config = config_from(&config_with_layout_and_two_pages(layout), TOKEN);

    assert_eq!(config.columns, Some(3));
    assert_eq!(config.rotate_every, Some(std::time::Duration::from_secs(8)));
}

#[test]
fn rotating_every_zero_seconds_is_rejected() {
    let layout = "layout:\n  rotate_seconds: 0\n";

    let message = error_from(&config_with_layout_and_two_pages(layout), TOKEN);

    assert!(message.contains("rotate_seconds"), "got: {message}");
}

#[test]
fn rotating_a_negative_number_of_seconds_is_rejected() {
    let layout = "layout:\n  rotate_seconds: -5\n";

    let message = error_from(&config_with_layout_and_two_pages(layout), TOKEN);

    assert!(message.contains("invalid yaml"), "got: {message}");
}

#[test]
fn rotating_seconds_that_are_not_a_number_is_rejected() {
    let layout = "layout:\n  rotate_seconds: soon\n";

    let message = error_from(&config_with_layout_and_two_pages(layout), TOKEN);

    assert!(message.contains("invalid yaml"), "got: {message}");
}

#[test]
fn rotating_a_list_of_tiles_with_no_pages_is_rejected() {
    let tiles_and_sources = config_with(
        METRICS_SOURCE,
        "  - label: x\n    source: metrics\n    query: q",
    );
    let yaml_text = format!("layout:\n  rotate_seconds: 10\n{tiles_and_sources}");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("two pages"), "got: {message}");
}

#[test]
fn rotating_one_page_is_rejected() {
    let tile = sensor_tile("only");
    let yaml_text = format!(
        "layout:\n  rotate_seconds: 10\nsources:\n{HOME_SOURCE}\npages:\n  - name: One\n    tiles:\n{tile}\n"
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("two pages"), "got: {message}");
}

// ---------------------------------------------------------------------------
// how often the tiles are asked for a value
// ---------------------------------------------------------------------------

const POLLED_TILE: &str = "  - label: x\n    source: metrics\n    query: q";

fn seconds(count: u64) -> std::time::Duration {
    std::time::Duration::from_secs(count)
}

#[test]
fn a_tile_is_asked_every_five_seconds_unless_told_otherwise() {
    let config = config_from(&config_with(METRICS_SOURCE, POLLED_TILE), TOKEN);

    assert_eq!(config.poll_intervals, vec![seconds(5)]);
}

#[test]
fn there_is_an_interval_for_each_tile() {
    let tiles = format!("{POLLED_TILE}\n{POLLED_TILE}\n{SYSTEM_TILE}");
    let config = config_from(&config_with(METRICS_SOURCE, &tiles), TOKEN);

    assert_eq!(config.poll_intervals.len(), config.widgets.len());
}

#[test]
fn an_interval_for_the_whole_file_is_for_every_tile() {
    let yaml_text = format!(
        "poll_interval: 10s\n{}",
        config_with(METRICS_SOURCE, POLLED_TILE)
    );

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.poll_intervals, vec![seconds(10)]);
}

#[test]
fn an_interval_for_the_whole_file_is_also_for_tiles_with_no_source() {
    let yaml_text = format!("poll_interval: 10s\ntiles:\n{SYSTEM_TILE}\n");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.poll_intervals, vec![seconds(10)]);
}

#[test]
fn a_source_can_have_an_interval_for_its_tiles() {
    let sources = format!("{METRICS_SOURCE}\n    poll_interval: 30s");
    let tiles = format!("{POLLED_TILE}\n{SYSTEM_TILE}");

    let config = config_from(&config_with(&sources, &tiles), TOKEN);

    // the tile with no source is not on the source
    assert_eq!(config.poll_intervals, vec![seconds(30), seconds(5)]);
}

#[test]
fn the_interval_of_a_source_wins_over_the_one_of_the_whole_file() {
    let sources = format!("{METRICS_SOURCE}\n    poll_interval: 30s");
    let yaml_text = format!("poll_interval: 10s\n{}", config_with(&sources, POLLED_TILE));

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.poll_intervals, vec![seconds(30)]);
}

#[test]
fn a_tile_can_have_an_interval_of_its_own() {
    let tile = format!("{POLLED_TILE}\n    poll_interval: 1m");

    let config = config_from(&config_with(METRICS_SOURCE, &tile), TOKEN);

    assert_eq!(config.poll_intervals, vec![seconds(60)]);
}

#[test]
fn the_interval_of_a_tile_wins_over_its_source_and_the_whole_file() {
    let sources = format!("{METRICS_SOURCE}\n    poll_interval: 30s");
    let tile = format!("{POLLED_TILE}\n    poll_interval: 2m");
    let yaml_text = format!("poll_interval: 10s\n{}", config_with(&sources, &tile));

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.poll_intervals, vec![seconds(120)]);
}

#[test]
fn tiles_on_the_same_source_can_have_different_intervals() {
    let sources = format!("{METRICS_SOURCE}\n    poll_interval: 30s");
    let tiles = format!("{POLLED_TILE}\n    poll_interval: 5s\n{POLLED_TILE}");

    let config = config_from(&config_with(&sources, &tiles), TOKEN);

    assert_eq!(config.poll_intervals, vec![seconds(5), seconds(30)]);
}

#[test]
fn an_interval_can_be_in_hours() {
    let yaml_text = format!(
        "poll_interval: 1h\n{}",
        config_with(METRICS_SOURCE, POLLED_TILE)
    );

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.poll_intervals, vec![seconds(3600)]);
}

#[test]
fn an_interval_of_zero_is_rejected_and_says_where() {
    let yaml_text = format!(
        "poll_interval: 0s\n{}",
        config_with(METRICS_SOURCE, POLLED_TILE)
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("poll_interval"), "got: {message}");
    assert!(message.contains("longer than zero"), "got: {message}");
}

#[test]
fn an_interval_with_no_unit_is_rejected() {
    let yaml_text = format!(
        "poll_interval: 10\n{}",
        config_with(METRICS_SOURCE, POLLED_TILE)
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("needs a unit"), "got: {message}");
}

#[test]
fn an_interval_that_is_not_a_time_is_rejected() {
    let tile = format!("{POLLED_TILE}\n    poll_interval: soon");

    let message = error_from(&config_with(METRICS_SOURCE, &tile), TOKEN);

    assert!(message.contains("poll_interval"), "got: {message}");
}

#[test]
fn a_bad_interval_of_a_source_names_the_source() {
    let sources = format!("{METRICS_SOURCE}\n    poll_interval: 0s");

    let message = error_from(&config_with(&sources, POLLED_TILE), TOKEN);

    assert!(message.contains("source metrics"), "got: {message}");
}

#[test]
fn a_bad_interval_of_a_source_that_no_tile_uses_is_rejected_too() {
    let sources = format!(
        "{METRICS_SOURCE}\n  other:\n    kind: prometheus\n    url: http://other.example\n    poll_interval: nope"
    );

    let message = error_from(&config_with(&sources, POLLED_TILE), TOKEN);

    assert!(message.contains("source other"), "got: {message}");
}

#[test]
fn a_bad_interval_of_a_tile_names_the_tile() {
    let tile = format!("{POLLED_TILE}\n    poll_interval: 0s");

    let message = error_from(&config_with(METRICS_SOURCE, &tile), TOKEN);

    assert!(message.contains("tile 1 (x)"), "got: {message}");
}

// the fingerprint

#[test]
fn the_fingerprint_matches_the_known_fnv_values() {
    assert_eq!(fingerprint(""), "cbf29ce484222325");
    assert_eq!(fingerprint("a"), "af63dc4c8601ec8c");
}

#[test]
fn the_same_text_gives_the_same_fingerprint_and_another_text_another() {
    assert_eq!(fingerprint("layout: x"), fingerprint("layout: x"));
    assert_ne!(fingerprint("layout: x"), fingerprint("layout: y"));
}

#[test]
fn a_loaded_config_carries_the_fingerprint_of_its_text() {
    let config = config_from(VALID_CONFIG, TOKEN);

    assert_eq!(config.fingerprint, fingerprint(VALID_CONFIG));
}

// checking a file

// Writes a config file that only this test uses, and gives its path
fn write_temporary_config(name: &str, text: &str) -> String {
    let path = std::env::temp_dir().join(format!("zugpanel-check-{}-{name}", std::process::id()));
    if let Err(error) = std::fs::write(&path, text) {
        panic!("could not write the test file {}: {error}", path.display());
    }

    path.to_string_lossy().into_owned()
}

// The result of checking a file that should be good
fn summary_from(path: &str) -> CheckSummary {
    match check_file(path) {
        Ok(summary) => summary,
        Err(message) => panic!("expected a good file, got error: {message}"),
    }
}

// The error of checking a file that should be bad
fn check_error_from(path: &str) -> String {
    match check_file(path) {
        Ok(_) => panic!("expected an error, but the file was accepted"),
        Err(message) => message,
    }
}

#[test]
fn a_good_file_is_checked_without_any_token() {
    let path = write_temporary_config("good.yaml", VALID_CONFIG);

    let summary = summary_from(&path);

    assert_eq!(summary.tiles, 2);
    assert_eq!(summary.pages, 1);
    assert_eq!(summary.version, "1");
    assert_eq!(summary.fingerprint, fingerprint(VALID_CONFIG));
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_bad_file_is_reported_with_its_path() {
    let path = write_temporary_config("bad.yaml", "version: \"1\"\nlayout:\n  columns: 0\n");

    let message = check_error_from(&path);

    assert!(message.contains("bad.yaml"), "{message}");
    assert!(message.contains("at least 1"), "{message}");
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_file_that_is_not_there_is_reported() {
    let message = check_error_from("/definitely/not/here.yaml");

    assert!(message.contains("could not read config file"), "{message}");
}

// ---------------------------------------------------------------------------
// version and display
// ---------------------------------------------------------------------------

#[test]
fn the_config_carries_its_version() {
    let config = config_from(
        "version: summer\ntiles:\n  - label: m\n    widget: system\n",
        None,
    );

    assert_eq!(config.version, "summer");
}

#[test]
fn a_version_given_as_a_number_is_kept_as_text() {
    let config = config_from(
        "version: 7\ntiles:\n  - label: m\n    widget: system\n",
        None,
    );

    assert_eq!(config.version, "7");
}

#[test]
fn a_version_with_a_dot_keeps_its_zeros() {
    let config = config_from(
        "version: 0.10\ntiles:\n  - label: m\n    widget: system\n",
        None,
    );

    assert_eq!(config.version, "0.10");
}

#[test]
fn a_file_without_a_version_is_rejected() {
    let message = match parse_config(
        "tiles:\n  - label: m\n    widget: system\n",
        &secrets_with_token(None),
    ) {
        Ok(_) => panic!("expected an error, but the config was accepted"),
        Err(message) => message,
    };

    assert!(message.contains("version"), "got: {message}");
}

#[test]
fn an_empty_version_is_rejected() {
    let message = error_from(
        "version: \" \"\ntiles:\n  - label: m\n    widget: system\n",
        None,
    );

    assert!(
        message.contains("version must not be empty"),
        "got: {message}"
    );
}

#[test]
fn a_version_that_is_too_long_for_the_screen_is_rejected() {
    let message = error_from(
        "version: \"a very long version\"\ntiles:\n  - label: m\n    widget: system\n",
        None,
    );

    assert!(message.contains("longer than"), "got: {message}");
}

#[test]
fn a_framebuffer_is_read_from_the_display_section() {
    let config = config_from(
        &format!("{VALID_CONFIG}\ndisplay:\n  framebuffer: /dev/fb1\n"),
        TOKEN,
    );

    assert_eq!(config.display.framebuffer.as_deref(), Some("/dev/fb1"));
}

#[test]
fn the_version_can_no_longer_be_turned_off() {
    let message = error_from(
        &format!("{VALID_CONFIG}\ndisplay:\n  show_version: false\n"),
        TOKEN,
    );

    assert!(message.contains("show_version"), "got: {message}");
}

// ---------------------------------------------------------------------------
// dimmers
// ---------------------------------------------------------------------------

const DIMMER_TILE: &str =
    "  - label: lamp\n    source: home\n    widget: dimmer\n    entity: light.example";

#[test]
fn a_dimmer_tile_has_a_target_action_and_no_toggle() {
    let config = config_from(&config_with(HOME_SOURCE, DIMMER_TILE), TOKEN);

    assert_eq!(config.widgets, vec![Widget::Dimmer]);
    assert!(config.target_actions[0].is_some());
    assert!(config.actions[0].is_none());
}

#[test]
fn a_dimmer_may_set_its_step_in_percent() {
    let tile = format!("{DIMMER_TILE}\n    step: 5");

    let config = config_from(&config_with(HOME_SOURCE, &tile), TOKEN);

    assert_eq!(config.widgets, vec![Widget::Dimmer]);
}

#[test]
fn a_step_of_nothing_or_more_than_the_whole_range_is_rejected() {
    for step in ["0", "-5", "100.5", "1000"] {
        let tile = format!("{DIMMER_TILE}\n    step: {step}");

        let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

        assert!(
            message.contains("step must be more than 0 and at most 100"),
            "step {step}, got: {message}"
        );
    }
}

#[test]
fn a_step_on_a_tile_that_is_not_a_dimmer_is_rejected() {
    let tile = format!("{THERMOSTAT_TILE}\n    step: 5");

    let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

    assert!(message.contains("step is for a dimmer"), "got: {message}");
}

#[test]
fn a_dimmer_needs_an_entity() {
    let tile = "  - label: t\n    source: home\n    widget: dimmer";

    let message = error_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert!(message.contains("no entity"), "got: {message}");
}

#[test]
fn a_dimmer_needs_the_home_assistant_token() {
    let message = error_from(&config_with(HOME_SOURCE, DIMMER_TILE), None);

    assert!(message.contains("HA_TOKEN"), "got: {message}");
}

#[test]
fn a_dimmer_needs_a_home_assistant_source() {
    let tile = "  - label: t\n    source: metrics\n    widget: dimmer\n    query: up";

    let message = error_from(&config_with(METRICS_SOURCE, tile), TOKEN);

    assert!(message.contains("home assistant source"), "got: {message}");
}

#[test]
fn a_dimmer_rejects_graph_options_and_a_unit() {
    let with_graph = format!("{DIMMER_TILE}\n    graph:\n      history: local");
    let with_unit = format!("{DIMMER_TILE}\n    unit: F");

    let graph_message = error_from(&config_with(HOME_SOURCE, &with_graph), TOKEN);
    let unit_message = error_from(&config_with(HOME_SOURCE, &with_unit), TOKEN);

    assert!(
        graph_message.contains("graph options need widget: graph"),
        "got: {graph_message}"
    );
    assert!(unit_message.contains("remove unit"), "got: {unit_message}");
}

// ---------------------------------------------------------------------------
// text
// ---------------------------------------------------------------------------

const TEXT_TILE: &str = "  - label: Help\n    widget: text\n    text: Edit config/local.yaml";

#[test]
fn a_text_tile_needs_no_source_and_keeps_its_text() {
    let yaml_text = format!("tiles:\n{TEXT_TILE}\n");

    let config = config_from(&yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::Text]);
    assert_eq!(config.tile_labels, vec![String::from("Help")]);
    assert_eq!(
        config.tile_texts,
        vec![String::from("Edit config/local.yaml")]
    );
}

#[test]
fn a_text_can_have_several_lines() {
    let tile =
        "  - label: Help\n    widget: text\n    text: |\n      first line\n      second line";
    let yaml_text = format!("tiles:\n{tile}\n");

    let config = config_from(&yaml_text, None);

    assert_eq!(
        config.tile_texts,
        vec![String::from("first line\nsecond line\n")]
    );
}

#[test]
fn every_other_tile_has_an_empty_text() {
    let config = config_from(&config_with(HOME_SOURCE, LOG_TILE), TOKEN);

    assert_eq!(config.tile_texts, vec![String::new()]);
}

#[test]
fn a_text_tile_needs_a_text() {
    for tile in [
        "  - label: Help\n    widget: text",
        "  - label: Help\n    widget: text\n    text: \"   \"",
    ] {
        let message = error_from(&format!("tiles:\n{tile}\n"), None);

        assert!(
            message.contains("a text tile needs a text"),
            "got: {message}"
        );
    }
}

#[test]
fn a_text_is_only_for_a_text_tile() {
    let tile = "  - label: errors\n    widget: log\n    text: hello";

    let message = error_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert!(
        message.contains("text is for a text tile, it needs widget: text"),
        "got: {message}"
    );
}

#[test]
fn a_text_tile_refuses_the_settings_it_cannot_use() {
    for (setting, line) in [
        ("source", "    source: home"),
        ("entity", "    entity: sensor.example"),
        ("query", "    query: up"),
        ("unit", "    unit: ms"),
    ] {
        let tile = format!("{TEXT_TILE}\n{line}");

        let message = error_from(&config_with(HOME_SOURCE, &tile), TOKEN);

        assert!(
            message.contains(&format!("a text tile has no {setting}")),
            "{setting}: got: {message}"
        );
    }
}

// ---------------------------------------------------------------------------
// sleep
// ---------------------------------------------------------------------------

#[test]
fn a_sleep_tile_needs_no_source() {
    let yaml_text = "tiles:\n  - label: Sleep\n    widget: sleep\n";

    let config = config_from(yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::Sleep]);
    assert_eq!(config.tile_labels, vec![String::from("Sleep")]);
}

#[test]
fn a_sleep_tile_refuses_a_source() {
    let tile = "  - label: Sleep\n    widget: sleep\n    source: home\n    entity: light.example";

    let message = error_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert!(
        message.contains("a sleep tile has no source, remove it"),
        "got: {message}"
    );
}

#[test]
fn a_screen_tile_needs_no_source() {
    let yaml_text = "tiles:\n  - label: Screen\n    widget: screen\n";

    let config = config_from(yaml_text, None);

    assert_eq!(config.widgets, vec![Widget::ScreenInfo]);
}

#[test]
fn a_screen_tile_refuses_a_source() {
    let tile = "  - label: Screen\n    widget: screen\n    source: home\n    entity: light.example";

    let message = error_from(&config_with(HOME_SOURCE, tile), TOKEN);

    assert!(
        message.contains("a screen tile has no source, remove it"),
        "got: {message}"
    );
}

// tiles past the grid

// A config of this many system tiles in the layout, on one page, with no pages named
fn config_with_tiles(layout: &str, tile_count: usize) -> String {
    let tiles = vec![SYSTEM_TILE; tile_count].join("\n");

    format!("version: \"1\"\n{layout}\ntiles:\n{tiles}\n")
}

#[test]
fn tiles_that_fit_the_grid_give_no_warning() {
    let text = config_with_tiles("layout:\n  columns: 3\n  rows: 2", 6);
    let path = write_temporary_config("fits.yaml", &text);

    let summary = summary_from(&path);

    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);
    let _ = std::fs::remove_file(path);
}

#[test]
fn tiles_past_the_grid_are_named_in_a_warning() {
    let tiles = "  - label: first\n    widget: system\n  - label: second\n    widget: system\n  - label: third\n    widget: system\n";
    let text = format!("version: \"1\"\nlayout:\n  columns: 2\n  rows: 1\ntiles:\n{tiles}");
    let path = write_temporary_config("past.yaml", &text);

    let summary = summary_from(&path);

    // the file is still good, the tiles are counted
    assert_eq!(summary.tiles, 3);
    assert_eq!(summary.warnings.len(), 1);
    let warning = &summary.warnings[0];
    assert!(warning.contains("\"third\""), "{warning}");
    assert!(!warning.contains("\"second\""), "{warning}");
    assert!(warning.contains("2 columns and 1 rows"), "{warning}");
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_warning_names_the_page_with_tiles_past_the_grid() {
    let text = r#"
version: "1"
layout:
  columns: 1
  rows: 1
pages:
  - name: Roomy
    tiles:
      - label: only one
        widget: system
  - name: Crowded
    tiles:
      - label: shown
        widget: system
      - label: hidden
        widget: system
"#;
    let path = write_temporary_config("pages.yaml", text);

    let summary = summary_from(&path);

    assert_eq!(summary.warnings.len(), 1);
    let warning = &summary.warnings[0];
    assert!(warning.contains("page \"Crowded\""), "{warning}");
    assert!(warning.contains("\"hidden\""), "{warning}");
    assert!(!warning.contains("\"shown\""), "{warning}");
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_grid_the_screen_picks_gives_no_warning() {
    let columns_only = config_with_tiles("layout:\n  columns: 1", 12);
    let nothing_given = config_with_tiles("", 12);

    for (name, text) in [("columns.yaml", columns_only), ("none.yaml", nothing_given)] {
        let path = write_temporary_config(name, &text);

        let summary = summary_from(&path);

        assert!(
            summary.warnings.is_empty(),
            "{name}: {:?}",
            summary.warnings
        );
        let _ = std::fs::remove_file(path);
    }
}

// ---------------------------------------------------------------------------
// theme
// ---------------------------------------------------------------------------

fn config_with_theme(theme_block: &str) -> String {
    format!("{theme_block}\nsources:\n{HOME_SOURCE}\ntiles:\n{METRICS_TILES}\n")
}

fn red_green_blue(color: tiny_skia::Color) -> (u8, u8, u8) {
    let bytes = color.to_color_u8();
    (bytes.red(), bytes.green(), bytes.blue())
}

#[test]
fn a_config_with_no_theme_block_uses_the_dark_theme() {
    let config = config_from(VALID_CONFIG, TOKEN);

    assert_eq!(red_green_blue(config.theme.toggle_on), (255, 190, 60));
    assert_eq!(red_green_blue(config.theme.background), (0, 0, 0));
}

#[test]
fn a_theme_block_changes_only_the_colors_it_names() {
    let yaml_text = config_with_theme("theme:\n  toggle_on: \"#00ff7f\"\n  card: \"#102030\"");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(red_green_blue(config.theme.toggle_on), (0, 255, 127));
    assert_eq!(red_green_blue(config.theme.card), (16, 32, 48));
    assert_eq!(red_green_blue(config.theme.text), (255, 255, 255));
}

#[test]
fn a_theme_color_must_be_a_hash_and_six_hex_digits() {
    for bad_color in ["red", "#fff", "ffbe3c", "#ffbe3", "#ffbe3cc", "#gggggg", ""] {
        let yaml_text = config_with_theme(&format!("theme:\n  text: \"{bad_color}\""));

        let message = error_from(&yaml_text, TOKEN);

        assert!(message.contains("theme text"), "{bad_color}: {message}");
    }
}

#[test]
fn a_theme_block_with_an_unknown_color_name_is_an_error() {
    let yaml_text = config_with_theme("theme:\n  sparkle: \"#ffffff\"");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("sparkle"), "{message}");
}

#[test]
fn a_theme_color_left_as_a_yaml_comment_is_an_error() {
    // text: #ffffff is a comment in yaml, which leaves the color empty
    let yaml_text = config_with_theme("theme:\n  text: #ffffff");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("invalid yaml"), "{message}");
}

#[test]
fn a_config_with_no_sleep_after_never_sleeps_by_itself() {
    let config = config_from(VALID_CONFIG, TOKEN);

    assert_eq!(config.display.sleep_after, None);
}

#[test]
fn a_display_block_sets_when_the_screen_sleeps() {
    for (text, seconds) in [("10m", 600), ("90s", 90), ("1h", 3600)] {
        let yaml_text = config_with_display(&format!("display:\n  sleep_after: {text}"));

        let config = config_from(&yaml_text, TOKEN);

        assert_eq!(
            config.display.sleep_after,
            Some(Duration::from_secs(seconds)),
            "{text}"
        );
    }
}

#[test]
fn a_bad_sleep_after_is_an_error_that_names_it() {
    for bad_time in ["10", "0m", "soon", "-5m"] {
        let yaml_text = config_with_display(&format!("display:\n  sleep_after: \"{bad_time}\""));

        let message = error_from(&yaml_text, TOKEN);

        assert!(
            message.contains("display sleep_after"),
            "{bad_time}: {message}"
        );
    }
}

// ---------------------------------------------------------------------------
// intercom
// ---------------------------------------------------------------------------

fn config_with_intercom_tile(extra_tile_lines: &str, top_level: &str) -> String {
    format!(
        "version: \"1\"\n{top_level}\ntiles:\n  - label: Kitchen\n    widget: intercom\n{extra_tile_lines}\n"
    )
}

#[test]
fn an_intercom_tile_has_a_peer_and_no_source() {
    let yaml_text = config_with_intercom_tile("    peer: 192.168.1.50", "");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.widgets, vec![Widget::Intercom]);
    let peer = config.tile_peers[0].map(|peer| peer.to_string());
    assert_eq!(peer.as_deref(), Some("192.168.1.50:5004"));
    assert_eq!(config.actions.len(), 1);
}

fn intercom_peer_names(config: &zugpanel_config::Config) -> Vec<(String, String)> {
    let Some(intercom) = &config.intercom else {
        panic!("the intercom was not set up");
    };
    intercom
        .peer_names
        .iter()
        .map(|(address, name)| (address.to_string(), name.clone()))
        .collect()
}

#[test]
fn a_panel_that_talks_is_called_by_the_label_of_its_tile() {
    let yaml_text = config_with_intercom_tile("    peer: 192.168.1.50", "");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(
        intercom_peer_names(&config),
        vec![(String::from("192.168.1.50"), String::from("Kitchen"))]
    );
}

#[test]
fn two_tiles_to_one_panel_call_it_by_the_first_label() {
    let yaml_text = "version: \"1\"\ntiles:\n  - label: Garage talk\n    widget: intercom\n    peer: 192.168.1.60\n  - label: Garage buzz\n    widget: buzz\n    peer: 192.168.1.60:5004\n";

    let config = config_from(yaml_text, TOKEN);

    assert_eq!(
        intercom_peer_names(&config),
        vec![(String::from("192.168.1.60"), String::from("Garage talk"))]
    );
}

#[test]
fn each_panel_has_its_own_name() {
    let yaml_text = "version: \"1\"\ntiles:\n  - label: Garage\n    widget: intercom\n    peer: 192.168.1.60\n  - label: Kitchen\n    widget: buzz\n    peer: 192.168.1.50\n";

    let config = config_from(yaml_text, TOKEN);

    assert_eq!(
        intercom_peer_names(&config),
        vec![
            (String::from("192.168.1.60"), String::from("Garage")),
            (String::from("192.168.1.50"), String::from("Kitchen")),
        ]
    );
}

#[test]
fn an_address_that_is_only_allowed_has_no_name() {
    let yaml_text = config_with_intercom_tile(
        "    peer: 192.168.1.50",
        "intercom:\n  allow: [192.168.1.70]",
    );

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(intercom_peer_names(&config).len(), 1);
}

#[test]
fn a_peer_may_name_its_port() {
    let yaml_text = config_with_intercom_tile("    peer: 192.168.1.50:6000", "");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.tile_peers[0].map(|peer| peer.port()), Some(6000));
}

#[test]
fn a_panel_with_an_intercom_tile_listens_on_the_port_5004_and_plays_its_peer() {
    let yaml_text = config_with_intercom_tile("    peer: 192.168.1.50", "");

    let config = config_from(&yaml_text, TOKEN);

    let Some(intercom) = config.intercom else {
        panic!("the intercom was not set up");
    };
    assert_eq!(intercom.listen.port(), 5004);
    assert_eq!(intercom.allowed.len(), 1);
    assert_eq!(intercom.allowed[0].to_string(), "192.168.1.50");
    // a Mac has no arecord and aplay, it uses ffmpeg and ffplay
    if cfg!(target_os = "macos") {
        assert_eq!(intercom.capture_command[0], "ffmpeg");
        assert_eq!(intercom.playback_command[0], "ffplay");
    } else {
        assert_eq!(intercom.capture_command[0], "arecord");
        assert_eq!(intercom.playback_command[0], "aplay");
    }
}

#[test]
fn an_intercom_block_changes_the_port_the_addresses_and_the_device() {
    let yaml_text = config_with_intercom_tile(
        "    peer: 192.168.1.50",
        "intercom:\n  listen: 0.0.0.0:6000\n  allow: [192.168.1.60, 192.168.1.50]\n  device: plughw:1,0\n",
    );

    let config = config_from(&yaml_text, TOKEN);

    let Some(intercom) = config.intercom else {
        panic!("the intercom was not set up");
    };
    assert_eq!(intercom.listen.port(), 6000);
    // the peer is listed twice and kept once
    assert_eq!(intercom.allowed.len(), 2);
    assert!(
        intercom
            .capture_command
            .contains(&String::from("plughw:1,0"))
    );
    // ffplay plays on the default output, so the device of the Mac is only for the microphone
    let speaker_uses_the_device = intercom
        .playback_command
        .contains(&String::from("plughw:1,0"));
    assert_eq!(speaker_uses_the_device, !cfg!(target_os = "macos"));
}

#[test]
fn a_panel_that_only_listens_has_an_intercom_block_and_no_tile() {
    let yaml_text =
        format!("version: \"1\"\nintercom:\n  allow: [192.168.1.50]\ntiles:\n{SYSTEM_TILE}\n");

    let config = config_from(&yaml_text, TOKEN);

    assert!(config.intercom.is_some());
    assert_eq!(config.tile_peers, vec![None]);
}

#[test]
fn a_panel_with_no_intercom_tile_and_no_block_has_no_intercom() {
    let config = config_from(VALID_CONFIG, TOKEN);

    assert!(config.intercom.is_none());
    assert!(config.tile_peers.iter().all(Option::is_none));
}

#[test]
fn an_intercom_tile_without_a_peer_is_an_error() {
    let yaml_text = config_with_intercom_tile("", "");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("needs a peer"), "{message}");
}

#[test]
fn a_peer_that_is_a_name_is_an_error_that_says_to_use_a_number() {
    let yaml_text = config_with_intercom_tile("    peer: zp-kitchen", "");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("peer"), "{message}");
    assert!(message.contains("is not an address"), "{message}");
}

#[test]
fn a_peer_on_a_tile_that_is_not_an_intercom_is_an_error() {
    let yaml_text = String::from(
        "version: \"1\"\ntiles:\n  - label: machine\n    widget: system\n    peer: 192.168.1.50\n",
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(
        message.contains("peer is for an intercom or buzz tile"),
        "{message}"
    );
}

#[test]
fn an_intercom_tile_has_no_source_or_entity() {
    let yaml_text =
        config_with_intercom_tile("    peer: 192.168.1.50\n    entity: light.example", "");

    let message = error_from(&yaml_text, TOKEN);

    assert!(
        message.contains("an intercom tile has no entity"),
        "{message}"
    );
}

#[test]
fn an_intercom_that_plays_nobody_is_an_error() {
    let yaml_text =
        format!("version: \"1\"\nintercom:\n  listen: 0.0.0.0:5004\ntiles:\n{SYSTEM_TILE}\n");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("plays sound from nobody"), "{message}");
}

#[test]
fn a_bad_allow_address_or_device_is_an_error_that_names_it() {
    let bad_allow =
        config_with_intercom_tile("    peer: 192.168.1.50", "intercom:\n  allow: [kitchen]\n");
    let bad_device =
        config_with_intercom_tile("    peer: 192.168.1.50", "intercom:\n  device: \"\"\n");
    let bad_listen =
        config_with_intercom_tile("    peer: 192.168.1.50", "intercom:\n  listen: kitchen\n");

    assert!(error_from(&bad_allow, TOKEN).contains("intercom allow"));
    assert!(error_from(&bad_device, TOKEN).contains("intercom device"));
    assert!(error_from(&bad_listen, TOKEN).contains("intercom listen"));
}

#[test]
fn an_intercom_block_with_an_unknown_key_is_an_error() {
    let yaml_text =
        config_with_intercom_tile("    peer: 192.168.1.50", "intercom:\n  volume: 10\n");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("volume"), "{message}");
}

// ---------------------------------------------------------------------------
// buzz
// ---------------------------------------------------------------------------

fn config_with_buzz_tile(extra_tile_lines: &str, top_level: &str) -> String {
    format!(
        "version: \"1\"\n{top_level}\ntiles:\n  - label: Kitchen\n    widget: buzz\n{extra_tile_lines}\n"
    )
}

#[test]
fn a_buzz_tile_has_a_peer_and_no_source_and_buzzes() {
    let yaml_text = config_with_buzz_tile("    peer: 192.168.1.50", "");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.widgets, vec![Widget::Buzz]);
    assert_eq!(config.actions.len(), 1);
    assert_eq!(config.tile_buzzes, [true]);
    let peer = config.tile_peers[0].map(|peer| peer.to_string());
    assert_eq!(peer.as_deref(), Some("192.168.1.50:5004"));
}

#[test]
fn an_intercom_tile_does_not_buzz() {
    let yaml_text = config_with_intercom_tile("    peer: 192.168.1.50", "");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(config.tile_buzzes, [false]);
}

#[test]
fn a_buzz_tile_without_a_peer_is_an_error() {
    let message = error_from(&config_with_buzz_tile("", ""), TOKEN);

    assert!(message.contains("a buzz tile needs a peer"), "{message}");
}

#[test]
fn the_peer_of_a_buzz_tile_that_is_a_name_is_an_error_that_says_to_use_a_number() {
    let message = error_from(&config_with_buzz_tile("    peer: kitchen.lan", ""), TOKEN);

    assert!(message.contains("is not an address"), "{message}");
}

#[test]
fn a_buzz_tile_has_no_source_or_entity() {
    let yaml_text = config_with_buzz_tile("    peer: 192.168.1.50\n    entity: light.example", "");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("a buzz tile has no entity"), "{message}");
}

#[test]
fn a_panel_with_only_a_buzz_tile_listens_for_the_buzzes_of_its_peer() {
    let yaml_text = config_with_buzz_tile("    peer: 192.168.1.50", "");

    let config = config_from(&yaml_text, TOKEN);

    let Some(intercom) = config.intercom else {
        panic!("a buzz tile has no intercom to start");
    };
    assert_eq!(intercom.listen.port(), 5004);
    let allowed: Vec<String> = intercom.allowed.iter().map(ToString::to_string).collect();
    assert_eq!(allowed, ["192.168.1.50"]);
    assert_eq!(intercom.name, None);
}

#[test]
fn the_name_of_the_panel_is_the_one_the_intercom_block_gives() {
    let yaml_text = config_with_buzz_tile("    peer: 192.168.1.50", "intercom:\n  name: Garage");

    let config = config_from(&yaml_text, TOKEN);

    let name = config.intercom.and_then(|intercom| intercom.name);
    assert_eq!(name.as_deref(), Some("Garage"));
}

#[test]
fn the_name_of_the_panel_may_have_spaces_and_is_trimmed() {
    let yaml_text = config_with_buzz_tile(
        "    peer: 192.168.1.50",
        "intercom:\n  name: \"  Back door  \"",
    );

    let config = config_from(&yaml_text, TOKEN);

    let name = config.intercom.and_then(|intercom| intercom.name);
    assert_eq!(name.as_deref(), Some("Back door"));
}

#[test]
fn a_panel_that_only_receives_buzzes_has_an_intercom_block_with_who_may_buzz_it() {
    let yaml_text = String::from(
        "version: \"1\"\nintercom:\n  allow: [192.168.1.60]\n  device: plughw:1,0\ntiles:\n  - label: Time\n    widget: clock\n",
    );

    let config = config_from(&yaml_text, TOKEN);

    let Some(intercom) = config.intercom else {
        panic!("the intercom block was not used");
    };
    assert_eq!(intercom.allowed.len(), 1);
    assert_eq!(config.tile_buzzes, [false]);
}

#[test]
fn a_name_that_is_empty_too_long_or_not_plain_text_is_an_error() {
    let empty = config_with_buzz_tile("    peer: 192.168.1.50", "intercom:\n  name: \"  \"");
    let long_name = "k".repeat(33);
    let long = config_with_buzz_tile(
        "    peer: 192.168.1.50",
        &format!("intercom:\n  name: {long_name}"),
    );
    let control = config_with_buzz_tile(
        "    peer: 192.168.1.50",
        "intercom:\n  name: \"Kit\\nchen\"",
    );

    assert!(error_from(&empty, TOKEN).contains("intercom name must not be empty"));
    assert!(error_from(&long, TOKEN).contains("is too long"));
    assert!(error_from(&control, TOKEN).contains("plain text"));
}

#[test]
fn a_buzz_tile_takes_no_graph_options() {
    let yaml_text = config_with_buzz_tile(
        "    peer: 192.168.1.50\n    graph:\n      history: local",
        "",
    );

    let message = error_from(&yaml_text, TOKEN);

    assert!(
        message.contains("graph options need widget: graph"),
        "{message}"
    );
}

// ---------------------------------------------------------------------------
// intercom settings: buzz_volume, longest_talk, hold_over, and the colors of the buzz screen
// ---------------------------------------------------------------------------

const BUZZ_PEER_LINE: &str = "    peer: 192.168.1.50";

fn buzz_config_with_intercom(intercom_lines: &str) -> String {
    config_with_buzz_tile(BUZZ_PEER_LINE, &format!("intercom:\n{intercom_lines}"))
}

#[test]
fn the_settings_of_the_intercom_have_defaults_when_the_file_says_nothing() {
    let config = config_from(&config_with_buzz_tile(BUZZ_PEER_LINE, ""), TOKEN);

    let Some(intercom) = config.intercom else {
        panic!("the intercom was not made");
    };
    assert_eq!(intercom.buzz_volume_percent, 37);
    assert_eq!(intercom.longest_talk, Duration::from_secs(60));
    assert_eq!(config.talk_hold_over, Duration::from_secs(1));
}

#[test]
fn a_panel_with_no_intercom_still_has_the_default_hold_over() {
    let yaml_text = String::from("version: \"1\"\ntiles:\n  - label: Time\n    widget: clock\n");

    let config = config_from(&yaml_text, TOKEN);

    assert!(config.intercom.is_none());
    assert_eq!(config.talk_hold_over, Duration::from_secs(1));
}

#[test]
fn the_intercom_block_sets_the_volume_the_longest_talk_and_the_hold_over() {
    let yaml_text =
        buzz_config_with_intercom("  buzz_volume: 80\n  longest_talk: 2m\n  hold_over: 250ms");

    let config = config_from(&yaml_text, TOKEN);

    let Some(intercom) = config.intercom else {
        panic!("the intercom was not made");
    };
    assert_eq!(intercom.buzz_volume_percent, 80);
    assert_eq!(intercom.longest_talk, Duration::from_secs(120));
    assert_eq!(config.talk_hold_over, Duration::from_millis(250));
}

#[test]
fn a_buzz_volume_from_1_to_100_is_good_and_anything_else_is_an_error() {
    for good in ["1", "37", "100"] {
        let yaml_text = buzz_config_with_intercom(&format!("  buzz_volume: {good}"));
        assert!(config_from(&yaml_text, TOKEN).intercom.is_some(), "{good}");
    }

    for bad in ["0", "101", "5000"] {
        let yaml_text = buzz_config_with_intercom(&format!("  buzz_volume: {bad}"));
        let message = error_from(&yaml_text, TOKEN);
        assert!(
            message.contains("intercom buzz_volume") && message.contains("1 to 100"),
            "{bad}: {message}"
        );
    }
}

#[test]
fn a_buzz_volume_that_is_not_a_whole_number_is_an_error() {
    for bad in ["loud", "\"40%\"", "-5", "37.5"] {
        let yaml_text = buzz_config_with_intercom(&format!("  buzz_volume: {bad}"));
        let message = error_from(&yaml_text, TOKEN);
        assert!(message.contains("buzz_volume"), "{bad}: {message}");
    }
}

#[test]
fn a_longest_talk_of_a_second_to_ten_minutes_is_good() {
    for (text, seconds) in [("1s", 1), ("30s", 30), ("10m", 600)] {
        let yaml_text = buzz_config_with_intercom(&format!("  longest_talk: {text}"));
        let Some(intercom) = config_from(&yaml_text, TOKEN).intercom else {
            panic!("the intercom was not made");
        };
        assert_eq!(
            intercom.longest_talk,
            Duration::from_secs(seconds),
            "{text}"
        );
    }
}

#[test]
fn a_longest_talk_that_is_zero_too_long_or_not_a_time_is_an_error() {
    for (bad, words) in [
        ("0s", "longer than zero"),
        ("11m", "too long"),
        ("1h", "too long"),
        ("60", "needs a unit"),
        ("soon", "needs a unit"),
        ("1.5m", "whole number"),
    ] {
        let yaml_text = buzz_config_with_intercom(&format!("  longest_talk: {bad}"));
        let message = error_from(&yaml_text, TOKEN);
        assert!(
            message.contains("intercom longest_talk") && message.contains(words),
            "{bad}: {message}"
        );
    }
}

#[test]
fn a_hold_over_of_nothing_to_five_seconds_is_good() {
    for (text, milliseconds) in [("0ms", 0), ("300ms", 300), ("2s", 2000), ("5s", 5000)] {
        let yaml_text = buzz_config_with_intercom(&format!("  hold_over: {text}"));
        let config = config_from(&yaml_text, TOKEN);
        assert_eq!(
            config.talk_hold_over,
            Duration::from_millis(milliseconds),
            "{text}"
        );
    }
}

#[test]
fn a_hold_over_that_is_too_long_or_not_a_time_is_an_error() {
    for (bad, words) in [
        ("5001ms", "too long"),
        ("6s", "too long"),
        ("1m", "needs a unit"),
        ("1", "needs a unit"),
        ("fast", "needs a unit"),
        ("1.5s", "whole number"),
        ("-1s", "whole number"),
    ] {
        let yaml_text = buzz_config_with_intercom(&format!("  hold_over: {bad}"));
        let message = error_from(&yaml_text, TOKEN);
        assert!(
            message.contains("intercom hold_over") && message.contains(words),
            "{bad}: {message}"
        );
    }
}

#[test]
fn an_intercom_block_with_a_key_that_does_not_exist_is_still_an_error() {
    let yaml_text = buzz_config_with_intercom("  buzz_pitch: 200");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("buzz_pitch"), "{message}");
}

#[test]
fn the_buzz_screen_has_amber_with_dark_words_unless_the_theme_changes_it() {
    let config = config_from(&config_with_theme("theme:\n  card: \"#102030\""), TOKEN);

    assert_eq!(red_green_blue(config.theme.buzz_background), (255, 190, 60));
    assert_eq!(red_green_blue(config.theme.buzz_text), (30, 20, 0));
}

#[test]
fn the_time_range_of_a_graph_is_yellow_unless_the_theme_changes_it() {
    let config = config_from(&config_with_theme("theme:\n  card: \"#102030\""), TOKEN);

    assert_eq!(red_green_blue(config.theme.graph_range), (255, 225, 77));
}

#[test]
fn the_intercom_screen_has_green_with_dark_words_unless_the_theme_changes_it() {
    let config = config_from(&config_with_theme("theme:\n  card: \"#102030\""), TOKEN);

    assert_eq!(
        red_green_blue(config.theme.intercom_background),
        (60, 200, 120)
    );
    assert_eq!(red_green_blue(config.theme.intercom_text), (0, 30, 15));
}

#[test]
fn a_theme_block_changes_the_colors_of_the_intercom_screen() {
    let yaml_text = config_with_theme(
        "theme:\n  intercom_background: \"#0033cc\"\n  intercom_text: \"#ffffff\"",
    );

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(
        red_green_blue(config.theme.intercom_background),
        (0, 51, 204)
    );
    assert_eq!(red_green_blue(config.theme.intercom_text), (255, 255, 255));
    assert_eq!(red_green_blue(config.theme.buzz_background), (255, 190, 60));
}

#[test]
fn a_color_of_the_intercom_screen_must_be_a_hash_and_six_hex_digits() {
    let message = error_from(
        &config_with_theme("theme:\n  intercom_text: \"white\""),
        TOKEN,
    );

    assert!(message.contains("theme intercom_text"), "{message}");
}

#[test]
fn a_theme_block_changes_the_color_of_the_graph_range() {
    let config = config_from(
        &config_with_theme("theme:\n  graph_range: \"#00ff99\""),
        TOKEN,
    );

    assert_eq!(red_green_blue(config.theme.graph_range), (0, 255, 153));
    assert_eq!(red_green_blue(config.theme.graph_line), (80, 170, 255));
}

#[test]
fn the_color_of_the_graph_range_must_be_a_hash_and_six_hex_digits() {
    let message = error_from(
        &config_with_theme("theme:\n  graph_range: \"yellow\""),
        TOKEN,
    );

    assert!(message.contains("theme graph_range"), "{message}");
}

#[test]
fn a_theme_block_changes_the_colors_of_the_buzz_screen() {
    let yaml_text =
        config_with_theme("theme:\n  buzz_background: \"#cc0000\"\n  buzz_text: \"#ffffff\"");

    let config = config_from(&yaml_text, TOKEN);

    assert_eq!(red_green_blue(config.theme.buzz_background), (204, 0, 0));
    assert_eq!(red_green_blue(config.theme.buzz_text), (255, 255, 255));
    assert_eq!(red_green_blue(config.theme.toggle_on), (255, 190, 60));
}

#[test]
fn a_color_of_the_buzz_screen_must_be_a_hash_and_six_hex_digits() {
    let yaml_text = config_with_theme("theme:\n  buzz_text: \"white\"");

    let message = error_from(&yaml_text, TOKEN);

    assert!(message.contains("theme buzz_text"), "{message}");
}
