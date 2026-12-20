use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tiny_skia::{Pixmap, Rect};

use super::fit::fit_text;
use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::{BUILD_ID, BUILD_TIME, TextRenderer, Theme, Tile};

// the title of the tile
const TITLE: &str = "Zugpanel info";

// the lines of text, the first line is this far below the top of the tile
const LINES_TOP_OFFSET: f32 = 80.0;
const LINE_FONT_SIZE: f32 = 22.0;
const LINE_HEIGHT: f32 = 36.0;

// what a line says when it does not know
const NOT_KNOWN: &str = "n/a";

const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 60 * SECONDS_PER_MINUTE;
const SECONDS_PER_DAY: u64 = 24 * SECONDS_PER_HOUR;

/// What the Zugpanel info widget shows, the main loop fills it in after each frame
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelInfo {
    /// The version the config file gives itself
    pub config_version: String,
    /// When the config file was last changed, `None` when that is not known
    pub config_modified: Option<SystemTime>,
    /// How long drawing the last frame took
    pub render_time: Duration,
    /// How long zugpanel has been running, a config reload does not start it over
    pub uptime: Duration,
}

/// Draws a title with a line of text for each number
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) {
    let text_left = rect.left() + TILE_PADDING;
    let room_for_text = rect.width() - 2.0 * TILE_PADDING;

    text_renderer.draw(
        pixmap,
        TITLE,
        text_left,
        rect.top() + TILE_PADDING,
        LABEL_FONT_SIZE,
        theme.text,
    );

    let mut line_top = rect.top() + LINES_TOP_OFFSET;
    for line in lines(&tile.panel_info) {
        // a line that is too long must not run out of the tile
        let line = fit_text(text_renderer, &line, LINE_FONT_SIZE, room_for_text);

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

// The text of the widget, one line for each number
fn lines(info: &PanelInfo) -> Vec<String> {
    lines_for_build(info, BUILD_ID, BUILD_TIME)
}

// Like lines, with the build passed in so tests do not depend on how this program was built
fn lines_for_build(info: &PanelInfo, build_id: &str, build_time: &str) -> Vec<String> {
    vec![
        format!("config: {}", config_version_text(&info.config_version)),
        format!("config date: {}", date_text(info.config_modified)),
        format!("build: {build_id}"),
        format!("build date: {build_time}"),
        format!("uptime: {}", uptime_text(info.uptime)),
        format!("render: {}", milliseconds_text(info.render_time)),
    ]
}

// The version as the config wrote it, or "n/a" before there is one
fn config_version_text(version: &str) -> &str {
    if version.is_empty() {
        NOT_KNOWN
    } else {
        version
    }
}

// Like "12.3 ms", one decimal is enough to see one frame take longer than the last
fn milliseconds_text(duration: Duration) -> String {
    let milliseconds = duration.as_secs_f64() * 1000.0;

    format!("{milliseconds:.1} ms")
}

// The two biggest units that are not zero, like "45s", "12m 5s", "3h 12m" or "2d 4h"
// A unit that is zero is shown when it is the second one, so "1h 0m" and not "1h"
fn uptime_text(uptime: Duration) -> String {
    let seconds = uptime.as_secs();

    let days = seconds / SECONDS_PER_DAY;
    let hours = seconds % SECONDS_PER_DAY / SECONDS_PER_HOUR;
    let minutes = seconds % SECONDS_PER_HOUR / SECONDS_PER_MINUTE;
    let seconds = seconds % SECONDS_PER_MINUTE;

    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds}s")
    } else {
        format!("{seconds}s")
    }
}

// Like "2026-12-19 23:36 UTC", or "n/a" when the date is not known
// UTC is the same everywhere, and a panel has no time zone setting of its own
fn date_text(time: Option<SystemTime>) -> String {
    let Some(time) = time else {
        return String::from(NOT_KNOWN);
    };
    // a date before 1970 means the clock was wrong
    let Ok(since_epoch) = time.duration_since(UNIX_EPOCH) else {
        return String::from(NOT_KNOWN);
    };

    let seconds = since_epoch.as_secs();
    let days_since_epoch = (seconds / SECONDS_PER_DAY) as i64;
    let seconds_of_day = seconds % SECONDS_PER_DAY;
    let (year, month, day) = civil_date(days_since_epoch);

    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        seconds_of_day / SECONDS_PER_HOUR,
        seconds_of_day % SECONDS_PER_HOUR / SECONDS_PER_MINUTE,
    )
}

// The year, month and day of a number of days since 1970-01-01
// The method is Howard Hinnant's days_from_civil run backwards, it counts in eras of 400 years,
// which have the same pattern of leap years, and years that start on the first of March so
// the leap day is the last day of a year
fn civil_date(days_since_epoch: i64) -> (i64, i64, i64) {
    let days_since_year_zero = days_since_epoch + 719_468;
    let era = days_since_year_zero.div_euclid(146_097);
    let day_of_era = days_since_year_zero.rem_euclid(146_097);

    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);

    // months are counted from March: 0 is March and 11 is February
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };

    let year = year_of_era + era * 400;
    let year = if month <= 2 { year + 1 } else { year };

    (year, month, day)
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // the time of this many seconds after 1970-01-01 00:00 UTC
    fn at(seconds: u64) -> Option<SystemTime> {
        Some(UNIX_EPOCH + Duration::from_secs(seconds))
    }

    // milliseconds
    #[test]
    fn no_time_is_zero_milliseconds() {
        assert_eq!(milliseconds_text(Duration::ZERO), "0.0 ms");
    }

    #[test]
    fn a_time_is_shown_in_milliseconds_with_one_decimal() {
        assert_eq!(milliseconds_text(Duration::from_micros(12_340)), "12.3 ms");
    }

    #[test]
    fn the_decimal_is_rounded() {
        assert_eq!(milliseconds_text(Duration::from_micros(1_960)), "2.0 ms");
    }

    #[test]
    fn a_whole_second_is_a_thousand_milliseconds() {
        assert_eq!(milliseconds_text(Duration::from_secs(1)), "1000.0 ms");
    }

    // uptime
    #[test]
    fn under_a_minute_the_uptime_is_in_seconds() {
        assert_eq!(uptime_text(Duration::ZERO), "0s");
        assert_eq!(uptime_text(Duration::from_secs(45)), "45s");
        assert_eq!(uptime_text(Duration::from_millis(59_999)), "59s");
    }

    #[test]
    fn under_an_hour_the_uptime_is_minutes_and_seconds() {
        assert_eq!(uptime_text(Duration::from_secs(60)), "1m 0s");
        assert_eq!(uptime_text(Duration::from_secs(12 * 60 + 5)), "12m 5s");
        assert_eq!(uptime_text(Duration::from_secs(59 * 60 + 59)), "59m 59s");
    }

    #[test]
    fn under_a_day_the_uptime_is_hours_and_minutes() {
        assert_eq!(uptime_text(Duration::from_secs(3_600)), "1h 0m");
        assert_eq!(
            uptime_text(Duration::from_secs(3 * 3_600 + 12 * 60 + 59)),
            "3h 12m"
        );
        assert_eq!(
            uptime_text(Duration::from_secs(23 * 3_600 + 59 * 60)),
            "23h 59m"
        );
    }

    #[test]
    fn from_a_day_the_uptime_is_days_and_hours() {
        assert_eq!(uptime_text(Duration::from_secs(86_400)), "1d 0h");
        assert_eq!(
            uptime_text(Duration::from_secs(2 * 86_400 + 4 * 3_600 + 59)),
            "2d 4h"
        );
        assert_eq!(uptime_text(Duration::from_secs(400 * 86_400)), "400d 0h");
    }

    // dates
    #[test]
    fn the_start_of_1970_is_the_first_date() {
        assert_eq!(date_text(at(0)), "1970-01-01 00:00 UTC");
    }

    #[test]
    fn a_date_has_the_hour_and_minute_in_utc() {
        assert_eq!(date_text(at(1_766_187_360)), "2025-12-19 23:36 UTC");
    }

    #[test]
    fn seconds_are_cut_off() {
        assert_eq!(date_text(at(1_766_187_419)), "2025-12-19 23:36 UTC");
        assert_eq!(date_text(at(1_766_187_420)), "2025-12-19 23:37 UTC");
    }

    #[test]
    fn the_leap_day_exists_in_a_leap_year() {
        assert_eq!(date_text(at(1_709_208_000)), "2024-02-29 12:00 UTC");
    }

    #[test]
    fn the_day_after_a_leap_day_is_the_first_of_march() {
        assert_eq!(date_text(at(951_868_800)), "2000-03-01 00:00 UTC");
    }

    #[test]
    fn the_last_minute_of_a_year_stays_in_that_year() {
        assert_eq!(date_text(at(1_735_689_599)), "2024-12-31 23:59 UTC");
    }

    #[test]
    fn a_century_year_that_is_not_a_leap_year_goes_from_february_to_march() {
        // 2100 is not a leap year, 2100-03-01 00:00 UTC
        assert_eq!(date_text(at(4_107_542_400)), "2100-03-01 00:00 UTC");
        assert_eq!(date_text(at(4_102_444_800)), "2100-01-01 00:00 UTC");
    }

    #[test]
    fn a_date_that_is_not_known_is_not_available() {
        assert_eq!(date_text(None), "n/a");
    }

    #[test]
    fn a_date_before_1970_is_not_available() {
        assert_eq!(date_text(Some(UNIX_EPOCH - Duration::from_secs(1))), "n/a");
    }

    // lines
    #[test]
    fn nothing_known_yet_shows_not_available_and_zeros() {
        assert_eq!(
            lines(&PanelInfo::default()),
            vec![
                "config: n/a".to_string(),
                "config date: n/a".to_string(),
                format!("build: {BUILD_ID}"),
                format!("build date: {BUILD_TIME}"),
                "uptime: 0s".to_string(),
                "render: 0.0 ms".to_string(),
            ]
        );
    }

    #[test]
    fn each_number_has_its_own_line() {
        let info = PanelInfo {
            config_version: String::from("0.7"),
            config_modified: at(1_766_187_360),
            render_time: Duration::from_micros(8_200),
            uptime: Duration::from_secs(4_521),
        };

        assert_eq!(
            lines_for_build(&info, "v0.1.0", "2026-12-18 21:43 UTC"),
            vec![
                "config: 0.7".to_string(),
                "config date: 2025-12-19 23:36 UTC".to_string(),
                "build: v0.1.0".to_string(),
                "build date: 2026-12-18 21:43 UTC".to_string(),
                "uptime: 1h 15m".to_string(),
                "render: 8.2 ms".to_string(),
            ]
        );
    }

    #[test]
    fn every_line_fits_the_width_of_a_tile() {
        let mut text_renderer = TextRenderer::new();
        // the most a line can say, a build id with a tag and a commit, a version of the full length
        // and a long uptime, a build that is not committed adds -devbuild
        let info = PanelInfo {
            config_version: String::from("summer-2026"),
            config_modified: at(1_766_187_360),
            render_time: Duration::from_millis(2_273),
            uptime: Duration::from_secs(99_999_999),
        };
        // a tile is 440 wide, less the padding on both sides
        let room = 440.0 - 2.0 * TILE_PADDING;

        for line in lines_for_build(&info, "v0.1.0-12-gabcdef0", "2026-12-18 21:43 UTC") {
            let width = text_renderer.measure(&line, LINE_FONT_SIZE);

            assert!(width <= room, "\"{line}\" is {width} wide, room is {room}");
        }
    }

    #[test]
    fn all_the_lines_fit_the_height_of_a_tile() {
        let lines_count = lines(&PanelInfo::default()).len() as f32;
        // a tile is 300 high
        let bottom_of_last_line =
            LINES_TOP_OFFSET + (lines_count - 1.0) * LINE_HEIGHT + LINE_FONT_SIZE;

        assert!(
            bottom_of_last_line <= 300.0 - 8.0,
            "the last line ends at {bottom_of_last_line}"
        );
    }
}
