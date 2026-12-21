use tiny_skia::{Pixmap, Rect};

use super::climate::{BUTTON_SIZE, Button, button_area, draw_buttons, fill_rounded};
use super::{LABEL_FONT_SIZE, TILE_PADDING, draw_value, fit_font_size};
use crate::{TextRenderer, Theme, Tile};

// the brightness, big, under the label
const LEVEL_TOP_OFFSET: f32 = 64.0;
const LEVEL_FONT_SIZE: f32 = 80.0;

// on or off, under the brightness
const STATE_TOP_OFFSET: f32 = 160.0;
const STATE_FONT_SIZE: f32 = 24.0;

// the bar between the buttons shows how bright the light is
const BAR_HEIGHT: f32 = 16.0;
const BAR_SIDE_GAP: f32 = 20.0;

/// Draws the label, the brightness as a number and a bar, and the two buttons that change it
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) -> Option<()> {
    // before the first answer, or when the source fails, show the same thing as the value widget
    let (Some(Ok(reading)), Some(level)) = (&tile.latest, tile.displayed_target()) else {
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

    let text_left = rect.left() + TILE_PADDING;
    let text_width = rect.width() - 2.0 * TILE_PADDING;

    text_renderer.draw(
        pixmap,
        &reading.label,
        text_left,
        rect.top() + TILE_PADDING - 4.0,
        LABEL_FONT_SIZE,
        theme.text,
    );

    // a level that is still on its way to the light is drawn in color
    let level_text = level_text(level);
    let level_size = fit_font_size(text_renderer, &level_text, text_width, LEVEL_FONT_SIZE);
    let level_color = if tile.has_unconfirmed_target() {
        theme.toggle_on
    } else {
        theme.text
    };
    text_renderer.draw(
        pixmap,
        &level_text,
        text_left,
        rect.top() + LEVEL_TOP_OFFSET,
        level_size,
        level_color,
    );

    text_renderer.draw(
        pixmap,
        state_text(level),
        text_left,
        rect.top() + STATE_TOP_OFFSET,
        STATE_FONT_SIZE,
        theme.text_muted,
    );

    draw_buttons(pixmap, theme, rect, tile)?;
    draw_level_bar(pixmap, theme, rect, level)
}

// The bar between the buttons, as full as the light is bright
fn draw_level_bar(pixmap: &mut Pixmap, theme: &Theme, rect: Rect, level: f64) -> Option<()> {
    let minus = button_area(rect, Button::Minus)?;
    let plus = button_area(rect, Button::Plus)?;

    let bar_left = minus.right() + BAR_SIDE_GAP;
    let bar_width = plus.left() - BAR_SIDE_GAP - bar_left;
    let bar_top = minus.top() + (BUTTON_SIZE - BAR_HEIGHT) / 2.0;

    let track = Rect::from_xywh(bar_left, bar_top, bar_width, BAR_HEIGHT)?;
    fill_rounded(pixmap, track, BAR_HEIGHT / 2.0, theme.card_pressed)?;

    let filled_width = bar_width * filled_part(level);
    // a bar shorter than its own height would not stay round
    if filled_width >= BAR_HEIGHT {
        let filled = Rect::from_xywh(bar_left, bar_top, filled_width, BAR_HEIGHT)?;
        fill_rounded(pixmap, filled, BAR_HEIGHT / 2.0, theme.toggle_on)?;
    }

    Some(())
}

// How much of the bar is full, from 0 to 1, for a brightness in percent
fn filled_part(level: f64) -> f32 {
    (level / 100.0).clamp(0.0, 1.0) as f32
}

// The brightness, like 70%
fn level_text(level: f64) -> String {
    format!("{}%", level.round())
}

// A light at 0 is off, and any other brightness is on
fn state_text(level: f64) -> &'static str {
    if level.round() <= 0.0 { "off" } else { "on" }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brightness_is_shown_in_whole_percent() {
        assert_eq!(level_text(70.0), "70%");
        assert_eq!(level_text(69.6), "70%");
        assert_eq!(level_text(0.0), "0%");
    }

    #[test]
    fn a_light_at_zero_is_off() {
        assert_eq!(state_text(0.0), "off");
        assert_eq!(state_text(0.4), "off");
        assert_eq!(state_text(1.0), "on");
        assert_eq!(state_text(100.0), "on");
    }

    #[test]
    fn the_bar_is_as_full_as_the_light_is_bright() {
        assert_eq!(filled_part(0.0), 0.0);
        assert_eq!(filled_part(50.0), 0.5);
        assert_eq!(filled_part(100.0), 1.0);
    }

    #[test]
    fn the_bar_never_goes_past_its_ends() {
        assert_eq!(filled_part(-20.0), 0.0);
        assert_eq!(filled_part(250.0), 1.0);
    }
}
