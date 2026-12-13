use std::collections::VecDeque;
use std::time::Instant;

use zugpanel_data::{HistoryPoint, Reading};

use crate::{History, TOGGLE_ON_THRESHOLD, Widget};

/// A tile contains a single widget
pub struct Tile {
    pub(crate) widget: Widget,
    // latest value to display, None means nothing has arrived yet
    pub(crate) latest: Option<Result<Reading, String>>,
    // store history data, for graphs only
    pub(crate) history: VecDeque<(Instant, f64)>,
    // why loading the history failed, None when it has not failed
    pub(crate) history_error: Option<String>,
}

impl Tile {
    pub fn new(widget: Widget) -> Self {
        Self {
            widget,
            latest: None,
            history: VecDeque::new(),
            history_error: None,
        }
    }

    /// Stores a new result
    pub fn record(&mut self, result: Result<Reading, String>) {
        self.record_at(Instant::now(), result);
    }

    /// Like record, but the time is passed in so tests can control it
    pub(crate) fn record_at(&mut self, now: Instant, result: Result<Reading, String>) {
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

    /// Whether tapping this tile should flip something
    pub fn is_toggle(&self) -> bool {
        self.widget == Widget::Toggle
    }

    /// Shows the opposite state right away, so a tap feels instant
    pub fn flip_toggle(&mut self) {
        if !self.is_toggle() {
            return;
        }

        if let Some(Ok(reading)) = &mut self.latest {
            reading.value = if reading.value >= TOGGLE_ON_THRESHOLD {
                0.0
            } else {
                1.0
            };
        }
    }

    /// Shows why a toggle did not work, until the next answer from the source
    pub fn show_toggle_error(&mut self, message: &str) {
        if self.is_toggle() {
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
    fn flipping_an_on_toggle_turns_it_off() {
        let mut tile = toggle_tile_with(1.0);

        tile.flip_toggle();

        assert_eq!(latest_value_of(&tile), 0.0);
    }

    #[test]
    fn flipping_an_off_toggle_turns_it_on() {
        let mut tile = toggle_tile_with(0.0);

        tile.flip_toggle();

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn flipping_twice_gets_back_to_where_it_started() {
        let mut tile = toggle_tile_with(1.0);

        tile.flip_toggle();
        tile.flip_toggle();

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn a_new_answer_from_the_source_replaces_the_guess() {
        let mut tile = toggle_tile_with(1.0);

        tile.flip_toggle();
        tile.record(Ok(reading(1.0)));

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn flipping_a_tile_that_is_not_a_toggle_changes_nothing() {
        let mut tile = Tile::new(Widget::Value);
        tile.record(Ok(reading(1.0)));

        tile.flip_toggle();

        assert_eq!(latest_value_of(&tile), 1.0);
    }

    #[test]
    fn flipping_before_the_first_answer_changes_nothing() {
        let mut tile = Tile::new(Widget::Toggle);

        tile.flip_toggle();

        assert!(tile.latest.is_none());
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
}
