use std::time::{Duration, Instant};

use crate::DebugInfo;

/// Counts the frames a loop draws and works out the numbers the debug widget shows
pub struct FrameStats {
    started_at: Instant,
    frames_drawn: u64,
    poll_intervals: Vec<Duration>,
}

impl Default for FrameStats {
    fn default() -> FrameStats {
        FrameStats::new(Vec::new())
    }
}

impl FrameStats {
    /// `poll_intervals` is how often each source is asked for a value, the debug widget shows them
    /// The uptime the widget shows counts from the moment this is made
    pub fn new(poll_intervals: Vec<Duration>) -> FrameStats {
        FrameStats {
            started_at: Instant::now(),
            frames_drawn: 0,
            poll_intervals,
        }
    }

    /// Call this once after each frame is on the screen
    ///
    /// `render_time` is how long the drawing took
    pub fn finish_frame(&mut self, render_time: Duration) -> DebugInfo {
        self.frames_drawn += 1;

        DebugInfo {
            render_time,
            frames_drawn: self.frames_drawn,
            uptime: self.started_at.elapsed(),
            poll_intervals: self.poll_intervals.clone(),
        }
    }
}
