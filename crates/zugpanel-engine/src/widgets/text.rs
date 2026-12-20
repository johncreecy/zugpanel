use tiny_skia::{Pixmap, Rect};

use super::fit::fit_text;
use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::error_screen::{fit_lines, wrap_text};
use crate::{TextRenderer, Theme, Tile};

// the lines of text, the first line is this far below the top of the tile
const LINES_TOP_OFFSET: f32 = 80.0;
const LINE_FONT_SIZE: f32 = 26.0;
const LINE_HEIGHT: f32 = 36.0;

/// Draws a title and a text that does not change, broken into lines that fit the tile
/// A text with more lines than the tile has room for ends with dots
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) {
    let text_left = rect.left() + TILE_PADDING;
    let room_for_text = rect.width() - 2.0 * TILE_PADDING;

    let title = fit_text(
        text_renderer,
        &tile.text_title,
        LABEL_FONT_SIZE,
        room_for_text,
    );
    text_renderer.draw(
        pixmap,
        &title,
        text_left,
        rect.top() + TILE_PADDING,
        LABEL_FONT_SIZE,
        theme.text,
    );

    let room_for_lines = lines_that_fit(rect.height());
    let lines = wrap_text(text_renderer, &tile.text, LINE_FONT_SIZE, room_for_text);

    let mut line_top = rect.top() + LINES_TOP_OFFSET;
    for line in fit_lines(lines, room_for_lines) {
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

// How many lines go in a tile of this height, at least one
fn lines_that_fit(tile_height: f32) -> usize {
    let room = tile_height - LINES_TOP_OFFSET - TILE_PADDING;

    ((room / LINE_HEIGHT).floor() as usize).max(1)
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_has_room_for_the_lines_below_its_title() {
        // 80 for the title, 32 under the last line, then 36 for each line
        assert_eq!(lines_that_fit(80.0 + 32.0 + 5.0 * 36.0), 5);
        assert_eq!(lines_that_fit(80.0 + 32.0 + 5.0 * 36.0 - 1.0), 4);
    }

    #[test]
    fn a_tile_too_small_for_a_line_still_has_one() {
        assert_eq!(lines_that_fit(10.0), 1);
    }
}
