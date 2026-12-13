use std::error::Error;
use std::time::Duration;

use zugpanel_config::load;
use zugpanel_data::poll_data_sources;
use zugpanel_engine::{TextRenderer, Theme, Tile, render};

const POLL_INTERVAL: Duration = Duration::from_secs(5);
const REDRAW_INTERVAL: Duration = Duration::from_secs(1);
const WINDOW_WIDTH: u32 = 1024;
const WINDOW_HEIGHT: u32 = 768;

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    let config = load()?;
    let mut tiles: Vec<Tile> = config.widgets.into_iter().map(Tile::new).collect();
    let updates = poll_data_sources(config.sources, POLL_INTERVAL);

    zugpanel_mac::run(
        "zugpanel",
        WINDOW_WIDTH,
        WINDOW_HEIGHT,
        REDRAW_INTERVAL,
        move |width, height| {
            // hand every reading that arrived since the last frame to its tile
            while let Ok(update) = updates.try_recv() {
                if let Some(tile) = tiles.get_mut(update.source_index) {
                    tile.record(update.result);
                }
            }
            render(width, height, &theme, &mut text_renderer, &tiles)
        },
        |x, y| println!("click loc: X:{x:.0}, Y:{y:.0}"),
    )
}
