use std::time::Duration;

use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect};

use super::{LABEL_FONT_SIZE, TILE_PADDING, draw_value};
use crate::{TOGGLE_ON_THRESHOLD, TextRenderer, Theme, Tile, rounded_rect};

// the switch, measured from the top left of the tile's padding
pub(super) const SWITCH_TOP_OFFSET: f32 = 130.0;
pub(super) const SWITCH_WIDTH: f32 = 160.0;
pub(super) const SWITCH_HEIGHT: f32 = 80.0;
const KNOB_INSET: f32 = 8.0;

// the word next to the switch
const STATE_FONT_SIZE: f32 = 64.0;
const STATE_LEFT_GAP: f32 = 28.0;
const STATE_TOP_OFFSET: f32 = 8.0;

// the spinner shown in place of the word while the toggle waits for the source
const SPINNER_DOTS: usize = 8;
const SPINNER_RADIUS: f32 = 26.0;
const SPINNER_DOT_RADIUS: f32 = 5.0;
// the screen is redrawn every 200 milliseconds while it spins, so each frame moves it one dot
const SPINNER_STEP: Duration = Duration::from_millis(200);
const SPINNER_TAIL_ALPHA_LOSS: f32 = 0.11;

/// Draws the label with a switch that is on or off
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

    let is_on = reading.value >= TOGGLE_ON_THRESHOLD;
    let text_left = rect.left() + TILE_PADDING;

    text_renderer.draw(
        pixmap,
        &reading.label,
        text_left,
        rect.top() + TILE_PADDING,
        LABEL_FONT_SIZE,
        theme.text,
    );

    let switch_top = rect.top() + SWITCH_TOP_OFFSET;
    let track = Rect::from_xywh(text_left, switch_top, SWITCH_WIDTH, SWITCH_HEIGHT)?;
    let track_color = if is_on {
        theme.toggle_on
    } else {
        theme.toggle_off
    };
    // the knob sits at the right end when on and at the left end when off
    draw_switch(pixmap, theme, track, track_color, is_on)?;
    let knob_center_y = switch_top + SWITCH_HEIGHT / 2.0;

    // while waiting the switch stays where it was, and the spinner takes the place of the word
    if let Some(started) = tile.toggle_started {
        let spinner_center_x = track.right() + STATE_LEFT_GAP + SPINNER_RADIUS + SPINNER_DOT_RADIUS;
        draw_spinner(
            pixmap,
            theme.text,
            spinner_center_x,
            knob_center_y,
            started.elapsed(),
        );
        return Some(());
    }

    let state_text = if is_on { "On" } else { "Off" };
    text_renderer.draw(
        pixmap,
        state_text,
        track.right() + STATE_LEFT_GAP,
        switch_top - STATE_TOP_OFFSET,
        STATE_FONT_SIZE,
        theme.text,
    );

    Some(())
}

/// Draws a switch in `track`, with its knob at the right end when `knob_at_right` and at the left end when not
/// The track is `SWITCH_HEIGHT` tall
pub(super) fn draw_switch(
    pixmap: &mut Pixmap,
    theme: &Theme,
    track: Rect,
    track_color: Color,
    knob_at_right: bool,
) -> Option<()> {
    fill_path(
        pixmap,
        rounded_rect(track, SWITCH_HEIGHT / 2.0)?,
        track_color,
    );

    let knob_radius = SWITCH_HEIGHT / 2.0 - KNOB_INSET;
    let knob_center_x = if knob_at_right {
        track.right() - KNOB_INSET - knob_radius
    } else {
        track.left() + KNOB_INSET + knob_radius
    };
    let knob_center_y = track.top() + SWITCH_HEIGHT / 2.0;

    let mut knob_builder = PathBuilder::new();
    knob_builder.push_circle(knob_center_x, knob_center_y, knob_radius);
    fill_path(pixmap, knob_builder.finish()?, theme.text);

    Some(())
}

/// Which of the dots is the bright one, it moves one dot clockwise each step
fn spinner_head(elapsed: Duration) -> usize {
    let steps = elapsed.as_millis() / SPINNER_STEP.as_millis();
    (steps % SPINNER_DOTS as u128) as usize
}

/// How bright a dot is, 1 for the head and less for each dot behind it
fn dot_brightness(dot: usize, head: usize) -> f32 {
    let dots_behind_head = (head + SPINNER_DOTS - dot) % SPINNER_DOTS;
    1.0 - dots_behind_head as f32 * SPINNER_TAIL_ALPHA_LOSS
}

pub(super) fn draw_spinner(
    pixmap: &mut Pixmap,
    color: Color,
    center_x: f32,
    center_y: f32,
    elapsed: Duration,
) {
    let head = spinner_head(elapsed);

    for dot in 0..SPINNER_DOTS {
        // dot 0 is at the top, the others follow clockwise
        let angle = dot as f32 / SPINNER_DOTS as f32 * std::f32::consts::TAU;
        let dot_x = center_x + SPINNER_RADIUS * angle.sin();
        let dot_y = center_y - SPINNER_RADIUS * angle.cos();

        let mut dot_color = color;
        dot_color.set_alpha(dot_brightness(dot, head));

        let mut dot_builder = PathBuilder::new();
        dot_builder.push_circle(dot_x, dot_y, SPINNER_DOT_RADIUS);
        if let Some(path) = dot_builder.finish() {
            fill_path(pixmap, path, dot_color);
        }
    }
}

fn fill_path(pixmap: &mut Pixmap, path: tiny_skia::Path, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        crate::scale::transform(),
        None,
    );
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spinner_starts_at_the_top_dot() {
        assert_eq!(spinner_head(Duration::ZERO), 0);
    }

    #[test]
    fn the_spinner_moves_one_dot_each_step() {
        assert_eq!(spinner_head(SPINNER_STEP - Duration::from_millis(1)), 0);
        assert_eq!(spinner_head(SPINNER_STEP), 1);
        assert_eq!(spinner_head(SPINNER_STEP * 3 + SPINNER_STEP / 2), 3);
    }

    #[test]
    fn the_spinner_goes_around_and_starts_again() {
        let one_turn = SPINNER_STEP * SPINNER_DOTS as u32;

        assert_eq!(spinner_head(one_turn), 0);
        assert_eq!(spinner_head(one_turn + SPINNER_STEP * 2), 2);
    }

    #[test]
    fn the_head_is_the_brightest_dot() {
        assert_eq!(dot_brightness(3, 3), 1.0);
    }

    #[test]
    fn the_dots_behind_the_head_fade() {
        assert!(dot_brightness(2, 3) < dot_brightness(3, 3));
        assert!(dot_brightness(1, 3) < dot_brightness(2, 3));
    }

    #[test]
    fn the_tail_wraps_around_the_top() {
        // with the head at dot 1, dot 7 is two dots behind it
        assert!(dot_brightness(7, 1) < dot_brightness(0, 1));
        assert!(dot_brightness(7, 1) > 0.0);
    }

    #[test]
    fn no_dot_is_ever_invisible() {
        for head in 0..SPINNER_DOTS {
            for dot in 0..SPINNER_DOTS {
                assert!(dot_brightness(dot, head) > 0.0);
            }
        }
    }
}
