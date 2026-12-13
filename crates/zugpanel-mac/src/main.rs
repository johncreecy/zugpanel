use std::error::Error;
use std::time::Duration;

use zugpanel_config::load;
use zugpanel_data::{SourceUpdate, poll_data_sources};
use zugpanel_engine::{TextRenderer, Theme, Tile, Widget, render};

const POLL_INTERVAL: Duration = Duration::from_secs(5);
const REDRAW_INTERVAL: Duration = Duration::from_secs(1);
const WINDOW_WIDTH: u32 = 1024;
const WINDOW_HEIGHT: u32 = 768;

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    let config = load()?;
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
            render(width, height, &theme, &mut text_renderer, &tiles)
        },
        |x, y| println!("click loc: X:{x:.0}, Y:{y:.0}"),
    )
}
