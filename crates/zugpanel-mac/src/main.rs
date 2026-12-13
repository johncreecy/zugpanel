use std::error::Error;
use std::time::{Duration, Instant};

use zugpanel_config::load;
use zugpanel_data::{SourceUpdate, poll_data_sources};
use zugpanel_engine::{TextRenderer, Theme, Tile, Widget, render};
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
    let updates = poll_data_sources(config.sources, history_requests, POLL_INTERVAL);

    zugpanel_mac::run(
        "zugpanel",
        WINDOW_WIDTH,
        WINDOW_HEIGHT,
        REDRAW_INTERVAL,
        move |width, height| {
            // hand every update that arrived since the last frame to its tile
            while let Ok(update) = updates.try_recv() {
                match update {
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

            let render_started = Instant::now();
            let frame = render(width, height, &theme, &mut text_renderer, &tiles);

            if let Some(metrics) = &metrics {
                metrics.set_display_size(width, height);
                metrics.record_render(render_started.elapsed());
            }
            frame
        },
        |x, y| println!("click loc: X:{x:.0}, Y:{y:.0}"),
    )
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
