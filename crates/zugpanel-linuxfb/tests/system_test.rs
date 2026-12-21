use std::time::Duration;

use zugpanel_linuxfb::{
    CpuMeter, CpuTimes, cpu_used_percent, parse_cpu_temperature, parse_cpu_times, parse_hostname,
    parse_load_average, parse_memory_total_kilobytes, parse_memory_used_percent,
    parse_resident_kilobytes, parse_thread_count, parse_undervoltage, parse_uptime,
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

// memory total

#[test]
fn the_memory_total_is_in_kilobytes() {
    assert_eq!(parse_memory_total_kilobytes(MEMINFO_FILE), Some(3_886_760));
}

#[test]
fn memory_info_without_a_total_has_no_total() {
    assert_eq!(parse_memory_total_kilobytes("MemFree: 500 kB\n"), None);
    assert_eq!(parse_memory_total_kilobytes(""), None);
}

// hostname

#[test]
fn the_hostname_loses_its_newline() {
    assert_eq!(
        parse_hostname("zugpanel2\n"),
        Some(String::from("zugpanel2"))
    );
}

#[test]
fn an_empty_hostname_is_not_known() {
    assert_eq!(parse_hostname(""), None);
    assert_eq!(parse_hostname("\n"), None);
}

// cpu times

// the first line of /proc/stat on a Raspberry Pi 4, the lines of the single cores follow it
const STAT_FILE: &str = "cpu  147708 26 19428 17715971 624 0 2688 0 0 0\n\
cpu0 36000 6 4800 4428000 150 0 700 0 0 0\n\
intr 12345\n";

#[test]
fn the_cpu_times_add_up_all_the_ticks_and_the_idle_ones() {
    // total: 147708 + 26 + 19428 + 17715971 + 624 + 0 + 2688 + 0 = 17886445, idle: 17715971 + 624
    assert_eq!(
        parse_cpu_times(STAT_FILE),
        Some(CpuTimes {
            total: 17_886_445,
            idle: 17_716_595
        })
    );
}

#[test]
fn the_guest_ticks_are_not_counted_twice() {
    // guest and guest_nice (the last two) are already inside user and nice
    let with_guest = "cpu  100 0 100 700 100 0 0 0 500 500\n";

    assert_eq!(
        parse_cpu_times(with_guest),
        Some(CpuTimes {
            total: 1000,
            idle: 800
        })
    );
}

#[test]
fn an_older_kernel_with_fewer_columns_is_read_too() {
    assert_eq!(
        parse_cpu_times("cpu  10 0 10 70 10\n"),
        Some(CpuTimes {
            total: 100,
            idle: 80
        })
    );
}

#[test]
fn cpu_times_that_are_not_the_total_line_are_not_known() {
    assert_eq!(parse_cpu_times("cpu0 1 2 3 4 5\n"), None);
    assert_eq!(parse_cpu_times("intr 5\n"), None);
    assert_eq!(parse_cpu_times(""), None);
}

#[test]
fn cpu_times_with_too_few_or_broken_numbers_are_not_known() {
    assert_eq!(parse_cpu_times("cpu  1 2 3\n"), None);
    assert_eq!(parse_cpu_times("cpu  1 2 x 4 5\n"), None);
}

// cpu use

#[test]
fn a_cpu_that_was_busy_a_quarter_of_the_time_is_twenty_five_percent() {
    let before = CpuTimes {
        total: 1000,
        idle: 800,
    };
    let after = CpuTimes {
        total: 1400,
        idle: 1100,
    };

    // 400 ticks passed, 300 of them idle
    assert_close(cpu_used_percent(before, after).unwrap_or(f32::NAN), 25.0);
}

#[test]
fn a_cpu_that_was_only_idle_is_zero_percent() {
    let before = CpuTimes {
        total: 1000,
        idle: 800,
    };
    let after = CpuTimes {
        total: 1100,
        idle: 900,
    };

    assert_close(cpu_used_percent(before, after).unwrap_or(f32::NAN), 0.0);
}

#[test]
fn a_cpu_that_was_never_idle_is_a_hundred_percent() {
    let before = CpuTimes {
        total: 1000,
        idle: 800,
    };
    let after = CpuTimes {
        total: 1100,
        idle: 800,
    };

    assert_close(cpu_used_percent(before, after).unwrap_or(f32::NAN), 100.0);
}

#[test]
fn no_time_between_two_readings_is_not_known() {
    let times = CpuTimes {
        total: 1000,
        idle: 800,
    };

    assert_eq!(cpu_used_percent(times, times), None);
}

#[test]
fn counters_that_went_backwards_are_not_known() {
    let before = CpuTimes {
        total: 1000,
        idle: 800,
    };
    let after = CpuTimes {
        total: 500,
        idle: 400,
    };

    assert_eq!(cpu_used_percent(before, after), None);
}

// cpu meter

fn times(total: u64, idle: u64) -> CpuTimes {
    CpuTimes { total, idle }
}

#[test]
fn the_first_reading_of_a_cpu_meter_has_nothing_to_compare_with() {
    let mut meter = CpuMeter::default();

    assert_eq!(meter.update(times(1000, 800)), None);
}

#[test]
fn the_second_reading_is_compared_to_the_first() {
    let mut meter = CpuMeter::default();
    meter.update(times(1000, 800));

    let used = meter.update(times(1400, 1100));

    assert_close(used.unwrap_or(f32::NAN), 25.0);
}

#[test]
fn each_reading_is_compared_to_the_one_before() {
    let mut meter = CpuMeter::default();
    meter.update(times(1000, 800));
    meter.update(times(1400, 1100));

    // 100 more ticks, all of them busy
    let used = meter.update(times(1500, 1100));

    assert_close(used.unwrap_or(f32::NAN), 100.0);
}

#[test]
fn a_reading_with_no_time_since_the_last_keeps_the_older_one_to_compare_with() {
    let mut meter = CpuMeter::default();
    meter.update(times(1000, 800));

    assert_eq!(meter.update(times(1000, 800)), None);
    let used = meter.update(times(1400, 1100));

    assert_close(used.unwrap_or(f32::NAN), 25.0);
}

#[test]
fn counters_that_went_backwards_do_not_stop_the_meter_for_good() {
    let mut meter = CpuMeter::default();
    meter.update(times(1000, 800));

    // a core went offline and the total dropped
    assert_eq!(meter.update(times(500, 400)), None);
    let used = meter.update(times(600, 450));

    assert_close(used.unwrap_or(f32::NAN), 50.0);
}

// memory of this program

#[test]
fn the_memory_of_the_program_is_the_resident_size_in_kilobytes() {
    let status_file = "Name:\tzugpanel-linuxfb\nVmPeak:\t  412345 kB\nVmRSS:\t   20048 kB\nVmSwap:\t       0 kB\n";

    assert_eq!(parse_resident_kilobytes(status_file), Some(20_048));
}

#[test]
fn a_status_without_a_resident_size_gives_none() {
    assert_eq!(parse_resident_kilobytes("VmPeak:\t 100 kB\n"), None);
    assert_eq!(parse_resident_kilobytes(""), None);
}

#[test]
fn the_threads_of_the_program_are_counted_by_the_system() {
    let status_file = "Name:\tzugpanel-linuxfb\nVmRSS:\t   20048 kB\nThreads:\t40\n";

    assert_eq!(parse_thread_count(status_file), Some(40));
    assert_eq!(parse_thread_count("Name:\tx\n"), None);
}
