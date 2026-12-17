use std::time::Duration;

use zugpanel_linuxfb::{
    parse_cpu_temperature, parse_load_average, parse_memory_used_percent, parse_undervoltage,
    parse_uptime,
};

// the real text of the files on a Raspberry Pi 4
const UPTIME_FILE: &str = "42307.96 167372.06\n";
const LOADAVG_FILE: &str = "0.00 0.01 0.05 2/184 172256\n";
const TEMPERATURE_FILE: &str = "50634\n";
const MEMINFO_FILE: &str = "MemTotal:        3886760 kB\n\
MemFree:         3490036 kB\n\
MemAvailable:    3678100 kB\n\
Buffers:           22136 kB\n\
Cached:           210628 kB\n";

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.01,
        "{actual} is not {expected}"
    );
}

// uptime

#[test]
fn the_uptime_is_the_first_number_in_seconds() {
    assert_eq!(
        parse_uptime(UPTIME_FILE),
        Some(Duration::from_secs_f64(42307.96))
    );
}

#[test]
fn an_uptime_of_zero_is_a_duration_of_zero() {
    assert_eq!(parse_uptime("0.00 0.00"), Some(Duration::ZERO));
}

#[test]
fn an_uptime_that_is_not_a_number_is_not_known() {
    assert_eq!(parse_uptime("soon 1.0"), None);
    assert_eq!(parse_uptime(""), None);
}

#[test]
fn a_negative_uptime_is_not_known() {
    assert_eq!(parse_uptime("-5.0 1.0"), None);
}

#[test]
fn an_uptime_that_is_infinite_or_not_a_number_is_not_known() {
    assert_eq!(parse_uptime("inf 1.0"), None);
    assert_eq!(parse_uptime("NaN 1.0"), None);
}

// load

#[test]
fn the_load_is_the_first_number() {
    assert_eq!(parse_load_average(LOADAVG_FILE), Some(0.0));
    assert_eq!(parse_load_average("3.92 2.10 1.00 4/200 999"), Some(3.92));
}

#[test]
fn a_load_that_is_not_a_number_is_not_known() {
    assert_eq!(parse_load_average("busy 1 2"), None);
    assert_eq!(parse_load_average(""), None);
}

#[test]
fn a_load_that_is_negative_or_infinite_is_not_known() {
    assert_eq!(parse_load_average("-1.0 0 0"), None);
    assert_eq!(parse_load_average("inf 0 0"), None);
}

// temperature

#[test]
fn the_temperature_is_in_thousandths_of_a_degree() {
    assert_close(
        parse_cpu_temperature(TEMPERATURE_FILE).unwrap_or(f32::NAN),
        50.634,
    );
}

#[test]
fn a_temperature_without_a_newline_is_read_too() {
    assert_close(parse_cpu_temperature("42600").unwrap_or(f32::NAN), 42.6);
}

#[test]
fn a_temperature_below_zero_is_kept() {
    assert_close(parse_cpu_temperature("-5000").unwrap_or(f32::NAN), -5.0);
}

#[test]
fn a_temperature_that_is_not_a_number_is_not_known() {
    assert_eq!(parse_cpu_temperature("hot"), None);
    assert_eq!(parse_cpu_temperature(""), None);
    assert_eq!(parse_cpu_temperature("42.6"), None);
}

// memory

#[test]
fn the_memory_in_use_is_the_total_minus_what_is_available() {
    // 3886760 total, 3678100 available, so 208660 in use
    assert_close(
        parse_memory_used_percent(MEMINFO_FILE).unwrap_or(f32::NAN),
        5.37,
    );
}

#[test]
fn all_the_memory_in_use_is_a_hundred_percent() {
    let text = "MemTotal: 1000 kB\nMemAvailable: 0 kB\n";

    assert_close(parse_memory_used_percent(text).unwrap_or(f32::NAN), 100.0);
}

#[test]
fn none_of_the_memory_in_use_is_zero_percent() {
    let text = "MemTotal: 1000 kB\nMemAvailable: 1000 kB\n";

    assert_close(parse_memory_used_percent(text).unwrap_or(f32::NAN), 0.0);
}

#[test]
fn more_available_than_the_total_does_not_go_below_zero() {
    let text = "MemTotal: 1000 kB\nMemAvailable: 1200 kB\n";

    assert_close(parse_memory_used_percent(text).unwrap_or(f32::NAN), 0.0);
}

#[test]
fn memory_info_without_the_available_line_is_not_known() {
    let text = "MemTotal: 1000 kB\nMemFree: 500 kB\n";

    assert_eq!(parse_memory_used_percent(text), None);
}

#[test]
fn memory_info_without_a_total_is_not_known() {
    assert_eq!(parse_memory_used_percent("MemAvailable: 500 kB\n"), None);
    assert_eq!(parse_memory_used_percent(""), None);
}

#[test]
fn a_total_of_zero_is_not_known_and_does_not_divide_by_zero() {
    let text = "MemTotal: 0 kB\nMemAvailable: 0 kB\n";

    assert_eq!(parse_memory_used_percent(text), None);
}

#[test]
fn a_memory_line_that_only_starts_like_the_name_is_not_taken() {
    // "MemTotalExtra:" does not start with "MemTotal:" so it is not the total
    let text = "MemTotalExtra: 999 kB\nMemAvailable: 500 kB\n";

    assert_eq!(parse_memory_used_percent(text), None);
}

// undervoltage

#[test]
fn one_is_an_undervoltage_and_zero_is_none() {
    assert_eq!(parse_undervoltage("1\n"), Some(true));
    assert_eq!(parse_undervoltage("0\n"), Some(false));
}

#[test]
fn anything_else_is_not_known() {
    assert_eq!(parse_undervoltage("2"), None);
    assert_eq!(parse_undervoltage(""), None);
    assert_eq!(parse_undervoltage("yes"), None);
}
