use std::error::Error;
use std::time::{Duration, Instant};

use zugpanel_data::FailureLog;
use zugpanel_engine::{
    ClockInfo, FrameStats, LOG_LINES_SHOWN, PageRotation, Screen, TextRenderer, Theme, Tile,
    Uptime, Widget, render,
};
use zugpanel_linuxfb::{Backlight, CpuMeter, Framebuffer};
use zugpanel_metrics::Metrics;

// The tiles that show how things are right now, they are given their numbers before each frame is drawn
pub struct LiveTiles {
    has_system_tile: bool,
    has_network_tile: bool,
    has_hardware_tile: bool,
    has_screen_tile: bool,
    has_log_tile: bool,
    has_clock_tile: bool,
    cpu_meter: CpuMeter,
}

impl LiveTiles {
    pub fn new(widgets: &[Widget]) -> Self {
        Self {
            has_system_tile: widgets.contains(&Widget::System),
            has_network_tile: widgets.contains(&Widget::Network),
            has_hardware_tile: widgets.contains(&Widget::Hardware),
            has_screen_tile: widgets.contains(&Widget::ScreenInfo),
            has_log_tile: widgets.contains(&Widget::Log),
            has_clock_tile: widgets.contains(&Widget::Clock),
            cpu_meter: CpuMeter::default(),
        }
    }

    pub fn has_screen_tile(&self) -> bool {
        self.has_screen_tile
    }

    // the cpu use is the change between two readings, so the first reading is taken here
    pub fn take_first_cpu_reading(&mut self) {
        if self.has_system_tile {
            self.cpu_meter.read();
        }
    }

    pub fn refresh(
        &mut self,
        tiles: &mut [Tile],
        screen: &mut Screen,
        framebuffer: &Framebuffer,
        backlight: Option<&Backlight>,
        failures: &FailureLog,
    ) {
        if self.has_system_tile {
            let system_info = zugpanel_linuxfb::read_system_info(&mut self.cpu_meter);
            for tile in tiles.iter_mut() {
                tile.set_system_info(system_info.clone());
            }
        }

        if self.has_network_tile {
            let network_info = zugpanel_linuxfb::read_network_info();
            for tile in tiles.iter_mut() {
                tile.set_network_info(network_info.clone());
            }
        }

        if self.has_hardware_tile {
            let hardware_info = zugpanel_linuxfb::read_hardware_info();
            for tile in tiles.iter_mut() {
                tile.set_hardware_info(hardware_info.clone());
            }
        }

        if self.has_screen_tile {
            let mut screen_info = framebuffer.read_screen_info(backlight);
            // the grid depends on the size of the screen
            if let Some((width, height)) = screen_info.size {
                screen.set_size(width as f32, height as f32);
            }
            screen_info.grid = Some(screen.grid());
            for tile in tiles.iter_mut() {
                tile.set_screen_info(screen_info.clone());
            }
        }

        if self.has_log_tile {
            let entries = failures.log().latest(LOG_LINES_SHOWN);
            for tile in tiles.iter_mut() {
                tile.set_log_entries(entries.clone());
            }
        }

        if self.has_clock_tile {
            let clock_info = ClockInfo::now();
            for tile in tiles.iter_mut() {
                tile.set_clock_info(clock_info);
            }
        }
    }
}

// Draws a frame on the screen, and keeps the numbers about the frames drawn
pub struct FrameDrawer {
    theme: Theme,
    text_renderer: TextRenderer,
    frame_stats: FrameStats,
}

impl FrameDrawer {
    pub fn new(
        theme: Theme,
        text_renderer: TextRenderer,
        uptime: Uptime,
        config_version: String,
    ) -> Self {
        Self {
            theme,
            text_renderer,
            frame_stats: FrameStats::new(uptime, config_version),
        }
    }

    pub fn draw(
        &mut self,
        framebuffer: &Framebuffer,
        screen: &mut Screen,
        rotation: &PageRotation,
        tiles: &mut [Tile],
        metrics: &Option<Metrics>,
    ) -> Result<(), Box<dyn Error>> {
        let mut render_duration = Duration::ZERO;

        let frame_started = Instant::now();
        let frame_times = zugpanel_linuxfb::render(framebuffer, |width, height| {
            if let Some(metrics) = metrics {
                metrics.set_display_size(width, height);
            }

            // a screen narrower than the layout shows it made smaller
            screen.set_size(width as f32, height as f32);
            // the nav bar counts down to the next page, as of the moment of this frame
            screen.set_next_page_in(rotation.time_left(Instant::now()));

            let render_started = Instant::now();
            let frame = render(
                width,
                height,
                &self.theme,
                &mut self.text_renderer,
                screen,
                tiles,
            );
            render_duration = render_started.elapsed();
            frame
        })?;

        // the Zugpanel info tiles show the numbers of this frame when they are next drawn
        let mut panel_info = self.frame_stats.finish_frame(render_duration);
        let process_status = zugpanel_linuxfb::read_process_status();
        panel_info.memory_kilobytes = process_status
            .as_deref()
            .and_then(zugpanel_linuxfb::parse_resident_kilobytes);
        panel_info.threads = process_status
            .as_deref()
            .and_then(zugpanel_linuxfb::parse_thread_count);
        for tile in tiles.iter_mut() {
            tile.set_panel_info(panel_info.clone());
        }

        if let Some(metrics) = metrics {
            metrics.record_render(render_duration);
            // everything in the frame that was not drawing: reading the screen info, converting and writing
            metrics.record_frame_write(frame_started.elapsed().saturating_sub(render_duration));
            metrics.record_frame_write_parts(frame_times.convert, frame_times.device_write);
        }

        Ok(())
    }
}
