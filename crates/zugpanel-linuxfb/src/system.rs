use std::fs;
use std::path::Path;
use std::time::Duration;

use zugpanel_engine::SystemInfo;

const UPTIME_PATH: &str = "/proc/uptime";
const LOAD_PATH: &str = "/proc/loadavg";
const MEMORY_PATH: &str = "/proc/meminfo";
const TEMPERATURE_PATH: &str = "/sys/class/thermal/thermal_zone0/temp";
const HARDWARE_MONITORS_DIR: &str = "/sys/class/hwmon";

// The name of the sensor that reports the power supply of a Raspberry Pi
const VOLTAGE_SENSOR_NAME: &str = "rpi_volt";

/// Reads what the machine reports about itself
/// A number the machine does not have, like the power sensor on a Mac or a Pi without one, is None
pub fn read_system_info() -> SystemInfo {
    SystemInfo {
        cpu_temperature_celsius: read_text(TEMPERATURE_PATH)
            .and_then(|text| parse_cpu_temperature(&text)),
        memory_used_percent: read_text(MEMORY_PATH)
            .and_then(|text| parse_memory_used_percent(&text)),
        load_average: read_text(LOAD_PATH).and_then(|text| parse_load_average(&text)),
        uptime: read_text(UPTIME_PATH).and_then(|text| parse_uptime(&text)),
        undervoltage: read_undervoltage(Path::new(HARDWARE_MONITORS_DIR)),
    }
}

// The text of a file, or None when it is missing or cannot be read
fn read_text(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok()
}

// The number of the hwmon folder changes between boots, so look for the sensor by its name
fn read_undervoltage(monitors_dir: &Path) -> Option<bool> {
    for entry in fs::read_dir(monitors_dir).ok()?.flatten() {
        let folder = entry.path();

        let name = read_text(folder.join("name")).unwrap_or_default();
        if name.trim() != VOLTAGE_SENSOR_NAME {
            continue;
        }

        let alarm = read_text(folder.join("in0_lcrit_alarm"))?;
        return parse_undervoltage(&alarm);
    }

    None
}

/// How long the machine has been up, from the text of /proc/uptime
/// The file looks like "42307.96 167372.06", the first number is the seconds since the boot
pub fn parse_uptime(text: &str) -> Option<Duration> {
    let seconds: f64 = text.split_whitespace().next()?.parse().ok()?;

    // a negative number, or one that is not a number, is not a duration
    Duration::try_from_secs_f64(seconds).ok()
}

/// The load of the last minute, from the text of /proc/loadavg
/// The file looks like "0.00 0.01 0.05 2/184 172256", the first number is the last minute
pub fn parse_load_average(text: &str) -> Option<f32> {
    let load: f32 = text.split_whitespace().next()?.parse().ok()?;

    (load.is_finite() && load >= 0.0).then_some(load)
}

/// The temperature in degrees celsius, from the text of the temp file of a thermal zone
/// The file looks like "50634", which is thousandths of a degree
pub fn parse_cpu_temperature(text: &str) -> Option<f32> {
    let thousandths: i32 = text.trim().parse().ok()?;

    Some(thousandths as f32 / 1000.0)
}

/// How much of the memory is in use, from 0 to 100, from the text of /proc/meminfo
/// What is in use is the total minus what is available, the free memory alone would count the file cache as in use
pub fn parse_memory_used_percent(text: &str) -> Option<f32> {
    let total_kilobytes = find_kilobytes(text, "MemTotal:")?;
    let available_kilobytes = find_kilobytes(text, "MemAvailable:")?;

    if total_kilobytes == 0 {
        return None;
    }

    let used_kilobytes = total_kilobytes.saturating_sub(available_kilobytes);

    Some(used_kilobytes as f32 / total_kilobytes as f32 * 100.0)
}

// The number of a line like "MemTotal:        3886760 kB"
fn find_kilobytes(text: &str, name: &str) -> Option<u64> {
    let rest = text.lines().find_map(|line| line.strip_prefix(name))?;

    rest.split_whitespace().next()?.parse().ok()
}

/// Whether the power supply dropped too low, from the text of the in0_lcrit_alarm file of the rpi_volt sensor
/// The file holds 1 for an undervoltage and 0 for none
pub fn parse_undervoltage(text: &str) -> Option<bool> {
    match text.trim() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}
