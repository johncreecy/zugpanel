use std::error::Error;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use zugpanel_config::load;
use zugpanel_data::{PanelEvent, SourceUpdate, poll_data_sources, run_toggle_actions};
use zugpanel_engine::{TextRenderer, Theme, Tile, Widget, render, toggle_tile_at};
use zugpanel_metrics::{FetchKind, Metrics};

const POLL_INTERVAL: Duration = Duration::from_secs(5);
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
            let metrics = Metrics::new(&settings.device, BOARD_MODEL);
            metrics.serve(&settings.listen)?;
            Some(metrics)
        }
        None => None,
    };

    let tile_labels = config.tile_labels;
    let history_requests = config.widgets.iter().map(Widget::history_request).collect();
    let mut tiles: Vec<Tile> = config.widgets.into_iter().map(Tile::new).collect();

    // everything that happens arrives here: source answers, taps and finished toggles
    let (events_sender, events) = mpsc::channel();
    poll_data_sources(
        config.sources,
        history_requests,
        POLL_INTERVAL,
        events_sender.clone(),
    );
    let toggle_requests = run_toggle_actions(config.actions, events_sender.clone());
    let tap_sender = events_sender;

    zugpanel_mac::run(
        "zugpanel",
        WINDOW_WIDTH,
        WINDOW_HEIGHT,
        REDRAW_INTERVAL,
        move |width, height| {
            // hand everything that happened since the last frame to its tile
            while let Ok(event) = events.try_recv() {
                handle_event(event, &mut tiles, &metrics, &tile_labels, &toggle_requests);
            }

            let render_started = Instant::now();
            let frame = render(width, height, &theme, &mut text_renderer, &tiles);

            if let Some(metrics) = &metrics {
                metrics.set_display_size(width, height);
                metrics.record_render(render_started.elapsed());
            }
            frame
        },
        move |x, y| {
            // send fails only when the window has closed
            let _ = tap_sender.send(PanelEvent::Tap {
                x: x as f32,
                y: y as f32,
            });
        },
    )
}

fn handle_event(
    event: PanelEvent,
    tiles: &mut [Tile],
    metrics: &Option<Metrics>,
    tile_labels: &[String],
    toggle_requests: &Sender<usize>,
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
        PanelEvent::Tap { x, y } => {
            let Some(tile_index) = toggle_tile_at(tiles, x, y) else {
                return;
            };

            // show the new state at once, the next answer from the source fixes it if it was wrong
            if let Some(tile) = tiles.get_mut(tile_index) {
                tile.flip_toggle();
            }
            if toggle_requests.send(tile_index).is_err() {
                eprintln!("the toggle was not sent, its thread has stopped");
            }
        }
        PanelEvent::ToggleFinished { tile_index, result } => {
            if let (Err(message), Some(tile)) = (result, tiles.get_mut(tile_index)) {
                tile.show_toggle_error(&message);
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
