use std::collections::VecDeque;
use std::time::Instant;

use zugpanel_data::Reading;

use crate::{History, Widget};

/// A tile contains a single widget
pub struct Tile {
    pub(crate) widget: Widget,
    // latest value to display, None means nothing has arrived yet
    pub(crate) latest: Option<Result<Reading, String>>,
    // store history data, for graphs only
    pub(crate) history: VecDeque<(Instant, f64)>,
}

impl Tile {
    pub fn new(widget: Widget) -> Self {
        Self {
            widget,
            latest: None,
            history: VecDeque::new(),
        }
    }

    /// Stores a new result
    pub fn record(&mut self, result: Result<Reading, String>) {
        self.record_at(Instant::now(), result);
    }

    /// Same as record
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
            }
        }

        self.latest = Some(result);
    }
}

#[cfg(test)]
mod tests;
