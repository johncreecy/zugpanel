use std::time::{Duration, SystemTime};

use crate::{PanelInfo, Uptime};

/// Works out the numbers the Zugpanel info widget shows after each frame
pub struct FrameStats {
    uptime: Uptime,
    config_version: String,
    config_modified: Option<SystemTime>,
}

impl Default for FrameStats {
    fn default() -> FrameStats {
        FrameStats::new(Uptime::after(Duration::ZERO), String::new(), None)
    }
}

impl FrameStats {
    /// `uptime` says how long zugpanel has run
    /// `config_version` and `config_modified` are the version of the config file in use and when the file was last changed
    pub fn new(
        uptime: Uptime,
        config_version: String,
        config_modified: Option<SystemTime>,
    ) -> FrameStats {
        FrameStats {
            uptime,
            config_version,
            config_modified,
        }
    }

    /// Call this once after each frame is on the screen
    ///
    /// `render_time` is how long the drawing took
    pub fn finish_frame(&mut self, render_time: Duration) -> PanelInfo {
        PanelInfo {
            config_version: self.config_version.clone(),
            config_modified: self.config_modified,
            render_time,
            uptime: self.uptime.total(),
        }
    }
}
