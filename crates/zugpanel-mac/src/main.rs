use std::error::Error;
use std::time::Duration;

use zugpanel_data::poll_data_sources;
use zugpanel_engine::{TextRenderer, Theme, render};
use zugpanel_homeassistant::HomeAssistantSource;

const POLL_INTERVAL: Duration = Duration::from_secs(5);
const REDRAW_INTERVAL: Duration = Duration::from_secs(1);
const WINDOW_WIDTH: u32 = 1024;
const WINDOW_LENGTH: u32 = 1024;

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    let source = HomeAssistantSource::from_environment()?;
    let updates = poll_data_sources(Box::new(source), POLL_INTERVAL);

    let mut latest = None;

    zugpanel_mac::run(
        "zugpanel",
        WINDOW_WIDTH,
        WINDOW_LENGTH,
        REDRAW_INTERVAL,
        move |width, height| {
            // take every reading that arrived since the last frame, keep the newest
            while let Ok(update) = updates.try_recv() {
                latest = Some(update);
            }
            render(width, height, &theme, &mut text_renderer, latest.as_ref())
        },
        |x, y| println!("click loc: X:{x:.0}, Y:{y:.0}"),
    )
}
