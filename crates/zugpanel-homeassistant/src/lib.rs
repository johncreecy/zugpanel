use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use zugpanel_data::{Climate, CurrentValueSource, Reading, TargetAction, ToggleAction};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// What the entity of a source is, which decides how its state is read
enum EntityKind {
    // a number, or on and off
    State,
    // a thermostat, with the unit its temperatures are shown in
    Climate { unit: Option<String> },
}

/// Reads a single numeric or on and off entity, or a thermostat, from Home Assistant's REST API
pub struct HomeAssistantSource {
    state_url: String,
    token: String,
    label: String,
    kind: EntityKind,
    agent: Agent,
}

impl HomeAssistantSource {
    pub fn new(base_url: &str, token: &str, entity_id: &str, label: &str) -> Self {
        Self::with_kind(base_url, token, entity_id, label, EntityKind::State)
    }

    /// For a thermostat, a `climate` entity
    /// `unit` is what its temperatures are in, like F, Home Assistant does not say
    pub fn climate(
        base_url: &str,
        token: &str,
        entity_id: &str,
        label: &str,
        unit: Option<&str>,
    ) -> Self {
        let kind = EntityKind::Climate {
            unit: unit.map(String::from),
        };

        Self::with_kind(base_url, token, entity_id, label, kind)
    }

    fn with_kind(
        base_url: &str,
        token: &str,
        entity_id: &str,
        label: &str,
        kind: EntityKind,
    ) -> Self {
        let agent_config = Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build();

        Self {
            state_url: format!("{}/api/states/{entity_id}", base_url.trim_end_matches('/')),
            token: token.to_string(),
            label: label.to_string(),
            kind,
            agent: agent_config.into(),
        }
    }
}

impl CurrentValueSource for HomeAssistantSource {
    fn current_value(&self) -> Result<Reading, String> {
        let mut response = self
            .agent
            .get(&self.state_url)
            .header("Authorization", format!("Bearer {}", self.token))
            .call()
            .map_err(|error| format!("home assistant request failed: {error}"))?;

        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| format!("could not read home assistant response: {error}"))?;

        match &self.kind {
            EntityKind::State => reading_from_state_json(&self.label, &body),
            EntityKind::Climate { unit } => {
                reading_from_climate_json(&self.label, unit.as_deref(), &body)
            }
        }
    }
}

/// Sets the target temperature of a thermostat, by calling Home Assistant's set_temperature service
pub struct HomeAssistantTarget {
    set_temperature_url: String,
    token: String,
    entity_id: String,
    agent: Agent,
}

impl HomeAssistantTarget {
    pub fn new(base_url: &str, token: &str, entity_id: &str) -> Self {
        // keep 4xx responses, Home Assistant says what is wrong with a temperature in the body
        let agent_config = Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .http_status_as_error(false)
            .build();

        Self {
            set_temperature_url: format!(
                "{}/api/services/climate/set_temperature",
                base_url.trim_end_matches('/')
            ),
            token: token.to_string(),
            entity_id: entity_id.to_string(),
            agent: agent_config.into(),
        }
    }
}

impl TargetAction for HomeAssistantTarget {
    fn set_target(&self, target: f64) -> Result<Option<f64>, String> {
        let body =
            serde_json::json!({ "entity_id": self.entity_id, "temperature": target }).to_string();

        let mut response = self
            .agent
            .post(&self.set_temperature_url)
            .header("Authorization", format!("Bearer {}", self.token))
            .content_type("application/json")
            .send(body)
            .map_err(|error| format!("home assistant set temperature failed: {error}"))?;

        let status = response.status();
        let response_text = response.body_mut().read_to_string();

        if !status.is_success() {
            let message = response_text
                .ok()
                .and_then(|text| error_message_from_response(&text));
            return Err(match message {
                Some(message) => format!("{message} (http {})", status.as_u16()),
                None => format!(
                    "home assistant set temperature failed (http {})",
                    status.as_u16()
                ),
            });
        }

        // the change worked, so a reply that cannot be read only means the new target is not known
        let Ok(response_text) = response_text else {
            return Ok(None);
        };
        Ok(new_target_from_response(&self.entity_id, &response_text))
    }
}

/// Flips an entity like a light or a switch, by calling Home Assistant's toggle service
pub struct HomeAssistantToggle {
    toggle_url: String,
    token: String,
    entity_id: String,
    agent: Agent,
}

impl HomeAssistantToggle {
    pub fn new(base_url: &str, token: &str, entity_id: &str) -> Self {
        let agent_config = Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build();

        Self {
            toggle_url: format!(
                "{}/api/services/homeassistant/toggle",
                base_url.trim_end_matches('/')
            ),
            token: token.to_string(),
            entity_id: entity_id.to_string(),
            agent: agent_config.into(),
        }
    }
}

impl ToggleAction for HomeAssistantToggle {
    fn toggle(&self) -> Result<Option<f64>, String> {
        let body = serde_json::json!({ "entity_id": self.entity_id }).to_string();

        let mut response = self
            .agent
            .post(&self.toggle_url)
            .header("Authorization", format!("Bearer {}", self.token))
            .content_type("application/json")
            .send(body)
            .map_err(|error| format!("home assistant toggle failed: {error}"))?;

        // the toggle worked, so a reply that cannot be read only means the new state is not known
        let Ok(response_text) = response.body_mut().read_to_string() else {
            return Ok(None);
        };
        Ok(new_value_from_toggle_response(
            &self.entity_id,
            &response_text,
        ))
    }
}

/// Get reading value from JSON
///
/// The new on or off value of an entity, from the reply to a service call
fn new_value_from_toggle_response(entity_id: &str, response_text: &str) -> Option<f64> {
    let states: serde_json::Value = serde_json::from_str(response_text).ok()?;

    states
        .as_array()?
        .iter()
        .find(|state| state["entity_id"].as_str() == Some(entity_id))
        .and_then(|state| state["state"].as_str())
        .and_then(|state_text| match state_text {
            "on" => Some(1.0),
            "off" => Some(0.0),
            _ => None,
        })
}

// The reason Home Assistant gives for refusing a request, like a temperature out of range
fn error_message_from_response(response_text: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(response_text).ok()?;

    json["message"].as_str().map(String::from)
}

/// The new target temperature of a thermostat, from the reply to a service call
fn new_target_from_response(entity_id: &str, response_text: &str) -> Option<f64> {
    let states: serde_json::Value = serde_json::from_str(response_text).ok()?;

    states
        .as_array()?
        .iter()
        .find(|state| state["entity_id"].as_str() == Some(entity_id))
        .and_then(|state| state["attributes"]["temperature"].as_f64())
}

// how much a tap changes the target when the thermostat does not say, a whole degree in F and half in C
const DEFAULT_STEP_FAHRENHEIT: f64 = 1.0;
const DEFAULT_STEP_CELSIUS: f64 = 0.5;

// the range Home Assistant gives a thermostat that does not say, 7 to 35 in C
const DEFAULT_RANGE_CELSIUS: (f64, f64) = (7.0, 35.0);
const DEFAULT_RANGE_FAHRENHEIT: (f64, f64) = (45.0, 95.0);

/// The temperature of a thermostat is the value, with what else it reports next to it
///
/// A thermostat has a mode like heat or off as its state, and its temperatures are attributes
/// The unit is the one the thermostat reports, `fallback_unit` is used when it does not
pub fn reading_from_climate_json(
    label: &str,
    fallback_unit: Option<&str>,
    json_text: &str,
) -> Result<Reading, String> {
    let json: Value = serde_json::from_str(json_text)
        .map_err(|error| format!("home assistant sent invalid json: {error}"))?;

    let mode = json
        .get("state")
        .and_then(Value::as_str)
        .ok_or_else(|| String::from("home assistant response has no state"))?;

    if mode == "unavailable" || mode == "unknown" {
        return Err(format!("{label} is {mode}"));
    }

    let attributes = json.get("attributes").unwrap_or(&Value::Null);

    let current = attributes
        .get("current_temperature")
        .and_then(Value::as_f64)
        .filter(|temperature| temperature.is_finite())
        .ok_or_else(|| format!("{label} reports no current temperature"))?;

    let unit = attributes
        .get("temperature_unit")
        .and_then(Value::as_str)
        .or(fallback_unit);

    let uses_fahrenheit = unit.is_some_and(|text| text.to_uppercase().contains('F'));
    let (default_step, (default_min, default_max)) = if uses_fahrenheit {
        (DEFAULT_STEP_FAHRENHEIT, DEFAULT_RANGE_FAHRENHEIT)
    } else {
        (DEFAULT_STEP_CELSIUS, DEFAULT_RANGE_CELSIUS)
    };

    let number = |name: &str| attributes.get(name).and_then(Value::as_f64);

    // a step of nothing would make a button that does nothing
    let step = number("target_temp_step")
        .filter(|step| *step > 0.0)
        .unwrap_or(default_step);

    Ok(Reading {
        label: label.to_string(),
        value: current,
        unit: unit.map(String::from),
        climate: Some(Climate {
            target: number("temperature"),
            mode: mode.to_string(),
            action: attributes
                .get("hvac_action")
                .and_then(Value::as_str)
                .map(String::from),
            step,
            min: number("min_temp").unwrap_or(default_min),
            max: number("max_temp").unwrap_or(default_max),
        }),
    })
}

/// A number is used as it is, and the on and off of a light or switch become 1 and 0
pub fn reading_from_state_json(label: &str, json_text: &str) -> Result<Reading, String> {
    let json: Value = serde_json::from_str(json_text)
        .map_err(|error| format!("home assistant sent invalid json: {error}"))?;

    let state_text = json
        .get("state")
        .and_then(Value::as_str)
        .ok_or_else(|| String::from("home assistant response has no state"))?;

    let value: f64 = match state_text {
        "on" => 1.0,
        "off" => 0.0,
        // states like "unavailable" and "unknown" are not numbers
        other => other
            .parse()
            .map_err(|_| format!("{label} is {state_text}"))?,
    };

    if !value.is_finite() {
        return Err(format!("{label} is {state_text}"));
    }

    let unit = match json
        .get("attributes")
        .and_then(|a| a.get("unit_of_measurement"))
    {
        // a missing unit and a null unit both mean "no unit"
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(other) => return Err(format!("{label}: unexpected unit format: {other}")),
    };

    Ok(Reading {
        label: label.to_string(),
        value,
        unit,
        climate: None,
    })
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn new_value(response_text: &str) -> Option<f64> {
        new_value_from_toggle_response("light.example", response_text)
    }

    fn new_target(response_text: &str) -> Option<f64> {
        new_target_from_response("climate.example", response_text)
    }

    #[test]
    fn the_target_of_the_thermostat_is_found_in_the_reply() {
        let reply = r#"[{"entity_id": "climate.other", "attributes": {"temperature": 50}},
            {"entity_id": "climate.example", "state": "heat", "attributes": {"temperature": 71.5}}]"#;

        assert_eq!(new_target(reply), Some(71.5));
    }

    #[test]
    fn no_target_is_known_when_the_thermostat_is_not_in_the_reply() {
        assert_eq!(new_target("[]"), None);
        assert_eq!(
            new_target(r#"[{"entity_id": "climate.other", "attributes": {"temperature": 50}}]"#),
            None
        );
    }

    #[test]
    fn no_target_is_known_from_a_reply_without_one() {
        let reply = r#"[{"entity_id": "climate.example", "attributes": {"temperature": null}}]"#;

        assert_eq!(new_target(reply), None);
        assert_eq!(
            new_target(r#"[{"entity_id": "climate.example", "attributes": {}}]"#),
            None
        );
        assert_eq!(new_target("not json"), None);
        assert_eq!(new_target(r#"{"message": "unauthorized"}"#), None);
    }

    #[test]
    fn the_reason_for_a_refusal_is_read_from_the_reply() {
        let reply = r#"{"message": "Provided temperature 99.0 is not valid. Accepted range is 10.0 to 30.0"}"#;

        assert_eq!(
            error_message_from_response(reply).as_deref(),
            Some("Provided temperature 99.0 is not valid. Accepted range is 10.0 to 30.0")
        );
        assert_eq!(error_message_from_response("not json"), None);
        assert_eq!(error_message_from_response("{}"), None);
    }

    #[test]
    fn an_entity_that_went_on_in_the_reply_is_one() {
        assert_eq!(
            new_value(r#"[{"entity_id": "light.example", "state": "on"}]"#),
            Some(1.0)
        );
    }

    #[test]
    fn an_entity_that_went_off_in_the_reply_is_zero() {
        assert_eq!(
            new_value(r#"[{"entity_id": "light.example", "state": "off"}]"#),
            Some(0.0)
        );
    }

    #[test]
    fn the_entity_is_found_among_others_in_the_reply() {
        let reply = r#"[
            {"entity_id": "switch.other", "state": "on"},
            {"entity_id": "light.example", "state": "off"}
        ]"#;

        assert_eq!(new_value(reply), Some(0.0));
    }

    #[test]
    fn a_reply_that_only_lists_other_entities_gives_nothing() {
        assert_eq!(
            new_value(r#"[{"entity_id": "light.other", "state": "on"}]"#),
            None
        );
    }

    #[test]
    fn an_empty_reply_gives_nothing() {
        assert_eq!(new_value("[]"), None);
    }

    #[test]
    fn a_reply_that_is_not_json_gives_nothing() {
        assert_eq!(new_value("not json"), None);
    }

    #[test]
    fn a_reply_that_is_not_a_list_gives_nothing() {
        assert_eq!(
            new_value(r#"{"entity_id": "light.example", "state": "on"}"#),
            None
        );
    }

    #[test]
    fn a_state_that_is_not_on_or_off_gives_nothing() {
        assert_eq!(
            new_value(r#"[{"entity_id": "light.example", "state": "unavailable"}]"#),
            None
        );
    }

    #[test]
    fn an_entry_with_no_state_gives_nothing() {
        assert_eq!(new_value(r#"[{"entity_id": "light.example"}]"#), None);
    }
}
