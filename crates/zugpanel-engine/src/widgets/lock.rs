use tiny_skia::{Pixmap, Rect};

use super::toggle::{SWITCH_HEIGHT, SWITCH_TOP_OFFSET, SWITCH_WIDTH, draw_spinner, draw_switch};
use super::{LABEL_FONT_SIZE, TILE_PADDING, draw_value};
use crate::{TOGGLE_ON_THRESHOLD, TextRenderer, Theme, Tile};

// the two words go under the two ends of the switch
const UNLOCKED_WORD: &str = "Unlocked";
const LOCKED_WORD: &str = "Locked";
const WORD_FONT_SIZE: f32 = 28.0;
// a tile that is very narrow shrinks the words, but never below this
const SMALLEST_WORD_FONT_SIZE: f32 = 16.0;
const WORD_TOP_GAP: f32 = 12.0;
// the least room between the two words
const WORDS_MIN_GAP: f32 = 16.0;

// the switch is as wide as the tile, up to this
const SWITCH_WIDEST: f32 = 2.0 * SWITCH_WIDTH;

// the spinner shown in place of the words while the lock waits for the source
const SPINNER_TOP_GAP: f32 = 24.0;

/// Draws the label with a switch, the knob at the right end for a locked lock and at the left end for an unlocked one
/// The words Unlocked and Locked are under the two ends, the one that is true is bright, an unlocked lock is in the color of an active switch
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) -> Option<()> {
    // before the first answer, or when the source fails, show the same thing as the value widget
    let Some(Ok(reading)) = &tile.latest else {
        draw_value(
            pixmap,
            theme,
            text_renderer,
            rect,
            &tile.label,
            tile.latest.as_ref(),
        );
        return Some(());
    };

    let is_locked = reading.value >= TOGGLE_ON_THRESHOLD;
    let text_left = rect.left() + TILE_PADDING;
    let room = rect.width() - 2.0 * TILE_PADDING;

    text_renderer.draw(
        pixmap,
        &reading.label,
        text_left,
        rect.top() + TILE_PADDING,
        LABEL_FONT_SIZE,
        theme.text,
    );

    let switch_top = rect.top() + SWITCH_TOP_OFFSET;
    let track = Rect::from_xywh(
        text_left,
        switch_top,
        room.min(SWITCH_WIDEST),
        SWITCH_HEIGHT,
    )?;
    // a locked lock is calm, an unlocked one stands out
    let track_color = if is_locked {
        theme.toggle_off
    } else {
        theme.toggle_on
    };
    draw_switch(pixmap, theme, track, track_color, is_locked)?;

    let words_top = switch_top + SWITCH_HEIGHT + WORD_TOP_GAP;

    // while waiting the switch stays where it was, and the spinner takes the place of the words
    if let Some(started) = tile.toggle_started {
        let spinner_center_x = track.left() + track.width() / 2.0;
        let spinner_center_y = words_top + SPINNER_TOP_GAP;
        draw_spinner(
            pixmap,
            theme.text,
            spinner_center_x,
            spinner_center_y,
            started.elapsed(),
        );
        return Some(());
    }

    let font_size = word_font_size(text_renderer, track.width());
    let unlocked_color = if is_locked {
        theme.text_muted
    } else {
        theme.toggle_on
    };
    let locked_color = if is_locked {
        theme.text
    } else {
        theme.text_muted
    };

    text_renderer.draw(
        pixmap,
        UNLOCKED_WORD,
        track.left(),
        words_top,
        font_size,
        unlocked_color,
    );
    let locked_width = text_renderer.measure(LOCKED_WORD, font_size);
    text_renderer.draw(
        pixmap,
        LOCKED_WORD,
        track.right() - locked_width,
        words_top,
        font_size,
        locked_color,
    );

    Some(())
}

// The largest font size up to WORD_FONT_SIZE where both words fit side by side in `room`
// Not smaller than SMALLEST_WORD_FONT_SIZE
fn word_font_size(text_renderer: &mut TextRenderer, room: f32) -> f32 {
    let unlocked_width = text_renderer.measure(UNLOCKED_WORD, WORD_FONT_SIZE);
    let locked_width = text_renderer.measure(LOCKED_WORD, WORD_FONT_SIZE);
    let width_at_wanted = unlocked_width + locked_width + WORDS_MIN_GAP;
    if width_at_wanted <= room {
        return WORD_FONT_SIZE;
    }

    // text is as wide as its font size, so shrinking it by the ratio makes it fit
    let shrunk = (WORD_FONT_SIZE * room / width_at_wanted).floor();
    shrunk.max(SMALLEST_WORD_FONT_SIZE)
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn widths_at(text_renderer: &mut TextRenderer, font_size: f32) -> f32 {
        text_renderer.measure(UNLOCKED_WORD, font_size)
            + text_renderer.measure(LOCKED_WORD, font_size)
            + WORDS_MIN_GAP
    }

    #[test]
    fn the_words_keep_their_size_when_there_is_room() {
        let mut text_renderer = TextRenderer::new();

        assert_eq!(word_font_size(&mut text_renderer, 1000.0), WORD_FONT_SIZE);
    }

    #[test]
    fn the_words_shrink_to_fit_a_narrow_switch() {
        let mut text_renderer = TextRenderer::new();
        let room = widths_at(&mut text_renderer, WORD_FONT_SIZE) - 20.0;

        let font_size = word_font_size(&mut text_renderer, room);

        assert!(font_size < WORD_FONT_SIZE);
        assert!(widths_at(&mut text_renderer, font_size) <= room);
    }

    #[test]
    fn the_words_are_never_smaller_than_the_smallest_size() {
        let mut text_renderer = TextRenderer::new();

        assert_eq!(
            word_font_size(&mut text_renderer, 10.0),
            SMALLEST_WORD_FONT_SIZE
        );
    }
}
