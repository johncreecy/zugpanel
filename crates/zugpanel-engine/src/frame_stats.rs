use std::time::Duration;

use crate::{PanelInfo, Uptime};

/// Works out the numbers the Zugpanel info widget shows after each frame
pub struct FrameStats {
    uptime: Uptime,
    config_version: String,
}

impl Default for FrameStats {
    fn default() -> FrameStats {
        FrameStats::new(Uptime::after(Duration::ZERO), String::new())
    }
}

impl FrameStats {
    /// `uptime` says how long zugpanel has run
    /// `config_version` is the version of the config file in use
    pub fn new(uptime: Uptime, config_version: String) -> FrameStats {
        FrameStats {
            uptime,
            config_version,
        }
    }

    /// Call this once after each frame is on the screen
    ///
    /// `render_time` is how long the drawing took
    pub fn finish_frame(&mut self, render_time: Duration) -> PanelInfo {
        PanelInfo {
            config_version: self.config_version.clone(),
            render_time,
            uptime: self.uptime.total(),
            // the main loop reads these from the system, only it knows how
            memory_kilobytes: None,
            threads: None,
        }
    }
}
