use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::{TextRenderer, Theme, Tile};

use std::time::Duration;

use tiny_skia::{Pixmap, Rect};

const NOT_KNOWN: &str = "n/a";
const TITLE: &str = "System info";

// the lines of numbers, the first line is this far below the top of the tile
const LINES_TOP_OFFSET: f32 = 88.0;
const LINE_FONT_SIZE: f32 = 28.0;
const LINE_HEIGHT: f32 = 42.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SystemInfo {
    pub cpu_temperature_celsius: Option<f32>,
    pub memory_used_percent: Option<f32>,
    pub load_average: Option<f32>,
    pub uptime: Option<Duration>,
    pub undervoltage: Option<bool>,
}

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
    for line in lines(&tile.system_info) {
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
fn lines(info: &SystemInfo) -> Vec<String> {
    vec![
        format!("cpu: {}", temperature_text(info.cpu_temperature_celsius)),
        format!("memory: {}", percent_text(info.memory_used_percent)),
        format!("load: {}", load_text(info.load_average)),
        format!("uptime: {}", uptime_text(info.uptime)),
        format!("power: {}", power_text(info.undervoltage)),
    ]
}

fn temperature_text(temperature_celsius: Option<f32>) -> String {
    match temperature_celsius {
        Some(celsius) => format!("{celsius:.1} °C"),
        None => NOT_KNOWN.to_string(),
    }
}

fn percent_text(percent: Option<f32>) -> String {
    match percent {
        Some(percent) => format!("{percent:.0}%"),
        None => NOT_KNOWN.to_string(),
    }
}

fn load_text(load_average: Option<f32>) -> String {
    match load_average {
        Some(load) => format!("{load:.2}"),
        None => NOT_KNOWN.to_string(),
    }
}

// Like "2d 3h", "3h 12m" or "5m", the two biggest units that are not zero are enough
fn uptime_text(uptime: Option<Duration>) -> String {
    let Some(uptime) = uptime else {
        return NOT_KNOWN.to_string();
    };

    let total_seconds = uptime.as_secs();
    let days = total_seconds / 86_400;
    let hours = (total_seconds % 86_400) / 3_600;
    let minutes = (total_seconds % 3_600) / 60;

    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

fn power_text(undervoltage: Option<bool>) -> String {
    match undervoltage {
        Some(true) => String::from("low voltage"),
        Some(false) => String::from("ok"),
        None => NOT_KNOWN.to_string(),
    }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_that_tells_nothing_shows_not_known_on_every_line() {
        assert_eq!(
            lines(&SystemInfo::default()),
            vec![
                "cpu: n/a",
                "memory: n/a",
                "load: n/a",
                "uptime: n/a",
                "power: n/a"
            ]
        );
    }

    #[test]
    fn each_number_has_its_own_line() {
        let info = SystemInfo {
            cpu_temperature_celsius: Some(42.64),
            memory_used_percent: Some(13.4),
            load_average: Some(0.451),
            uptime: Some(Duration::from_secs(3 * 3_600 + 12 * 60)),
            undervoltage: Some(false),
        };

        assert_eq!(
            lines(&info),
            vec![
                "cpu: 42.6 °C",
                "memory: 13%",
                "load: 0.45",
                "uptime: 3h 12m",
                "power: ok"
            ]
        );
    }

    #[test]
    fn the_temperature_has_one_decimal() {
        assert_eq!(temperature_text(Some(42.64)), "42.6 °C");
        assert_eq!(temperature_text(Some(50.0)), "50.0 °C");
    }

    #[test]
    fn the_memory_is_a_whole_percent_rounded() {
        assert_eq!(percent_text(Some(13.4)), "13%");
        assert_eq!(percent_text(Some(13.6)), "14%");
        assert_eq!(percent_text(Some(0.0)), "0%");
    }

    #[test]
    fn the_load_has_two_decimals() {
        assert_eq!(load_text(Some(0.451)), "0.45");
        assert_eq!(load_text(Some(2.0)), "2.00");
    }

    #[test]
    fn less_than_a_minute_of_uptime_is_zero_minutes() {
        assert_eq!(uptime_text(Some(Duration::from_secs(59))), "0m");
    }

    #[test]
    fn uptime_under_an_hour_is_in_minutes() {
        assert_eq!(uptime_text(Some(Duration::from_secs(5 * 60))), "5m");
    }

    #[test]
    fn uptime_under_a_day_is_hours_and_minutes() {
        let uptime = Duration::from_secs(3 * 3_600 + 12 * 60 + 40);

        assert_eq!(uptime_text(Some(uptime)), "3h 12m");
    }

    #[test]
    fn uptime_of_days_is_days_and_hours() {
        let uptime = Duration::from_secs(2 * 86_400 + 3 * 3_600 + 59 * 60);

        assert_eq!(uptime_text(Some(uptime)), "2d 3h");
    }

    #[test]
    fn exactly_a_day_is_one_day_and_no_hours() {
        assert_eq!(uptime_text(Some(Duration::from_secs(86_400))), "1d 0h");
    }

    #[test]
    fn an_exact_hour_has_no_minutes_left() {
        assert_eq!(uptime_text(Some(Duration::from_secs(3_600))), "1h 0m");
    }

    #[test]
    fn the_power_says_ok_or_low_voltage() {
        assert_eq!(power_text(Some(false)), "ok");
        assert_eq!(power_text(Some(true)), "low voltage");
    }
}
