use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use ureq::Agent;
use zugpanel_data::{CurrentValueSource, HistoryPoint, HistoryRequest, Reading};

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

/// Reads one number from Prometheus by running a PromQL query that returns a single series
pub struct PrometheusSource {
    query_url: String,
    range_url: String,
    query: String,
    label: String,
    unit: Option<String>,
    agent: Agent,
}

impl PrometheusSource {
    /// Trusts only the certificate authority in this file, for a server with a private certificate
    /// The file is in pem format, it is read now, so a file that is missing is an error of the config
    pub fn with_ca_cert(mut self, path: &str) -> Result<Self, String> {
        self.agent = agent_trusting(path, true)?;
        Ok(self)
    }

    pub fn new(base_url: &str, query: &str, label: &str, unit: Option<&str>) -> Self {
        // keep 4xx and 5xx responses so we can read the error message Prometheus sends
        let agent_config = Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .http_status_as_error(false)
            .build();

        let base_url = base_url.trim_end_matches('/');

        Self {
            query_url: format!("{base_url}/api/v1/query"),
            range_url: format!("{base_url}/api/v1/query_range"),
            query: query.to_string(),
            label: label.to_string(),
            unit: unit.map(String::from),
            agent: agent_config.into(),
        }
    }
}

impl PrometheusSource {
    /// Sends a GET request and turns the response body into a result with `parse_body`
    ///
    /// A failed query still has a body with the reason, so errors from Prometheus get `(http 400)` added
    fn get_and_parse<T>(
        &self,
        url: &str,
        parameters: &[(&str, String)],
        parse_body: impl FnOnce(&str) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut request = self.agent.get(url);
        for (name, value) in parameters {
            request = request.query(name, value);
        }

        let mut response = request
            .call()
            .map_err(|error| format!("prometheus request failed: {error}"))?;

        let http_status = response.status();

        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| format!("could not read prometheus response: {error}"))?;

        parse_body(&body).map_err(|message| {
            if http_status.is_success() {
                message
            } else {
                format!("{message} (http {})", http_status.as_u16())
            }
        })
    }
}

impl CurrentValueSource for PrometheusSource {
    fn current_value(&self) -> Result<Reading, String> {
        let parameters = [("query", self.query.clone())];

        self.get_and_parse(&self.query_url, &parameters, |body| {
            reading_from_query_json(&self.label, self.unit.as_deref(), body)
        })
    }

    fn history(&self, request: HistoryRequest) -> Result<Vec<HistoryPoint>, String> {
        let end_seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| String::from("the system clock is set before 1970"))?
            .as_secs_f64();
        let start_seconds = end_seconds - request.range.as_secs_f64();

        let parameters = [
            ("query", self.query.clone()),
            ("start", start_seconds.to_string()),
            ("end", end_seconds.to_string()),
            ("step", request.step.as_secs_f64().to_string()),
        ];

        self.get_and_parse(&self.range_url, &parameters, |body| {
            history_from_range_json(&self.label, body, end_seconds)
        })
    }
}

/// Turns the JSON from `GET /api/v1/query` into a reading
pub fn reading_from_query_json(
    label: &str,
    unit: Option<&str>,
    json_text: &str,
) -> Result<Reading, String> {
    let json: Value = serde_json::from_str(json_text)
        .map_err(|error| format!("prometheus sent invalid json: {error}"))?;
    let data = data_from_response(&json)?;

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
        climate: None,
    })
}

/// Turns the JSON from `GET /api/v1/query_range` into history points, oldest first
///
/// `end_seconds` is the end of the range that was asked for, in unix seconds
/// A value's age is how far before that end it was recorded
pub fn history_from_range_json(
    label: &str,
    json_text: &str,
    end_seconds: f64,
) -> Result<Vec<HistoryPoint>, String> {
    let json: Value = serde_json::from_str(json_text)
        .map_err(|error| format!("prometheus sent invalid json: {error}"))?;
    let data = data_from_response(&json)?;

    if data.get("resultType").and_then(Value::as_str) != Some("matrix") {
        return Err(format!("{label}: query must return a range of values"));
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

    // each value is [timestamp, "number as text"]
    let pairs = series
        .get("values")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{label}: series has no values"))?;

    let mut points = Vec::with_capacity(pairs.len());

    for pair in pairs {
        let Some(timestamp_seconds) = pair.get(0).and_then(Value::as_f64) else {
            continue;
        };
        let Some(value_text) = pair.get(1).and_then(Value::as_str) else {
            continue;
        };

        // "NaN" and "+Inf" parse but cannot be drawn, so they are left out as gaps
        let Ok(value) = value_text.parse::<f64>() else {
            continue;
        };
        if !value.is_finite() {
            continue;
        }

        let age_seconds = (end_seconds - timestamp_seconds).max(0.0);
        points.push(HistoryPoint {
            age: Duration::from_secs_f64(age_seconds),
            value,
        });
    }

    Ok(points)
}

/// Checks that Prometheus reported success and returns its `data` part
fn data_from_response(json: &Value) -> Result<&Value, String> {
    // a bad query comes back as status "error" with a message
    if json.get("status").and_then(Value::as_str) != Some("success") {
        let error_message = json
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("unknown error");
        return Err(format!("prometheus error: {error_message}"));
    }

    json.get("data")
        .ok_or_else(|| String::from("prometheus response has no data"))
}
