use chrono::{Local, Timelike};
use tiny_skia::{Pixmap, Rect};

use super::{LABEL_FONT_SIZE, TILE_PADDING, VALUE_FONT_SIZE, VALUE_TOP_OFFSET, fit_font_size};
use crate::{TextRenderer, Theme, Tile};

/// What the clock widget shows, the main loop sets it before each frame
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClockInfo {
    /// The hour of the day from 0 to 23
    pub hour: u8,
    /// The minute of the hour from 0 to 59
    pub minute: u8,
}

impl ClockInfo {
    /// The time of day right now, on the clock of the machine and in its time zone
    pub fn now() -> Self {
        let now = Local::now();

        Self {
            hour: now.hour() as u8,
            minute: now.minute() as u8,
        }
    }
}

/// Draws the label of the tile with the time of day below it, like HH:MM
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) {
    let text_left = rect.left() + TILE_PADDING;
    let label_top = rect.top() + TILE_PADDING;
    let time_top = label_top + VALUE_TOP_OFFSET;
    let room_for_text = rect.width() - 2.0 * TILE_PADDING;

    text_renderer.draw(
        pixmap,
        &tile.label,
        text_left,
        label_top,
        LABEL_FONT_SIZE,
        theme.text,
    );

    // a narrow tile shows the time smaller, so it does not run out of the tile
    let time_text = time_text(tile.clock_info);
    let time_font_size = fit_font_size(text_renderer, &time_text, room_for_text, VALUE_FONT_SIZE);
    text_renderer.draw(
        pixmap,
        &time_text,
        text_left,
        time_top,
        time_font_size,
        theme.text,
    );
}

// The time as 24 hour clock text with two digits each, like "09:05" or "23:59"
fn time_text(clock_info: ClockInfo) -> String {
    format!("{:02}:{:02}", clock_info.hour, clock_info.minute)
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_is_all_zeros() {
        assert_eq!(time_text(ClockInfo { hour: 0, minute: 0 }), "00:00");
    }

    #[test]
    fn a_single_digit_hour_and_minute_get_a_zero_in_front() {
        assert_eq!(time_text(ClockInfo { hour: 9, minute: 5 }), "09:05");
    }

    #[test]
    fn the_afternoon_is_shown_on_a_24_hour_clock() {
        assert_eq!(
            time_text(ClockInfo {
                hour: 15,
                minute: 30
            }),
            "15:30"
        );
        assert_eq!(
            time_text(ClockInfo {
                hour: 23,
                minute: 59
            }),
            "23:59"
        );
    }

    #[test]
    fn a_clock_nobody_has_set_shows_midnight() {
        assert_eq!(time_text(ClockInfo::default()), "00:00");
    }

    #[test]
    fn the_time_now_is_a_time_of_day() {
        let now = ClockInfo::now();

        assert!(now.hour < 24, "the hour is {}", now.hour);
        assert!(now.minute < 60, "the minute is {}", now.minute);
    }

    #[test]
    fn the_widest_time_fits_the_text_room_of_a_tile() {
        let mut text_renderer = TextRenderer::new();
        // a tile is 440 wide, less the padding on both sides
        let room = 440.0 - 2.0 * TILE_PADDING;

        // digits can differ in width, so every hour and minute is measured
        let widest = (0..24)
            .flat_map(|hour| (0..60).map(move |minute| ClockInfo { hour, minute }))
            .map(|clock_info| text_renderer.measure(&time_text(clock_info), VALUE_FONT_SIZE))
            .fold(0.0_f32, f32::max);

        assert!(
            widest <= room,
            "the widest time is {widest} wide, room is {room}"
        );
    }
}
