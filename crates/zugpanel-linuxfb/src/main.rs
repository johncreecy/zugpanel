use std::error::Error;
use std::time::Duration;

use zugpanel_config::load;
use zugpanel_data::{SourceUpdate, poll_data_sources};
use zugpanel_engine::{TextRenderer, Theme, Tile, Widget, render};

const POLL_INTERVAL: Duration = Duration::from_secs(5); // how often each source is asked for a value

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    let config = load()?;
    let history_requests = config.widgets.iter().map(Widget::history_request).collect();
    let mut tiles: Vec<Tile> = config.widgets.into_iter().map(Tile::new).collect();
    let updates = poll_data_sources(config.sources, history_requests, POLL_INTERVAL);

    loop {
        zugpanel_linuxfb::render(|width, height| {
            render(width, height, &theme, &mut text_renderer, &tiles)
        })?;

        // wait here until any source has a new reading
        match updates.recv()? {
            SourceUpdate::Value {
                source_index,
                result,
            } => {
                if let Some(tile) = tiles.get_mut(source_index) {
                    tile.record(result);
                }
            }
            SourceUpdate::History {
                source_index,
                result,
            } => {
                if let Some(tile) = tiles.get_mut(source_index) {
                    tile.set_history(result);
                }
            }
        }
    }
}
