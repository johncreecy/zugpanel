use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use zugpanel_data::{
    CurrentValueSource, DEFAULT_NOTICE_PRIORITY, Notice, PanelEvent, Reading, SourceUpdate,
    TargetAction, TileRequest, ToggleAction, poll_data_sources, run_tile_actions,
};

const WAIT_FOR_EVENT: Duration = Duration::from_secs(2);

struct FakeSource;

impl CurrentValueSource for FakeSource {
    fn current_value(&self) -> Result<Reading, String> {
        Ok(Reading {
            label: String::from("fake"),
            value: 1.0,
            unit: None,
            control: None,
        })
    }
}

struct FakeToggle {
    result: Result<Option<f64>, String>,
}

impl ToggleAction for FakeToggle {
    fn toggle(&self) -> Result<Option<f64>, String> {
        self.result.clone()
    }
}

struct FakeTarget {
    result: Result<Option<f64>, String>,
}

impl TargetAction for FakeTarget {
    fn set_target(&self, _target: f64) -> Result<Option<f64>, String> {
        self.result.clone()
    }
}

// Says what it was asked to set, so a test can see the target arrive
struct EchoTarget;

impl TargetAction for EchoTarget {
    fn set_target(&self, target: f64) -> Result<Option<f64>, String> {
        Ok(Some(target))
    }
}

fn next_event(events: &Receiver<PanelEvent>) -> PanelEvent {
    match events.recv_timeout(WAIT_FOR_EVENT) {
        Ok(event) => event,
        Err(error) => panic!("expected an event, got: {error}"),
    }
}

fn toggle_actions(
    results: Vec<Option<Result<Option<f64>, String>>>,
) -> Vec<Option<Box<dyn ToggleAction>>> {
    results
        .into_iter()
        .map(|result| result.map(|result| Box::new(FakeToggle { result }) as Box<dyn ToggleAction>))
        .collect()
}

#[test]
fn a_polled_source_sends_its_value_as_a_source_event() {
    let (events_sender, events) = mpsc::channel();

    poll_data_sources(
        vec![Box::new(FakeSource)],
        vec![None],
        vec![Duration::from_millis(10)],
        events_sender,
    );

    match next_event(&events) {
        PanelEvent::Source(SourceUpdate::Value {
            source_index,
            result,
            ..
        }) => {
            assert_eq!(source_index, 0);
            assert!(result.is_ok());
        }
        _ => panic!("expected a value from the source"),
    }
}

// A source of notifications, it has notices and no value
struct FakeNoticeSource {
    answer: Result<Vec<Notice>, String>,
}

impl CurrentValueSource for FakeNoticeSource {
    fn current_value(&self) -> Result<Reading, String> {
        Err(String::from("a source of notices has no value"))
    }

    fn notices(&self) -> Option<Result<Vec<Notice>, String>> {
        Some(self.answer.clone())
    }
}

fn notice(id: &str) -> Notice {
    Notice {
        id: id.to_string(),
        sent_at: 1_000,
        title: String::new(),
        message: String::from("the disk is full"),
        priority: DEFAULT_NOTICE_PRIORITY,
    }
}

#[test]
fn a_source_of_notices_sends_its_notices_and_no_value() {
    let (events_sender, events) = mpsc::channel();

    poll_data_sources(
        vec![Box::new(FakeNoticeSource {
            answer: Ok(vec![notice("a")]),
        })],
        vec![None],
        vec![Duration::from_secs(60)],
        events_sender,
    );

    match next_event(&events) {
        PanelEvent::Source(SourceUpdate::Notices {
            source_index,
            result,
            ..
        }) => {
            assert_eq!(source_index, 0);
            assert_eq!(result, Ok(vec![notice("a")]));
        }
        _ => panic!("expected notices from the source"),
    }

    // nothing else is sent before the next poll, no value and no history
    assert!(events.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn a_source_of_notices_that_fails_sends_the_reason() {
    let (events_sender, events) = mpsc::channel();

    poll_data_sources(
        vec![Box::new(FakeNoticeSource {
            answer: Err(String::from("ntfy request failed: refused")),
        })],
        vec![None],
        vec![Duration::from_secs(60)],
        events_sender,
    );

    match next_event(&events) {
        PanelEvent::Source(SourceUpdate::Notices { result, .. }) => {
            assert_eq!(result, Err(String::from("ntfy request failed: refused")));
        }
        _ => panic!("expected notices from the source"),
    }
}

#[test]
fn a_source_of_notices_is_asked_again_at_its_interval() {
    let (events_sender, events) = mpsc::channel();

    poll_data_sources(
        vec![Box::new(FakeNoticeSource {
            answer: Ok(Vec::new()),
        })],
        vec![None],
        vec![Duration::from_millis(10)],
        events_sender,
    );

    for _ in 0..3 {
        assert!(matches!(
            next_event(&events),
            PanelEvent::Source(SourceUpdate::Notices { .. })
        ));
    }
}

// How many answers each of two sources gave in a while
fn answers_of_two_sources_in(intervals: Vec<Duration>, how_long: Duration) -> [usize; 2] {
    let (events_sender, events) = mpsc::channel();
    poll_data_sources(
        vec![Box::new(FakeSource), Box::new(FakeSource)],
        vec![None, None],
        intervals,
        events_sender,
    );

    let mut answers = [0, 0];
    let ends_at = Instant::now() + how_long;
    while let Some(time_left) = ends_at.checked_duration_since(Instant::now()) {
        if let Ok(PanelEvent::Source(SourceUpdate::Value { source_index, .. })) =
            events.recv_timeout(time_left)
            && let Some(count) = answers.get_mut(source_index)
        {
            *count += 1;
        }
    }

    answers
}

#[test]
fn each_source_is_asked_at_its_own_interval() {
    // the slow one answers once, right away, and then waits much longer than the test
    let answers = answers_of_two_sources_in(
        vec![Duration::from_millis(10), Duration::from_secs(60)],
        Duration::from_millis(400),
    );

    assert!(
        answers[0] >= 5,
        "the fast source answered {} times",
        answers[0]
    );
    assert_eq!(answers[1], 1);
}

#[test]
fn a_source_with_no_interval_waits_the_default_one() {
    // only the first has an interval, the second is not given one
    let answers =
        answers_of_two_sources_in(vec![Duration::from_millis(10)], Duration::from_millis(400));

    assert!(answers[0] >= 5);
    assert_eq!(answers[1], 1);
}

#[test]
fn a_toggle_that_works_reports_success_for_its_tile() {
    let (events_sender, events) = mpsc::channel();
    let requests = run_tile_actions(
        toggle_actions(vec![None, Some(Ok(Some(1.0)))]),
        Vec::new(),
        events_sender,
    );

    if requests
        .send(TileRequest::Toggle { tile_index: 1 })
        .is_err()
    {
        panic!("could not ask for a toggle");
    }

    match next_event(&events) {
        PanelEvent::ToggleFinished { tile_index, result } => {
            assert_eq!(tile_index, 1);
            assert_eq!(result, Ok(Some(1.0)));
        }
        _ => panic!("expected a finished toggle"),
    }
}

#[test]
fn a_toggle_that_fails_reports_its_error() {
    let (events_sender, events) = mpsc::channel();
    let requests = run_tile_actions(
        toggle_actions(vec![Some(Err(String::from("home assistant is down")))]),
        Vec::new(),
        events_sender,
    );

    if requests
        .send(TileRequest::Toggle { tile_index: 0 })
        .is_err()
    {
        panic!("could not ask for a toggle");
    }

    match next_event(&events) {
        PanelEvent::ToggleFinished { tile_index, result } => {
            assert_eq!(tile_index, 0);
            assert_eq!(result, Err(String::from("home assistant is down")));
        }
        _ => panic!("expected a finished toggle"),
    }
}

#[test]
fn a_tile_with_nothing_to_toggle_gets_an_error_so_it_stops_waiting() {
    let (events_sender, events) = mpsc::channel();
    let requests = run_tile_actions(
        toggle_actions(vec![None, Some(Ok(Some(1.0)))]),
        Vec::new(),
        events_sender,
    );

    // tile 0 has no action and tile 7 does not exist
    for tile_index in [0, 7, 1] {
        if requests.send(TileRequest::Toggle { tile_index }).is_err() {
            panic!("could not ask for a toggle");
        }
    }

    let mut answers = Vec::new();
    for _ in 0..3 {
        match next_event(&events) {
            PanelEvent::ToggleFinished { tile_index, result } => answers.push((tile_index, result)),
            _ => panic!("expected a finished toggle"),
        }
    }

    let nothing_to_toggle = Err(String::from("this tile has nothing to toggle"));
    assert_eq!(
        answers,
        vec![
            (0, nothing_to_toggle.clone()),
            (7, nothing_to_toggle),
            (1, Ok(Some(1.0))),
        ]
    );
}

// ---------------------------------------------------------------------------
// thermostat targets
// ---------------------------------------------------------------------------

fn target_actions(
    results: Vec<Option<Result<Option<f64>, String>>>,
) -> Vec<Option<Box<dyn TargetAction>>> {
    results
        .into_iter()
        .map(|result| result.map(|result| Box::new(FakeTarget { result }) as Box<dyn TargetAction>))
        .collect()
}

fn send(requests: &mpsc::Sender<TileRequest>, request: TileRequest) {
    if requests.send(request).is_err() {
        panic!("could not send a request");
    }
}

#[test]
fn a_target_that_is_set_reports_what_the_thermostat_says() {
    let (events_sender, events) = mpsc::channel();
    let requests = run_tile_actions(
        Vec::new(),
        target_actions(vec![None, Some(Ok(Some(70.5)))]),
        events_sender,
    );

    send(
        &requests,
        TileRequest::SetTarget {
            tile_index: 1,
            target: 70.5,
        },
    );

    match next_event(&events) {
        PanelEvent::TargetFinished { tile_index, result } => {
            assert_eq!(tile_index, 1);
            assert_eq!(result, Ok(Some(70.5)));
        }
        _ => panic!("expected a finished target"),
    }
}

#[test]
fn the_target_asked_for_reaches_the_action() {
    let (events_sender, events) = mpsc::channel();
    let echo: Vec<Option<Box<dyn TargetAction>>> = vec![Some(Box::new(EchoTarget))];
    let requests = run_tile_actions(Vec::new(), echo, events_sender);

    send(
        &requests,
        TileRequest::SetTarget {
            tile_index: 0,
            target: 68.0,
        },
    );

    match next_event(&events) {
        PanelEvent::TargetFinished { result, .. } => assert_eq!(result, Ok(Some(68.0))),
        _ => panic!("expected a finished target"),
    }
}

#[test]
fn a_target_that_fails_reports_its_error() {
    let (events_sender, events) = mpsc::channel();
    let requests = run_tile_actions(
        Vec::new(),
        target_actions(vec![Some(Err(String::from("thermostat is offline")))]),
        events_sender,
    );

    send(
        &requests,
        TileRequest::SetTarget {
            tile_index: 0,
            target: 70.0,
        },
    );

    match next_event(&events) {
        PanelEvent::TargetFinished { result, .. } => {
            assert_eq!(result, Err(String::from("thermostat is offline")));
        }
        _ => panic!("expected a finished target"),
    }
}

#[test]
fn a_tile_with_no_thermostat_gets_an_error_so_it_stops_waiting() {
    let (events_sender, events) = mpsc::channel();
    let requests = run_tile_actions(Vec::new(), target_actions(vec![None]), events_sender);

    // tile 0 has no action and tile 5 does not exist
    send(
        &requests,
        TileRequest::SetTarget {
            tile_index: 0,
            target: 70.0,
        },
    );
    send(
        &requests,
        TileRequest::SetTarget {
            tile_index: 5,
            target: 70.0,
        },
    );

    for _ in 0..2 {
        match next_event(&events) {
            PanelEvent::TargetFinished { result, .. } => {
                assert_eq!(result, Err(String::from("this tile has nothing to set")));
            }
            _ => panic!("expected a finished target"),
        }
    }
}

#[test]
fn toggles_and_targets_are_answered_in_the_order_they_were_asked() {
    let (events_sender, events) = mpsc::channel();
    let requests = run_tile_actions(
        toggle_actions(vec![Some(Ok(Some(0.0))), None]),
        target_actions(vec![None, Some(Ok(Some(71.0)))]),
        events_sender,
    );

    send(
        &requests,
        TileRequest::SetTarget {
            tile_index: 1,
            target: 71.0,
        },
    );
    send(&requests, TileRequest::Toggle { tile_index: 0 });
    send(
        &requests,
        TileRequest::SetTarget {
            tile_index: 1,
            target: 72.0,
        },
    );

    let kinds: Vec<&str> = (0..3)
        .map(|_| match next_event(&events) {
            PanelEvent::TargetFinished { .. } => "target",
            PanelEvent::ToggleFinished { .. } => "toggle",
            _ => "other",
        })
        .collect();

    assert_eq!(kinds, vec!["target", "toggle", "target"]);
}
