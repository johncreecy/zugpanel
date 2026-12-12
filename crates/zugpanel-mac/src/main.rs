use std::env;
use std::error::Error;
use std::time::Duration;

use zugpanel_data::{CurrentValueSource, poll_data_sources};
use zugpanel_engine::{TextRenderer, Theme, render};
use zugpanel_homeassistant::HomeAssistantSource;
use zugpanel_prometheus::PrometheusSource;

const POLL_INTERVAL: Duration = Duration::from_secs(5);
const REDRAW_INTERVAL: Duration = Duration::from_secs(1);
const WINDOW_WIDTH: u32 = 1024;
const WINDOW_HEIGHT: u32 = 768;

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    let sources = sources_from_environment()?;
    let mut latest_by_tile = vec![None; sources.len()];
    let updates = poll_data_sources(sources, POLL_INTERVAL);

    zugpanel_mac::run(
        "zugpanel",
        WINDOW_WIDTH,
        WINDOW_HEIGHT,
        REDRAW_INTERVAL,
        move |width, height| {
            // take every reading that arrived since the last frame, keep the newest of each tile
            while let Ok(update) = updates.try_recv() {
                if let Some(latest) = latest_by_tile.get_mut(update.source_index) {
                    *latest = Some(update.result);
                }
            }
            render(width, height, &theme, &mut text_renderer, &latest_by_tile)
        },
        |x, y| println!("click loc: X:{x:.0}, Y:{y:.0}"),
    )
}

/// Home Assistant is always the first tile, Prometheus is the second tile if PROM_URL is set
fn sources_from_environment() -> Result<Vec<Box<dyn CurrentValueSource>>, String> {
    let mut sources: Vec<Box<dyn CurrentValueSource>> = Vec::new();

    sources.push(Box::new(HomeAssistantSource::from_environment()?));

    if env::var("PROM_URL").is_ok() {
        sources.push(Box::new(PrometheusSource::from_environment()?));
    }

    Ok(sources)
}
