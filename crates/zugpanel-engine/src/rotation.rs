use std::time::{Duration, Instant};

use crate::Screen;

/// Shows the pages of a screen one after the other, for a panel that nobody touches
/// It does not look at the clock itself, the main loop says what time it is
pub struct PageRotation {
    // how long each page is shown, None when the pages do not rotate
    page_time: Option<Duration>,
    // when the page after the one shown is due
    next_flip: Instant,
}

impl PageRotation {
    /// The first page is shown for the whole page time, counted from `now`
    pub fn new(page_time: Option<Duration>, now: Instant) -> PageRotation {
        PageRotation {
            page_time,
            next_flip: now + page_time.unwrap_or_default(),
        }
    }

    /// How long until the next page is due, `None` when the pages do not rotate
    /// The main loop waits no longer than this for something to happen
    pub fn time_left(&self, now: Instant) -> Option<Duration> {
        self.page_time?;

        Some(self.next_flip.saturating_duration_since(now))
    }

    /// Shows the next page when it is due, gives true when the page changed
    /// A loop that was busy for longer than the page time still moves on by one page only
    pub fn flip_if_due(&mut self, screen: &mut Screen, now: Instant) -> bool {
        let Some(page_time) = self.page_time else {
            return false;
        };

        if now < self.next_flip {
            return false;
        }

        screen.show_next_page();
        self.next_flip = now + page_time;
        true
    }

    /// Gives the page that is shown a whole page time again, for when someone touches the screen
    /// They are reading it, or they just chose it
    pub fn restart(&mut self, now: Instant) {
        if let Some(page_time) = self.page_time {
            self.next_flip = now + page_time;
        }
    }
}
