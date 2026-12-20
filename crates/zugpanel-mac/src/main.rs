use std::cell::Cell;
use std::error::Error;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use zugpanel_config::{config_modified, load, metrics_device_name};
use zugpanel_data::{
    FailureLog, Log, PanelEvent, SourceUpdate, TileRequest, poll_data_sources, run_tile_actions,
};
use zugpanel_engine::{
    BUILD_ID, BUILD_TIME, FrameStats, LOG_LINES_SHOWN, PageRotation, Presses, Screen, TextRenderer,
    Theme, Tile, Uptime, Widget, render,
};
use zugpanel_mac::Mouse;
use zugpanel_metrics::{FetchKind, Metrics};

const LOG_CAPACITY: usize = 50; // how many problems the log keeps, the log tile shows the latest few
const REDRAW_INTERVAL: Duration = Duration::from_secs(1);
const WINDOW_WIDTH: u32 = 1024;
const WINDOW_HEIGHT: u32 = 768;
const BOARD_MODEL: &str = "mac";

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    let config = load()?;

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
    let tile_requests =
        run_tile_actions(config.actions, config.target_actions, events_sender.clone());
    let mut presses = Presses::default();
    // the window is drawn every second, so that is how exactly a page flips
    let mut rotation = PageRotation::new(config.rotate_every, Instant::now());
    let animating = Rc::new(Cell::new(false));
    let mouse_sender = events_sender;
    let mut frame_stats = FrameStats::new(
        Uptime::from_environment(),
        config.version.clone(),
        config_modified(),
    );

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

fn handle_event(
    event: PanelEvent,
    tiles: &mut [Tile],
    screen: &mut Screen,
    presses: &mut Presses,
    metrics: &Option<Metrics>,
    tile_requests: &Sender<TileRequest>,
    failures: &mut FailureLog,
) {
    match event {
        PanelEvent::Source(SourceUpdate::Value {
            source_index,
            result,
            fetch_duration,
        }) => {
            record_fetch(
                metrics,
                failures.tile_label(source_index),
                FetchKind::Value,
                fetch_duration,
                result.is_ok(),
            );
            failures.record_value(source_index, &result);
            if let Some(tile) = tiles.get_mut(source_index) {
                tile.record(result);
            }
        }
        PanelEvent::Source(SourceUpdate::History {
            source_index,
            result,
            fetch_duration,
        }) => {
            record_fetch(
                metrics,
                failures.tile_label(source_index),
                FetchKind::History,
                fetch_duration,
                result.is_ok(),
            );
            failures.record_history(source_index, &result);
            if let Some(tile) = tiles.get_mut(source_index) {
                tile.set_history(result);
            }
        }
        PanelEvent::Press { x, y } => presses.press(screen, tiles, x, y),
        PanelEvent::Release { x, y } => {
            // a switch stays as it was and shows a spinner, until the answer comes back
            // a thermostat shows its new target at once, and the answer confirms it
            let Some(request) = presses.release(screen, tiles, x, y) else {
                return;
            };

            // without this the tile would wait for an answer that can never come
            if tile_requests.send(request).is_err() {
                let message = "the request was not sent, its thread has stopped";
                match request {
                    TileRequest::Toggle { tile_index } => {
                        failures.report(tile_index, message);
                        if let Some(tile) = tiles.get_mut(tile_index) {
                            tile.show_toggle_error("could not send the toggle");
                        }
                    }
                    TileRequest::SetTarget { tile_index, .. } => {
                        failures.report(tile_index, message);
                        if let Some(tile) = tiles.get_mut(tile_index) {
                            tile.show_target_error("could not send the new value");
                        }
                    }
                }
            }
        }
        PanelEvent::TargetFinished { tile_index, result } => {
            failures.record_target(tile_index, &result);
            if let Some(tile) = tiles.get_mut(tile_index) {
                tile.finish_target(result);
            }
        }
        PanelEvent::ToggleFinished { tile_index, result } => {
            failures.record_toggle(tile_index, &result);
            let Some(tile) = tiles.get_mut(tile_index) else {
                return;
            };

            match result {
                Ok(new_value) => tile.finish_toggle(new_value),
                Err(message) => tile.show_toggle_error(&message),
            }
        }
    }
}

fn record_fetch(
    metrics: &Option<Metrics>,
    label: Option<&str>,
    kind: FetchKind,
    fetch_duration: Duration,
    succeeded: bool,
) {
    let (Some(metrics), Some(label)) = (metrics, label) else {
        return;
    };

    metrics.record_fetch(label, kind, fetch_duration, succeeded);
}
