use zugpanel_data::ToggleAction;
use zugpanel_homeassistant::{
    HomeAssistantToggle, reading_from_climate_json, reading_from_state_json,
};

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

// ---------------------------------------------------------------------------
// thermostats
// ---------------------------------------------------------------------------

const HEATING: &str = r#"{
    "entity_id": "climate.example",
    "state": "heat",
    "attributes": {
        "hvac_modes": ["off", "heat"],
        "min_temp": 55,
        "max_temp": 85,
        "target_temp_step": 1,
        "current_temperature": 68.5,
        "temperature": 72,
        "hvac_action": "heating",
        "friendly_name": "Example"
    }
}"#;

fn climate_of(json_text: &str, unit: Option<&str>) -> zugpanel_data::Reading {
    match reading_from_climate_json("thermostat", unit, json_text) {
        Ok(reading) => reading,
        Err(message) => panic!("expected a reading, got: {message}"),
    }
}

fn climate_error_of(json_text: &str) -> String {
    match reading_from_climate_json("thermostat", Some("F"), json_text) {
        Ok(_) => panic!("expected an error"),
        Err(message) => message,
    }
}

#[test]
fn a_thermostat_reading_is_its_current_temperature() {
    let reading = climate_of(HEATING, Some("F"));

    assert_eq!(reading.value, 68.5);
    assert_eq!(reading.label, "thermostat");
    assert_eq!(reading.unit.as_deref(), Some("F"));
}

#[test]
fn a_thermostat_reports_its_target_mode_and_action() {
    let climate = match climate_of(HEATING, Some("F")).climate {
        Some(climate) => climate,
        None => panic!("expected climate details"),
    };

    assert_eq!(climate.target, Some(72.0));
    assert_eq!(climate.mode, "heat");
    assert_eq!(climate.action.as_deref(), Some("heating"));
    assert_eq!((climate.step, climate.min, climate.max), (1.0, 55.0, 85.0));
}

#[test]
fn a_thermostat_with_no_single_target_has_none() {
    let json_text = r#"{"state": "heat_cool", "attributes": {"current_temperature": 70,
        "temperature": null, "target_temp_low": 68, "target_temp_high": 75}}"#;

    let climate = climate_of(json_text, Some("F")).climate;

    assert_eq!(climate.map(|climate| climate.target), Some(None));
}

#[test]
fn a_thermostat_that_does_not_say_what_it_is_doing_has_no_action() {
    let json_text =
        r#"{"state": "off", "attributes": {"current_temperature": 70, "temperature": 65}}"#;

    let climate = climate_of(json_text, Some("F")).climate;

    assert_eq!(climate.map(|climate| climate.action), Some(None));
}

#[test]
fn the_unit_is_the_one_the_thermostat_reports() {
    let json_text = r#"{"state": "heat", "attributes": {"current_temperature": 20,
        "temperature": 21, "temperature_unit": "°C"}}"#;

    // the unit from the thermostat wins over the one in the config
    let reading = climate_of(json_text, Some("F"));

    assert_eq!(reading.unit.as_deref(), Some("°C"));
}

#[test]
fn the_unit_that_the_thermostat_reports_decides_the_default_step() {
    let fahrenheit = r#"{"state": "heat", "attributes": {"current_temperature": 70,
        "temperature": 71, "temperature_unit": "°F"}}"#;

    let climate = climate_of(fahrenheit, None).climate;

    assert_eq!(climate.map(|climate| climate.step), Some(1.0));
}

#[test]
fn the_step_and_range_default_by_the_unit_when_the_thermostat_does_not_say() {
    let json_text =
        r#"{"state": "heat", "attributes": {"current_temperature": 20, "temperature": 21}}"#;

    let fahrenheit = climate_of(json_text, Some("F")).climate;
    let celsius = climate_of(json_text, Some("C")).climate;
    let no_unit = climate_of(json_text, None).climate;

    let numbers = |climate: Option<zugpanel_data::Climate>| {
        climate.map(|climate| (climate.step, climate.min, climate.max))
    };
    assert_eq!(numbers(fahrenheit), Some((1.0, 45.0, 95.0)));
    assert_eq!(numbers(celsius), Some((0.5, 7.0, 35.0)));
    assert_eq!(numbers(no_unit), Some((0.5, 7.0, 35.0)));
}

#[test]
fn a_step_of_nothing_is_replaced_by_the_default() {
    let json_text = r#"{"state": "heat", "attributes": {"current_temperature": 70, "temperature": 71, "target_temp_step": 0}}"#;

    let climate = climate_of(json_text, Some("F")).climate;

    assert_eq!(climate.map(|climate| climate.step), Some(1.0));
}

#[test]
fn an_unavailable_thermostat_is_an_error_naming_it() {
    let message = climate_error_of(r#"{"state": "unavailable", "attributes": {}}"#);

    assert_eq!(message, "thermostat is unavailable");
}

#[test]
fn a_thermostat_with_no_current_temperature_is_an_error() {
    let message =
        climate_error_of(r#"{"state": "heat", "attributes": {"current_temperature": null}}"#);

    assert!(message.contains("no current temperature"), "got: {message}");
    assert!(
        climate_error_of(r#"{"state": "heat", "attributes": {}}"#)
            .contains("no current temperature")
    );
    assert!(climate_error_of(r#"{"state": "heat"}"#).contains("no current temperature"));
}

#[test]
fn a_reply_that_is_not_a_thermostat_is_an_error() {
    assert!(climate_error_of("not json").contains("invalid json"));
    assert!(climate_error_of(r#"{"attributes": {}}"#).contains("no state"));
}
