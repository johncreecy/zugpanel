use tiny_skia::{Pixmap, Rect};

use super::fit::fit_text;
use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::{TextRenderer, Theme, Tile};

const NOT_KNOWN: &str = "n/a";

// the title of the tile
const TITLE: &str = "Screen info";

// the lines of text, the first line is this far below the top of the tile
const LINES_TOP_OFFSET: f32 = 80.0;
const LINE_FONT_SIZE: f32 = 28.0;
const LINE_HEIGHT: f32 = 36.0;

/// What the screen widget shows, the main loop fills it in before a frame
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenInfo {
    /// The size of the screen in pixels
    pub size: Option<(u32, u32)>,
    /// How many bits a pixel takes on the screen
    pub bits_per_pixel: Option<u32>,
    /// How bright the backlight is in percent, `None` for a screen without one that can be read
    pub brightness_percent: Option<u8>,
    /// How many columns and rows of tiles the screen shows
    pub grid: Option<(usize, usize)>,
    /// The device the panel draws on, like /dev/fb0
    pub device: Option<String>,
}

/// Draws a title with a line of text for each item
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) {
    let text_left = rect.left() + TILE_PADDING;
    let room_for_text = rect.width() - 2.0 * TILE_PADDING;

    text_renderer.draw(
        pixmap,
        TITLE,
        text_left,
        rect.top() + TILE_PADDING,
        LABEL_FONT_SIZE,
        theme.text,
    );

    let mut line_top = rect.top() + LINES_TOP_OFFSET;
    for line in lines(&tile.screen_info) {
        let line = fit_text(text_renderer, &line, LINE_FONT_SIZE, room_for_text);

        text_renderer.draw(
            pixmap,
            &line,
            text_left,
            line_top,
            LINE_FONT_SIZE,
            theme.text,
        );
        line_top += LINE_HEIGHT;
    }
}

// The text of the widget, one line for each item
fn lines(info: &ScreenInfo) -> Vec<String> {
    vec![
        format!(
            "size: {}",
            pair_text(
                info.size
                    .map(|(width, height)| (width as usize, height as usize)),
                "px"
            )
        ),
        format!(
            "depth: {}",
            info.bits_per_pixel
                .map_or(NOT_KNOWN.to_string(), |bits| format!("{bits} bit"))
        ),
        format!(
            "backlight: {}",
            info.brightness_percent
                .map_or(String::from("none"), |percent| format!("{percent}%"))
        ),
        format!("tiles: {}", pair_text(info.grid, "")),
        format!("device: {}", info.device.as_deref().unwrap_or(NOT_KNOWN)),
    ]
}

// Like "800 × 480 px", or "3 × 2" when there is no unit
fn pair_text(pair: Option<(usize, usize)>, unit: &str) -> String {
    match (pair, unit) {
        (None, _) => NOT_KNOWN.to_string(),
        (Some((first, second)), "") => format!("{first} × {second}"),
        (Some((first, second)), unit) => format!("{first} × {second} {unit}"),
    }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_that_tells_nothing_shows_not_known_and_no_backlight() {
        assert_eq!(
            lines(&ScreenInfo::default()),
            vec![
                "size: n/a",
                "depth: n/a",
                "backlight: none",
                "tiles: n/a",
                "device: n/a"
            ]
        );
    }

    #[test]
    fn each_item_has_its_own_line() {
        let info = ScreenInfo {
            size: Some((800, 480)),
            bits_per_pixel: Some(16),
            brightness_percent: Some(70),
            grid: Some((3, 2)),
            device: Some(String::from("/dev/fb0")),
        };

        assert_eq!(
            lines(&info),
            vec![
                "size: 800 × 480 px",
                "depth: 16 bit",
                "backlight: 70%",
                "tiles: 3 × 2",
                "device: /dev/fb0"
            ]
        );
    }
}
