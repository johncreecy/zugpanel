use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::{TextRenderer, Theme, Tile};

use std::time::Duration;

use tiny_skia::{Pixmap, Rect};

const NOT_KNOWN: &str = "n/a";
const TITLE: &str = "System info";

// the lines of numbers, the first line is this far below the top of the tile
const LINES_TOP_OFFSET: f32 = 80.0;
const LINE_FONT_SIZE: f32 = 28.0;
const LINE_HEIGHT: f32 = 36.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemInfo {
    pub hostname: Option<String>,
    pub cpu_used_percent: Option<f32>,
    pub cpu_temperature_celsius: Option<f32>,
    pub memory_used_percent: Option<f32>,
    pub memory_total_kilobytes: Option<u64>,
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
        format!("host: {}", hostname_text(&info.hostname)),
        format!(
            "cpu: {}",
            cpu_text(info.cpu_used_percent, info.cpu_temperature_celsius)
        ),
        format!(
            "memory: {}",
            memory_text(info.memory_used_percent, info.memory_total_kilobytes)
        ),
        format!("load: {}", load_text(info.load_average)),
        format!("uptime: {}", uptime_text(info.uptime)),
        format!("voltage: {}", voltage_text(info.undervoltage)),
    ]
}

fn hostname_text(hostname: &Option<String>) -> String {
    match hostname {
        Some(name) => name.clone(),
        None => NOT_KNOWN.to_string(),
    }
}

// Like "23%, 42.6 °C", whichever of the two is known
fn cpu_text(used_percent: Option<f32>, temperature_celsius: Option<f32>) -> String {
    match (used_percent, temperature_celsius) {
        (Some(percent), Some(celsius)) => {
            format!(
                "{}, {}",
                percent_text(Some(percent)),
                temperature_text(Some(celsius))
            )
        }
        (Some(percent), None) => percent_text(Some(percent)),
        (None, Some(celsius)) => temperature_text(Some(celsius)),
        (None, None) => NOT_KNOWN.to_string(),
    }
}

// Like "13% of 3.7 GB", or just the percent when the total is not known
fn memory_text(used_percent: Option<f32>, total_kilobytes: Option<u64>) -> String {
    match (used_percent, total_kilobytes) {
        (Some(percent), Some(total)) => {
            format!("{} of {}", percent_text(Some(percent)), size_text(total))
        }
        (Some(percent), None) => percent_text(Some(percent)),
        (None, _) => NOT_KNOWN.to_string(),
    }
}

// Like "3.7 GB", or "512 MB" below a gigabyte
fn size_text(kilobytes: u64) -> String {
    let megabytes = kilobytes as f64 / 1024.0;

    if megabytes >= 1024.0 {
        format!("{:.1} GB", megabytes / 1024.0)
    } else {
        format!("{megabytes:.0} MB")
    }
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

// The Raspberry Pi only reports whether the voltage dropped too low, not the volts
fn voltage_text(undervoltage: Option<bool>) -> String {
    match undervoltage {
        Some(true) => String::from("low"),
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
                "host: n/a",
                "cpu: n/a",
                "memory: n/a",
                "load: n/a",
                "uptime: n/a",
                "voltage: n/a"
            ]
        );
    }

    #[test]
    fn each_number_has_its_own_line() {
        let info = SystemInfo {
            hostname: Some(String::from("zugpanel2")),
            cpu_used_percent: Some(23.4),
            cpu_temperature_celsius: Some(42.64),
            memory_used_percent: Some(13.4),
            memory_total_kilobytes: Some(3_886_760),
            load_average: Some(0.451),
            uptime: Some(Duration::from_secs(3 * 3_600 + 12 * 60)),
            undervoltage: Some(false),
        };

        assert_eq!(
            lines(&info),
            vec![
                "host: zugpanel2",
                "cpu: 23%, 42.6 °C",
                "memory: 13% of 3.7 GB",
                "load: 0.45",
                "uptime: 3h 12m",
                "voltage: ok"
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
    fn the_voltage_says_ok_or_low() {
        assert_eq!(voltage_text(Some(false)), "ok");
        assert_eq!(voltage_text(Some(true)), "low");
    }

    #[test]
    fn the_cpu_shows_what_is_known_of_use_and_temperature() {
        assert_eq!(cpu_text(Some(23.4), Some(42.64)), "23%, 42.6 °C");
        assert_eq!(cpu_text(Some(23.4), None), "23%");
        assert_eq!(cpu_text(None, Some(42.64)), "42.6 °C");
        assert_eq!(cpu_text(None, None), "n/a");
    }

    #[test]
    fn the_memory_shows_the_use_and_the_total() {
        assert_eq!(memory_text(Some(13.4), Some(3_886_760)), "13% of 3.7 GB");
        assert_eq!(memory_text(Some(13.4), None), "13%");
        assert_eq!(memory_text(None, Some(3_886_760)), "n/a");
        assert_eq!(memory_text(None, None), "n/a");
    }

    #[test]
    fn a_size_is_in_gigabytes_from_a_gigabyte_up_and_in_megabytes_below() {
        assert_eq!(size_text(1_048_576), "1.0 GB");
        assert_eq!(size_text(524_288), "512 MB");
        assert_eq!(size_text(8_000_000), "7.6 GB");
    }

    #[test]
    fn the_hostname_is_shown_as_it_is() {
        assert_eq!(hostname_text(&Some(String::from("zugpanel2"))), "zugpanel2");
        assert_eq!(hostname_text(&None), "n/a");
    }
}
