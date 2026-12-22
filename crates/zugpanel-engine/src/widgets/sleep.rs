use tiny_skia::{Pixmap, Rect};

use super::fit::fit_text;
use super::{LABEL_FONT_SIZE, TILE_PADDING, VALUE_TOP_OFFSET};
use crate::{TextRenderer, Theme, Tile};

const HINT_FONT_SIZE: f32 = 48.0;
const NOTE_FONT_SIZE: f32 = 24.0;
const NOTE_TOP_OFFSET: f32 = 192.0;
const NOTE_LINE_HEIGHT: f32 = 32.0;

// what the screen does, an HDMI monitor is only blanked, only some DSI screens turn their backlight off
const NOTE_LINES: [&str; 2] = ["Blanks the screen", "Backlight off: some DSI displays"];

/// Draws the title of the tile and what a tap does
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) {
    let text_left = rect.left() + TILE_PADDING;
    let room_for_text = rect.width() - 2.0 * TILE_PADDING;

    let title = fit_text(text_renderer, &tile.label, LABEL_FONT_SIZE, room_for_text);
    let top = rect.top() + TILE_PADDING;
    text_renderer.draw(pixmap, &title, text_left, top, LABEL_FONT_SIZE, theme.text);

    let hint = fit_text(text_renderer, "Tap to sleep", HINT_FONT_SIZE, room_for_text);
    text_renderer.draw(
        pixmap,
        &hint,
        text_left,
        top + VALUE_TOP_OFFSET,
        HINT_FONT_SIZE,
        theme.text_muted,
    );

    for (line_index, line) in NOTE_LINES.iter().enumerate() {
        let note = fit_text(text_renderer, line, NOTE_FONT_SIZE, room_for_text);
        text_renderer.draw(
            pixmap,
            &note,
            text_left,
            top + NOTE_TOP_OFFSET + line_index as f32 * NOTE_LINE_HEIGHT,
            NOTE_FONT_SIZE,
            theme.text_muted,
        );
    }
}
