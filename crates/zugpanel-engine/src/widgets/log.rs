use std::time::Duration;

use tiny_skia::{Pixmap, Rect};
use zugpanel_data::LogEntry;

use super::fit::fit_text;
use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::{TextRenderer, Theme, Tile};

// the title of the tile
const TITLE: &str = "Error log";

// what the tile says while nothing has gone wrong
const NOTHING_WRONG: &str = "no errors";

// the lines of text, the first line is this far below the top of the tile
const LINES_TOP_OFFSET: f32 = 80.0;
const LINE_FONT_SIZE: f32 = 26.0;
const LINE_HEIGHT: f32 = 36.0;

/// How many lines the tile has room for
pub const LINES_SHOWN: usize = 5;

/// Draws a title and the most recent problems, the newest first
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
    for line in lines(&tile.log_entries) {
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

// The text of the widget, one line for each problem
fn lines(entries: &[LogEntry]) -> Vec<String> {
    if entries.is_empty() {
        return vec![NOTHING_WRONG.to_string()];
    }

    entries
        .iter()
        .take(LINES_SHOWN)
        .map(|entry| {
            // a message of several lines is one line here
            let message = entry
                .message
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");

            format!("{} ago  {message}", age_text(entry.age))
        })
        .collect()
}

// Like "12s", "5m", "3h" or "2d", only the biggest unit
fn age_text(age: Duration) -> String {
    let seconds = age.as_secs();

    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3_600 {
        format!("{}m", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h", seconds / 3_600)
    } else {
        format!("{}d", seconds / 86_400)
    }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(seconds_ago: u64, message: &str) -> LogEntry {
        LogEntry {
            age: Duration::from_secs(seconds_ago),
            message: message.to_string(),
        }
    }

    #[test]
    fn nothing_logged_says_there_are_no_errors() {
        assert_eq!(lines(&[]), vec!["no errors"]);
    }

    #[test]
    fn each_problem_has_its_age_and_its_own_line() {
        let entries = [
            entry(5, "Garage: connection refused"),
            entry(125, "Porch: http error 401"),
        ];

        assert_eq!(
            lines(&entries),
            vec![
                "5s ago  Garage: connection refused",
                "2m ago  Porch: http error 401"
            ]
        );
    }

    #[test]
    fn no_more_than_five_lines_are_shown() {
        let entries: Vec<LogEntry> = (0..9).map(|number| entry(number, "problem")).collect();

        assert_eq!(lines(&entries).len(), 5);
    }

    #[test]
    fn a_message_of_several_lines_is_one_line() {
        let entries = [entry(1, "Garage: failed\n  caused by:\n  timeout")];

        assert_eq!(
            lines(&entries),
            vec!["1s ago  Garage: failed caused by: timeout"]
        );
    }

    #[test]
    fn an_age_is_in_its_biggest_unit() {
        assert_eq!(age_text(Duration::from_secs(0)), "0s");
        assert_eq!(age_text(Duration::from_secs(59)), "59s");
        assert_eq!(age_text(Duration::from_secs(60)), "1m");
        assert_eq!(age_text(Duration::from_secs(3_599)), "59m");
        assert_eq!(age_text(Duration::from_secs(3_600)), "1h");
        assert_eq!(age_text(Duration::from_secs(86_399)), "23h");
        assert_eq!(age_text(Duration::from_secs(86_400)), "1d");
        assert_eq!(age_text(Duration::from_secs(3 * 86_400 + 5)), "3d");
    }
}
