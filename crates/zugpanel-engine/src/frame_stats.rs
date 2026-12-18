use std::time::Duration;

use crate::DebugInfo;

/// Counts the frames a loop draws and works out the numbers the debug widget shows
#[derive(Default)]
pub struct FrameStats {
    frames_drawn: u64,
    poll_intervals: Vec<Duration>,
}

impl FrameStats {
    /// `poll_intervals` is how often each source is asked for a value, the debug widget shows them
    pub fn new(poll_intervals: Vec<Duration>) -> FrameStats {
        FrameStats {
            frames_drawn: 0,
            poll_intervals,
        }
    }

    /// Call this once after each frame is on the screen
    ///
    /// `render_time` is how long the drawing took
    /// `frame_time` is the whole frame, from before the drawing until the frame was written
    pub fn finish_frame(&mut self, render_time: Duration, frame_time: Duration) -> DebugInfo {
        self.frames_drawn += 1;

        DebugInfo {
            render_time,
            write_time: frame_time.saturating_sub(render_time),
            frames_drawn: self.frames_drawn,
            poll_intervals: self.poll_intervals.clone(),
        }
    }
}
