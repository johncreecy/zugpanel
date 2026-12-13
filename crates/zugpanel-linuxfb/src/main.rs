use std::error::Error;
use std::time::Duration;

use zugpanel_config::load;
use zugpanel_data::poll_data_sources;
use zugpanel_engine::{TextRenderer, Theme, Tile, render};

const POLL_INTERVAL: Duration = Duration::from_secs(5); // how often each source is asked for a value

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    let config = load()?;
    let mut tiles: Vec<Tile> = config.widgets.into_iter().map(Tile::new).collect();
    let updates = poll_data_sources(config.sources, POLL_INTERVAL);

    loop {
        zugpanel_linuxfb::render(|width, height| {
            render(width, height, &theme, &mut text_renderer, &tiles)
        })?;

        // wait here until any source has a new reading
        let update = updates.recv()?;
        if let Some(tile) = tiles.get_mut(update.source_index) {
            tile.record(update.result);
        }
    }
}
