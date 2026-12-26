//! Reads the latest notices from an ntfy server, by asking for the ones it has cached

use std::cmp::Reverse;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use zugpanel_data::{CurrentValueSource, DEFAULT_NOTICE_PRIORITY, Notice, Reading};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// How many notices are kept, the newest ones
pub const NOTICES_KEPT: usize = 50;

// Each ask goes back this many seconds before the newest notice that is kept
// A notice that the server took in a little late is then still found, the ones already kept are skipped
const OVERLAP_SECONDS: i64 = 120;

// The longest name of a topic that ntfy accepts
const LONGEST_TOPIC_NAME: usize = 64;

// An agent that trusts only the certificate authority in this file, for a server with a private certificate
fn agent_trusting(path: &str) -> Result<Agent, String> {
    let config = Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .http_status_as_error(false)
        .tls_config(zugpanel_http::tls_trusting(path)?)
        .build();

    Ok(config.into())
}

/// Reads the notices of one or more topics of an ntfy server
///
/// The first ask gets everything the server has cached, after that only what is newer than the newest notice
/// The server only sends what is cached, so a notice that is older than its cache is gone from the panel after a restart
pub struct NtfySource {
    notices_url: String,
    // an access token for a server that wants one, sent as a bearer token
    token: Option<String>,
    agent: Agent,
    // the notices so far, the newest first
    kept: Mutex<Vec<Notice>>,
}

impl NtfySource {
    /// `topics` are the names to read, at least one
    /// `token` is an ntfy access token, `None` for a server that lets anyone read
    pub fn new(base_url: &str, topics: &[String], token: Option<&str>) -> Result<Self, String> {
        check_topics(topics)?;

        // keep 4xx and 5xx responses so we can read the reason ntfy sends
        let agent_config = Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .http_status_as_error(false)
            .build();

        let base_url = base_url.trim_end_matches('/');

        Ok(Self {
            notices_url: format!("{base_url}/{}/json", topics.join(",")),
            token: token.map(String::from),
            agent: agent_config.into(),
            kept: Mutex::new(Vec::new()),
        })
    }

    /// Trusts only the certificate authority in this file, for a server with a private certificate
    /// The file is in pem format, it is read now, so a file that is missing is an error of the config
    pub fn with_ca_cert(mut self, path: &str) -> Result<Self, String> {
        self.agent = agent_trusting(path)?;
        Ok(self)
    }

    // A thread that panicked while holding the list leaves it as it was, which is fine to keep using
    fn kept_notices(&self) -> MutexGuard<'_, Vec<Notice>> {
        self.kept
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // Asks the server for the notices since this, a number of seconds since 1970 or "all"
    fn ask_server(&self, since: &str) -> Result<String, String> {
        let mut request = self
            .agent
            .get(&self.notices_url)
            .query("poll", "1")
            .query("since", since);
        if let Some(token) = &self.token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }

        let mut response = request
            .call()
            .map_err(|error| format!("ntfy request failed: {error}"))?;
        let http_status = response.status();

        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| format!("could not read ntfy response: {error}"))?;

        if !http_status.is_success() {
            return Err(error_from_body(http_status.as_u16(), &body));
        }

        Ok(body)
    }

    fn fetch_notices(&self) -> Result<Vec<Notice>, String> {
        // the list is not held while the server is asked, that can take a few seconds
        let since = since_parameter(&self.kept_notices());

        let body = self.ask_server(&since)?;
        let fetched = notices_from_json_lines(&body)?;

        let mut kept = self.kept_notices();
        keep_notices(&mut kept, fetched);
        Ok(kept.clone())
    }
}

impl CurrentValueSource for NtfySource {
    fn current_value(&self) -> Result<Reading, String> {
        Err(String::from(
            "an ntfy source gives notices, use it with widget: events",
        ))
    }

    fn notices(&self) -> Option<Result<Vec<Notice>, String>> {
        Some(self.fetch_notices())
    }
}

/// Checks the names of the topics, they go in the address, so only what ntfy accepts is let through
pub fn check_topics(topics: &[String]) -> Result<(), String> {
    if topics.is_empty() {
        return Err(String::from("an ntfy source needs at least one topic"));
    }

    for topic in topics {
        let is_name = !topic.is_empty()
            && topic.len() <= LONGEST_TOPIC_NAME
            && topic
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character));

        if !is_name {
            return Err(format!(
                "\"{topic}\" is not the name of an ntfy topic, \
                 use up to {LONGEST_TOPIC_NAME} letters, digits, - and _"
            ));
        }
    }

    Ok(())
}

/// What to ask the server for, the seconds since 1970 to start from, or "all" when nothing is kept yet
/// `kept` has the newest notice first
pub fn since_parameter(kept: &[Notice]) -> String {
    match kept.first() {
        Some(newest) => (newest.sent_at - OVERLAP_SECONDS).max(0).to_string(),
        None => String::from("all"),
    }
}

/// The notices in the answer of the server, in the order it sent them, which is the oldest first
///
/// The answer is one json object on each line
/// Only lines that are a message count, the server may also say it is open or alive
/// A message with no id or no time is skipped
pub fn notices_from_json_lines(body: &str) -> Result<Vec<Notice>, String> {
    let mut notices = Vec::new();

    for line in body.lines() {
        if line.trim().is_empty() {
            continue;
        }

        let json: Value = match serde_json::from_str(line) {
            Ok(json) => json,
            Err(error) => return Err(format!("ntfy sent invalid json: {error}")),
        };

        if json.get("event").and_then(Value::as_str) != Some("message") {
            continue;
        }

        let (Some(id), Some(sent_at)) = (
            json.get("id").and_then(Value::as_str),
            json.get("time").and_then(Value::as_i64),
        ) else {
            continue;
        };

        notices.push(Notice {
            id: id.to_string(),
            sent_at,
            title: text_field(&json, "title"),
            message: text_field(&json, "message"),
            priority: priority_field(&json),
        });
    }

    Ok(notices)
}

/// A text of a message, empty when the server sent none
fn text_field(json: &Value, name: &str) -> String {
    json.get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The priority of a message, 1 to 5, or the default when the server sent none or a number outside that
fn priority_field(json: &Value) -> u8 {
    match json.get("priority").and_then(Value::as_u64) {
        Some(number @ 1..=5) => number as u8,
        _ => DEFAULT_NOTICE_PRIORITY,
    }
}

/// Adds the notices that are not kept yet, newest first, and drops the oldest past `NOTICES_KEPT`
/// `fetched` is in the order the server sent it, which is the oldest first, though not within one second
pub fn keep_notices(kept: &mut Vec<Notice>, fetched: Vec<Notice>) {
    // ntfy times are whole seconds, so of two with the same time the one later in the answer is shown first
    let mut new_notices: Vec<Notice> = fetched
        .into_iter()
        .rev()
        .filter(|notice| !kept.iter().any(|known| known.id == notice.id))
        .collect();

    // the same notice twice in one answer is kept once
    let mut seen_ids = Vec::new();
    new_notices.retain(|notice| {
        let is_new = !seen_ids.contains(&notice.id);
        seen_ids.push(notice.id.clone());
        is_new
    });

    kept.splice(0..0, new_notices);
    // the sort keeps the order of notices sent in the same second
    kept.sort_by_key(|notice| Reverse(notice.sent_at));
    kept.truncate(NOTICES_KEPT);
}

// The reason in the answer of an error, ntfy sends json like {"code":40101,"http":401,"error":"unauthorized"}
fn error_from_body(http_status: u16, body: &str) -> String {
    let reason = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|json| json.get("error").and_then(Value::as_str).map(String::from));

    match reason {
        Some(reason) => format!("ntfy said {reason} (http {http_status})"),
        None => format!("ntfy answered with http {http_status}"),
    }
}
