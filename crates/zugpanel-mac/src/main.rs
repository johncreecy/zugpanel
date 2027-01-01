use std::cell::Cell;
use std::error::Error;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use zugpanel_config::{load, metrics_device_name};
use zugpanel_data::{
    FailureLog, Log, PanelEvent, poll_data_sources, run_tile_actions_with_hold_over,
};
use zugpanel_engine::{
    BUILD_ID, BUILD_TIME, ClockInfo, FrameStats, LOG_LINES_SHOWN, PageRotation, Presses, Screen,
    TextRenderer, Tile, Uptime, Widget, handle_event, render,
};
use zugpanel_intercom::{Intercom, tile_actions};
use zugpanel_mac::Mouse;
use zugpanel_metrics::Metrics;

const LOG_CAPACITY: usize = 50; // how many problems the log keeps, the log tile shows the latest few
const REDRAW_INTERVAL: Duration = Duration::from_secs(1);
const WINDOW_WIDTH: u32 = 1024;
const WINDOW_HEIGHT: u32 = 768;
const BOARD_MODEL: &str = "mac";

fn main() -> Result<(), Box<dyn Error>> {
    let mut text_renderer = TextRenderer::new();

    let config = load()?;
    let theme = config.theme;

    let metrics = match &config.metrics {
        Some(settings) => {
            let device = metrics_device_name(settings.device.as_deref(), None);
            let metrics = Metrics::new(&device, BOARD_MODEL, BUILD_ID, BUILD_TIME);
            metrics.serve(&settings.listen)?;
            Some(metrics)
        }
        None => None,
    };

    let tile_labels = config.tile_labels;
    let has_log_tile = config.widgets.contains(&Widget::Log);
    let has_clock_tile = config.widgets.contains(&Widget::Clock);

    // the problems of the panel, for the log tile and for the terminal
    let mut failures = FailureLog::new(Log::new(LOG_CAPACITY), tile_labels.clone());
    let history_requests = config.widgets.iter().map(Widget::history_request).collect();
    let mut tiles: Vec<Tile> = config
        .widgets
        .into_iter()
        .zip(config.tile_pages)
        .zip(tile_labels.iter().zip(config.tile_texts))
        .map(|((widget, page), (label, text))| {
            Tile::new(widget).with_page(page).with_text(label, text)
        })
        .collect();
    // a clock tile shows 12 hours with AM and PM when the config says hours: 12
    for (tile, twelve_hour_clock) in tiles.iter_mut().zip(&config.tile_twelve_hour_clocks) {
        tile.set_twelve_hour_clock(*twelve_hour_clock);
    }
    // which page is shown, and the nav bar when the config has pages
    let mut screen = Screen::with_grid(config.columns, config.rows, config.pages);

    // everything that happens arrives here: source answers, taps and finished toggles
    let (events_sender, events) = mpsc::channel();
    poll_data_sources(
        config.sources,
        history_requests,
        config.poll_intervals,
        events_sender.clone(),
    );
    // the intercom of the Mac uses ffmpeg and ffplay, a problem of it is shown in the log
    let intercom = match config.intercom {
        Some(mut settings) => {
            // a buzz says which panel it is from, the name of the machine when the config has none
            let name = metrics_device_name(settings.name.as_deref(), None);
            settings.name = Some(name);

            match Intercom::start(settings, events_sender.clone()) {
                Ok(intercom) => Some(intercom),
                Err(message) => {
                    eprintln!("{message}");
                    failures.log().error(message);
                    None
                }
            }
        }
        None => None,
    };
    let talk_actions = tile_actions(intercom.as_ref(), &config.tile_peers, &config.tile_buzzes);
    let tile_requests = run_tile_actions_with_hold_over(
        config.actions,
        config.target_actions,
        talk_actions,
        config.talk_hold_over,
        events_sender.clone(),
    );
    let mut presses = Presses::default();
    // the window is drawn every second, so that is how exactly a page flips
    let mut rotation = PageRotation::new(config.rotate_every, Instant::now());
    let animating = Rc::new(Cell::new(false));
    let mouse_sender = events_sender;
    let mut frame_stats = FrameStats::new(Uptime::from_environment(), config.version.clone());

    zugpanel_mac::run(
        "zugpanel",
        WINDOW_WIDTH,
        WINDOW_HEIGHT,
        REDRAW_INTERVAL,
        animating.clone(),
        move |width, height| {
            // hand everything that happened since the last frame to its tile
            while let Ok(event) = events.try_recv() {
                // someone is using the window, the page they are on stays for a whole page time again
                if matches!(event, PanelEvent::Press { .. } | PanelEvent::Release { .. }) {
                    rotation.restart(Instant::now());
                }

                // the window is drawn every second, so it does not matter whether the screen changed
                handle_event(
                    event,
                    &mut tiles,
                    &mut screen,
                    &mut presses,
                    &metrics,
                    &tile_requests,
                    &mut failures,
                );
            }

            rotation.flip_if_due(&mut screen, Instant::now());

            // the log tile shows the problems up to now
            if has_log_tile {
                let entries = failures.log().latest(LOG_LINES_SHOWN);
                for tile in &mut tiles {
                    tile.set_log_entries(entries.clone());
                }
            }
            // the clock tile shows the time of this frame
            if has_clock_tile {
                let clock_info = ClockInfo::now();
                for tile in &mut tiles {
                    tile.set_clock_info(clock_info);
                }
            }
            animating.set(tiles.iter().any(Tile::is_animating));

            // a window narrower than the layout shows it made smaller
            screen.set_size(width as f32, height as f32);
            // the nav bar counts down to the next page, as of the moment of this frame
            screen.set_next_page_in(rotation.time_left(Instant::now()));

            let render_started = Instant::now();
            let frame = render(width, height, &theme, &mut text_renderer, &screen, &tiles);

            if let Some(metrics) = &metrics {
                metrics.set_display_size(width, height);
                metrics.record_render(render_started.elapsed());
            }

            // the window copies the frame after this returns, so only the drawing is timed here
            let panel_info = frame_stats.finish_frame(render_started.elapsed());
            for tile in &mut tiles {
                tile.set_panel_info(panel_info.clone());
            }
            frame
        },
        move |mouse| {
            let event = match mouse {
                Mouse::Down { x, y } => PanelEvent::Press {
                    x: x as f32,
                    y: y as f32,
                },
                Mouse::Up { x, y } => PanelEvent::Release {
                    x: x as f32,
                    y: y as f32,
                },
            };
            // send fails only when the window has closed
            let _ = mouse_sender.send(event);
        },
    )
}
