use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use zugpanel_data::{
    CurrentValueSource, PanelEvent, Reading, SourceUpdate, ToggleAction, poll_data_sources,
    run_toggle_actions,
};

const WAIT_FOR_EVENT: Duration = Duration::from_secs(2);

struct FakeSource;

impl CurrentValueSource for FakeSource {
    fn current_value(&self) -> Result<Reading, String> {
        Ok(Reading {
            label: String::from("fake"),
            value: 1.0,
            unit: None,
        })
    }
}

struct FakeToggle {
    result: Result<(), String>,
}

impl ToggleAction for FakeToggle {
    fn toggle(&self) -> Result<(), String> {
        self.result.clone()
    }
}

fn next_event(events: &Receiver<PanelEvent>) -> PanelEvent {
    match events.recv_timeout(WAIT_FOR_EVENT) {
        Ok(event) => event,
        Err(error) => panic!("expected an event, got: {error}"),
    }
}

fn toggle_actions(results: Vec<Option<Result<(), String>>>) -> Vec<Option<Box<dyn ToggleAction>>> {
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
        Duration::from_millis(10),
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

#[test]
fn a_toggle_that_works_reports_success_for_its_tile() {
    let (events_sender, events) = mpsc::channel();
    let requests = run_toggle_actions(toggle_actions(vec![None, Some(Ok(()))]), events_sender);

    if requests.send(1).is_err() {
        panic!("could not ask for a toggle");
    }

    match next_event(&events) {
        PanelEvent::ToggleFinished { tile_index, result } => {
            assert_eq!(tile_index, 1);
            assert_eq!(result, Ok(()));
        }
        _ => panic!("expected a finished toggle"),
    }
}

#[test]
fn a_toggle_that_fails_reports_its_error() {
    let (events_sender, events) = mpsc::channel();
    let requests = run_toggle_actions(
        toggle_actions(vec![Some(Err(String::from("home assistant is down")))]),
        events_sender,
    );

    if requests.send(0).is_err() {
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
fn a_tile_with_nothing_to_toggle_is_skipped() {
    let (events_sender, events) = mpsc::channel();
    let requests = run_toggle_actions(toggle_actions(vec![None, Some(Ok(()))]), events_sender);

    // tile 0 has no action and tile 7 does not exist, so only tile 1 answers
    for tile_index in [0, 7, 1] {
        if requests.send(tile_index).is_err() {
            panic!("could not ask for a toggle");
        }
    }

    match next_event(&events) {
        PanelEvent::ToggleFinished { tile_index, .. } => assert_eq!(tile_index, 1),
        _ => panic!("expected a finished toggle"),
    }
}
