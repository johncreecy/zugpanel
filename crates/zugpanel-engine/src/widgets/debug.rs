use std::time::Duration;

use tiny_skia::{Pixmap, Rect};

use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::{BUILD_DATE, BUILD_ID, TextRenderer, Theme, Tile};

// the title of the tile
const TITLE: &str = "Engine info";

// the lines of numbers, the first line is this far below the top of the tile
const LINES_TOP_OFFSET: f32 = 80.0;
const LINE_FONT_SIZE: f32 = 28.0;
const LINE_HEIGHT: f32 = 36.0;

/// What the debug widget shows, the main loop fills it in after each frame
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DebugInfo {
    /// How long drawing the last frame took
    pub render_time: Duration,
    /// How long converting and writing the last frame to the screen took
    pub write_time: Duration,
    /// How many frames have been drawn since the panel started
    pub frames_drawn: u64,
    /// How often each source is asked for a value
    pub poll_interval: Duration,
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
    vec![
        format!("render: {}", milliseconds_text(info.render_time)),
        format!("write: {}", milliseconds_text(info.write_time)),
        format!("frames: {}", info.frames_drawn),
        format!("poll: {}", interval_text(info.poll_interval)),
        format!("build: {BUILD_ID}"),
        format!("built: {BUILD_DATE}"),
    ]
}

// Like "5 s", or "500 ms" when it is not a whole number of seconds
fn interval_text(interval: Duration) -> String {
    if interval.subsec_millis() == 0 {
        format!("{} s", interval.as_secs())
    } else {
        format!("{} ms", interval.as_millis())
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
    fn nothing_drawn_yet_shows_zeros() {
        assert_eq!(
            lines(&DebugInfo::default()),
            vec![
                "render: 0.0 ms".to_string(),
                "write: 0.0 ms".to_string(),
                "frames: 0".to_string(),
                "poll: 0 s".to_string(),
                format!("build: {BUILD_ID}"),
                format!("built: {BUILD_DATE}"),
            ]
        );
    }

    #[test]
    fn each_number_has_its_own_line() {
        let info = DebugInfo {
            render_time: Duration::from_micros(8_200),
            write_time: Duration::from_micros(15_700),
            frames_drawn: 4821,
            poll_interval: Duration::from_secs(5),
        };

        assert_eq!(
            lines(&info),
            vec![
                "render: 8.2 ms".to_string(),
                "write: 15.7 ms".to_string(),
                "frames: 4821".to_string(),
                "poll: 5 s".to_string(),
                format!("build: {BUILD_ID}"),
                format!("built: {BUILD_DATE}"),
            ]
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
        assert_eq!(interval_text(Duration::from_secs(5)), "5 s");
        assert_eq!(interval_text(Duration::from_secs(60)), "60 s");
    }

    #[test]
    fn an_interval_that_is_not_whole_seconds_is_shown_in_milliseconds() {
        assert_eq!(interval_text(Duration::from_millis(500)), "500 ms");
        assert_eq!(interval_text(Duration::from_millis(1500)), "1500 ms");
    }
}
