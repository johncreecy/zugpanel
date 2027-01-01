use jiff::Timestamp;
use jiff::tz::TimeZone;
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
    /// The time zone is the one of the system, the TZ variable or else /etc/localtime
    /// it is looked up again every few minutes, so a change of time zone shows up within that time
    pub fn now() -> Self {
        Self::at(Timestamp::now(), TimeZone::system())
    }

    // The time of day at this moment in this time zone, tests pass a moment and a zone of their own
    fn at(moment: Timestamp, time_zone: TimeZone) -> Self {
        let local = moment.to_zoned_datetime(time_zone);

        Self {
            hour: local.hour() as u8,
            minute: local.minute() as u8,
        }
    }
}

/// Draws the label of the tile with the time of day below it, like 15:30 or 3:30 PM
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
    let time_text = time_text(tile.clock_info, tile.twelve_hour_clock);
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

// The time as text, on a 24 hour clock with two digits each, like "09:05" or "23:59"
// or on a 12 hour clock, like "9:05 AM" or "11:59 PM", where midnight is 12:00 AM and noon is 12:00 PM
fn time_text(clock_info: ClockInfo, twelve_hour_clock: bool) -> String {
    if !twelve_hour_clock {
        return format!("{:02}:{:02}", clock_info.hour, clock_info.minute);
    }

    let hour_on_the_clock_face = match clock_info.hour % 12 {
        0 => 12,
        hour => hour,
    };
    let morning_or_afternoon = half_of_the_day(clock_info.hour);

    format!(
        "{hour_on_the_clock_face}:{:02} {morning_or_afternoon}",
        clock_info.minute
    )
}

fn half_of_the_day(hour: u8) -> &'static str {
    if hour < 12 { "AM" } else { "PM" }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_is_all_zeros() {
        assert_eq!(time_text(ClockInfo { hour: 0, minute: 0 }, false), "00:00");
    }

    #[test]
    fn a_single_digit_hour_and_minute_get_a_zero_in_front() {
        assert_eq!(time_text(ClockInfo { hour: 9, minute: 5 }, false), "09:05");
    }

    #[test]
    fn the_afternoon_is_shown_on_a_24_hour_clock() {
        assert_eq!(
            time_text(
                ClockInfo {
                    hour: 15,
                    minute: 30
                },
                false
            ),
            "15:30"
        );
        assert_eq!(
            time_text(
                ClockInfo {
                    hour: 23,
                    minute: 59
                },
                false
            ),
            "23:59"
        );
    }

    #[test]
    fn a_clock_nobody_has_set_shows_midnight() {
        assert_eq!(time_text(ClockInfo::default(), false), "00:00");
    }

    #[test]
    fn the_hours_before_noon_are_am() {
        for hour in 0..12 {
            assert_eq!(half_of_the_day(hour), "AM", "hour {hour}");
        }
    }

    #[test]
    fn noon_and_the_hours_after_it_are_pm() {
        for hour in 12..24 {
            assert_eq!(half_of_the_day(hour), "PM", "hour {hour}");
        }
    }

    // the time text of an hour and minute on a 12 hour clock
    fn twelve_hour(hour: u8, minute: u8) -> String {
        time_text(ClockInfo { hour, minute }, true)
    }

    #[test]
    fn midnight_is_12_am_and_noon_is_12_pm_on_a_12_hour_clock() {
        assert_eq!(twelve_hour(0, 0), "12:00 AM");
        assert_eq!(twelve_hour(12, 0), "12:00 PM");
    }

    #[test]
    fn the_minutes_after_midnight_and_noon_keep_the_12() {
        assert_eq!(twelve_hour(0, 5), "12:05 AM");
        assert_eq!(twelve_hour(12, 59), "12:59 PM");
    }

    #[test]
    fn the_morning_hours_are_am_with_no_zero_in_front() {
        assert_eq!(twelve_hour(1, 0), "1:00 AM");
        assert_eq!(twelve_hour(9, 5), "9:05 AM");
        assert_eq!(twelve_hour(11, 59), "11:59 AM");
    }

    #[test]
    fn the_afternoon_hours_are_pm_from_1_to_11() {
        assert_eq!(twelve_hour(13, 0), "1:00 PM");
        assert_eq!(twelve_hour(15, 30), "3:30 PM");
        assert_eq!(twelve_hour(23, 59), "11:59 PM");
    }

    #[test]
    fn every_hour_of_the_day_has_the_right_hour_and_half_of_the_day() {
        for hour in 0..24u8 {
            let text = twelve_hour(hour, 7);
            let (time, half) = text.split_once(' ').unwrap_or(("", ""));
            let shown_hour: u8 = time
                .split(':')
                .next()
                .and_then(|hour| hour.parse().ok())
                .unwrap_or(0);

            assert!((1..=12).contains(&shown_hour), "{hour}: {text}");
            assert_eq!(half, if hour < 12 { "AM" } else { "PM" }, "{hour}: {text}");
            assert_eq!(shown_hour % 12, hour % 12, "{hour}: {text}");
            assert!(time.ends_with(":07"), "{hour}: {text}");
        }
    }

    #[test]
    fn a_24_hour_clock_is_the_same_as_before() {
        assert_eq!(time_text(ClockInfo { hour: 0, minute: 7 }, false), "00:07");
        assert_eq!(
            time_text(
                ClockInfo {
                    hour: 12,
                    minute: 0
                },
                false
            ),
            "12:00"
        );
        assert_eq!(
            time_text(
                ClockInfo {
                    hour: 18,
                    minute: 45
                },
                false
            ),
            "18:45"
        );
    }

    #[test]
    fn the_time_now_is_a_time_of_day() {
        let now = ClockInfo::now();

        assert!(now.hour < 24, "the hour is {}", now.hour);
        assert!(now.minute < 60, "the minute is {}", now.minute);
    }

    // 2026-12-23 19:16:00 UTC
    const A_MOMENT_IN_SECONDS: i64 = 1_798_053_360;

    // a time zone that is this many hours from UTC, with no time zone files needed
    fn zone_hours_from_utc(hours: i32) -> Result<TimeZone, jiff::Error> {
        Ok(jiff::tz::Offset::from_seconds(hours * 3_600)?.to_time_zone())
    }

    #[test]
    fn a_moment_is_shown_in_the_time_zone_it_is_given() -> Result<(), jiff::Error> {
        let moment = Timestamp::from_second(A_MOMENT_IN_SECONDS)?;

        let utc = ClockInfo::at(moment, zone_hours_from_utc(0)?);

        assert_eq!(
            utc,
            ClockInfo {
                hour: 19,
                minute: 16
            }
        );
        Ok(())
    }

    #[test]
    fn eastern_standard_time_is_five_hours_behind_utc() -> Result<(), jiff::Error> {
        let moment = Timestamp::from_second(A_MOMENT_IN_SECONDS)?;

        let est = ClockInfo::at(moment, zone_hours_from_utc(-5)?);

        assert_eq!(
            est,
            ClockInfo {
                hour: 14,
                minute: 16
            }
        );
        Ok(())
    }

    #[test]
    fn a_time_zone_ahead_of_utc_can_be_on_the_next_day() -> Result<(), jiff::Error> {
        let moment = Timestamp::from_second(A_MOMENT_IN_SECONDS)?;

        // Tokyo, nine hours ahead, is 04:16 on the morning after
        let tokyo = ClockInfo::at(moment, zone_hours_from_utc(9)?);

        assert_eq!(
            tokyo,
            ClockInfo {
                hour: 4,
                minute: 16
            }
        );
        Ok(())
    }

    #[test]
    fn the_widest_time_fits_the_text_room_of_a_tile() {
        let mut text_renderer = TextRenderer::new();
        // a tile is 440 wide, less the padding on both sides
        let room = 440.0 - 2.0 * TILE_PADDING;

        // digits can differ in width, so every hour and minute is measured
        let widest = (0..24)
            .flat_map(|hour| (0..60).map(move |minute| ClockInfo { hour, minute }))
            .map(|clock_info| text_renderer.measure(&time_text(clock_info, false), VALUE_FONT_SIZE))
            .fold(0.0_f32, f32::max);

        assert!(
            widest <= room,
            "the widest time is {widest} wide, room is {room}"
        );
    }

    #[test]
    fn the_widest_12_hour_time_fits_the_text_room_of_a_tile_at_a_readable_size() {
        let mut text_renderer = TextRenderer::new();
        let room = 440.0 - 2.0 * TILE_PADDING;

        // "12:59 PM" is longer than "23:59", so the text may be drawn smaller, but not much smaller
        let widest_text = (0..24)
            .flat_map(|hour| (0..60).map(move |minute| ClockInfo { hour, minute }))
            .map(|clock_info| time_text(clock_info, true))
            .max_by(|first, second| {
                text_renderer
                    .measure(first, VALUE_FONT_SIZE)
                    .total_cmp(&text_renderer.measure(second, VALUE_FONT_SIZE))
            })
            .unwrap_or_default();
        let size = fit_font_size(&mut text_renderer, &widest_text, room, VALUE_FONT_SIZE);

        assert!(
            text_renderer.measure(&widest_text, size) <= room + 0.5,
            "{widest_text} at {size} does not fit {room}"
        );
        assert!(
            size >= VALUE_FONT_SIZE * 0.6,
            "{widest_text} is drawn at {size} of {VALUE_FONT_SIZE}"
        );
    }
}
