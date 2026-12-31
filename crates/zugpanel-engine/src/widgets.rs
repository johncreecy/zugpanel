mod climate;
mod clock;
mod dimmer;
mod events;
mod fit;
mod graph;
mod hardware;
mod intercom;
mod lock;
mod log;
mod network;
mod screen_info;
mod sleep;
mod system;
mod text;
mod toggle;
mod zugpanel_info;

use std::time::Duration;

use tiny_skia::{Pixmap, Rect};
use zugpanel_data::{HistoryRequest, Reading};

use crate::error_screen::{fit_lines, wrap_text};
use crate::{TextRenderer, Theme, Tile};

pub(crate) use climate::{Button, button_at as target_button_at};
pub use clock::ClockInfo;
pub use graph::{GraphOptions, History, Scale};
pub use hardware::HardwareInfo;
pub use log::LINES_SHOWN as LOG_LINES_SHOWN;
pub use network::NetworkInfo;
pub use screen_info::ScreenInfo;
pub use system::SystemInfo;
pub use zugpanel_info::PanelInfo;

// layout of the text inside a tile
const TILE_PADDING: f32 = 32.0;
const VALUE_TOP_OFFSET: f32 = 120.0;

const LABEL_FONT_SIZE: f32 = 32.0;
const VALUE_FONT_SIZE: f32 = 96.0;
const ERROR_FONT_SIZE: f32 = 24.0;
const ERROR_LINE_HEIGHT: f32 = 30.0;
// a long value is shrunk to fit its tile, but never smaller than this
const SMALLEST_VALUE_FONT_SIZE: f32 = 32.0;

// how many values a queried history asks for across the whole graph
const HISTORY_POINTS: u32 = 150;

/// How a tile shows its data
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Widget {
    /// The current value as big text
    Value,
    /// The current value as text with a line of recent values below it
    LineGraph(GraphOptions),
    /// An on and off switch, tapping it flips the light or switch it controls
    Toggle,
    /// A lock, its state as the word Locked or Unlocked, tapping it locks or unlocks the door it controls
    Lock,
    /// A thermostat, its temperature and target, with buttons that change the target
    Climate,
    /// A dimmable light, its brightness in percent, with buttons that change it by a step
    Dimmer,
    /// A widget with info about zugpanel itself, like its build and how long it has run
    ZugpanelInfo,
    System,
    /// A network widget with the address of the panel, its gateway and its name server
    Network,
    /// A log widget with the most recent problems of the panel, it is as wide as the screen
    Log,
    /// A hardware widget with the board, its cpu and how fast it runs
    Hardware,
    /// A title and a text that does not change, it is as wide as the screen
    Text,
    /// A button that blacks out the screen, the next tap anywhere wakes it
    Sleep,
    /// A button that sends the microphone to another panel for as long as a finger is held on it
    Intercom,
    /// A button that buzzes another panel for as long as a finger is held on it
    Buzz,
    /// A screen widget with its size, its pixels, its backlight and the tiles it shows
    ScreenInfo,
    /// The time of day as HH:MM, on the clock and in the time zone of the machine
    Clock,
    /// The latest notices of a notification server, a row for each, it takes the rest of the page
    Events,
}

impl Widget {
    /// The history this widget needs loaded from its source, `None` if it needs none
    pub fn history_request(&self) -> Option<HistoryRequest> {
        let Widget::LineGraph(options) = self else {
            return None;
        };
        if options.history != History::Query {
            return None;
        }

        // one value per step, but never closer than a second
        let step = (options.range / HISTORY_POINTS).max(Duration::from_secs(1));

        Some(HistoryRequest {
            range: options.range,
            step,
        })
    }
}

/// Draws the tile's widget inside `rect`
pub(crate) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) -> Option<()> {
    match tile.widget {
        Widget::Value => {
            draw_value(
                pixmap,
                theme,
                text_renderer,
                rect,
                &tile.label,
                tile.latest.as_ref(),
            );
            Some(())
        }
        Widget::LineGraph(options) => {
            graph::draw(pixmap, theme, text_renderer, rect, tile, &options)
        }
        Widget::Toggle => toggle::draw(pixmap, theme, text_renderer, rect, tile),
        Widget::Lock => lock::draw(pixmap, theme, text_renderer, rect, tile),
        Widget::Climate => climate::draw(pixmap, theme, text_renderer, rect, tile),
        Widget::Dimmer => dimmer::draw(pixmap, theme, text_renderer, rect, tile),
        Widget::ZugpanelInfo => {
            zugpanel_info::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
        Widget::System => {
            system::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
        Widget::Network => {
            network::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
        Widget::Log => {
            log::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
        Widget::Hardware => {
            hardware::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
        Widget::Text => {
            text::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
        Widget::Sleep => {
            sleep::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
        Widget::Intercom | Widget::Buzz => {
            intercom::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
        Widget::ScreenInfo => {
            screen_info::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
        Widget::Clock => {
            clock::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
        Widget::Events => {
            events::draw(pixmap, theme, text_renderer, rect, tile);
            Some(())
        }
    }
}

fn draw_value(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    label: &str,
    latest: Option<&Result<Reading, String>>,
) {
    // an error keeps the name of its tile, so it can be told from the others
    let (label_text, value_text, value_font_size) = match latest {
        None => (String::new(), String::from("..."), VALUE_FONT_SIZE),
        Some(Ok(reading)) => (reading.label.clone(), reading.value_text(), VALUE_FONT_SIZE),
        Some(Err(message)) if label.is_empty() => (
            String::from("Unavailable"),
            message.clone(),
            ERROR_FONT_SIZE,
        ),
        Some(Err(message)) => (label.to_string(), message.clone(), ERROR_FONT_SIZE),
    };

    let text_left = rect.left() + TILE_PADDING;
    let label_top = rect.top() + TILE_PADDING;
    let value_top = label_top + VALUE_TOP_OFFSET;
    let room_for_text = rect.width() - 2.0 * TILE_PADDING;

    text_renderer.draw(
        pixmap,
        &label_text,
        text_left,
        label_top,
        LABEL_FONT_SIZE,
        theme.text,
    );

    // an error message is broken into lines, a value shrinks when it is too wide for the tile
    if matches!(latest, Some(Err(_))) {
        let room_for_lines = error_lines_that_fit(rect.height());
        let lines = wrap_text(text_renderer, &value_text, ERROR_FONT_SIZE, room_for_text);

        let mut line_top = value_top;
        for line in fit_lines(lines, room_for_lines) {
            text_renderer.draw(
                pixmap,
                &line,
                text_left,
                line_top,
                ERROR_FONT_SIZE,
                theme.text,
            );
            line_top += ERROR_LINE_HEIGHT;
        }
        return;
    }

    let value_font_size = fit_font_size(text_renderer, &value_text, room_for_text, value_font_size);
    text_renderer.draw(
        pixmap,
        &value_text,
        text_left,
        value_top,
        value_font_size,
        theme.text,
    );
}

// How many lines of an error message go in a tile of this height, at least one
fn error_lines_that_fit(tile_height: f32) -> usize {
    let room = tile_height - TILE_PADDING - VALUE_TOP_OFFSET - TILE_PADDING;

    ((room / ERROR_LINE_HEIGHT).floor() as usize).max(1)
}

// The largest font size up to `wanted` where the text is no wider than `max_width`
// Not smaller than SMALLEST_VALUE_FONT_SIZE, so a very long text can still run past the tile
fn fit_font_size(text_renderer: &mut TextRenderer, text: &str, max_width: f32, wanted: f32) -> f32 {
    let width_at_wanted = text_renderer.measure(text, wanted);
    if width_at_wanted <= max_width {
        return wanted;
    }

    // text is as wide as its font size, so shrinking it by the ratio makes it fit
    let shrunk = (wanted * max_width / width_at_wanted).floor();
    shrunk.max(SMALLEST_VALUE_FONT_SIZE)
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const TILE_TEXT_WIDTH: f32 = 440.0 - 2.0 * TILE_PADDING;

    #[test]
    fn a_text_that_fits_keeps_the_wanted_size() {
        let mut text_renderer = TextRenderer::new();

        let size = fit_font_size(&mut text_renderer, "21.5 C", TILE_TEXT_WIDTH, 96.0);

        assert_eq!(size, 96.0);
    }

    #[test]
    fn a_text_that_is_too_wide_is_shrunk_until_it_fits() {
        let mut text_renderer = TextRenderer::new();
        let text = "0.0 gal/min";
        assert!(text_renderer.measure(text, 96.0) > TILE_TEXT_WIDTH);

        let size = fit_font_size(&mut text_renderer, text, TILE_TEXT_WIDTH, 96.0);

        assert!(size < 96.0);
        assert!(text_renderer.measure(text, size) <= TILE_TEXT_WIDTH);
    }

    #[test]
    fn a_shrunk_text_is_not_much_smaller_than_it_has_to_be() {
        let mut text_renderer = TextRenderer::new();
        let text = "0.0 gal/min";

        let size = fit_font_size(&mut text_renderer, text, TILE_TEXT_WIDTH, 96.0);

        // one size bigger would be too wide, give or take a pixel of rounding
        assert!(text_renderer.measure(text, size + 2.0) > TILE_TEXT_WIDTH);
    }

    // The last row at or below `from_row` that has something drawn on it, in a pixmap that started empty
    fn lowest_drawn_row(pixmap: &Pixmap, from_row: u32) -> Option<u32> {
        (from_row..pixmap.height()).rev().find(|row| {
            (0..pixmap.width()).any(|column| {
                pixmap
                    .pixel(column, *row)
                    .is_some_and(|pixel| pixel.alpha() > 0)
            })
        })
    }

    fn widest_drawn_column(pixmap: &Pixmap) -> Option<u32> {
        (0..pixmap.width()).rev().find(|column| {
            (0..pixmap.height()).any(|row| {
                pixmap
                    .pixel(*column, row)
                    .is_some_and(|pixel| pixel.alpha() > 0)
            })
        })
    }

    // a tile with this label that shows this error, drawn on its own
    fn labelled_tile_with_error(label: &str, message: &str) -> Result<Pixmap, String> {
        let mut pixmap = Pixmap::new(440, 300).ok_or("no pixmap")?;
        let rect = Rect::from_xywh(0.0, 0.0, 440.0, 300.0).ok_or("no rect")?;
        let latest = Err(String::from(message));

        draw_value(
            &mut pixmap,
            &Theme::dark(),
            &mut TextRenderer::new(),
            rect,
            label,
            Some(&latest),
        );
        Ok(pixmap)
    }

    fn tile_with_error(message: &str) -> Result<Pixmap, String> {
        labelled_tile_with_error("", message)
    }

    // the pixels of the rows of the title, as they were drawn
    fn title_rows(pixmap: &Pixmap) -> Vec<u8> {
        let row_bytes = pixmap.width() as usize * 4;
        let first = TILE_PADDING as usize * row_bytes;
        let last = (TILE_PADDING + LABEL_FONT_SIZE) as usize * row_bytes;

        pixmap.data()[first..last].to_vec()
    }

    #[test]
    fn an_error_shows_the_label_of_its_tile_as_the_title() -> Result<(), String> {
        let unnamed = tile_with_error("home assistant has no entity")?;
        let named = labelled_tile_with_error("Garage light", "home assistant has no entity")?;
        let other = labelled_tile_with_error("Porch light", "home assistant has no entity")?;

        assert_ne!(title_rows(&named), title_rows(&unnamed));
        assert_ne!(title_rows(&named), title_rows(&other));
        Ok(())
    }

    #[test]
    fn an_error_of_a_tile_with_no_label_has_the_title_unavailable() -> Result<(), String> {
        let unnamed = tile_with_error("home assistant has no entity")?;
        let called_unavailable =
            labelled_tile_with_error("Unavailable", "home assistant has no entity")?;

        assert_eq!(title_rows(&unnamed), title_rows(&called_unavailable));
        Ok(())
    }

    const FIRST_MESSAGE_ROW: u32 = (TILE_PADDING + VALUE_TOP_OFFSET) as u32;

    #[test]
    fn a_short_error_is_on_one_line() -> Result<(), String> {
        let pixmap = tile_with_error("home assistant request failed")?;

        let lowest = lowest_drawn_row(&pixmap, FIRST_MESSAGE_ROW).ok_or("nothing drawn")?;

        assert!(lowest < FIRST_MESSAGE_ROW + ERROR_LINE_HEIGHT as u32);
        Ok(())
    }

    #[test]
    fn a_long_error_goes_on_to_a_second_line() -> Result<(), String> {
        let pixmap =
            tile_with_error("home assistant request failed: http status: 404 for the entity")?;

        let lowest = lowest_drawn_row(&pixmap, FIRST_MESSAGE_ROW).ok_or("nothing drawn")?;

        assert!(lowest >= FIRST_MESSAGE_ROW + ERROR_LINE_HEIGHT as u32);
        Ok(())
    }

    #[test]
    fn a_long_error_stays_inside_the_padding_of_the_tile() -> Result<(), String> {
        let pixmap =
            tile_with_error("home assistant request failed: http status: 404 for the entity")?;

        let widest = widest_drawn_column(&pixmap).ok_or("nothing drawn")?;

        assert!(widest <= (440.0 - TILE_PADDING) as u32);
        Ok(())
    }

    #[test]
    fn an_error_too_long_for_the_tile_is_cut_above_its_bottom_padding() -> Result<(), String> {
        let message = "a very long message ".repeat(40);
        let pixmap = tile_with_error(&message)?;

        let lowest = lowest_drawn_row(&pixmap, FIRST_MESSAGE_ROW).ok_or("nothing drawn")?;

        assert!(lowest < (300.0 - TILE_PADDING) as u32);
        Ok(())
    }

    #[test]
    fn a_very_long_text_stops_shrinking_at_the_smallest_size() {
        let mut text_renderer = TextRenderer::new();
        let text = "0.0 gallons per minute per square foot per second";

        let size = fit_font_size(&mut text_renderer, text, TILE_TEXT_WIDTH, 96.0);

        assert_eq!(size, SMALLEST_VALUE_FONT_SIZE);
    }
}
