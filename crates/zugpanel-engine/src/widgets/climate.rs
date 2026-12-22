use tiny_skia::{Color, FillRule, Paint, Pixmap, Rect};

use super::{LABEL_FONT_SIZE, TILE_PADDING, draw_value, fit_font_size};
use crate::{TextRenderer, Theme, Tile, rounded_rect};
use zugpanel_data::Control;

// the current temperature, big, under the label
const TEMPERATURE_TOP_OFFSET: f32 = 64.0;
const TEMPERATURE_FONT_SIZE: f32 = 80.0;

// what the thermostat is doing, under the temperature
const MODE_TOP_OFFSET: f32 = 160.0;
const MODE_FONT_SIZE: f32 = 24.0;

// the row with the target and its two buttons
const BUTTON_ROW_TOP_OFFSET: f32 = 200.0;
pub(super) const BUTTON_SIZE: f32 = 84.0;
const BUTTON_CORNER_RADIUS: f32 = 20.0;
const TARGET_FONT_SIZE: f32 = 48.0;

// the sign on a button, a plus is two bars
const SIGN_LENGTH: f32 = 56.0;
const SIGN_THICKNESS: f32 = 12.0;

// a finger is wider than a button, so a tap just outside still counts
const TOUCH_MARGIN: f32 = 20.0;

/// One of the two buttons next to the target temperature
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Button {
    /// Lowers the target
    Minus,
    /// Raises the target
    Plus,
}

/// Where a button is drawn, inside the tile
pub(crate) fn button_area(tile_area: Rect, button: Button) -> Option<Rect> {
    let top = tile_area.top() + BUTTON_ROW_TOP_OFFSET;
    let left = match button {
        Button::Minus => tile_area.left() + TILE_PADDING,
        Button::Plus => tile_area.right() - TILE_PADDING - BUTTON_SIZE,
    };

    Rect::from_xywh(left, top, BUTTON_SIZE, BUTTON_SIZE)
}

/// The button a tap lands on, the buttons have room around them for a finger
pub(crate) fn button_at(tile_area: Rect, x: f32, y: f32) -> Option<Button> {
    for button in [Button::Minus, Button::Plus] {
        let area = button_area(tile_area, button)?;

        let near = x >= area.left() - TOUCH_MARGIN
            && x < area.right() + TOUCH_MARGIN
            && y >= area.top() - TOUCH_MARGIN
            && y < area.bottom() + TOUCH_MARGIN;
        if near {
            return Some(button);
        }
    }

    None
}

/// Draws the label, the temperature now, what the thermostat is doing and the target with its buttons
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) -> Option<()> {
    // before the first answer, or when the source fails, show the same thing as the value widget
    let (Some(Ok(reading)), true) = (&tile.latest, tile.is_climate()) else {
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
    let Some(control) = &reading.control else {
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

    let temperature = temperature_text(reading.value, reading.unit.as_deref());
    let temperature_size = fit_font_size(
        text_renderer,
        &temperature,
        text_width,
        TEMPERATURE_FONT_SIZE,
    );
    text_renderer.draw(
        pixmap,
        &temperature,
        text_left,
        rect.top() + TEMPERATURE_TOP_OFFSET,
        temperature_size,
        theme.text,
    );

    text_renderer.draw(
        pixmap,
        &mode_text(control),
        text_left,
        rect.top() + MODE_TOP_OFFSET,
        MODE_FONT_SIZE,
        theme.text_muted,
    );

    draw_target_row(pixmap, theme, text_renderer, rect, tile)
}

// The minus and the plus button, shared with the dimmer
pub(super) fn draw_buttons(
    pixmap: &mut Pixmap,
    theme: &Theme,
    rect: Rect,
    tile: &Tile,
) -> Option<()> {
    for button in [Button::Minus, Button::Plus] {
        let area = button_area(rect, button)?;

        // a button does nothing when there is no target, and when the target is at its limit
        let works = tile.button_works(button);
        let color = if tile.pressed_button == Some(button) {
            theme.toggle_off
        } else {
            theme.card_pressed
        };
        fill_rounded(pixmap, area, BUTTON_CORNER_RADIUS, color)?;

        let sign_color = if works { theme.text } else { theme.text_muted };
        draw_sign(pixmap, area, button, sign_color)?;
    }

    Some(())
}

// The row with the target between the two buttons
fn draw_target_row(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) -> Option<()> {
    let target = tile.displayed_target();

    draw_buttons(pixmap, theme, rect, tile)?;

    // the target sits between the buttons, a target that is still on its way is drawn in color
    let target_text = match target {
        Some(target) => format!("{target:.1}"),
        None => String::from("--"),
    };
    let target_color = if tile.has_unconfirmed_target() {
        theme.toggle_on
    } else if target.is_some() {
        theme.text
    } else {
        theme.text_muted
    };

    let minus = button_area(rect, Button::Minus)?;
    let plus = button_area(rect, Button::Plus)?;
    let space_between = plus.left() - minus.right();
    let target_width = text_renderer.measure(&target_text, TARGET_FONT_SIZE);
    let target_left = minus.right() + ((space_between - target_width) / 2.0).max(0.0);
    let target_top = minus.top() + (BUTTON_SIZE - TARGET_FONT_SIZE * 1.2) / 2.0;
    text_renderer.draw(
        pixmap,
        &target_text,
        target_left,
        target_top,
        TARGET_FONT_SIZE,
        target_color,
    );

    Some(())
}

// The temperature now, like 68.5 °F
fn temperature_text(value: f64, unit: Option<&str>) -> String {
    match unit {
        Some(unit) => format!("{value:.1} {unit}"),
        None => format!("{value:.1}"),
    }
}

// What the thermostat is set to do, and what it is doing, like heat and heating
fn mode_text(control: &Control) -> String {
    match &control.action {
        Some(action) if action != &control.mode && action != "off" => {
            format!("{} · {action}", control.mode)
        }
        _ => control.mode.clone(),
    }
}

// A plus or a minus made of bars, so it does not depend on the font having the signs
fn draw_sign(pixmap: &mut Pixmap, button_area: Rect, button: Button, color: Color) -> Option<()> {
    let center_x = button_area.left() + button_area.width() / 2.0;
    let center_y = button_area.top() + button_area.height() / 2.0;

    let flat = Rect::from_xywh(
        center_x - SIGN_LENGTH / 2.0,
        center_y - SIGN_THICKNESS / 2.0,
        SIGN_LENGTH,
        SIGN_THICKNESS,
    )?;
    fill_rect(pixmap, flat, color);

    if button == Button::Plus {
        let upright = Rect::from_xywh(
            center_x - SIGN_THICKNESS / 2.0,
            center_y - SIGN_LENGTH / 2.0,
            SIGN_THICKNESS,
            SIGN_LENGTH,
        )?;
        fill_rect(pixmap, upright, color);
    }

    Some(())
}

fn fill_rect(pixmap: &mut Pixmap, area: Rect, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    pixmap.fill_rect(area, &paint, crate::scale::transform(), None);
}

pub(super) fn fill_rounded(
    pixmap: &mut Pixmap,
    area: Rect,
    radius: f32,
    color: Color,
) -> Option<()> {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;

    let path = rounded_rect(area, radius)?;
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        crate::scale::transform(),
        None,
    );

    Some(())
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn tile_area() -> Rect {
        match Rect::from_xywh(32.0, 104.0, 440.0, 300.0) {
            Some(area) => area,
            None => panic!("not a rectangle"),
        }
    }

    fn control(mode: &str, action: Option<&str>) -> Control {
        Control {
            target: Some(70.0),
            mode: mode.to_string(),
            action: action.map(String::from),
            step: 1.0,
            min: 55.0,
            max: 85.0,
        }
    }

    #[test]
    fn the_buttons_are_at_the_two_ends_of_the_row_inside_the_tile() {
        let area = tile_area();

        let minus = button_area(area, Button::Minus);
        let plus = button_area(area, Button::Plus);

        assert_eq!(
            minus.map(|rect| rect.left()),
            Some(area.left() + TILE_PADDING)
        );
        assert_eq!(
            plus.map(|rect| rect.right()),
            Some(area.right() - TILE_PADDING)
        );
        assert_eq!(minus.map(|rect| rect.top()), plus.map(|rect| rect.top()));
        assert!(minus.is_some_and(|rect| rect.bottom() < area.bottom()));
    }

    #[test]
    fn a_tap_on_a_button_finds_it() {
        let area = tile_area();
        let (minus, plus) = match (
            button_area(area, Button::Minus),
            button_area(area, Button::Plus),
        ) {
            (Some(minus), Some(plus)) => (minus, plus),
            _ => panic!("no buttons"),
        };

        let in_minus = button_at(area, minus.left() + 10.0, minus.top() + 10.0);
        let in_plus = button_at(area, plus.left() + 10.0, plus.top() + 10.0);

        assert_eq!(in_minus, Some(Button::Minus));
        assert_eq!(in_plus, Some(Button::Plus));
    }

    #[test]
    fn a_tap_just_outside_a_button_still_finds_it() {
        let area = tile_area();
        let minus = match button_area(area, Button::Minus) {
            Some(minus) => minus,
            None => panic!("no button"),
        };

        let just_left = button_at(area, minus.left() - TOUCH_MARGIN + 1.0, minus.top() + 10.0);
        let too_far = button_at(area, minus.left() - TOUCH_MARGIN - 1.0, minus.top() + 10.0);

        assert_eq!(just_left, Some(Button::Minus));
        assert_eq!(too_far, None);
    }

    #[test]
    fn a_tap_between_the_buttons_finds_nothing() {
        let area = tile_area();

        let in_the_middle = button_at(area, area.left() + area.width() / 2.0, area.top() + 230.0);

        assert_eq!(in_the_middle, None);
    }

    #[test]
    fn a_tap_on_the_temperature_finds_nothing() {
        let area = tile_area();

        assert_eq!(
            button_at(area, area.left() + 60.0, area.top() + 100.0),
            None
        );
    }

    #[test]
    fn the_mode_is_shown_with_what_the_thermostat_is_doing() {
        assert_eq!(
            mode_text(&control("heat", Some("heating"))),
            "heat · heating"
        );
        assert_eq!(mode_text(&control("cool", Some("idle"))), "cool · idle");
    }

    #[test]
    fn the_mode_is_alone_when_there_is_nothing_to_add() {
        assert_eq!(mode_text(&control("heat", None)), "heat");
        assert_eq!(mode_text(&control("off", Some("off"))), "off");
        assert_eq!(mode_text(&control("heat", Some("heat"))), "heat");
    }

    #[test]
    fn the_temperature_has_one_decimal_and_the_unit() {
        assert_eq!(temperature_text(68.5, Some("°F")), "68.5 °F");
        assert_eq!(temperature_text(21.0, None), "21.0");
    }
}
