use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use zugpanel_data::{Control, CurrentValueSource, Reading, TargetAction, ToggleAction};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

// An agent that trusts only the certificate authority in this file, for a server with a private certificate
// `keep_error_responses` is for the ones that read the reason in the body of an error answer
fn agent_trusting(path: &str, keep_error_responses: bool) -> Result<Agent, String> {
    let config = Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .http_status_as_error(!keep_error_responses)
        .tls_config(zugpanel_http::tls_trusting(path)?)
        .build();

    Ok(config.into())
}

/// What the entity of a source is, which decides how its state is read
enum EntityKind {
    // a number, or on and off
    State,
    // a thermostat, with the unit its temperatures are shown in
    Climate { unit: Option<String> },
    // a dimmable light, with how many percent a press of a button changes it by
    Dimmer { step: f64 },
}

/// Reads a single numeric or on and off entity, a thermostat or a dimmable light, from Home Assistant's REST API
pub struct HomeAssistantSource {
    state_url: String,
    entity_id: String,
    token: String,
    label: String,
    kind: EntityKind,
    agent: Agent,
}

impl HomeAssistantSource {
    /// Trusts only the certificate authority in this file, for a server with a private certificate
    /// The file is in pem format, it is read now, so a file that is missing is an error of the config
    pub fn with_ca_cert(mut self, path: &str) -> Result<Self, String> {
        self.agent = agent_trusting(path, false)?;
        Ok(self)
    }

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

    /// For a dimmable light, a `light` entity, its brightness is read in percent
    /// `step` is how many percent a press of a button changes it by
    pub fn dimmer(base_url: &str, token: &str, entity_id: &str, label: &str, step: f64) -> Self {
        Self::with_kind(
            base_url,
            token,
            entity_id,
            label,
            EntityKind::Dimmer { step },
        )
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
            entity_id: entity_id.to_string(),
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
            .map_err(|error| match error {
                ureq::Error::StatusCode(404) => no_such_entity(&self.entity_id),
                error => format!("home assistant request failed: {error}"),
            })?;

        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| format!("could not read home assistant response: {error}"))?;

        match &self.kind {
            EntityKind::State => reading_from_state_json(&self.label, &body),
            EntityKind::Climate { unit } => {
                reading_from_climate_json(&self.label, unit.as_deref(), &body)
            }
            EntityKind::Dimmer { step } => reading_from_light_json(&self.label, *step, &body),
        }
    }
}

/// What a target is, which decides the service that sets it
enum TargetKind {
    // the temperature of a thermostat
    Temperature,
    // the brightness of a light, in percent
    Brightness,
}

/// Sets the target temperature of a thermostat, or the brightness of a light
///
/// It calls Home Assistant's set_temperature service, or turn_on and turn_off for a light
pub struct HomeAssistantTarget {
    base_url: String,
    kind: TargetKind,
    token: String,
    entity_id: String,
    agent: Agent,
}

impl HomeAssistantTarget {
    /// Trusts only the certificate authority in this file, for a server with a private certificate
    /// The file is in pem format, it is read now, so a file that is missing is an error of the config
    pub fn with_ca_cert(mut self, path: &str) -> Result<Self, String> {
        self.agent = agent_trusting(path, true)?;
        Ok(self)
    }

    /// For a thermostat, a `climate` entity
    pub fn new(base_url: &str, token: &str, entity_id: &str) -> Self {
        Self::with_kind(base_url, token, entity_id, TargetKind::Temperature)
    }

    /// For a dimmable light, a `light` entity, the target is its brightness in percent
    /// A brightness of 0 turns the light off
    pub fn dimmer(base_url: &str, token: &str, entity_id: &str) -> Self {
        Self::with_kind(base_url, token, entity_id, TargetKind::Brightness)
    }

    fn with_kind(base_url: &str, token: &str, entity_id: &str, kind: TargetKind) -> Self {
        // keep 4xx responses, Home Assistant says what is wrong with a temperature in the body
        let agent_config = Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .http_status_as_error(false)
            .build();

        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            kind,
            token: token.to_string(),
            entity_id: entity_id.to_string(),
            agent: agent_config.into(),
        }
    }
}

impl TargetAction for HomeAssistantTarget {
    fn set_target(&self, target: f64) -> Result<Option<f64>, String> {
        let (service, body, what) = match self.kind {
            TargetKind::Temperature => (
                "climate/set_temperature",
                serde_json::json!({ "entity_id": self.entity_id, "temperature": target }),
                "temperature",
            ),
            // a light that is dimmed to nothing is turned off
            TargetKind::Brightness if target < 0.5 => (
                "light/turn_off",
                serde_json::json!({ "entity_id": self.entity_id }),
                "brightness",
            ),
            TargetKind::Brightness => (
                "light/turn_on",
                serde_json::json!({ "entity_id": self.entity_id, "brightness_pct": target.round() }),
                "brightness",
            ),
        };

        let mut response = self
            .agent
            .post(format!("{}/api/services/{service}", self.base_url))
            .header("Authorization", format!("Bearer {}", self.token))
            .content_type("application/json")
            .send(body.to_string())
            .map_err(|error| format!("home assistant set {what} failed: {error}"))?;

        let status = response.status();
        let response_text = response.body_mut().read_to_string();

        if !status.is_success() {
            let message = response_text
                .ok()
                .and_then(|text| error_message_from_response(&text));
            return Err(match message {
                Some(message) => format!("{message} (http {})", status.as_u16()),
                None => format!(
                    "home assistant set {what} failed (http {})",
                    status.as_u16()
                ),
            });
        }

        // the change worked, so a reply that cannot be read only means the new target is not known
        let Ok(response_text) = response_text else {
            return Ok(None);
        };
        Ok(match self.kind {
            TargetKind::Temperature => new_target_from_response(&self.entity_id, &response_text),
            TargetKind::Brightness => new_level_from_response(&self.entity_id, &response_text),
        })
    }
}

/// Flips an entity like a light or a switch, by calling Home Assistant's toggle service
pub struct HomeAssistantToggle {
    toggle_url: String,
    state_url: String,
    token: String,
    entity_id: String,
    agent: Agent,
}

impl HomeAssistantToggle {
    /// Trusts only the certificate authority in this file, for a server with a private certificate
    /// The file is in pem format, it is read now, so a file that is missing is an error of the config
    pub fn with_ca_cert(mut self, path: &str) -> Result<Self, String> {
        self.agent = agent_trusting(path, false)?;
        Ok(self)
    }

    pub fn new(base_url: &str, token: &str, entity_id: &str) -> Self {
        let agent_config = Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build();

        Self {
            toggle_url: format!(
                "{}/api/services/homeassistant/toggle",
                base_url.trim_end_matches('/')
            ),
            state_url: format!("{}/api/states/{entity_id}", base_url.trim_end_matches('/')),
            token: token.to_string(),
            entity_id: entity_id.to_string(),
            agent: agent_config.into(),
        }
    }

    // Home Assistant answers a toggle of an entity it does not know like any other toggle that worked,
    // so when the reply says nothing about the entity, this asks for it
    fn entity_is_missing(&self) -> bool {
        let result = self
            .agent
            .get(&self.state_url)
            .header("Authorization", format!("Bearer {}", self.token))
            .call();

        matches!(result, Err(ureq::Error::StatusCode(404)))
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
        let new_value = new_value_from_toggle_response(&self.entity_id, &response_text);

        if new_value.is_none() && self.entity_is_missing() {
            return Err(no_such_entity(&self.entity_id));
        }
        Ok(new_value)
    }
}

/// Locks a lock that is unlocked and unlocks one that is locked, by calling Home Assistant's lock and unlock services
///
/// Home Assistant has no toggle for a lock, so the state is asked for first
pub struct HomeAssistantLock {
    base_url: String,
    token: String,
    entity_id: String,
    agent: Agent,
}

impl HomeAssistantLock {
    /// Trusts only the certificate authority in this file, for a server with a private certificate
    /// The file is in pem format, it is read now, so a file that is missing is an error of the config
    pub fn with_ca_cert(mut self, path: &str) -> Result<Self, String> {
        self.agent = agent_trusting(path, true)?;
        Ok(self)
    }

    pub fn new(base_url: &str, token: &str, entity_id: &str) -> Self {
        // keep 4xx responses, Home Assistant says what is wrong in the body
        let agent_config = Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .http_status_as_error(false)
            .build();

        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            token: token.to_string(),
            entity_id: entity_id.to_string(),
            agent: agent_config.into(),
        }
    }

    // The state Home Assistant reports for the lock, like locked or unlocked
    fn state(&self) -> Result<String, String> {
        let url = format!("{}/api/states/{}", self.base_url, self.entity_id);
        let call = self
            .agent
            .get(url)
            .header("Authorization", format!("Bearer {}", self.token))
            .call();
        let mut response = match call {
            Ok(response) => response,
            Err(error) => return Err(format!("home assistant lock state failed: {error}")),
        };

        let status = response.status();
        if status.as_u16() == 404 {
            return Err(no_such_entity(&self.entity_id));
        }
        if !status.is_success() {
            return Err(format!(
                "home assistant lock state failed (http {})",
                status.as_u16()
            ));
        }

        let text = match response.body_mut().read_to_string() {
            Ok(text) => text,
            Err(error) => return Err(format!("home assistant lock state failed: {error}")),
        };
        let json: Value = match serde_json::from_str(&text) {
            Ok(json) => json,
            Err(error) => return Err(format!("home assistant sent invalid json: {error}")),
        };

        match json.get("state").and_then(Value::as_str) {
            Some(state) => Ok(state.to_string()),
            None => Err(String::from("home assistant response has no state")),
        }
    }
}

impl ToggleAction for HomeAssistantLock {
    fn toggle(&self) -> Result<Option<f64>, String> {
        // a lock that is working or stuck is left alone, a second command could make it worse
        let service = match self.state()?.as_str() {
            "locked" => "unlock",
            "unlocked" => "lock",
            other => {
                return Err(format!(
                    "the lock is {other}, it can only be changed from locked or unlocked"
                ));
            }
        };

        let body = serde_json::json!({ "entity_id": self.entity_id }).to_string();
        let call = self
            .agent
            .post(format!("{}/api/services/lock/{service}", self.base_url))
            .header("Authorization", format!("Bearer {}", self.token))
            .content_type("application/json")
            .send(body);
        let mut response = match call {
            Ok(response) => response,
            Err(error) => return Err(format!("home assistant {service} failed: {error}")),
        };

        let status = response.status();
        let response_text = response.body_mut().read_to_string();

        if !status.is_success() {
            let reason = match response_text {
                Ok(text) => error_message_from_response(&text),
                Err(_) => None,
            };
            return Err(match reason {
                Some(reason) => format!("{reason} (http {})", status.as_u16()),
                None => format!("home assistant {service} failed (http {})", status.as_u16()),
            });
        }

        // the change worked, so a reply that cannot be read only means the new state is not known
        match response_text {
            Ok(text) => Ok(new_value_from_lock_response(&self.entity_id, &text)),
            Err(_) => Ok(None),
        }
    }
}

fn no_such_entity(entity_id: &str) -> String {
    format!("home assistant has no entity {entity_id}")
}

/// The new locked or unlocked value of a lock, 1 or 0, from the reply to a service call
/// A lock that is still moving, or stuck, gives no value
fn new_value_from_lock_response(entity_id: &str, response_text: &str) -> Option<f64> {
    let states: serde_json::Value = serde_json::from_str(response_text).ok()?;

    let state = states
        .as_array()?
        .iter()
        .find(|state| state["entity_id"].as_str() == Some(entity_id))?;

    match state["state"].as_str()? {
        "locked" => Some(1.0),
        "unlocked" => Some(0.0),
        _ => None,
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

/// The new brightness of a light in percent, from the reply to a service call
fn new_level_from_response(entity_id: &str, response_text: &str) -> Option<f64> {
    let states: serde_json::Value = serde_json::from_str(response_text).ok()?;

    let state = states
        .as_array()?
        .iter()
        .find(|state| state["entity_id"].as_str() == Some(entity_id))?;

    level_of_light(state["state"].as_str()?, &state["attributes"])
}

// The brightness of a light in percent, 0 when it is off, and full for a light that is on and cannot be dimmed
// Home Assistant gives the brightness from 0 to 255
fn level_of_light(state: &str, attributes: &Value) -> Option<f64> {
    match state {
        "off" => Some(0.0),
        "on" => {
            let level = match attributes.get("brightness").and_then(Value::as_f64) {
                Some(brightness) => (brightness / 255.0 * 100.0).round(),
                None => 100.0,
            };

            Some(level.clamp(0.0, 100.0))
        }
        _ => None,
    }
}

/// The brightness of a dimmable light is the value of its reading, in percent
///
/// The level is also the target, the buttons move it by `step` percent, from 0 to 100
pub fn reading_from_light_json(label: &str, step: f64, json_text: &str) -> Result<Reading, String> {
    let json: Value = serde_json::from_str(json_text)
        .map_err(|error| format!("home assistant sent invalid json: {error}"))?;

    let state = json
        .get("state")
        .and_then(Value::as_str)
        .ok_or_else(|| String::from("home assistant response has no state"))?;

    let attributes = json.get("attributes").unwrap_or(&Value::Null);
    let Some(level) = level_of_light(state, attributes) else {
        return Err(format!("{label} is {state}"));
    };

    Ok(Reading {
        label: label.to_string(),
        value: level,
        unit: Some(String::from("%")),
        control: Some(Control {
            target: Some(level),
            mode: state.to_string(),
            action: None,
            step,
            min: 0.0,
            max: 100.0,
        }),
    })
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
        control: Some(Control {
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

/// A number is used as it is, and the on and off of a light or switch, and the locked and unlocked of a lock, become 1 and 0
pub fn reading_from_state_json(label: &str, json_text: &str) -> Result<Reading, String> {
    let json: Value = serde_json::from_str(json_text)
        .map_err(|error| format!("home assistant sent invalid json: {error}"))?;

    let state_text = json
        .get("state")
        .and_then(Value::as_str)
        .ok_or_else(|| String::from("home assistant response has no state"))?;

    let value: f64 = match state_text {
        "on" | "locked" => 1.0,
        "off" | "unlocked" => 0.0,
        // states like "unavailable", "unknown" and "jammed" are not numbers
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
        control: None,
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

    fn new_level(response_text: &str) -> Option<f64> {
        new_level_from_response("light.lamp", response_text)
    }

    fn light(json_text: &str) -> Result<Reading, String> {
        reading_from_light_json("lamp", 10.0, json_text)
    }

    #[test]
    fn the_brightness_of_a_light_is_read_in_percent() {
        let reading = light(r#"{"state": "on", "attributes": {"brightness": 128}}"#);

        let Ok(reading) = reading else {
            panic!("expected a reading");
        };
        // 128 of 255 is 50 percent
        assert_eq!(reading.value, 50.0);
        assert_eq!(reading.unit.as_deref(), Some("%"));
    }

    #[test]
    fn a_light_that_is_off_is_at_zero() {
        let reading = light(r#"{"state": "off", "attributes": {}}"#);

        assert!(matches!(reading, Ok(reading) if reading.value == 0.0));
    }

    #[test]
    fn a_light_that_is_on_and_cannot_be_dimmed_is_at_full() {
        let reading =
            light(r#"{"state": "on", "attributes": {"supported_color_modes": ["onoff"]}}"#);

        assert!(matches!(reading, Ok(reading) if reading.value == 100.0));
    }

    #[test]
    fn the_level_is_also_the_target_with_the_step_and_the_range_of_percent() {
        let Ok(reading) = light(r#"{"state": "on", "attributes": {"brightness": 255}}"#) else {
            panic!("expected a reading");
        };
        let Some(control) = reading.control else {
            panic!("a dimmer has a target");
        };

        assert_eq!(control.target, Some(100.0));
        assert_eq!((control.step, control.min, control.max), (10.0, 0.0, 100.0));
    }

    #[test]
    fn a_light_that_is_not_available_is_an_error() {
        let message = light(r#"{"state": "unavailable", "attributes": {}}"#);

        assert_eq!(message.err(), Some(String::from("lamp is unavailable")));
        assert!(light("not json").is_err());
        assert!(light(r#"{"attributes": {}}"#).is_err());
    }

    #[test]
    fn the_new_level_is_found_in_the_reply() {
        let reply = r#"[{"entity_id": "light.other", "state": "off", "attributes": {}},
            {"entity_id": "light.lamp", "state": "on", "attributes": {"brightness": 77}}]"#;

        // 77 of 255 is 30 percent
        assert_eq!(new_level(reply), Some(30.0));
    }

    #[test]
    fn a_light_that_was_turned_off_is_at_zero_in_the_reply() {
        let reply = r#"[{"entity_id": "light.lamp", "state": "off", "attributes": {}}]"#;

        assert_eq!(new_level(reply), Some(0.0));
    }

    #[test]
    fn no_level_is_known_when_the_light_is_not_in_the_reply() {
        assert_eq!(new_level("[]"), None);
        assert_eq!(new_level("not json"), None);
        assert_eq!(new_level(r#"{"message": "unauthorized"}"#), None);
    }

    // -----------------------------------------------------------------------
    // locks
    // -----------------------------------------------------------------------

    fn new_lock_value(response_text: &str) -> Option<f64> {
        new_value_from_lock_response("lock.example", response_text)
    }

    #[test]
    fn a_lock_that_locked_gives_one() {
        assert_eq!(
            new_lock_value(r#"[{"entity_id": "lock.example", "state": "locked"}]"#),
            Some(1.0)
        );
    }

    #[test]
    fn a_lock_that_unlocked_gives_zero() {
        assert_eq!(
            new_lock_value(r#"[{"entity_id": "lock.example", "state": "unlocked"}]"#),
            Some(0.0)
        );
    }

    #[test]
    fn a_lock_that_is_still_moving_or_stuck_gives_nothing() {
        for state in ["locking", "unlocking", "jammed", "open", "unavailable"] {
            let reply = format!(r#"[{{"entity_id": "lock.example", "state": "{state}"}}]"#);

            assert_eq!(new_lock_value(&reply), None, "state: {state}");
        }
    }

    #[test]
    fn the_lock_is_found_among_others_in_the_reply() {
        let reply = r#"[
            {"entity_id": "lock.other", "state": "locked"},
            {"entity_id": "lock.example", "state": "unlocked"}
        ]"#;

        assert_eq!(new_lock_value(reply), Some(0.0));
    }

    #[test]
    fn a_lock_reply_that_cannot_be_used_gives_nothing() {
        assert_eq!(new_lock_value("[]"), None);
        assert_eq!(new_lock_value("not json"), None);
        assert_eq!(
            new_lock_value(r#"[{"entity_id": "lock.other", "state": "locked"}]"#),
            None
        );
    }
}
