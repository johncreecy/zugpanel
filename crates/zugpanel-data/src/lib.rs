use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// One current value
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub label: String,
    pub value: f64,
    pub unit: Option<String>,
}

impl Reading {
    /// The value as shown on screen
    pub fn value_text(&self) -> String {
        match &self.unit {
            Some(unit) => format!("{:.1} {unit}", self.value),
            None => format!("{:.1}", self.value),
        }
    }
}

/// One value from the past
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HistoryPoint {
    /// How long before the request this value was recorded
    pub age: Duration,
    pub value: f64,
}

/// How far back to look and how far apart the values should be
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HistoryRequest {
    pub range: Duration,
    pub step: Duration,
}

/// Anything that can report one current value
pub trait CurrentValueSource: Send {
    fn current_value(&self) -> Result<Reading, String>;

    /// Past values, oldest first
    ///
    /// Sources that cannot look back keep this default
    fn history(&self, _request: HistoryRequest) -> Result<Vec<HistoryPoint>, String> {
        Err(String::from("this source cannot load history"))
    }
}

/// Something a tile can do when it is tapped
pub trait ToggleAction: Send {
    /// Flips the thing the tile controls, like a light
    fn toggle(&self) -> Result<(), String>;
}

/// Something the main loop has to react to
pub enum PanelEvent {
    /// A data source answered
    Source(SourceUpdate),
    /// The screen was tapped, in screen pixels
    Tap { x: f32, y: f32 },
    /// A toggle that was sent to a data source has finished
    ToggleFinished {
        tile_index: usize,
        result: Result<(), String>,
    },
}

/// A new result from one source, tagged with which source sent it
pub enum SourceUpdate {
    Value {
        source_index: usize,
        result: Result<Reading, String>,
        /// How long the request took
        fetch_duration: Duration,
    },
    History {
        source_index: usize,
        result: Result<Vec<HistoryPoint>, String>,
        /// How long the request took
        fetch_duration: Duration,
    },
}

/// Asks every source for its value each interval, one background thread per source
///
/// Each answer is sent on `events` as a `PanelEvent::Source`
/// `history_requests` has one entry per source, in the same order
/// A source with a request also has its history loaded each time it polls
pub fn poll_data_sources(
    sources: Vec<Box<dyn CurrentValueSource>>,
    history_requests: Vec<Option<HistoryRequest>>,
    interval: Duration,
    events: Sender<PanelEvent>,
) {
    for (source_index, source) in sources.into_iter().enumerate() {
        let sender_for_source = events.clone();
        let history_request = history_requests.get(source_index).copied().flatten();

        thread::spawn(move || {
            poll_until_receiver_is_dropped(
                source_index,
                source,
                history_request,
                interval,
                sender_for_source,
            )
        });
    }
}

/// Runs toggles on a background thread, so a slow request never freezes the screen
pub fn run_toggle_actions(
    actions: Vec<Option<Box<dyn ToggleAction>>>,
    events: Sender<PanelEvent>,
) -> Sender<usize> {
    let (requests, tile_indexes) = mpsc::channel::<usize>();

    thread::spawn(move || {
        // the loop ends when every sender for requests has been dropped
        for tile_index in tile_indexes {
            let Some(Some(action)) = actions.get(tile_index) else {
                continue;
            };

            let result = action.toggle();

            let nobody_is_listening = events
                .send(PanelEvent::ToggleFinished { tile_index, result })
                .is_err();
            if nobody_is_listening {
                return;
            }
        }
    });

    requests
}

fn poll_until_receiver_is_dropped(
    source_index: usize,
    source: Box<dyn CurrentValueSource>,
    history_request: Option<HistoryRequest>,
    interval: Duration,
    sender: Sender<PanelEvent>,
) {
    loop {
        let fetch_started = Instant::now();
        let result = source.current_value();
        let fetch_duration = fetch_started.elapsed();

        // send fails only when the receiver was dropped
        let nobody_is_listening = sender
            .send(PanelEvent::Source(SourceUpdate::Value {
                source_index,
                result,
                fetch_duration,
            }))
            .is_err();
        if nobody_is_listening {
            return;
        }

        if let Some(request) = history_request {
            let fetch_started = Instant::now();
            let result = source.history(request);
            let fetch_duration = fetch_started.elapsed();

            let nobody_is_listening = sender
                .send(PanelEvent::Source(SourceUpdate::History {
                    source_index,
                    result,
                    fetch_duration,
                }))
                .is_err();
            if nobody_is_listening {
                return;
            }
        }

        thread::sleep(interval);
    }
}
