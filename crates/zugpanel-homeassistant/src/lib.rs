use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use zugpanel_data::{CurrentValueSource, Reading, ToggleAction};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// Reads a single numeric or on and off entity from Home Assistant's REST API
pub struct HomeAssistantSource {
    state_url: String,
    token: String,
    label: String,
    agent: Agent,
}

impl HomeAssistantSource {
    pub fn new(base_url: &str, token: &str, entity_id: &str, label: &str) -> Self {
        let agent_config = Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build();

        Self {
            state_url: format!("{}/api/states/{entity_id}", base_url.trim_end_matches('/')),
            token: token.to_string(),
            label: label.to_string(),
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

        reading_from_state_json(&self.label, &body)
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
    })
}
