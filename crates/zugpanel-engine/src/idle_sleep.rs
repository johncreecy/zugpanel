use std::time::{Duration, Instant};

use crate::Screen;

/// Puts the screen to sleep when nobody has touched it for a while
/// It does not look at the clock itself, the main loop says what time it is
pub struct IdleSleep {
    // how long the screen stays awake without a touch, None when it never sleeps by itself
    idle_time: Option<Duration>,
    // when the screen goes to sleep if nobody touches it before
    sleep_at: Instant,
}

impl IdleSleep {
    /// The screen is awake for the whole idle time, counted from `now`
    pub fn new(idle_time: Option<Duration>, now: Instant) -> IdleSleep {
        IdleSleep {
            idle_time,
            sleep_at: now + idle_time.unwrap_or_default(),
        }
    }

    /// How long until the screen goes to sleep, `None` when it never does, or already sleeps
    /// The main loop waits no longer than this for something to happen
    pub fn time_left(&self, screen: &Screen, now: Instant) -> Option<Duration> {
        self.idle_time?;

        if screen.is_asleep() {
            return None;
        }

        Some(self.sleep_at.saturating_duration_since(now))
    }

    /// Puts the screen to sleep when the idle time is over, gives true when it did
    pub fn sleep_if_due(&mut self, screen: &mut Screen, now: Instant) -> bool {
        if self.idle_time.is_none() || screen.is_asleep() || now < self.sleep_at {
            return false;
        }

        screen.sleep();
        true
    }

    /// Gives the screen a whole idle time again, for when someone touches it
    /// A touch on a sleeping screen wakes it, and starts the idle time as well
    pub fn restart(&mut self, now: Instant) {
        if let Some(idle_time) = self.idle_time {
            self.sleep_at = now + idle_time;
        }
    }
}
