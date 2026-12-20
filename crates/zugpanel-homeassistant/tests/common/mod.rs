// Helpers for the live tests, which talk to the real Home Assistant that runs in docker
// Start it with dev/scripts/ha-up.sh

use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use ureq::Agent;
use zugpanel_data::CurrentValueSource;
use zugpanel_homeassistant::HomeAssistantSource;

const DEFAULT_URL: &str = "http://127.0.0.1:18123";
const URL_VARIABLE: &str = "HA_TEST_URL";

// the made up user of the test home assistant, it only exists inside the throwaway container
const USERNAME: &str = "zugpanel-test";
const PASSWORD: &str = "zugpanel-test-password";

// how long an entity gets to report its new state, the slow dimmer takes two seconds
const SETTLE_TIMEOUT: Duration = Duration::from_secs(8);
const SETTLE_CHECK_EVERY: Duration = Duration::from_millis(250);

/// Where the test home assistant is
pub fn url() -> String {
    std::env::var(URL_VARIABLE).unwrap_or_else(|_| String::from(DEFAULT_URL))
}

/// A token for the test home assistant, made once and then reused by every test
///
/// The first time it also creates the test user, when home assistant is new
pub fn token() -> String {
    static TOKEN: OnceLock<String> = OnceLock::new();

    TOKEN
        .get_or_init(|| match fetch_token() {
            Ok(token) => token,
            Err(message) => panic!(
                "could not get a token from the test home assistant at {}: {message}\n\
                 start it with dev/scripts/ha-up.sh",
                url()
            ),
        })
        .clone()
}

/// Turns an entity on or off, and waits until home assistant reports that state
pub fn settle(entity_id: &str, on: bool) {
    let service = if on { "turn_on" } else { "turn_off" };
    let service_url = format!("{}/api/services/homeassistant/{service}", url());

    if let Err(message) = post_json(
        &Agent::new_with_defaults(),
        &service_url,
        &json!({ "entity_id": entity_id }),
        Some(&token()),
    ) {
        panic!("could not turn {entity_id} {service}: {message}");
    }

    wait_for_value(entity_id, if on { 1.0 } else { 0.0 });
}

/// Waits until an entity reads this value, gives up with a panic after a few seconds
pub fn wait_for_value(entity_id: &str, expected: f64) {
    let started = Instant::now();

    loop {
        let reading = read_value(entity_id);
        if reading == Ok(expected) {
            return;
        }

        if started.elapsed() > SETTLE_TIMEOUT {
            panic!("{entity_id} never read {expected}, last reading: {reading:?}");
        }
        thread::sleep(SETTLE_CHECK_EVERY);
    }
}

/// What an entity reads right now
pub fn read_value(entity_id: &str) -> Result<f64, String> {
    HomeAssistantSource::new(&url(), &token(), entity_id, "test")
        .current_value()
        .map(|reading| reading.value)
}

fn fetch_token() -> Result<String, String> {
    let base_url = url();
    let client_id = format!("{}/", base_url.trim_end_matches('/'));
    let agent = Agent::new_with_defaults();

    let steps = get_json(&agent, &format!("{base_url}/api/onboarding"))?;
    let user_exists = steps.as_array().is_some_and(|steps| {
        steps
            .iter()
            .any(|step| step["step"] == "user" && step["done"] == true)
    });

    let auth_code = if user_exists {
        log_in(&agent, &base_url, &client_id)?
    } else {
        create_user(&agent, &base_url, &client_id)?
    };

    // the code is swapped for a token, the same as a browser does after logging in
    let mut response = agent
        .post(&format!("{base_url}/auth/token"))
        .send_form([
            ("grant_type", "authorization_code"),
            ("code", auth_code.as_str()),
            ("client_id", client_id.as_str()),
        ])
        .map_err(|error| format!("token request failed: {error}"))?;
    let answer = read_json(&mut response)?;

    answer["access_token"]
        .as_str()
        .map(String::from)
        .ok_or_else(|| format!("no access token in the answer: {answer}"))
}

// A new home assistant has no user, the first one that is made becomes the owner
fn create_user(agent: &Agent, base_url: &str, client_id: &str) -> Result<String, String> {
    let answer = post_json(
        agent,
        &format!("{base_url}/api/onboarding/users"),
        &json!({
            "client_id": client_id,
            "name": "zugpanel test",
            "username": USERNAME,
            "password": PASSWORD,
            "language": "en",
        }),
        None,
    )?;

    auth_code_from(&answer["auth_code"], &answer)
}

fn log_in(agent: &Agent, base_url: &str, client_id: &str) -> Result<String, String> {
    let flow = post_json(
        agent,
        &format!("{base_url}/auth/login_flow"),
        &json!({
            "client_id": client_id,
            "handler": ["homeassistant", null],
            "redirect_uri": client_id,
        }),
        None,
    )?;
    let flow_id = flow["flow_id"]
        .as_str()
        .ok_or_else(|| format!("no flow id in the answer: {flow}"))?;

    let answer = post_json(
        agent,
        &format!("{base_url}/auth/login_flow/{flow_id}"),
        &json!({
            "client_id": client_id,
            "username": USERNAME,
            "password": PASSWORD,
        }),
        None,
    )?;

    auth_code_from(&answer["result"], &answer)
}

fn auth_code_from(code: &Value, whole_answer: &Value) -> Result<String, String> {
    code.as_str()
        .map(String::from)
        .ok_or_else(|| format!("no code in the answer: {whole_answer}"))
}

fn get_json(agent: &Agent, url: &str) -> Result<Value, String> {
    let mut response = agent
        .get(url)
        .call()
        .map_err(|error| format!("request to {url} failed: {error}"))?;

    read_json(&mut response)
}

fn post_json(agent: &Agent, url: &str, body: &Value, token: Option<&str>) -> Result<Value, String> {
    let mut request = agent.post(url).content_type("application/json");
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }

    let mut response = request
        .send(body.to_string())
        .map_err(|error| format!("request to {url} failed: {error}"))?;

    read_json(&mut response)
}

fn read_json(response: &mut ureq::http::Response<ureq::Body>) -> Result<Value, String> {
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|error| format!("could not read the answer: {error}"))?;

    serde_json::from_str(&text).map_err(|error| format!("the answer is not json: {error}: {text}"))
}
