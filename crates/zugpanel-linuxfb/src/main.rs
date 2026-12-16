use std::error::Error;
use std::fs;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use zugpanel_config::load;
use zugpanel_data::{PanelEvent, SourceUpdate, TileRequest, poll_data_sources, run_tile_actions};
use zugpanel_engine::{FrameStats, Presses, Screen, TextRenderer, Theme, Tile, Widget, render};
use zugpanel_linuxfb::{Framebuffer, Touch};
use zugpanel_metrics::{FetchKind, Metrics};

const POLL_INTERVAL: Duration = Duration::from_secs(5); // how often each source is asked for a value
const ANIMATION_FRAME: Duration = Duration::from_millis(200); // entire screen redraws on each animation frame update
const DEVICE_TREE_MODEL_PATH: &str = "/sys/firmware/devicetree/base/model"; // the board name on a pi

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    let config = load()?;

    // optional prom metrics server, start if configured
    let metrics = match &config.metrics {
        Some(settings) => {
            let metrics = Metrics::new(&settings.device, &read_board_model());
            metrics.serve(&settings.listen)?;
            Some(metrics)
        }
        None => None,
    };

    // the screen to draw on, /dev/fb0 unless the config names another
    let framebuffer = match &config.display.framebuffer {
        Some(device_path) => Framebuffer::new(device_path)?,
        None => Framebuffer::default(),
    };

    let tile_labels = config.tile_labels;
    let history_requests = config.widgets.iter().map(Widget::history_request).collect();
    let mut tiles: Vec<Tile> = config
        .widgets
        .into_iter()
        .zip(config.tile_pages)
        .map(|(widget, page)| Tile::new(widget).with_page(page))
        .collect();
    // which page is shown, and the nav bar when the config has pages
    let mut screen = Screen::new(config.columns, config.pages);

    // everything that happens arrives here: source answers, taps and finished toggles
    let (events_sender, events) = mpsc::channel();
    poll_data_sources(
        config.sources,
        history_requests,
        POLL_INTERVAL,
        events_sender.clone(),
    );
    let tile_requests =
        run_tile_actions(config.actions, config.target_actions, events_sender.clone());
    let mut presses = Presses::default();

    // a panel with no touchscreen still shows its tiles
    let tap_sender = events_sender.clone();
    let touch_started = zugpanel_linuxfb::watch_touch(framebuffer.clone(), move |touch| {
        let event = match touch {
            Touch::Down { x, y } => PanelEvent::Press { x, y },
            Touch::Up { x, y } => PanelEvent::Release { x, y },
        };
        // send fails only when the main loop has ended
        let _ = tap_sender.send(event);
    });
    if let Err(message) = touch_started {
        eprintln!("touch input is off: {message}");
    }

    let mut frame_stats = FrameStats::default();
    //
    loop {
        let mut render_duration = Duration::ZERO;

        let frame_started = Instant::now();
        zugpanel_linuxfb::render(&framebuffer, |width, height| {
            if let Some(metrics) = &metrics {
                metrics.set_display_size(width, height);
            }

            // tabs that do not fit the screen are made narrower
            screen.set_width(width as f32);

            let render_started = Instant::now();
            let frame = render(width, height, &theme, &mut text_renderer, &screen, &tiles);
            render_duration = render_started.elapsed();
            frame
        })?;

        // the debug tiles show the numbers of this frame when they are next drawn
        let debug_info = frame_stats.finish_frame(render_duration, frame_started.elapsed());
        for tile in &mut tiles {
            tile.set_debug_info(debug_info);
        }

        if let Some(metrics) = &metrics {
            metrics.record_render(render_duration);
            // everything in the frame that was not drawing: reading the screen info, converting and writing
            metrics.record_frame_write(frame_started.elapsed().saturating_sub(render_duration));
        }

        let animating = tiles.iter().any(Tile::is_animating);
        if let Some(event) = wait_for_event(&events, animating)? {
            handle_event(
                event,
                &mut tiles,
                &mut screen,
                &mut presses,
                &metrics,
                &tile_labels,
                &tile_requests,
            );
        }
    }
}

// wait here until a source answers, the screen is touched or a toggle finishes
fn wait_for_event(
    events: &Receiver<PanelEvent>,
    animating: bool,
) -> Result<Option<PanelEvent>, Box<dyn Error>> {
    if !animating {
        return Ok(Some(events.recv()?));
    }

    match events.recv_timeout(ANIMATION_FRAME) {
        Ok(event) => Ok(Some(event)),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(error @ RecvTimeoutError::Disconnected) => Err(error.into()),
    }
}

fn handle_event(
    event: PanelEvent,
    tiles: &mut [Tile],
    screen: &mut Screen,
    presses: &mut Presses,
    metrics: &Option<Metrics>,
    tile_labels: &[String],
    tile_requests: &Sender<TileRequest>,
) {
    match event {
        PanelEvent::Source(SourceUpdate::Value {
            source_index,
            result,
            fetch_duration,
        }) => {
            record_fetch(
                metrics,
                tile_labels,
                source_index,
                FetchKind::Value,
                fetch_duration,
                result.is_ok(),
            );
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
                tile_labels,
                source_index,
                FetchKind::History,
                fetch_duration,
                result.is_ok(),
            );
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
                eprintln!("the request was not sent, its thread has stopped");
                match request {
                    TileRequest::Toggle { tile_index } => {
                        if let Some(tile) = tiles.get_mut(tile_index) {
                            tile.show_toggle_error("could not send the toggle");
                        }
                    }
                    TileRequest::SetTarget { tile_index, .. } => {
                        if let Some(tile) = tiles.get_mut(tile_index) {
                            tile.show_target_error("could not send the temperature");
                        }
                    }
                }
            }
        }
        PanelEvent::TargetFinished { tile_index, result } => {
            if let Some(tile) = tiles.get_mut(tile_index) {
                tile.finish_target(result);
            }
        }
        PanelEvent::ToggleFinished { tile_index, result } => {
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
    tile_labels: &[String],
    source_index: usize,
    kind: FetchKind,
    fetch_duration: Duration,
    succeeded: bool,
) {
    let (Some(metrics), Some(label)) = (metrics, tile_labels.get(source_index)) else {
        return;
    };

    metrics.record_fetch(label, kind, fetch_duration, succeeded);
}

// The kernel reports the board name with a trailing zero byte
fn read_board_model() -> String {
    match fs::read_to_string(DEVICE_TREE_MODEL_PATH) {
        Ok(model) => model.trim_end_matches('\0').trim().to_string(),
        Err(_) => String::from("unknown"),
    }
}
