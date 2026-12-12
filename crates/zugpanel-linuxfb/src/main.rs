use std::error::Error;
use std::time::Duration;

use zugpanel_data::poll_data_sources;
use zugpanel_engine::{TextRenderer, Theme, render};
use zugpanel_homeassistant::HomeAssistantSource;

const POLL_INTERVAL: Duration = Duration::from_secs(5); // home assistant API poll interval

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    let source = HomeAssistantSource::from_environment()?;
    let updates = poll_data_sources(Box::new(source), POLL_INTERVAL);

    let mut latest = None;

    loop {
        zugpanel_linuxfb::render(|width, height| {
            render(width, height, &theme, &mut text_renderer, latest.as_ref())
        })?;

        // wait here until the next reading
        latest = Some(updates.recv()?);
    }
}
