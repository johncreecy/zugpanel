use std::env;
use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use zugpanel_data::{CurrentValueSource, Reading};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// Reads a single numeric entity from Home Assistants REST API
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

    /// Reads HA_URL, HA_TOKEN, HA_ENTITY_ID and the optional HA_LABEL
    pub fn from_environment() -> Result<Self, String> {
        let base_url = read_required_variable("HA_URL")?;
        let token = read_required_variable("HA_TOKEN")?;
        let entity_id = read_required_variable("HA_ENTITY_ID")?;

        // without a label, show the entity id
        let label = env::var("HA_LABEL").unwrap_or_else(|_| entity_id.clone());

        Ok(Self::new(&base_url, &token, &entity_id, &label))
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

fn read_required_variable(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("environment variable {name} is not set"))
}

/// Get reading value from JSON
fn reading_from_state_json(label: &str, json_text: &str) -> Result<Reading, String> {
    let json: Value = serde_json::from_str(json_text)
        .map_err(|error| format!("home assistant sent invalid json: {error}"))?;

    let state_text = json
        .get("state")
        .and_then(Value::as_str)
        .ok_or_else(|| String::from("home assistant response has no state"))?;

    // states like "unavailable" and "unknown" are not numbers
    let value: f64 = state_text
        .parse()
        .map_err(|_| format!("{label} is {state_text}"))?;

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
