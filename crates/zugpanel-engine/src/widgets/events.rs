use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use tiny_skia::{Color, Pixmap, Rect};
use zugpanel_data::Notice;

use super::fit::fit_text;
use super::{ERROR_FONT_SIZE, ERROR_LINE_HEIGHT, LABEL_FONT_SIZE, TILE_PADDING};
use crate::error_screen::{fit_lines, wrap_text};
use crate::{TextRenderer, Theme, Tile};

// what the tile says while the first answer has not come, and while nothing was sent
const WAITING: &str = "...";
const NOTHING_SENT: &str = "no events";

// the rows, the first one is this far below the top of the tile
const ROWS_TOP_OFFSET: f32 = 80.0;
const ROW_FONT_SIZE: f32 = 26.0;
const ROW_HEIGHT: f32 = 40.0;

// the room between the time of a row and its text
const TIME_GAP: f32 = 24.0;

// what a time shows when it is not a time that exists
const NO_TIME: &str = "--:--";

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

// the priorities of ntfy, 5 is urgent and 4 is high, 1 and 2 are the quiet ones
const URGENT_PRIORITY: u8 = 5;
const HIGH_PRIORITY: u8 = 4;
const QUIET_PRIORITY: u8 = 2;

const URGENT_COLOR: (u8, u8, u8) = (255, 90, 90); // red
const HIGH_COLOR: (u8, u8, u8) = (255, 170, 60); // amber

/// Draws the title, then a row for each notice, the newest first, as many as the tile is tall enough for
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) {
    let text_left = rect.left() + TILE_PADDING;
    let room_for_text = rect.width() - 2.0 * TILE_PADDING;
    let rows_top = rect.top() + ROWS_TOP_OFFSET;

    text_renderer.draw(
        pixmap,
        &tile.label,
        text_left,
        rect.top() + TILE_PADDING,
        LABEL_FONT_SIZE,
        theme.text,
    );

    match &tile.notices {
        None => draw_line(pixmap, theme, text_renderer, text_left, rows_top, WAITING),
        Some(Err(message)) => {
            let room_for_lines = lines_that_fit(rect.height(), ERROR_LINE_HEIGHT);
            let lines = wrap_text(text_renderer, message, ERROR_FONT_SIZE, room_for_text);

            let mut line_top = rows_top;
            for line in fit_lines(lines, room_for_lines) {
                text_renderer.draw(
                    pixmap,
                    &line,
                    text_left,
                    line_top,
                    ERROR_FONT_SIZE,
                    theme.text,
                );
                line_top += ERROR_LINE_HEIGHT;
            }
        }
        Some(Ok(notices)) if notices.is_empty() => draw_line(
            pixmap,
            theme,
            text_renderer,
            text_left,
            rows_top,
            NOTHING_SENT,
        ),
        Some(Ok(notices)) => {
            let time_zone = TimeZone::system();
            let now = Timestamp::now();
            let shown = notices
                .iter()
                .take(lines_that_fit(rect.height(), ROW_HEIGHT));

            // the text of every row starts after the widest time, so the texts line up
            let rows: Vec<(&Notice, String)> = shown
                .map(|notice| (notice, time_text(notice.sent_at, now, &time_zone)))
                .collect();
            let widest_time = rows
                .iter()
                .map(|(_, time)| text_renderer.measure(time, ROW_FONT_SIZE))
                .fold(0.0, f32::max);
            let time_room = widest_time + TIME_GAP;

            let mut row_top = rows_top;
            for (notice, time) in &rows {
                let color = color_of(theme, notice.priority);
                let text = fit_text(
                    text_renderer,
                    &row_text(notice),
                    ROW_FONT_SIZE,
                    room_for_text - time_room,
                );

                text_renderer.draw(pixmap, time, text_left, row_top, ROW_FONT_SIZE, color);
                text_renderer.draw(
                    pixmap,
                    &text,
                    text_left + time_room,
                    row_top,
                    ROW_FONT_SIZE,
                    color,
                );
                row_top += ROW_HEIGHT;
            }
        }
    }
}

fn draw_line(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    left: f32,
    top: f32,
    text: &str,
) {
    text_renderer.draw(pixmap, text, left, top, ROW_FONT_SIZE, theme.text_muted);
}

// How many lines of this height go in a tile of this height, at least one
fn lines_that_fit(tile_height: f32, line_height: f32) -> usize {
    let room = tile_height - ROWS_TOP_OFFSET - TILE_PADDING;

    ((room / line_height).floor() as usize).max(1)
}

// The color of a row, urgent and high ones stand out, quiet ones fade
fn color_of(theme: &Theme, priority: u8) -> Color {
    if priority >= URGENT_PRIORITY {
        Color::from_rgba8(URGENT_COLOR.0, URGENT_COLOR.1, URGENT_COLOR.2, 255)
    } else if priority == HIGH_PRIORITY {
        Color::from_rgba8(HIGH_COLOR.0, HIGH_COLOR.1, HIGH_COLOR.2, 255)
    } else if priority <= QUIET_PRIORITY {
        theme.text_muted
    } else {
        theme.text
    }
}

// The title and the message on one line, like "Disk full: /var is at 98%"
// A message of several lines is one line here
fn row_text(notice: &Notice) -> String {
    let in_one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");

    let title = in_one_line(&notice.title);
    let message = in_one_line(&notice.message);

    match (title.is_empty(), message.is_empty()) {
        (false, false) => format!("{title}: {message}"),
        (false, true) => title,
        (true, false) => message,
        (true, true) => String::from("(empty)"),
    }
}

// When a notice was sent, on the clock of the time zone, like "14:05"
// One from another day has its date in front, like "Dec 24 14:05"
fn time_text(sent_at: i64, now: Timestamp, time_zone: &TimeZone) -> String {
    let Ok(sent) = Timestamp::from_second(sent_at) else {
        return NO_TIME.to_string();
    };

    let sent_there = sent.to_zoned_datetime(time_zone.clone());
    let now_there = now.to_zoned_datetime(time_zone.clone());
    let clock = clock_text(&sent_there);

    if sent_there.date() == now_there.date() {
        return clock;
    }

    let month_name = usize::try_from(i32::from(sent_there.month()) - 1)
        .ok()
        .and_then(|position| MONTHS.get(position))
        .copied()
        .unwrap_or("???");

    format!("{month_name} {} {clock}", sent_there.day())
}

fn clock_text(time: &ZonedDateTime) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::tz::Offset;
    use zugpanel_data::DEFAULT_NOTICE_PRIORITY;

    // 2026-12-24 19:16:00 UTC
    const NOW_IN_SECONDS: i64 = 1_798_139_760;

    fn notice(title: &str, message: &str) -> Notice {
        Notice {
            id: String::from("id"),
            sent_at: NOW_IN_SECONDS,
            title: title.to_string(),
            message: message.to_string(),
            priority: DEFAULT_NOTICE_PRIORITY,
        }
    }

    fn zone_hours_from_utc(hours: i32) -> Result<TimeZone, jiff::Error> {
        Ok(Offset::from_seconds(hours * 3_600)?.to_time_zone())
    }

    fn time_in(sent_at: i64, hours_from_utc: i32) -> Result<String, jiff::Error> {
        let now = Timestamp::from_second(NOW_IN_SECONDS)?;

        Ok(time_text(
            sent_at,
            now,
            &zone_hours_from_utc(hours_from_utc)?,
        ))
    }

    #[test]
    fn a_notice_from_today_shows_the_time_only() -> Result<(), jiff::Error> {
        // 14:16 where the zone is five hours behind UTC, and so is now
        assert_eq!(time_in(NOW_IN_SECONDS, -5)?, "14:16");
        Ok(())
    }

    #[test]
    fn a_notice_from_an_earlier_day_has_its_date() -> Result<(), jiff::Error> {
        // a day and a half earlier, on the 23rd at 02:16 in this zone
        let sent_at = NOW_IN_SECONDS - 36 * 3_600;

        assert_eq!(time_in(sent_at, -5)?, "Dec 23 02:16");
        Ok(())
    }

    #[test]
    fn the_day_is_the_one_of_the_time_zone_not_of_utc() -> Result<(), jiff::Error> {
        // now is the 25th at 04:16 in Tokyo, and six hours before that it was the 24th at 22:16 there
        // in UTC both moments are on the 24th, so a date here comes from the zone and not from UTC
        let sent_at = NOW_IN_SECONDS - 6 * 3_600;

        assert_eq!(time_in(sent_at, 9)?, "Dec 24 22:16");
        assert_eq!(time_in(sent_at, 0)?, "13:16");
        Ok(())
    }

    #[test]
    fn an_early_time_is_zero_padded() -> Result<(), jiff::Error> {
        // 2026-12-24 05:03:00 UTC
        let sent_at = 1_798_088_580;

        // the same day as now in UTC, so only the time
        assert_eq!(time_in(sent_at, 0)?, "05:03");
        Ok(())
    }

    #[test]
    fn a_time_that_does_not_exist_is_dashes() -> Result<(), jiff::Error> {
        assert_eq!(time_in(i64::MAX, 0)?, "--:--");
        Ok(())
    }

    #[test]
    fn the_title_and_the_message_are_one_line() {
        assert_eq!(
            row_text(&notice("Disk full", "/var is at 98%")),
            "Disk full: /var is at 98%"
        );
    }

    #[test]
    fn a_notice_with_no_title_is_its_message() {
        assert_eq!(row_text(&notice("", "backup done")), "backup done");
    }

    #[test]
    fn a_notice_with_no_message_is_its_title() {
        assert_eq!(row_text(&notice("Backup done", "")), "Backup done");
    }

    #[test]
    fn a_notice_with_nothing_in_it_says_so() {
        assert_eq!(row_text(&notice("", "  ")), "(empty)");
    }

    #[test]
    fn a_message_of_several_lines_is_one_line() {
        assert_eq!(
            row_text(&notice("", "line one\n  line two")),
            "line one line two"
        );
    }

    #[test]
    fn urgent_and_high_priorities_have_colors_of_their_own() {
        let theme = Theme::dark();

        assert_ne!(color_of(&theme, 5), theme.text);
        assert_ne!(color_of(&theme, 4), theme.text);
        assert_ne!(color_of(&theme, 5), color_of(&theme, 4));
    }

    #[test]
    fn the_usual_priority_is_plain_and_the_quiet_ones_are_faded() {
        let theme = Theme::dark();

        assert_eq!(color_of(&theme, 3), theme.text);
        assert_eq!(color_of(&theme, 2), theme.text_muted);
        assert_eq!(color_of(&theme, 1), theme.text_muted);
    }

    #[test]
    fn a_tall_tile_has_room_for_more_rows() {
        assert!(lines_that_fit(900.0, ROW_HEIGHT) > lines_that_fit(300.0, ROW_HEIGHT));
    }

    #[test]
    fn a_tile_has_room_for_at_least_one_row() {
        assert_eq!(lines_that_fit(10.0, ROW_HEIGHT), 1);
    }
}
