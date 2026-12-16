use std::time::Duration;

use crate::DebugInfo;

/// Counts the frames a loop draws and works out the numbers the debug widget shows
#[derive(Default)]
pub struct FrameStats {
    frames_drawn: u64,
}

impl FrameStats {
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
        }
    }
}
