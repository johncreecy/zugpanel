use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

use super::{LABEL_FONT_SIZE, TILE_PADDING, draw_value};
use crate::{TOGGLE_ON_THRESHOLD, TextRenderer, Theme, Tile, rounded_rect};

// the switch, measured from the top left of the tile's padding
const SWITCH_TOP_OFFSET: f32 = 130.0;
const SWITCH_WIDTH: f32 = 160.0;
const SWITCH_HEIGHT: f32 = 80.0;
const KNOB_INSET: f32 = 8.0;

// the word next to the switch
const STATE_FONT_SIZE: f32 = 64.0;
const STATE_LEFT_GAP: f32 = 28.0;
const STATE_TOP_OFFSET: f32 = 8.0;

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
        draw_value(pixmap, theme, text_renderer, rect, tile.latest.as_ref());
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
    fill_path(
        pixmap,
        rounded_rect(track, SWITCH_HEIGHT / 2.0)?,
        track_color,
    );

    // the knob sits at the right end when on and at the left end when off
    let knob_radius = SWITCH_HEIGHT / 2.0 - KNOB_INSET;
    let knob_center_x = if is_on {
        track.right() - KNOB_INSET - knob_radius
    } else {
        track.left() + KNOB_INSET + knob_radius
    };
    let knob_center_y = switch_top + SWITCH_HEIGHT / 2.0;

    let mut knob_builder = PathBuilder::new();
    knob_builder.push_circle(knob_center_x, knob_center_y, knob_radius);
    fill_path(pixmap, knob_builder.finish()?, theme.text);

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

fn fill_path(pixmap: &mut Pixmap, path: tiny_skia::Path, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}
