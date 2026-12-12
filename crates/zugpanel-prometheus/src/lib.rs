use std::env;
use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use zugpanel_data::{CurrentValueSource, Reading};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// Reads one number from Prometheus by running a PromQL query that returns a single series
pub struct PrometheusSource {
    query_url: String,
    query: String,
    label: String,
    unit: Option<String>,
    agent: Agent,
}

impl PrometheusSource {
    pub fn new(base_url: &str, query: &str, label: &str, unit: Option<&str>) -> Self {
        // keep 4xx and 5xx responses so we can read the error message Prometheus sends
        let agent_config = Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .http_status_as_error(false)
            .build();

        Self {
            query_url: format!("{}/api/v1/query", base_url.trim_end_matches('/')),
            query: query.to_string(),
            label: label.to_string(),
            unit: unit.map(String::from),
            agent: agent_config.into(),
        }
    }

    /// Reads PROM_URL, PROM_QUERY and the optional PROM_LABEL and PROM_UNIT
    ///
    /// Without PROM_UNIT, the unit comes from the series' "unit" label if it has one
    pub fn from_environment() -> Result<Self, String> {
        let base_url = read_required_variable("PROM_URL")?;
        let query = read_required_variable("PROM_QUERY")?;

        // without a label, show the query
        let label = env::var("PROM_LABEL").unwrap_or_else(|_| query.clone());

        // an empty PROM_UNIT means not set
        let unit = env::var("PROM_UNIT").ok().filter(|text| !text.is_empty());

        Ok(Self::new(&base_url, &query, &label, unit.as_deref()))
    }
}

impl CurrentValueSource for PrometheusSource {
    fn current_value(&self) -> Result<Reading, String> {
        let mut response = self
            .agent
            .get(&self.query_url)
            .query("query", &self.query)
            .call()
            .map_err(|error| format!("prometheus request failed: {error}"))?;

        let http_status = response.status();

        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| format!("could not read prometheus response: {error}"))?;

        reading_from_query_json(&self.label, self.unit.as_deref(), &body).map_err(|message| {
            if http_status.is_success() {
                message
            } else {
                format!("{message} (http {})", http_status.as_u16())
            }
        })
    }
}

fn read_required_variable(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("environment variable {name} is not set"))
}

/// Turns the JSON from `GET /api/v1/query` into a reading
fn reading_from_query_json(
    label: &str,
    unit: Option<&str>,
    json_text: &str,
) -> Result<Reading, String> {
    let json: Value = serde_json::from_str(json_text)
        .map_err(|error| format!("prometheus sent invalid json: {error}"))?;

    // a bad query comes back as status "error" with a message
    if json.get("status").and_then(Value::as_str) != Some("success") {
        let error_message = json
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("unknown error");
        return Err(format!("prometheus error: {error_message}"));
    }

    let data = json
        .get("data")
        .ok_or_else(|| String::from("prometheus response has no data"))?;

    if data.get("resultType").and_then(Value::as_str) != Some("vector") {
        return Err(format!("{label}: query must return an instant vector"));
    }

    let series_list = data
        .get("result")
        .and_then(Value::as_array)
        .ok_or_else(|| String::from("prometheus response has no result list"))?;

    let series = match series_list.as_slice() {
        [] => return Err(format!("{label}: query returned no data")),
        [only_series] => only_series,
        many => {
            return Err(format!(
                "{label}: query returned {} series, expected 1",
                many.len()
            ));
        }
    };

    // the value is [timestamp, "number as text"]
    let value_text = series
        .get("value")
        .and_then(|pair| pair.get(1))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{label}: series has no value"))?;

    // Prometheus can send "NaN" and "+Inf", which parse but are not usable
    let value: f64 = value_text
        .parse()
        .map_err(|_| format!("{label} is {value_text}"))?;

    if !value.is_finite() {
        return Err(format!("{label} is {value_text}"));
    }

    // use the configured unit, or else the series' own "unit" label (LibreHardwareMonitor sends one)
    let unit_from_series_label = series
        .get("metric")
        .and_then(|labels| labels.get("unit"))
        .and_then(Value::as_str)
        .map(String::from);

    Ok(Reading {
        label: label.to_string(),
        value,
        unit: unit.map(String::from).or(unit_from_series_label),
    })
}
