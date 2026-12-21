// These talk to a real Home Assistant that runs in docker, with the entities in dev/ha/config
// They are ignored in a normal cargo test, dev/scripts/test-ha.sh starts Home Assistant and runs them
// They share the same entities, so they have to run one at a time

mod common;

use common::{read_value, settle, token, url, wait_for_value};
use zugpanel_data::{CurrentValueSource, TargetAction, ToggleAction};
use zugpanel_homeassistant::{HomeAssistantSource, HomeAssistantTarget, HomeAssistantToggle};

const SWITCH: &str = "input_boolean.test_switch";
const NUMBER: &str = "input_number.test_number";
// the light is on when the switch is
const LIGHT: &str = "light.instant_light";
// takes the command at once, and reports its new state two seconds later
const SLOW_DIMMER: &str = "light.slow_dimmer";
const UNAVAILABLE_SENSOR: &str = "sensor.unavailable_sensor";
const UNKNOWN_ENTITY: &str = "light.does_not_exist";

fn source_for(entity_id: &str) -> HomeAssistantSource {
    HomeAssistantSource::new(&url(), &token(), entity_id, "test")
}

fn toggle_for(entity_id: &str) -> HomeAssistantToggle {
    HomeAssistantToggle::new(&url(), &token(), entity_id)
}

// ---------------------------------------------------------------------------
// reading
// ---------------------------------------------------------------------------

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_switch_that_is_on_reads_one() {
    settle(SWITCH, true);

    assert_eq!(read_value(SWITCH), Ok(1.0));
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_switch_that_is_off_reads_zero() {
    settle(SWITCH, false);

    assert_eq!(read_value(SWITCH), Ok(0.0));
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_number_reads_as_a_number() {
    assert_eq!(read_value(NUMBER), Ok(42.0));
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn an_unavailable_entity_is_an_error() {
    let Err(message) = source_for(UNAVAILABLE_SENSOR).current_value() else {
        panic!("expected an error for an unavailable entity");
    };

    assert!(message.contains("unavailable"), "got: {message}");
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn an_entity_that_does_not_exist_is_an_error() {
    let Err(message) = source_for(UNKNOWN_ENTITY).current_value() else {
        panic!("expected an error for an unknown entity");
    };

    assert!(message.contains(UNKNOWN_ENTITY), "got: {message}");
    assert!(message.contains("no entity"), "got: {message}");
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn reading_with_a_wrong_token_is_an_error() {
    let source = HomeAssistantSource::new(&url(), "wrong-token", SWITCH, "test");

    let Err(message) = source.current_value() else {
        panic!("expected an error for a wrong token");
    };

    assert!(message.contains("401"), "got: {message}");
}

// ---------------------------------------------------------------------------
// toggling
// ---------------------------------------------------------------------------

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn toggling_a_switch_gives_its_new_state() {
    settle(SWITCH, false);
    let toggle = toggle_for(SWITCH);

    assert_eq!(toggle.toggle(), Ok(Some(1.0)));
    assert_eq!(read_value(SWITCH), Ok(1.0));

    assert_eq!(toggle.toggle(), Ok(Some(0.0)));
    assert_eq!(read_value(SWITCH), Ok(0.0));
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn toggling_a_light_gives_its_new_state() {
    settle(LIGHT, false);
    let toggle = toggle_for(LIGHT);

    assert_eq!(toggle.toggle(), Ok(Some(1.0)));
    assert_eq!(toggle.toggle(), Ok(Some(0.0)));
}

// The reply to a toggle of this light lists a script and not the light, because the light has
// not changed yet. So nothing is known about its new state, and it shows up two seconds later.
#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn toggling_a_light_that_reports_late_gives_nothing_and_changes_later() {
    settle(SLOW_DIMMER, false);

    assert_eq!(toggle_for(SLOW_DIMMER).toggle(), Ok(None));

    // right after the toggle it still reads as before
    assert_eq!(read_value(SLOW_DIMMER), Ok(0.0));

    // and a moment later it has changed
    wait_for_value(SLOW_DIMMER, 1.0);
}

// home assistant does not complain about an entity it does not know, so the toggle asks for it
#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn toggling_an_entity_that_does_not_exist_is_an_error_naming_it() {
    let Err(message) = toggle_for(UNKNOWN_ENTITY).toggle() else {
        panic!("expected an error for an unknown entity");
    };

    assert!(message.contains(UNKNOWN_ENTITY), "got: {message}");
    assert!(message.contains("no entity"), "got: {message}");
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn toggling_with_a_wrong_token_is_an_error() {
    let toggle = HomeAssistantToggle::new(&url(), "wrong-token", SWITCH);

    let Err(message) = toggle.toggle() else {
        panic!("expected an error for a wrong token");
    };

    assert!(message.contains("401"), "got: {message}");
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn toggling_works_when_the_url_has_a_trailing_slash() {
    settle(SWITCH, false);
    let toggle = HomeAssistantToggle::new(&format!("{}/", url()), &token(), SWITCH);

    assert_eq!(toggle.toggle(), Ok(Some(1.0)));
}

// ---------------------------------------------------------------------------
// thermostats
// ---------------------------------------------------------------------------

const THERMOSTAT: &str = "climate.test_thermostat";

fn thermostat_source() -> HomeAssistantSource {
    HomeAssistantSource::climate(&url(), &token(), THERMOSTAT, "thermostat", None)
}

fn target_for(entity_id: &str) -> HomeAssistantTarget {
    HomeAssistantTarget::new(&url(), &token(), entity_id)
}

// The target the thermostat has now
fn current_target() -> Option<f64> {
    match thermostat_source().current_value() {
        Ok(reading) => reading.climate.and_then(|climate| climate.target),
        Err(message) => panic!("{message}"),
    }
}

// Puts the thermostat back at 20, which every test starts from
fn reset_target() {
    if let Err(message) = target_for(THERMOSTAT).set_target(20.0) {
        panic!("could not reset the thermostat: {message}");
    }
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_thermostat_reads_its_temperature_and_settings() {
    reset_target();

    let reading = match thermostat_source().current_value() {
        Ok(reading) => reading,
        Err(message) => panic!("{message}"),
    };
    let climate = match reading.climate {
        Some(climate) => climate,
        None => panic!("expected climate details"),
    };

    // the room temperature is the test temperature, 21.5 unless a test changed it
    assert!(
        (-20.0..=120.0).contains(&reading.value),
        "got {}",
        reading.value
    );
    assert_eq!(reading.unit.as_deref(), Some("°C"));
    assert_eq!(climate.target, Some(20.0));
    assert_eq!(climate.mode, "heat");
    assert!(climate.action.is_some());
    assert_eq!((climate.min, climate.max, climate.step), (10.0, 30.0, 0.5));
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn setting_the_target_gives_the_new_target_and_it_stays() {
    reset_target();

    let reported = target_for(THERMOSTAT).set_target(22.5);

    assert_eq!(reported, Ok(Some(22.5)));
    assert_eq!(current_target(), Some(22.5));

    reset_target();
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_target_in_steps_of_a_half_is_kept_exactly() {
    reset_target();

    assert_eq!(target_for(THERMOSTAT).set_target(24.0), Ok(Some(24.0)));
    assert_eq!(target_for(THERMOSTAT).set_target(24.5), Ok(Some(24.5)));
    assert_eq!(current_target(), Some(24.5));

    reset_target();
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_target_out_of_range_is_refused_with_the_reason() {
    reset_target();

    let message = match target_for(THERMOSTAT).set_target(99.0) {
        Ok(reported) => panic!("expected an error, got {reported:?}"),
        Err(message) => message,
    };

    assert!(message.contains("not valid"), "got: {message}");
    assert!(message.contains("10.0 to 30.0"), "got: {message}");
    assert!(message.contains("http 400"), "got: {message}");
    // nothing changed
    assert_eq!(current_target(), Some(20.0));
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn setting_the_target_of_a_thermostat_that_does_not_exist_gives_nothing() {
    // like toggling an entity that does not exist, home assistant answers with an empty list
    assert_eq!(
        target_for("climate.nothing_here").set_target(20.0),
        Ok(None)
    );
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn setting_the_target_with_a_wrong_token_is_an_error() {
    let target = HomeAssistantTarget::new(&url(), "not a token", THERMOSTAT);

    let message = match target.set_target(20.0) {
        Ok(reported) => panic!("expected an error, got {reported:?}"),
        Err(message) => message,
    };

    assert!(message.contains("401"), "got: {message}");
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_thermostat_that_is_not_one_is_an_error() {
    // a light has no current temperature
    let source =
        HomeAssistantSource::climate(&url(), &token(), "light.instant_light", "light", None);

    let message = match source.current_value() {
        Ok(_) => panic!("expected an error"),
        Err(message) => message,
    };

    assert!(message.contains("no current temperature"), "got: {message}");
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_thermostat_that_does_not_exist_is_an_error() {
    let source = HomeAssistantSource::climate(&url(), &token(), "climate.nothing_here", "x", None);

    assert!(source.current_value().is_err());
}

// ---------------------------------------------------------------------------
// dimmers
// ---------------------------------------------------------------------------

// changes its brightness at once
const INSTANT_DIMMER: &str = "light.instant_level_dimmer";
// takes the command at once, and reports its new brightness two seconds later
const SLOW_LEVEL_DIMMER: &str = "light.slow_level_dimmer";

fn dimmer_source(entity_id: &str) -> HomeAssistantSource {
    HomeAssistantSource::dimmer(&url(), &token(), entity_id, "lamp", 10.0)
}

fn dimmer_target(entity_id: &str) -> HomeAssistantTarget {
    HomeAssistantTarget::dimmer(&url(), &token(), entity_id)
}

// The brightness in percent the light reports now
fn level_of(entity_id: &str) -> f64 {
    match dimmer_source(entity_id).current_value() {
        Ok(reading) => reading.value,
        Err(message) => panic!("{message}"),
    }
}

// Waits until the light reports the brightness, up to five seconds
fn wait_for_level(entity_id: &str, expected: f64) {
    for _ in 0..50 {
        if level_of(entity_id) == expected {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!(
        "{entity_id} did not get to {expected}, it is at {}",
        level_of(entity_id)
    );
}

// Every test starts with the light off
fn turn_off_and_wait(entity_id: &str) {
    if let Err(message) = dimmer_target(entity_id).set_target(0.0) {
        panic!("could not turn the light off: {message}");
    }
    wait_for_level(entity_id, 0.0);
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_dimmer_that_is_off_reads_zero_with_its_settings() {
    turn_off_and_wait(INSTANT_DIMMER);

    let Ok(reading) = dimmer_source(INSTANT_DIMMER).current_value() else {
        panic!("expected a reading");
    };
    let Some(climate) = reading.climate else {
        panic!("a dimmer has a target");
    };

    assert_eq!(reading.value, 0.0);
    assert_eq!(climate.target, Some(0.0));
    assert_eq!((climate.step, climate.min, climate.max), (10.0, 0.0, 100.0));
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn setting_the_brightness_gives_the_new_level_and_it_stays() {
    turn_off_and_wait(INSTANT_DIMMER);
    let target = dimmer_target(INSTANT_DIMMER);

    assert_eq!(target.set_target(40.0), Ok(Some(40.0)));
    assert_eq!(level_of(INSTANT_DIMMER), 40.0);
    assert_eq!(target.set_target(100.0), Ok(Some(100.0)));
    assert_eq!(level_of(INSTANT_DIMMER), 100.0);
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_brightness_of_zero_turns_the_light_off() {
    turn_off_and_wait(INSTANT_DIMMER);
    let target = dimmer_target(INSTANT_DIMMER);
    assert_eq!(target.set_target(30.0), Ok(Some(30.0)));

    assert_eq!(target.set_target(0.0), Ok(Some(0.0)));

    assert_eq!(level_of(INSTANT_DIMMER), 0.0);
}

// The reply lists a script and not the light, because the light has not changed yet
#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn a_dimmer_that_reports_late_gives_nothing_and_changes_later() {
    turn_off_and_wait(SLOW_LEVEL_DIMMER);

    assert_eq!(dimmer_target(SLOW_LEVEL_DIMMER).set_target(60.0), Ok(None));

    // right after the command it still reads as before
    assert_eq!(level_of(SLOW_LEVEL_DIMMER), 0.0);

    // and a moment later it has changed
    wait_for_level(SLOW_LEVEL_DIMMER, 60.0);
}

#[test]
#[ignore = "needs the test home assistant, run dev/scripts/test-ha.sh"]
fn setting_the_brightness_with_a_wrong_token_is_an_error() {
    let target = HomeAssistantTarget::dimmer(&url(), "not a token", INSTANT_DIMMER);

    let Err(message) = target.set_target(50.0) else {
        panic!("expected an error");
    };

    assert!(message.contains("401"), "got: {message}");
}

// ---------------------------------------------------------------------------
// tls
// ---------------------------------------------------------------------------

// home assistant with TLS in front of it, dev/scripts/tls-up.sh starts that, and the certificates are made there
const TLS_URL: &str = "https://localhost:18443";

fn certificate_path(name: &str) -> String {
    format!("{}/../../dev/tls/certs/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn trusting(source: HomeAssistantSource, ca_name: &str) -> HomeAssistantSource {
    match source.with_ca_cert(&certificate_path(ca_name)) {
        Ok(source) => source,
        Err(message) => panic!("{message}"),
    }
}

fn tls_error_of(ca_name: Option<&str>) -> String {
    let source = HomeAssistantSource::new(TLS_URL, &token(), SWITCH, "test");
    let source = match ca_name {
        Some(name) => trusting(source, name),
        None => source,
    };

    match source.current_value() {
        Ok(reading) => panic!("expected an error, got {}", reading.value),
        Err(message) => message,
    }
}

#[test]
#[ignore = "needs the TLS proxy of the test home assistant, run dev/scripts/test-tls.sh"]
fn a_value_is_read_over_tls_with_the_ca_cert() {
    settle(SWITCH, true);

    let source = trusting(
        HomeAssistantSource::new(TLS_URL, &token(), SWITCH, "test"),
        "ca.crt",
    );

    assert_eq!(source.current_value().map(|reading| reading.value), Ok(1.0));
}

#[test]
#[ignore = "needs the TLS proxy of the test home assistant, run dev/scripts/test-tls.sh"]
fn over_tls_the_address_of_the_server_matches_the_certificate_as_well_as_its_name() {
    settle(SWITCH, true);

    let source = trusting(
        HomeAssistantSource::new("https://127.0.0.1:18443", &token(), SWITCH, "test"),
        "ca.crt",
    );

    assert_eq!(source.current_value().map(|reading| reading.value), Ok(1.0));
}

#[test]
#[ignore = "needs the TLS proxy of the test home assistant, run dev/scripts/test-tls.sh"]
fn over_tls_a_certificate_of_a_private_authority_is_refused_without_the_ca_cert() {
    let message = tls_error_of(None);

    assert!(message.contains("request failed"), "got: {message}");
    assert!(
        message.to_lowercase().contains("certificate") || message.contains("UnknownIssuer"),
        "got: {message}"
    );
}

#[test]
#[ignore = "needs the TLS proxy of the test home assistant, run dev/scripts/test-tls.sh"]
fn over_tls_a_certificate_signed_by_another_authority_is_refused() {
    let message = tls_error_of(Some("other-ca.crt"));

    assert!(message.contains("request failed"), "got: {message}");
    assert!(
        message.to_lowercase().contains("certificate") || message.contains("UnknownIssuer"),
        "got: {message}"
    );
}

#[test]
#[ignore = "needs the TLS proxy of the test home assistant, run dev/scripts/test-tls.sh"]
fn a_toggle_works_over_tls() {
    settle(SWITCH, false);
    let toggle = match toggle_for_tls(SWITCH).with_ca_cert(&certificate_path("ca.crt")) {
        Ok(toggle) => toggle,
        Err(message) => panic!("{message}"),
    };

    assert_eq!(toggle.toggle(), Ok(Some(1.0)));
    assert_eq!(read_value(SWITCH), Ok(1.0));

    assert_eq!(toggle.toggle(), Ok(Some(0.0)));
}

fn toggle_for_tls(entity_id: &str) -> HomeAssistantToggle {
    HomeAssistantToggle::new(TLS_URL, &token(), entity_id)
}
