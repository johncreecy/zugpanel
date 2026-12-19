use std::time::Duration;

use tiny_skia::{Pixmap, Rect};

use super::fit::fit_text;
use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::{BUILD_ID, BUILD_TIME, TextRenderer, Theme, Tile};

// the title of the tile
const TITLE: &str = "Engine info";

// the lines of numbers, the first line is this far below the top of the tile
const LINES_TOP_OFFSET: f32 = 80.0;
const LINE_FONT_SIZE: f32 = 28.0;
const LINE_HEIGHT: f32 = 36.0;

/// What the debug widget shows, the main loop fills it in after each frame
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugInfo {
    /// How long drawing the last frame took
    pub render_time: Duration,
    /// How many frames have been drawn since the panel started
    pub frames_drawn: u64,
    /// How long the panel has been running
    pub uptime: Duration,
    /// How often the sources are asked for a value, one entry for each source
    /// The widget shows each different interval once
    pub poll_intervals: Vec<Duration>,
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
    for line in lines(&tile.debug_info) {
        // a long list of intervals must not run out of the tile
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
fn lines(info: &DebugInfo) -> Vec<String> {
    lines_for_build(info, BUILD_ID, BUILD_TIME)
}

// Like lines, with the build passed in so tests do not depend on how this program was built
fn lines_for_build(info: &DebugInfo, build_id: &str, build_time: &str) -> Vec<String> {
    vec![
        format!("render: {}", milliseconds_text(info.render_time)),
        format!("frames: {}", info.frames_drawn),
        format!("uptime: {}s", info.uptime.as_secs()),
        format!("poll: {}", intervals_text(&info.poll_intervals)),
        format!("build: {build_id}"),
        format!("built: {build_time}"),
    ]
}

// Each different interval once, the shortest first, like "5s/15s/45s", or "n/a" when there are none
fn intervals_text(intervals: &[Duration]) -> String {
    let mut different: Vec<Duration> = intervals.to_vec();
    different.sort();
    different.dedup();

    if different.is_empty() {
        return String::from("n/a");
    }

    let texts: Vec<String> = different.into_iter().map(interval_text).collect();

    texts.join("/")
}

// Like "5s", or "500ms" when it is not a whole number of seconds
fn interval_text(interval: Duration) -> String {
    if interval.subsec_millis() == 0 {
        format!("{}s", interval.as_secs())
    } else {
        format!("{}ms", interval.as_millis())
    }
}

// Like "12.3 ms", one decimal is enough to see one frame take longer than the last
fn milliseconds_text(duration: Duration) -> String {
    let milliseconds = duration.as_secs_f64() * 1000.0;

    format!("{milliseconds:.1} ms")
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn one_interval_is_shown_once_however_many_sources_have_it() {
        let intervals = vec![Duration::from_secs(5); 20];

        assert_eq!(intervals_text(&intervals), "5s");
    }

    #[test]
    fn the_different_intervals_are_shown_shortest_first() {
        let intervals = vec![
            Duration::from_secs(45),
            Duration::from_secs(5),
            Duration::from_secs(15),
            Duration::from_secs(5),
            Duration::from_secs(45),
        ];

        assert_eq!(intervals_text(&intervals), "5s/15s/45s");
    }

    #[test]
    fn a_list_with_a_part_of_a_second_shows_it_in_milliseconds() {
        let intervals = vec![Duration::from_millis(500), Duration::from_secs(5)];

        assert_eq!(intervals_text(&intervals), "500ms/5s");
    }

    #[test]
    fn no_intervals_are_not_known() {
        assert_eq!(intervals_text(&[]), "n/a");
    }

    #[test]
    fn nothing_drawn_yet_shows_zeros() {
        assert_eq!(
            lines(&DebugInfo::default()),
            vec![
                "render: 0.0 ms".to_string(),
                "frames: 0".to_string(),
                "uptime: 0s".to_string(),
                "poll: n/a".to_string(),
                format!("build: {BUILD_ID}"),
                format!("built: {BUILD_TIME}"),
            ]
        );
    }

    #[test]
    fn each_number_has_its_own_line() {
        let info = DebugInfo {
            render_time: Duration::from_micros(8_200),
            frames_drawn: 4821,
            uptime: Duration::from_millis(4_521_900),
            poll_intervals: vec![Duration::from_secs(5)],
        };

        assert_eq!(
            lines(&info),
            vec![
                "render: 8.2 ms".to_string(),
                "frames: 4821".to_string(),
                "uptime: 4521s".to_string(),
                "poll: 5s".to_string(),
                format!("build: {BUILD_ID}"),
                format!("built: {BUILD_TIME}"),
            ]
        );
    }

    #[test]
    fn the_uptime_is_in_whole_seconds() {
        let info = DebugInfo {
            uptime: Duration::from_millis(59_999),
            ..DebugInfo::default()
        };

        assert_eq!(lines(&info)[2], "uptime: 59s");
    }

    #[test]
    fn every_line_fits_the_width_of_a_tile() {
        let mut text_renderer = TextRenderer::new();
        // the most a line can say, a build id with a tag and a commit and a long uptime
        // a build that is not committed adds -devbuild, which is cut off when it does not fit
        let info = DebugInfo {
            render_time: Duration::from_millis(2_273),
            frames_drawn: 9_999_999,
            uptime: Duration::from_secs(99_999_999),
            poll_intervals: vec![Duration::from_secs(5), Duration::from_secs(15)],
        };
        // a tile is 440 wide, less the padding on both sides
        let room = 440.0 - 2.0 * TILE_PADDING;

        for line in lines_for_build(&info, "v0.1.0-12-gabcdef0", "2026-12-18 21:43 EST") {
            let width = text_renderer.measure(&line, LINE_FONT_SIZE);

            assert!(width <= room, "\"{line}\" is {width} wide, room is {room}");
        }
    }

    #[test]
    fn all_the_lines_fit_the_height_of_a_tile() {
        let lines_count = lines(&DebugInfo::default()).len() as f32;
        // a tile is 300 high
        let bottom_of_last_line =
            LINES_TOP_OFFSET + (lines_count - 1.0) * LINE_HEIGHT + LINE_FONT_SIZE;

        assert!(
            bottom_of_last_line <= 300.0 - 8.0,
            "the last line ends at {bottom_of_last_line}"
        );
    }

    #[test]
    fn the_last_two_lines_say_which_build_this_is() {
        let lines = lines(&DebugInfo::default());

        assert!(lines[4].starts_with("build: "));
        assert!(lines[5].starts_with("built: "));
    }

    #[test]
    fn a_whole_number_of_seconds_is_shown_in_seconds() {
        assert_eq!(interval_text(Duration::from_secs(5)), "5s");
        assert_eq!(interval_text(Duration::from_secs(60)), "60s");
    }

    #[test]
    fn an_interval_that_is_not_whole_seconds_is_shown_in_milliseconds() {
        assert_eq!(interval_text(Duration::from_millis(500)), "500ms");
        assert_eq!(interval_text(Duration::from_millis(1500)), "1500ms");
    }
}
