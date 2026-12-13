use std::error::Error;
use std::fs;
use std::time::{Duration, Instant};

use zugpanel_config::load;
use zugpanel_data::{SourceUpdate, poll_data_sources};
use zugpanel_engine::{TextRenderer, Theme, Tile, Widget, render};
use zugpanel_metrics::{FetchKind, Metrics};

const POLL_INTERVAL: Duration = Duration::from_secs(5); // how often each source is asked for a value
const DEVICE_TREE_MODEL_PATH: &str = "/sys/firmware/devicetree/base/model"; // the board name on a Raspberry Pi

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

    let tile_labels = config.tile_labels;
    let history_requests = config.widgets.iter().map(Widget::history_request).collect();
    let mut tiles: Vec<Tile> = config.widgets.into_iter().map(Tile::new).collect();
    let updates = poll_data_sources(config.sources, history_requests, POLL_INTERVAL);

    loop {
        let mut render_duration = Duration::ZERO;

        let frame_started = Instant::now();
        zugpanel_linuxfb::render(|width, height| {
            if let Some(metrics) = &metrics {
                metrics.set_display_size(width, height);
            }

            let render_started = Instant::now();
            let frame = render(width, height, &theme, &mut text_renderer, &tiles);
            render_duration = render_started.elapsed();
            frame
        })?;

        if let Some(metrics) = &metrics {
            metrics.record_render(render_duration);
            // everything in the frame that was not drawing: reading the screen info, converting and writing
            metrics.record_frame_write(frame_started.elapsed().saturating_sub(render_duration));
        }

        // wait here until any source has a new reading
        match updates.recv()? {
            SourceUpdate::Value {
                source_index,
                result,
                fetch_duration,
            } => {
                record_fetch(
                    &metrics,
                    &tile_labels,
                    source_index,
                    FetchKind::Value,
                    fetch_duration,
                    result.is_ok(),
                );
                if let Some(tile) = tiles.get_mut(source_index) {
                    tile.record(result);
                }
            }
            SourceUpdate::History {
                source_index,
                result,
                fetch_duration,
            } => {
                record_fetch(
                    &metrics,
                    &tile_labels,
                    source_index,
                    FetchKind::History,
                    fetch_duration,
                    result.is_ok(),
                );
                if let Some(tile) = tiles.get_mut(source_index) {
                    tile.set_history(result);
                }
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
