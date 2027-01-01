use std::collections::VecDeque;
use std::time::{Duration, Instant};

use zugpanel_data::{Control, HistoryPoint, LogEntry, Notice, Reading};

use crate::widgets::{
    Button, ClockInfo, HardwareInfo, NetworkInfo, PanelInfo, ScreenInfo, SystemInfo,
};
use crate::{History, TOGGLE_ON_THRESHOLD, Widget};

// how long a toggle ignores answers that still say the old state, when the source did not say the new one
// a slow dimmer reports its new state a few seconds late
const TOGGLE_SETTLE_TIME: Duration = Duration::from_secs(10);

// how long a target that was set ignores answers that still say the old one, when the source did not say the new one
const TARGET_SETTLE_TIME: Duration = Duration::from_secs(10);

// targets are steps of a few tenths at most, a difference below this is no difference
const SAME_TARGET: f64 = 1e-6;

/// A tile contains a single widget
pub struct Tile {
    pub(crate) widget: Widget,
    // latest value to display, None means nothing has arrived yet
    pub(crate) latest: Option<Result<Reading, String>>,
    // store history data, for graphs only
    pub(crate) history: VecDeque<(Instant, f64)>,
    // why loading the history failed, None when it has not failed
    pub(crate) history_error: Option<String>,
    // the page this tile is on, as a position in the list of pages
    pub(crate) page: usize,
    // a finger is down on this tile, toggles and intercom tiles only
    pub(crate) pressed: bool,
    // sound from another panel is playing, intercom tiles only
    pub(crate) receiving: bool,
    // when the toggle was sent, None unless the tile is waiting for the source to confirm it
    pub(crate) toggle_started: Option<Instant>,
    // the state a toggle had before it was tapped, and when it was tapped, when the source did not say the new state
    // answers that still say the old state are ignored for a while, a device may report its new state late
    pub(crate) state_before_toggle: Option<(bool, Instant)>,
    // the button a finger is down on, thermostats only
    pub(crate) pressed_button: Option<Button>,
    // the target the buttons have set, shown until the thermostat confirms it
    pub(crate) pending_target: Option<f64>,
    // how many targets were sent and are not answered yet
    pub(crate) target_requests: u32,
    // the target before the first of the buttons that are not answered yet was pressed
    pub(crate) target_before_requests: Option<f64>,
    // the target before the last change that the source did not confirm, and when it was answered
    // answers that still say it are ignored for a while, a device may report its new target late
    pub(crate) target_before_unconfirmed_change: Option<(f64, Instant)>,
    // what the Zugpanel info widget shows, the main loop sets it after each frame
    pub(crate) panel_info: PanelInfo,
    // system info tile
    pub(crate) system_info: SystemInfo,
    // what the network widget shows, the main loop sets it before a frame
    pub(crate) network_info: NetworkInfo,
    // what the hardware widget shows, the main loop sets it before a frame
    pub(crate) hardware_info: HardwareInfo,
    // what the screen widget shows, the main loop sets it before a frame
    pub(crate) screen_info: ScreenInfo,
    // what the clock widget shows, the main loop sets it before a frame
    pub(crate) clock_info: ClockInfo,
    // a clock tile that shows 3:30 PM and not 15:30
    pub(crate) twelve_hour_clock: bool,
    // what the log widget shows, the newest problem first, the main loop sets it before a frame
    pub(crate) log_entries: Vec<LogEntry>,
    // what the events widget shows, the newest notice first, None means nothing has arrived yet
    pub(crate) notices: Option<Result<Vec<Notice>, String>>,
    // the name of the tile, from the config, the text and sleep widgets show it as their title
    // an error shows it too, so the tile can be told apart
    pub(crate) label: String,
    // what the text widget shows below its title
    pub(crate) text: String,
}

impl Tile {
    pub fn new(widget: Widget) -> Self {
        Self {
            widget,
            latest: None,
            history: VecDeque::new(),
            history_error: None,
            page: 0,
            pressed: false,
            receiving: false,
            toggle_started: None,
            state_before_toggle: None,
            pressed_button: None,
            pending_target: None,
            target_requests: 0,
            target_before_requests: None,
            target_before_unconfirmed_change: None,
            panel_info: PanelInfo::default(),
            system_info: SystemInfo::default(),
            network_info: NetworkInfo::default(),
            hardware_info: HardwareInfo::default(),
            screen_info: ScreenInfo::default(),
            clock_info: ClockInfo::default(),
            twelve_hour_clock: false,
            log_entries: Vec::new(),
            notices: None,
            label: String::new(),
            text: String::new(),
        }
    }

    /// Puts the tile on a page, tiles are on the first page unless this says otherwise
    pub fn with_page(mut self, page: usize) -> Self {
        self.page = page;
        self
    }

    /// Gives the text widget its title and its text
    pub fn with_text(mut self, title: impl Into<String>, text: impl Into<String>) -> Self {
        self.label = title.into();
        self.text = text.into();
        self
    }

    /// Gives the Zugpanel info widget the numbers of the latest frame
    pub fn set_panel_info(&mut self, panel_info: PanelInfo) {
        self.panel_info = panel_info;
    }

    pub fn set_system_info(&mut self, system_info: SystemInfo) {
        self.system_info = system_info;
    }

    /// Gives the hardware widget what the panel knows about the board it runs on
    pub fn set_hardware_info(&mut self, hardware_info: HardwareInfo) {
        self.hardware_info = hardware_info;
    }

    /// Gives the screen widget what the panel knows about the screen
    pub fn set_screen_info(&mut self, screen_info: ScreenInfo) {
        self.screen_info = screen_info;
    }

    /// Makes a clock tile show the time on a 12 hour clock with AM and PM, or on a 24 hour one
    pub fn set_twelve_hour_clock(&mut self, twelve_hour_clock: bool) {
        self.twelve_hour_clock = twelve_hour_clock;
    }

    /// Gives the clock widget the time of day to show
    pub fn set_clock_info(&mut self, clock_info: ClockInfo) {
        self.clock_info = clock_info;
    }

    /// Gives the log widget the most recent problems, the newest first
    pub fn set_log_entries(&mut self, log_entries: Vec<LogEntry>) {
        self.log_entries = log_entries;
    }

    /// Gives the events widget the latest notices, or why there are none
    /// Gives true when this is not what the tile showed already, so the screen has to be drawn again
    pub fn set_notices(&mut self, result: Result<Vec<Notice>, String>) -> bool {
        let is_new = self.notices.as_ref() != Some(&result);
        if is_new {
            self.notices = Some(result);
        }

        is_new
    }

    /// Whether the tile is as wide as the screen, it has a row of its own
    pub fn spans_row(&self) -> bool {
        matches!(self.widget, Widget::Log | Widget::Text | Widget::Events)
    }

    /// Whether the tile takes every row of the page from its own down, so it is best alone on a page
    pub fn fills_rest_of_page(&self) -> bool {
        self.widget == Widget::Events
    }

    /// Whether the tile shows the log
    pub fn is_log(&self) -> bool {
        self.widget == Widget::Log
    }

    /// Gives the network widget what the panel knows about its network
    pub fn set_network_info(&mut self, network_info: NetworkInfo) {
        self.network_info = network_info;
    }

    /// Stores a new result
    pub fn record(&mut self, result: Result<Reading, String>) {
        self.record_at(Instant::now(), result);
    }

    /// Like record, but the time is passed in so tests can control it
    pub(crate) fn record_at(&mut self, now: Instant, result: Result<Reading, String>) {
        // an answer that comes while a toggle or a target is on its way may be from before it, their own answers are used
        if self.toggle_started.is_some() || self.target_requests > 0 {
            return;
        }

        if self.is_still_the_state_before_the_toggle(now, &result)
            || self.is_still_the_target_before_the_change(now, &result)
        {
            return;
        }

        if let (Widget::LineGraph(options), Ok(reading)) = (self.widget, &result) {
            match options.history {
                History::Local => {
                    self.history.push_back((now, reading.value));

                    // forget values that are too old to show
                    while let Some(&(oldest_time, _)) = self.history.front() {
                        if now.saturating_duration_since(oldest_time) <= options.range {
                            break;
                        }
                        self.history.pop_front();
                    }
                }
                // a queried history is loaded whole by set_history
                History::Query => {}
            }
        }

        self.latest = Some(result);
    }

    // Whether an answer still says what a toggle said before it was tapped
    // A device that reports late keeps answering with its old state for a while, those answers are ignored
    // until the source says something else or the time is over, then the source is believed again
    fn is_still_the_state_before_the_toggle(
        &mut self,
        now: Instant,
        result: &Result<Reading, String>,
    ) -> bool {
        let (Some((was_on, tapped_at)), Ok(reading)) = (self.state_before_toggle, result) else {
            return false;
        };

        let reported_is_on = reading.value >= TOGGLE_ON_THRESHOLD;
        let time_is_over = now.saturating_duration_since(tapped_at) >= TOGGLE_SETTLE_TIME;

        if reported_is_on != was_on || time_is_over {
            self.state_before_toggle = None;
            return false;
        }

        true
    }

    // Whether an answer still has the target a change started from, like a dimmer that has not reported its new level
    // The answer is ignored until the source says another target or the time is over, then it is believed again
    fn is_still_the_target_before_the_change(
        &mut self,
        now: Instant,
        result: &Result<Reading, String>,
    ) -> bool {
        let (Some((old_target, answered_at)), Ok(reading)) =
            (self.target_before_unconfirmed_change, result)
        else {
            return false;
        };

        let reported_target = reading.control.as_ref().and_then(|control| control.target);
        let is_old_target =
            reported_target.is_some_and(|target| (target - old_target).abs() < SAME_TARGET);
        let time_is_over = now.saturating_duration_since(answered_at) >= TARGET_SETTLE_TIME;

        if !is_old_target || time_is_over {
            self.target_before_unconfirmed_change = None;
            return false;
        }

        true
    }

    /// Whether tapping this tile should flip something, a switch or a lock
    pub fn is_toggle(&self) -> bool {
        matches!(self.widget, Widget::Toggle | Widget::Lock)
    }

    /// Whether holding a finger on this tile sends the microphone, or a buzz, to another panel
    pub fn is_talk(&self) -> bool {
        matches!(self.widget, Widget::Intercom | Widget::Buzz)
    }

    /// Whether tapping this tile puts the screen to sleep
    pub fn is_sleep(&self) -> bool {
        self.widget == Widget::Sleep
    }

    /// Tells an intercom tile that sound from another panel is playing, or that it has ended
    /// Gives true when that changes what the tile shows
    pub fn set_receiving(&mut self, receiving: bool) -> bool {
        let changed = self.widget == Widget::Intercom && self.receiving != receiving;
        if changed {
            self.receiving = receiving;
        }
        changed
    }

    /// Whether the tile shows the time of day, it is never drawn again just for itself
    pub fn is_clock(&self) -> bool {
        self.widget == Widget::Clock
    }

    /// Whether a finger is down on the tile, a pressed toggle is drawn lighter
    pub fn set_pressed(&mut self, pressed: bool) {
        if self.is_toggle() || self.is_talk() {
            self.pressed = pressed;
        }
    }

    /// Marks the toggle as sent, it waits for the source to confirm
    ///
    /// Gives false when nothing started, because the tile is not a toggle or is already waiting
    pub fn start_toggle(&mut self) -> bool {
        self.start_toggle_at(Instant::now())
    }

    /// Like start_toggle, but the time is passed in so tests can control it
    pub(crate) fn start_toggle_at(&mut self, now: Instant) -> bool {
        if !self.is_toggle() || self.toggle_started.is_some() {
            return false;
        }

        self.toggle_started = Some(now);
        true
    }

    /// Ends the wait and shows the new state
    ///
    /// `new_value` is what the source reported, when it did not report one the opposite is shown
    pub fn finish_toggle(&mut self, new_value: Option<f64>) {
        self.finish_toggle_at(Instant::now(), new_value);
    }

    /// Like finish_toggle, but the time is passed in so tests can control it
    pub(crate) fn finish_toggle_at(&mut self, now: Instant, new_value: Option<f64>) {
        if self.toggle_started.take().is_none() {
            return;
        }

        // what the source says is the truth, only a state it did not say has to be protected from older answers
        self.state_before_toggle = None;

        if let Some(Ok(reading)) = &mut self.latest {
            let was_on = reading.value >= TOGGLE_ON_THRESHOLD;

            reading.value = match new_value {
                Some(value) => value,
                None if reading.value >= TOGGLE_ON_THRESHOLD => 0.0,
                None => 1.0,
            };

            if new_value.is_none() {
                self.state_before_toggle = Some((was_on, now));
            }
        }
    }

    /// Whether this tile is a thermostat
    pub fn is_climate(&self) -> bool {
        self.widget == Widget::Climate
    }

    /// Whether this tile has a minus and a plus button that change a target, a thermostat or a dimmer
    pub fn has_target_buttons(&self) -> bool {
        matches!(self.widget, Widget::Climate | Widget::Dimmer)
    }

    // What the thermostat reports, None for any other tile, and before an answer
    pub(crate) fn control(&self) -> Option<&Control> {
        match &self.latest {
            Some(Ok(reading)) => reading.control.as_ref(),
            _ => None,
        }
    }

    // The target to show, one the buttons just set is shown before the thermostat confirms it
    pub(crate) fn displayed_target(&self) -> Option<f64> {
        self.pending_target
            .or_else(|| self.control().and_then(|control| control.target))
    }

    // Whether a target was sent and the thermostat did not answer yet
    pub(crate) fn has_unconfirmed_target(&self) -> bool {
        self.target_requests > 0
    }

    // Whether the button would change the target, no when there is no target or it is at its limit
    pub(crate) fn button_works(&self, button: Button) -> bool {
        let (Some(target), Some(control)) = (self.displayed_target(), self.control()) else {
            return false;
        };

        match button {
            Button::Minus => target > control.min + SAME_TARGET,
            Button::Plus => target < control.max - SAME_TARGET,
        }
    }

    /// Whether a finger is down on a button of a thermostat, the button is drawn lighter
    pub(crate) fn set_pressed_button(&mut self, button: Option<Button>) {
        if self.has_target_buttons() {
            self.pressed_button = button;
        }
    }

    /// Moves the target one step, and shows it at once
    ///
    /// Gives the new target to send, None when nothing changed because the tile is not a thermostat,
    /// has no target, or the target is already at its limit
    pub(crate) fn step_target(&mut self, button: Button) -> Option<f64> {
        if !self.has_target_buttons() {
            return None;
        }

        let target = self.displayed_target()?;
        let control = self.control()?;
        let (step, min, max) = (control.step, control.min, control.max);

        let direction = match button {
            Button::Minus => -1.0,
            Button::Plus => 1.0,
        };
        // rounded, so a few steps of 0.1 do not add up to 20.300000000000004
        let new_target = ((target + direction * step).clamp(min, max) * 1000.0).round() / 1000.0;

        if (new_target - target).abs() < SAME_TARGET {
            return None;
        }

        // a new series of presses starts from what is shown now, an older wait for a slow device is over
        if self.target_requests == 0 {
            self.target_before_requests = Some(target);
        }
        self.target_before_unconfirmed_change = None;

        self.pending_target = Some(new_target);
        self.target_requests += 1;
        Some(new_target)
    }

    /// A target that was sent has been answered
    ///
    /// `Ok` holds the target the thermostat reports, when it did, the one asked for is kept when it did not
    /// The target of the last answer is shown, an answer to an earlier one does not bring back an old target
    pub fn finish_target(&mut self, result: Result<Option<f64>, String>) {
        self.finish_target_at(Instant::now(), result);
    }

    /// Like finish_target, but the time is passed in so tests can control it
    pub(crate) fn finish_target_at(&mut self, now: Instant, result: Result<Option<f64>, String>) {
        self.target_requests = self.target_requests.saturating_sub(1);

        match result {
            Ok(reported) => {
                if self.target_requests > 0 {
                    return;
                }

                let confirmed = reported.or(self.pending_target);
                self.pending_target = None;

                // a source that did not say the new target may still say the old one for a while
                let target_before = self.target_before_requests.take();
                if reported.is_none()
                    && let Some(target_before) = target_before
                {
                    self.target_before_unconfirmed_change = Some((target_before, now));
                }

                if let (Some(target), Some(Ok(reading))) = (confirmed, &mut self.latest)
                    && let Some(control) = &mut reading.control
                {
                    control.target = Some(target);
                }
            }
            Err(message) => self.show_target_error(&message),
        }
    }

    /// Shows why a target could not be set, until the next answer from the source
    pub fn show_target_error(&mut self, message: &str) {
        if self.has_target_buttons() {
            let what_was_set = if self.is_climate() {
                "temperature"
            } else {
                "brightness"
            };

            self.pending_target = None;
            self.target_requests = 0;
            self.target_before_requests = None;
            self.target_before_unconfirmed_change = None;
            self.latest = Some(Err(format!("could not set the {what_was_set}: {message}")));
        }
    }

    /// Whether the tile has a value from its source to show, and not an error or nothing yet
    pub fn has_value(&self) -> bool {
        matches!(self.latest, Some(Ok(_)))
    }

    /// Whether the tile changes by itself over time, so the screen has to be redrawn often
    pub fn is_animating(&self) -> bool {
        // a talk or buzz tile stays pressed until its end is told, a window that looks often shows that quickly
        self.toggle_started.is_some() || (self.is_talk() && self.pressed)
    }

    /// Shows why a toggle did not work, until the next answer from the source
    pub fn show_toggle_error(&mut self, message: &str) {
        if self.is_toggle() {
            self.toggle_started = None;
            self.latest = Some(Err(format!("toggle failed: {message}")));
        }
    }

    /// Replaces the history with values loaded from the source
    ///
    /// Only tiles that ask for a queried history take it, the others ignore it
    pub fn set_history(&mut self, result: Result<Vec<HistoryPoint>, String>) {
        self.set_history_at(Instant::now(), result);
    }

    /// Like set_history, but the time is passed in so tests can control it
    pub(crate) fn set_history_at(
        &mut self,
        now: Instant,
        result: Result<Vec<HistoryPoint>, String>,
    ) {
        let Widget::LineGraph(options) = self.widget else {
            return;
        };
        if options.history != History::Query {
            return;
        }

        match result {
            Ok(points) => {
                // a point older than the machine has been running has no Instant, so it is dropped
                self.history = points
                    .iter()
                    .filter_map(|point| {
                        now.checked_sub(point.age)
                            .map(|taken_at| (taken_at, point.value))
                    })
                    .collect();
                self.history_error = None;
            }
            // keep the old values on screen, the message only shows when there are none
            Err(message) => self.history_error = Some(message),
        }
    }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{GraphOptions, History};
    use zugpanel_data::HistoryPoint;

    fn reading(value: f64) -> Reading {
        Reading {
            label: String::from("test"),
            value,
            unit: None,
            control: None,
        }
    }

    fn graph_tile(range_seconds: u64) -> Tile {
        let options = GraphOptions {
            range: Duration::from_secs(range_seconds),
            ..GraphOptions::default()
        };
        Tile::new(Widget::LineGraph(options))
    }

    #[test]
    fn value_tile_keeps_no_history() {
        let mut tile = Tile::new(Widget::Value);

        tile.record(Ok(reading(1.0)));
        tile.record(Ok(reading(2.0)));

        assert!(tile.history.is_empty());
        assert!(tile.latest.is_some());
    }

    #[test]
    fn graph_tile_keeps_good_readings_in_order() {
        let mut tile = graph_tile(100);
        let start = Instant::now();

        tile.record_at(start, Ok(reading(1.0)));
        tile.record_at(start + Duration::from_secs(5), Ok(reading(2.0)));

        let values: Vec<f64> = tile.history.iter().map(|(_, value)| *value).collect();
        assert_eq!(values, vec![1.0, 2.0]);
    }

    #[test]
    fn an_error_replaces_the_latest_but_not_the_history() {
        let mut tile = graph_tile(100);
        let start = Instant::now();

        tile.record_at(start, Ok(reading(1.0)));
        tile.record_at(start + Duration::from_secs(5), Err(String::from("down")));

        assert_eq!(tile.history.len(), 1);
        assert!(matches!(tile.latest, Some(Err(_))));
    }

    #[test]
    fn readings_older_than_the_range_are_forgotten() {
        let mut tile = graph_tile(10);
        let start = Instant::now();

        tile.record_at(start, Ok(reading(1.0)));
        tile.record_at(start + Duration::from_secs(5), Ok(reading(2.0)));
        tile.record_at(start + Duration::from_secs(20), Ok(reading(3.0)));

        let values: Vec<f64> = tile.history.iter().map(|(_, value)| *value).collect();
        assert_eq!(values, vec![3.0]);
    }

    fn query_tile(range_seconds: u64) -> Tile {
        let options = GraphOptions {
            history: History::Query,
            range: Duration::from_secs(range_seconds),
            ..GraphOptions::default()
        };
        Tile::new(Widget::LineGraph(options))
    }

    fn point(age_seconds: u64, value: f64) -> HistoryPoint {
        HistoryPoint {
            age: Duration::from_secs(age_seconds),
            value,
        }
    }

    #[test]
    fn queried_history_replaces_the_history_with_the_loaded_values() {
        let mut tile = query_tile(100);
        let now = Instant::now() + Duration::from_secs(1000);

        tile.set_history_at(now, Ok(vec![point(60, 1.0), point(30, 2.0), point(0, 3.0)]));

        let values: Vec<f64> = tile.history.iter().map(|(_, value)| *value).collect();
        assert_eq!(values, vec![1.0, 2.0, 3.0]);

        // each value is placed by its age
        assert_eq!(tile.history[0].0, now - Duration::from_secs(60));
        assert_eq!(tile.history[2].0, now);
    }

    #[test]
    fn loading_history_again_swaps_out_the_old_values() {
        let mut tile = query_tile(100);
        let now = Instant::now() + Duration::from_secs(1000);

        tile.set_history_at(now, Ok(vec![point(10, 1.0), point(0, 2.0)]));
        tile.set_history_at(now, Ok(vec![point(0, 9.0)]));

        let values: Vec<f64> = tile.history.iter().map(|(_, value)| *value).collect();
        assert_eq!(values, vec![9.0]);
    }

    #[test]
    fn a_failed_history_load_keeps_the_old_values_and_remembers_the_error() {
        let mut tile = query_tile(100);
        let now = Instant::now() + Duration::from_secs(1000);

        tile.set_history_at(now, Ok(vec![point(0, 1.0)]));
        tile.set_history_at(now, Err(String::from("prometheus is down")));

        assert_eq!(tile.history.len(), 1);
        assert_eq!(tile.history_error.as_deref(), Some("prometheus is down"));
    }

    #[test]
    fn a_good_history_load_clears_the_error() {
        let mut tile = query_tile(100);
        let now = Instant::now() + Duration::from_secs(1000);

        tile.set_history_at(now, Err(String::from("prometheus is down")));
        tile.set_history_at(now, Ok(vec![point(0, 1.0)]));

        assert!(tile.history_error.is_none());
    }

    #[test]
    fn a_queried_tile_does_not_record_values_as_they_arrive() {
        let mut tile = query_tile(100);

        tile.record_at(Instant::now(), Ok(reading(1.0)));

        assert!(tile.history.is_empty());
        assert!(tile.latest.is_some());
    }

    #[test]
    fn local_and_value_tiles_ignore_loaded_history() {
        let mut local_graph = graph_tile(100);
        let mut value_tile = Tile::new(Widget::Value);

        local_graph.set_history(Ok(vec![point(0, 1.0)]));
        value_tile.set_history(Ok(vec![point(0, 1.0)]));

        assert!(local_graph.history.is_empty());
        assert!(value_tile.history.is_empty());
    }

    fn toggle_tile_with(value: f64) -> Tile {
        let mut tile = Tile::new(Widget::Toggle);
        tile.record(Ok(reading(value)));
        tile
    }

    fn latest_value_of(tile: &Tile) -> f64 {
        match &tile.latest {
            Some(Ok(reading)) => reading.value,
            _ => panic!("expected a reading"),
        }
    }

    #[test]
    fn starting_a_toggle_makes_it_wait() {
        let mut tile = toggle_tile_with(1.0);

        assert!(tile.start_toggle());

        assert!(tile.is_animating());
    }

    #[test]
    fn a_toggle_that_is_already_waiting_does_not_start_again() {
        let mut tile = toggle_tile_with(1.0);

        assert!(tile.start_toggle());
        assert!(!tile.start_toggle());
    }

    #[test]
    fn a_tile_that_is_not_a_toggle_does_not_start() {
        let mut tile = Tile::new(Widget::Value);
        tile.record(Ok(reading(1.0)));

        assert!(!tile.start_toggle());
        assert!(!tile.is_animating());
    }

    #[test]
    fn the_switch_does_not_move_while_waiting() {
        let mut tile = toggle_tile_with(1.0);

        tile.start_toggle();

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn finishing_with_the_reported_state_shows_it() {
        let mut tile = toggle_tile_with(1.0);
        tile.start_toggle();

        tile.finish_toggle(Some(0.0));

        assert_eq!(latest_value_of(&tile), 0.0);
        assert!(!tile.is_animating());
    }

    #[test]
    fn finishing_without_a_reported_state_shows_the_opposite() {
        let mut turned_off = toggle_tile_with(1.0);
        turned_off.start_toggle();
        turned_off.finish_toggle(None);

        let mut turned_on = toggle_tile_with(0.0);
        turned_on.start_toggle();
        turned_on.finish_toggle(None);

        assert_eq!(latest_value_of(&turned_off), 0.0);
        assert_eq!(latest_value_of(&turned_on), 1.0);
    }

    // A toggle that was on and is tapped at the given moment, the source does not say the new state
    fn turned_off_at(moment: Instant) -> Tile {
        let mut tile = toggle_tile_with(1.0);
        tile.start_toggle_at(moment);
        tile.finish_toggle_at(moment, None);
        tile
    }

    #[test]
    fn an_answer_with_the_old_state_does_not_undo_a_tap() {
        let moment = Instant::now();
        let mut tile = turned_off_at(moment);

        // the device has not reported yet, and still says it is on
        tile.record_at(moment + Duration::from_secs(1), Ok(reading(1.0)));

        assert_eq!(latest_value_of(&tile), 0.0);
    }

    #[test]
    fn an_answer_with_another_state_ends_the_wait_for_the_device() {
        let moment = Instant::now();
        let mut tile = turned_off_at(moment);

        tile.record_at(moment + Duration::from_secs(2), Ok(reading(0.0)));
        // the device is believed again, someone turned it on with the wall switch
        tile.record_at(moment + Duration::from_secs(3), Ok(reading(1.0)));

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn the_source_is_believed_when_the_time_to_wait_is_over() {
        let moment = Instant::now();
        let mut tile = turned_off_at(moment);

        // the toggle did not do anything after all
        tile.record_at(moment + TOGGLE_SETTLE_TIME, Ok(reading(1.0)));

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn an_error_is_shown_while_the_old_state_is_ignored() {
        let moment = Instant::now();
        let mut tile = turned_off_at(moment);

        tile.record_at(
            moment + Duration::from_secs(1),
            Err(String::from("unavailable")),
        );

        assert!(matches!(tile.latest, Some(Err(_))));
    }

    #[test]
    fn a_state_the_source_reported_is_not_waited_for() {
        let moment = Instant::now();
        let mut tile = toggle_tile_with(1.0);
        tile.start_toggle_at(moment);
        tile.finish_toggle_at(moment, Some(0.0));

        tile.record_at(moment + Duration::from_secs(1), Ok(reading(1.0)));

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn a_new_tap_replaces_the_wait_of_the_one_before() {
        let moment = Instant::now();
        let mut tile = turned_off_at(moment);

        // tapped again, the tile is on again
        tile.start_toggle_at(moment + Duration::from_secs(1));
        tile.finish_toggle_at(moment + Duration::from_secs(1), None);
        // the device is late and reports the state of the first tap
        tile.record_at(moment + Duration::from_secs(2), Ok(reading(0.0)));

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn finishing_a_toggle_that_was_not_waiting_changes_nothing() {
        let mut tile = toggle_tile_with(1.0);

        tile.finish_toggle(Some(0.0));

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn finishing_before_the_first_answer_only_ends_the_wait() {
        let mut tile = Tile::new(Widget::Toggle);
        tile.start_toggle();

        tile.finish_toggle(None);

        assert!(tile.latest.is_none());
        assert!(!tile.is_animating());
    }

    #[test]
    fn an_answer_from_the_source_while_waiting_is_ignored() {
        let mut tile = toggle_tile_with(1.0);
        tile.start_toggle();

        tile.record(Ok(reading(0.0)));

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn an_answer_from_the_source_after_the_toggle_finished_is_used() {
        let mut tile = toggle_tile_with(1.0);
        tile.start_toggle();
        tile.finish_toggle(Some(0.0));

        tile.record(Ok(reading(1.0)));

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn a_toggle_can_start_again_after_it_finished() {
        let mut tile = toggle_tile_with(1.0);
        tile.start_toggle();
        tile.finish_toggle(Some(0.0));

        assert!(tile.start_toggle());
    }

    #[test]
    fn a_toggle_is_pressed_while_a_finger_is_on_it() {
        let mut tile = toggle_tile_with(1.0);

        tile.set_pressed(true);
        assert!(tile.pressed);

        tile.set_pressed(false);
        assert!(!tile.pressed);
    }

    #[test]
    fn a_tile_that_is_not_a_toggle_is_never_pressed() {
        let mut tile = Tile::new(Widget::Value);

        tile.set_pressed(true);

        assert!(!tile.pressed);
    }

    #[test]
    fn a_failed_toggle_shows_its_error() {
        let mut tile = toggle_tile_with(1.0);

        tile.show_toggle_error("home assistant is down");

        match &tile.latest {
            Some(Err(message)) => assert_eq!(message, "toggle failed: home assistant is down"),
            _ => panic!("expected the toggle error to be shown"),
        }
    }

    #[test]
    fn a_failed_toggle_stops_waiting() {
        let mut tile = toggle_tile_with(1.0);
        tile.start_toggle();

        tile.show_toggle_error("home assistant is down");

        assert!(!tile.is_animating());
    }

    #[test]
    fn a_tile_that_is_not_a_toggle_ignores_toggle_errors() {
        let mut tile = Tile::new(Widget::Value);
        tile.record(Ok(reading(1.0)));

        tile.show_toggle_error("home assistant is down");

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn only_a_toggle_widget_is_a_toggle() {
        assert!(Tile::new(Widget::Toggle).is_toggle());
        assert!(!Tile::new(Widget::Value).is_toggle());
        assert!(!graph_tile(100).is_toggle());
    }

    #[test]
    fn a_lock_widget_is_tapped_like_a_toggle() {
        let mut lock = Tile::new(Widget::Lock);

        assert!(lock.is_toggle());
        assert!(lock.start_toggle());
    }

    // ----- thermostats -----

    fn climate_reading(target: Option<f64>, step: f64) -> Reading {
        Reading {
            label: String::from("thermostat"),
            value: 68.5,
            unit: Some(String::from("°F")),
            control: Some(Control {
                target,
                mode: String::from("heat"),
                action: None,
                step,
                min: 55.0,
                max: 85.0,
            }),
        }
    }

    fn climate_tile(target: Option<f64>, step: f64) -> Tile {
        let mut tile = Tile::new(Widget::Climate);
        tile.record(Ok(climate_reading(target, step)));
        tile
    }

    fn target_of(tile: &Tile) -> Option<f64> {
        tile.control().and_then(|control| control.target)
    }

    #[test]
    fn a_plus_raises_the_target_by_a_step_and_shows_it_at_once() {
        let mut tile = climate_tile(Some(70.0), 1.0);

        let new_target = tile.step_target(Button::Plus);

        assert_eq!(new_target, Some(71.0));
        assert_eq!(tile.displayed_target(), Some(71.0));
        assert!(tile.has_unconfirmed_target());
        // what the thermostat reported is not touched until it confirms
        assert_eq!(target_of(&tile), Some(70.0));
    }

    #[test]
    fn a_minus_lowers_the_target_by_a_step() {
        let mut tile = climate_tile(Some(70.0), 0.5);

        assert_eq!(tile.step_target(Button::Minus), Some(69.5));
    }

    #[test]
    fn taps_in_a_row_build_on_the_target_shown() {
        let mut tile = climate_tile(Some(70.0), 1.0);

        tile.step_target(Button::Plus);
        let third = {
            tile.step_target(Button::Plus);
            tile.step_target(Button::Plus)
        };

        assert_eq!(third, Some(73.0));
        assert_eq!(tile.target_requests, 3);
    }

    #[test]
    fn the_target_stops_at_the_limits() {
        let mut at_max = climate_tile(Some(85.0), 1.0);
        let mut at_min = climate_tile(Some(55.0), 1.0);

        assert_eq!(at_max.step_target(Button::Plus), None);
        assert_eq!(at_min.step_target(Button::Minus), None);
        // nothing was started
        assert!(!at_max.has_unconfirmed_target());
        assert_eq!(at_max.displayed_target(), Some(85.0));
    }

    #[test]
    fn a_step_that_would_pass_a_limit_stops_at_the_limit() {
        let mut tile = climate_tile(Some(84.5), 1.0);

        assert_eq!(tile.step_target(Button::Plus), Some(85.0));
        assert_eq!(tile.step_target(Button::Plus), None);
    }

    #[test]
    fn steps_of_a_tenth_do_not_collect_rounding_noise() {
        let mut tile = climate_tile(Some(60.0), 0.1);

        tile.step_target(Button::Plus);
        tile.step_target(Button::Plus);
        let third = tile.step_target(Button::Plus);

        assert_eq!(third, Some(60.3));
    }

    #[test]
    fn a_thermostat_with_no_target_cannot_be_stepped() {
        let mut tile = climate_tile(None, 1.0);

        assert_eq!(tile.step_target(Button::Plus), None);
        assert!(!tile.button_works(Button::Plus));
        assert!(!tile.button_works(Button::Minus));
    }

    #[test]
    fn a_tile_that_is_not_a_thermostat_cannot_be_stepped() {
        let mut tile = Tile::new(Widget::Value);
        tile.record(Ok(climate_reading(Some(70.0), 1.0)));

        assert_eq!(tile.step_target(Button::Plus), None);
    }

    #[test]
    fn a_button_works_unless_the_target_is_at_its_limit() {
        let low = climate_tile(Some(55.0), 1.0);
        let middle = climate_tile(Some(70.0), 1.0);
        let high = climate_tile(Some(85.0), 1.0);

        assert!(!low.button_works(Button::Minus) && low.button_works(Button::Plus));
        assert!(middle.button_works(Button::Minus) && middle.button_works(Button::Plus));
        assert!(high.button_works(Button::Minus) && !high.button_works(Button::Plus));
    }

    #[test]
    fn the_answer_with_the_target_of_the_thermostat_is_kept() {
        let mut tile = climate_tile(Some(70.0), 1.0);
        tile.step_target(Button::Plus);

        tile.finish_target(Ok(Some(71.0)));

        assert_eq!(target_of(&tile), Some(71.0));
        assert_eq!(tile.pending_target, None);
        assert!(!tile.has_unconfirmed_target());
    }

    #[test]
    fn the_thermostat_has_the_last_word_on_the_target() {
        let mut tile = climate_tile(Some(70.0), 1.0);
        tile.step_target(Button::Plus);

        // it rounded the target to what it can do
        tile.finish_target(Ok(Some(70.5)));

        assert_eq!(tile.displayed_target(), Some(70.5));
    }

    #[test]
    fn an_answer_without_a_target_keeps_the_one_that_was_asked_for() {
        let mut tile = climate_tile(Some(70.0), 1.0);
        tile.step_target(Button::Plus);

        tile.finish_target(Ok(None));

        assert_eq!(target_of(&tile), Some(71.0));
        assert_eq!(tile.displayed_target(), Some(71.0));
    }

    #[test]
    fn an_answer_to_an_earlier_tap_does_not_bring_back_an_old_target() {
        let mut tile = climate_tile(Some(70.0), 1.0);
        tile.step_target(Button::Plus);
        tile.step_target(Button::Plus);

        // the first of two answers, the second tap is still on its way
        tile.finish_target(Ok(Some(71.0)));

        assert_eq!(tile.displayed_target(), Some(72.0));
        assert!(tile.has_unconfirmed_target());

        tile.finish_target(Ok(Some(72.0)));

        assert_eq!(tile.displayed_target(), Some(72.0));
        assert!(!tile.has_unconfirmed_target());
    }

    #[test]
    fn a_failed_target_shows_the_reason_and_drops_the_target_that_was_shown() {
        let mut tile = climate_tile(Some(70.0), 1.0);
        tile.step_target(Button::Plus);

        tile.finish_target(Err(String::from("thermostat is offline")));

        assert_eq!(
            tile.latest,
            Some(Err(String::from(
                "could not set the temperature: thermostat is offline"
            )))
        );
        assert_eq!(tile.pending_target, None);
        assert!(!tile.has_unconfirmed_target());
    }

    #[test]
    fn answers_that_come_after_a_failure_do_no_harm() {
        let mut tile = climate_tile(Some(70.0), 1.0);
        tile.step_target(Button::Plus);
        tile.step_target(Button::Plus);

        tile.finish_target(Err(String::from("offline")));
        tile.finish_target(Err(String::from("offline")));
        tile.finish_target(Ok(Some(72.0)));

        assert!(matches!(tile.latest, Some(Err(_))));
        assert_eq!(tile.target_requests, 0);
    }

    #[test]
    fn readings_that_arrive_while_a_target_is_on_its_way_are_ignored() {
        let mut tile = climate_tile(Some(70.0), 1.0);
        tile.step_target(Button::Plus);

        // a poll that started before the tap still says 70
        tile.record(Ok(climate_reading(Some(70.0), 1.0)));
        assert_eq!(tile.displayed_target(), Some(71.0));

        tile.finish_target(Ok(Some(71.0)));
        tile.record(Ok(climate_reading(Some(71.0), 1.0)));

        assert_eq!(target_of(&tile), Some(71.0));
    }

    #[test]
    fn a_new_reading_replaces_the_target_once_nothing_is_on_its_way() {
        let mut tile = climate_tile(Some(70.0), 1.0);

        tile.record(Ok(climate_reading(Some(66.0), 1.0)));

        assert_eq!(tile.displayed_target(), Some(66.0));
    }

    #[test]
    fn a_thermostat_is_not_a_toggle_and_a_toggle_is_not_a_thermostat() {
        assert!(Tile::new(Widget::Climate).is_climate());
        assert!(!Tile::new(Widget::Climate).is_toggle());
        assert!(!Tile::new(Widget::Toggle).is_climate());
    }

    #[test]
    fn only_a_thermostat_shows_a_pressed_button() {
        let mut thermostat = Tile::new(Widget::Climate);
        let mut value = Tile::new(Widget::Value);

        thermostat.set_pressed_button(Some(Button::Plus));
        value.set_pressed_button(Some(Button::Plus));

        assert_eq!(thermostat.pressed_button, Some(Button::Plus));
        assert_eq!(value.pressed_button, None);
    }

    #[test]
    fn a_target_error_is_only_shown_by_a_thermostat() {
        let mut value = Tile::new(Widget::Value);
        value.record(Ok(reading(1.0)));

        value.show_target_error("nope");

        assert!(matches!(value.latest, Some(Ok(_))));
    }

    // a dimmer is a tile with a target from 0 to 100, its level in percent
    fn dimmer_reading(level: f64, step: f64) -> Reading {
        Reading {
            label: String::from("lamp"),
            value: level,
            unit: Some(String::from("%")),
            control: Some(Control {
                target: Some(level),
                mode: String::from("on"),
                action: None,
                step,
                min: 0.0,
                max: 100.0,
            }),
        }
    }

    fn dimmer_tile(level: f64, step: f64) -> Tile {
        let mut tile = Tile::new(Widget::Dimmer);
        tile.record(Ok(dimmer_reading(level, step)));
        tile
    }

    #[test]
    fn a_dimmer_has_buttons_and_a_toggle_has_none() {
        assert!(Tile::new(Widget::Dimmer).has_target_buttons());
        assert!(Tile::new(Widget::Climate).has_target_buttons());
        assert!(!Tile::new(Widget::Toggle).has_target_buttons());
        assert!(!Tile::new(Widget::Value).has_target_buttons());
    }

    #[test]
    fn a_plus_and_a_minus_move_the_level_by_the_step() {
        let mut tile = dimmer_tile(50.0, 10.0);

        assert_eq!(tile.step_target(Button::Plus), Some(60.0));
        assert_eq!(tile.step_target(Button::Minus), Some(50.0));
        assert_eq!(tile.step_target(Button::Minus), Some(40.0));
    }

    #[test]
    fn a_dimmer_stops_at_off_and_at_full() {
        let mut nearly_off = dimmer_tile(5.0, 10.0);
        let mut nearly_full = dimmer_tile(95.0, 10.0);

        assert_eq!(nearly_off.step_target(Button::Minus), Some(0.0));
        assert_eq!(nearly_off.step_target(Button::Minus), None);
        assert_eq!(nearly_full.step_target(Button::Plus), Some(100.0));
        assert_eq!(nearly_full.step_target(Button::Plus), None);
    }

    #[test]
    fn a_dimmer_that_is_off_turns_on_at_one_step() {
        let mut tile = dimmer_tile(0.0, 25.0);

        assert_eq!(tile.step_target(Button::Plus), Some(25.0));
    }

    #[test]
    fn a_dimmer_error_names_the_brightness() {
        let mut tile = dimmer_tile(50.0, 10.0);

        tile.show_target_error("offline");

        assert!(matches!(&tile.latest, Some(Err(text)) if text.contains("brightness")));
    }

    #[test]
    fn a_late_dimmer_does_not_jump_back_to_the_old_level() {
        let moment = Instant::now();
        let mut tile = dimmer_tile(50.0, 10.0);
        tile.step_target(Button::Plus);

        // the reply does not say the new level, the light has not reported it yet
        tile.finish_target_at(moment, Ok(None));
        tile.record_at(
            moment + Duration::from_secs(1),
            Ok(dimmer_reading(50.0, 10.0)),
        );

        assert_eq!(tile.displayed_target(), Some(60.0));
    }

    #[test]
    fn the_level_the_light_reports_is_shown_when_it_arrives() {
        let moment = Instant::now();
        let mut tile = dimmer_tile(50.0, 10.0);
        tile.step_target(Button::Plus);
        tile.finish_target_at(moment, Ok(None));
        tile.record_at(
            moment + Duration::from_secs(1),
            Ok(dimmer_reading(50.0, 10.0)),
        );

        tile.record_at(
            moment + Duration::from_secs(2),
            Ok(dimmer_reading(60.0, 10.0)),
        );
        // the level is believed again, it was changed by hand
        tile.record_at(
            moment + Duration::from_secs(3),
            Ok(dimmer_reading(50.0, 10.0)),
        );

        assert_eq!(tile.displayed_target(), Some(50.0));
    }

    #[test]
    fn the_light_is_believed_again_when_the_time_to_wait_is_over() {
        let moment = Instant::now();
        let mut tile = dimmer_tile(50.0, 10.0);
        tile.step_target(Button::Plus);
        tile.finish_target_at(moment, Ok(None));

        // the change did not happen after all
        tile.record_at(moment + TARGET_SETTLE_TIME, Ok(dimmer_reading(50.0, 10.0)));

        assert_eq!(tile.displayed_target(), Some(50.0));
    }

    #[test]
    fn a_level_the_light_confirmed_is_not_waited_for() {
        let moment = Instant::now();
        let mut tile = dimmer_tile(50.0, 10.0);
        tile.step_target(Button::Plus);
        tile.finish_target_at(moment, Ok(Some(60.0)));

        tile.record_at(
            moment + Duration::from_secs(1),
            Ok(dimmer_reading(50.0, 10.0)),
        );

        assert_eq!(tile.displayed_target(), Some(50.0));
    }

    #[test]
    fn presses_in_a_row_wait_for_the_level_before_the_first_one() {
        let moment = Instant::now();
        let mut tile = dimmer_tile(50.0, 10.0);
        tile.step_target(Button::Plus);
        tile.step_target(Button::Plus);
        tile.finish_target_at(moment, Ok(None));
        tile.finish_target_at(moment, Ok(None));

        tile.record_at(
            moment + Duration::from_secs(1),
            Ok(dimmer_reading(50.0, 10.0)),
        );

        assert_eq!(tile.displayed_target(), Some(70.0));
    }

    #[test]
    fn a_new_press_ends_the_wait_for_the_one_before() {
        let moment = Instant::now();
        let mut tile = dimmer_tile(50.0, 10.0);
        tile.step_target(Button::Plus);
        tile.finish_target_at(moment, Ok(None));

        // pressed again, the light reports 60 and not 50, that is the answer to the first press
        tile.step_target(Button::Plus);
        tile.finish_target_at(moment + Duration::from_secs(1), Ok(None));
        tile.record_at(
            moment + Duration::from_secs(2),
            Ok(dimmer_reading(60.0, 10.0)),
        );
        tile.record_at(
            moment + Duration::from_secs(3),
            Ok(dimmer_reading(70.0, 10.0)),
        );

        assert_eq!(tile.displayed_target(), Some(70.0));
    }
}
