use tiny_skia::{Pixmap, Rect};

use super::Widget;
use super::fit::fit_text;
use super::{LABEL_FONT_SIZE, TILE_PADDING, VALUE_TOP_OFFSET};
use crate::{TextRenderer, Theme, Tile};

const STATE_FONT_SIZE: f32 = 48.0;

/// Draws the name of the tile and what it does, or what it is doing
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

    // what is being done is in the color of an on switch, the hint is quiet
    let buzzes = tile.widget == Widget::Buzz;
    let (words, color) = if tile.pressed {
        (
            if buzzes { "Buzzing..." } else { "Talking..." },
            theme.toggle_on,
        )
    } else if tile.receiving {
        ("Listening...", theme.toggle_on)
    } else {
        (
            if buzzes {
                "Hold to buzz"
            } else {
                "Hold to talk"
            },
            theme.text_muted,
        )
    };

    let state = fit_text(text_renderer, words, STATE_FONT_SIZE, room_for_text);
    text_renderer.draw(
        pixmap,
        &state,
        text_left,
        top + VALUE_TOP_OFFSET,
        STATE_FONT_SIZE,
        color,
    );
}
