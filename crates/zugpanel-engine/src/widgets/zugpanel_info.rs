use std::time::Duration;

use tiny_skia::{Pixmap, Rect};

use super::fit::fit_text;
use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::{BUILD_ID, TextRenderer, Theme, Tile};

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
    /// How long drawing the last frame took
    pub render_time: Duration,
    /// How long zugpanel has been running, a config reload does not start it over
    pub uptime: Duration,
    /// The memory zugpanel holds in kilobytes (resident set size), `None` when the system does not say
    pub memory_kilobytes: Option<u64>,
    /// How many threads zugpanel runs, `None` when the system does not say
    pub threads: Option<u64>,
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
    lines_for_build(info, BUILD_ID)
}

// Like lines, with the build passed in so tests do not depend on how this program was built
fn lines_for_build(info: &PanelInfo, build_id: &str) -> Vec<String> {
    vec![
        format!("config: {}", config_version_text(&info.config_version)),
        format!("build: {build_id}"),
        format!("uptime: {}", uptime_text(info.uptime)),
        format!("rss memory: {}", memory_text(info.memory_kilobytes)),
        format!("threads: {}", threads_text(info.threads)),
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

// Like "19.6 MB", or "n/a" when the system does not say
fn memory_text(kilobytes: Option<u64>) -> String {
    match kilobytes {
        Some(kilobytes) => format!("{:.1} MB", kilobytes as f64 / 1024.0),
        None => String::from(NOT_KNOWN),
    }
}

// Like "37", or "n/a" when the system does not say
fn threads_text(threads: Option<u64>) -> String {
    match threads {
        Some(threads) => threads.to_string(),
        None => String::from(NOT_KNOWN),
    }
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

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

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

    // lines
    #[test]
    fn nothing_known_yet_shows_not_available_and_zeros() {
        assert_eq!(
            lines(&PanelInfo::default()),
            vec![
                "config: n/a".to_string(),
                format!("build: {BUILD_ID}"),
                "uptime: 0s".to_string(),
                "rss memory: n/a".to_string(),
                "threads: n/a".to_string(),
                "render: 0.0 ms".to_string(),
            ]
        );
    }

    #[test]
    fn each_number_has_its_own_line() {
        let info = PanelInfo {
            config_version: String::from("0.7"),
            render_time: Duration::from_micros(8_200),
            uptime: Duration::from_secs(4_521),
            memory_kilobytes: Some(20_048),
            threads: Some(40),
        };

        assert_eq!(
            lines_for_build(&info, "v0.1.0"),
            vec![
                "config: 0.7".to_string(),
                "build: v0.1.0".to_string(),
                "uptime: 1h 15m".to_string(),
                "rss memory: 19.6 MB".to_string(),
                "threads: 40".to_string(),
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
            render_time: Duration::from_millis(2_273),
            uptime: Duration::from_secs(99_999_999),
            memory_kilobytes: Some(12_345_678),
            threads: Some(1_000_000),
        };
        // a tile is 440 wide, less the padding on both sides
        let room = 440.0 - 2.0 * TILE_PADDING;

        for line in lines_for_build(&info, "v0.1.0-12-gabcdef0") {
            let width = text_renderer.measure(&line, LINE_FONT_SIZE);

            assert!(width <= room, "\"{line}\" is {width} wide, room is {room}");
        }
    }

    #[test]
    fn the_memory_is_in_megabytes_with_one_decimal() {
        assert_eq!(memory_text(Some(20_048)), "19.6 MB");
        assert_eq!(memory_text(Some(55_600)), "54.3 MB");
        assert_eq!(memory_text(Some(0)), "0.0 MB");
        assert_eq!(memory_text(None), "n/a");
    }

    #[test]
    fn the_threads_are_a_number() {
        assert_eq!(threads_text(Some(37)), "37");
        assert_eq!(threads_text(None), "n/a");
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
