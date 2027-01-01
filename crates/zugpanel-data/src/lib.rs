mod log;

pub use log::{FailureLog, Log, LogEntry};

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// One current value
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub label: String,
    pub value: f64,
    pub unit: Option<String>,
    /// What can be adjusted, a thermostat and a dimmer report it, `None` for everything else
    pub control: Option<Control>,
}

/// What a thermostat or a dimmer reports besides its value, the part that taps change
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    /// The value it is set to reach, `None` when it has no single target, like a thermostat on heat and cool together
    pub target: Option<f64>,
    /// What it is set to do, like heat, cool or off, a dimmer says on or off
    pub mode: String,
    /// What it is doing now, like heating or idle, `None` when it does not say, a dimmer never does
    pub action: Option<String>,
    /// How much the target changes by a tap on a button
    pub step: f64,
    /// The lowest and highest target it takes
    pub min: f64,
    pub max: f64,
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

/// One notification from a notification server, as the events tile shows it
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    /// The id the server gave it, so the same notice is never kept twice
    pub id: String,
    /// When it was sent, in seconds since 1970
    pub sent_at: i64,
    /// The title it was sent with, empty when it has none
    pub title: String,
    pub message: String,
    /// From 1 (the lowest) to 5 (the highest), 3 is what a notice has when nothing was said
    pub priority: u8,
}

/// The priority of a notice that was sent with none
pub const DEFAULT_NOTICE_PRIORITY: u8 = 3;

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

    /// The latest notices, the newest first, for a source of notifications
    ///
    /// A source that answers with notices is asked for them, in place of its value and its history
    /// Every other source keeps this default and is asked for its value
    fn notices(&self) -> Option<Result<Vec<Notice>, String>> {
        None
    }
}

/// Something a tile can do when it is tapped
pub trait ToggleAction: Send {
    /// Flips the thing the tile controls, like a light
    ///
    /// Gives back the new value, 1 for on and 0 for off, when the source reports it
    fn toggle(&self) -> Result<Option<f64>, String>;
}

/// Something a thermostat tile can do when its buttons are tapped
pub trait TargetAction: Send {
    /// Sets the temperature the thermostat tries to reach
    ///
    /// Gives back the target the thermostat reports afterward, when it does
    fn set_target(&self, target: f64) -> Result<Option<f64>, String>;
}

/// Something an intercom or buzz tile can do while a finger is held on it
pub trait TalkAction: Send {
    /// Starts sending what the microphone hears, or the buzz, until `stop` is called
    fn start(&self) -> Result<(), String>;

    /// Stops sending, a stop that was not started first does nothing
    fn stop(&self);

    /// Whether it goes on for the hold over after the finger came up
    /// Talking does, so a finger the touch screen loses for a moment does not cut it
    /// A buzz does not, it stops as soon as the finger is up
    fn lingers(&self) -> bool {
        true
    }
}

/// Something a tile asks for, done on a background thread
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileRequest {
    /// A finger went down on an intercom tile, start sending the sound of the microphone
    StartTalking { tile_index: usize },
    /// The finger came up again, stop sending
    StopTalking { tile_index: usize },
    /// Flip the light or switch of a toggle tile
    Toggle { tile_index: usize },
    /// Set the target temperature of a thermostat tile
    SetTarget { tile_index: usize, target: f64 },
}

/// Something the main loop has to react to
pub enum PanelEvent {
    /// A data source answered
    Source(SourceUpdate),
    /// A finger went down on the screen, in screen pixels
    Press { x: f32, y: f32 },
    /// The finger came up again, in screen pixels
    Release { x: f32, y: f32 },
    /// A toggle that was sent to a data source has finished
    ToggleFinished {
        tile_index: usize,
        result: Result<Option<f64>, String>,
    },
    /// A new target temperature that was sent to a data source has finished
    /// The result is the target the thermostat reports, when it does
    TargetFinished {
        tile_index: usize,
        result: Result<Option<f64>, String>,
    },
    /// Sound from another panel started playing, with the name of the panel, or `None` when the last of it ended
    /// The name is the label of the tile that talks to that panel, and its address when no tile does
    IntercomReceiving(Option<String>),
    /// Another panel is buzzing this one, with its name, or `None` when the buzzing stopped
    IntercomBuzzing(Option<String>),
    /// The talking of an intercom tile ended, after the finger had been up for the hold over
    IntercomTalkEnded { tile_index: usize },
    /// Something went wrong with the intercom, in words for the log
    IntercomProblem(String),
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
    /// The latest notices of a source of notifications, the newest first
    Notices {
        source_index: usize,
        result: Result<Vec<Notice>, String>,
        /// How long the request took
        fetch_duration: Duration,
    },
}

/// How often a source is asked for its value when nothing says otherwise
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(5);

/// Asks every source for its value, one background thread per source
///
/// Each answer is sent on `events` as a `PanelEvent::Source`
/// `history_requests` and `intervals` have one entry per source, in the same order
/// Each source waits its own interval between two asks, one without an interval gets the default
/// A source with a request also has its history loaded each time it polls
pub fn poll_data_sources(
    sources: Vec<Box<dyn CurrentValueSource>>,
    history_requests: Vec<Option<HistoryRequest>>,
    intervals: Vec<Duration>,
    events: Sender<PanelEvent>,
) {
    for (source_index, source) in sources.into_iter().enumerate() {
        let sender_for_source = events.clone();
        let history_request = history_requests.get(source_index).copied().flatten();
        let interval = intervals
            .get(source_index)
            .copied()
            .unwrap_or(DEFAULT_POLL_INTERVAL);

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

/// How long the talking of an intercom tile goes on after the finger came up
///
/// A touch screen can lose a finger for a moment while it is held, this keeps that from ending the talking
/// A finger that comes back on the tile within this time carries on with the same talking
pub const TALK_HOLD_OVER: Duration = Duration::from_secs(1);

/// Does what tiles ask for on a background thread, so a slow request never freezes the screen
///
/// `toggles`, `targets` and `talks` have one entry per tile, a tile with nothing to do has `None`
/// A toggle or a target is answered on `events`, with `ToggleFinished` or `TargetFinished`
/// Talking is not answered when it starts, only a problem is told, with `IntercomProblem`
/// It ends `TALK_HOLD_OVER` (or the hold over that is given) after the stop was asked for, and that is told with `IntercomTalkEnded`
pub fn run_tile_actions(
    toggles: Vec<Option<Box<dyn ToggleAction>>>,
    targets: Vec<Option<Box<dyn TargetAction>>>,
    talks: Vec<Option<Box<dyn TalkAction>>>,
    events: Sender<PanelEvent>,
) -> Sender<TileRequest> {
    run_tile_actions_with_hold_over(toggles, targets, talks, TALK_HOLD_OVER, events)
}

/// The same as `run_tile_actions`, with the hold over of the talking given
/// A config can set it, and tests that cannot wait a second use it too
pub fn run_tile_actions_with_hold_over(
    toggles: Vec<Option<Box<dyn ToggleAction>>>,
    targets: Vec<Option<Box<dyn TargetAction>>>,
    talks: Vec<Option<Box<dyn TalkAction>>>,
    talk_hold_over: Duration,
    events: Sender<PanelEvent>,
) -> Sender<TileRequest> {
    let (requests, incoming) = mpsc::channel::<TileRequest>();

    thread::spawn(move || {
        // the talking whose finger came up, and when it ends if the finger does not come back
        let mut ending: Option<(usize, Instant)> = None;

        // the loop ends when every sender for requests has been dropped
        loop {
            let request = match ending {
                Some((tile_index, ends_at)) => {
                    let wait = ends_at.saturating_duration_since(Instant::now());
                    match incoming.recv_timeout(wait) {
                        Ok(request) => request,
                        Err(RecvTimeoutError::Timeout) => {
                            ending = None;
                            if !end_talking(&talks, tile_index, &events) {
                                return;
                            }
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => {
                            // the panel is shutting down, the microphone is not left open
                            end_talking(&talks, tile_index, &events);
                            return;
                        }
                    }
                }
                None => match incoming.recv() {
                    Ok(request) => request,
                    Err(_) => return,
                },
            };

            // a tile that waits for an answer must always get one, even when there is nothing to do
            let event = match request {
                TileRequest::StartTalking { tile_index } => {
                    // the finger came back on the tile that was about to stop, it talks on as it was
                    if let Some((ending_index, _)) = ending.take() {
                        if ending_index == tile_index {
                            continue;
                        }
                        // another tile takes over, the one before it ends now
                        if !end_talking(&talks, ending_index, &events) {
                            return;
                        }
                    }

                    let started = match talks.get(tile_index) {
                        Some(Some(action)) => action.start(),
                        _ => Err(String::from("intercom: this tile has nothing to talk to")),
                    };
                    // nothing to tell when it worked, the tile already shows that it is talking
                    let Err(message) = started else {
                        continue;
                    };
                    PanelEvent::IntercomProblem(message)
                }
                TileRequest::StopTalking { tile_index } => {
                    // a different tile that was about to stop ends now, only one talking waits at a time
                    if let Some((ending_index, _)) = ending
                        && ending_index != tile_index
                        && !end_talking(&talks, ending_index, &events)
                    {
                        return;
                    }

                    // a buzz stops at once, only talking waits to see if the finger comes back
                    let lingers = match talks.get(tile_index) {
                        Some(Some(action)) => action.lingers(),
                        _ => true,
                    };
                    if lingers {
                        ending = Some((tile_index, Instant::now() + talk_hold_over));
                    } else if !end_talking(&talks, tile_index, &events) {
                        return;
                    }
                    continue;
                }
                TileRequest::Toggle { tile_index } => PanelEvent::ToggleFinished {
                    tile_index,
                    result: match toggles.get(tile_index) {
                        Some(Some(action)) => action.toggle(),
                        _ => Err(String::from("this tile has nothing to toggle")),
                    },
                },
                TileRequest::SetTarget { tile_index, target } => PanelEvent::TargetFinished {
                    tile_index,
                    result: match targets.get(tile_index) {
                        Some(Some(action)) => action.set_target(target),
                        _ => Err(String::from("this tile has nothing to set")),
                    },
                },
            };

            let nobody_is_listening = events.send(event).is_err();
            if nobody_is_listening {
                return;
            }
        }
    });

    requests
}

// stops the talking of a tile and tells the screen, false means nobody is listening any more
fn end_talking(
    talks: &[Option<Box<dyn TalkAction>>],
    tile_index: usize,
    events: &Sender<PanelEvent>,
) -> bool {
    if let Some(Some(action)) = talks.get(tile_index) {
        action.stop();
    }
    events
        .send(PanelEvent::IntercomTalkEnded { tile_index })
        .is_ok()
}

fn poll_until_receiver_is_dropped(
    source_index: usize,
    source: Box<dyn CurrentValueSource>,
    history_request: Option<HistoryRequest>,
    interval: Duration,
    sender: Sender<PanelEvent>,
) {
    loop {
        // a source of notifications answers with its notices and nothing else
        let fetch_started = Instant::now();
        if let Some(result) = source.notices() {
            let fetch_duration = fetch_started.elapsed();

            let nobody_is_listening = sender
                .send(PanelEvent::Source(SourceUpdate::Notices {
                    source_index,
                    result,
                    fetch_duration,
                }))
                .is_err();
            if nobody_is_listening {
                return;
            }

            thread::sleep(interval);
            continue;
        }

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
