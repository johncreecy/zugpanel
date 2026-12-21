use std::fs;
use std::path::Path;
use std::time::Duration;

use zugpanel_engine::SystemInfo;

const UPTIME_PATH: &str = "/proc/uptime";
const LOAD_PATH: &str = "/proc/loadavg";
const MEMORY_PATH: &str = "/proc/meminfo";
const PROCESS_STATUS_PATH: &str = "/proc/self/status";
const TEMPERATURE_PATH: &str = "/sys/class/thermal/thermal_zone0/temp";
const HARDWARE_MONITORS_DIR: &str = "/sys/class/hwmon";
const CPU_TIMES_PATH: &str = "/proc/stat";
const HOSTNAME_PATH: &str = "/proc/sys/kernel/hostname";

// The name of the sensor that reports the power supply of a Raspberry Pi
const VOLTAGE_SENSOR_NAME: &str = "rpi_volt";

/// Remembers the cpu times of the last reading, how busy the cpu is is the change between two readings
#[derive(Default)]
pub struct CpuMeter {
    previous: Option<CpuTimes>,
}

impl CpuMeter {
    /// How busy the cpu has been since the last call, from 0 to 100
    /// The first call has nothing to compare with and gives None
    pub fn read(&mut self) -> Option<f32> {
        let current = read_text(CPU_TIMES_PATH).and_then(|text| parse_cpu_times(&text))?;

        self.update(current)
    }

    /// Like `read`, with the cpu times given
    pub fn update(&mut self, current: CpuTimes) -> Option<f32> {
        let used_percent = self
            .previous
            .and_then(|previous| cpu_used_percent(previous, current));

        // two readings with no time between them keep the older one, so the next has something to compare with
        // counters that went backwards, like when a core went offline, start over from the new reading
        let no_time_passed = self
            .previous
            .is_some_and(|previous| previous.total == current.total);
        if !no_time_passed {
            self.previous = Some(current);
        }

        used_percent
    }
}

/// Reads what the machine reports about itself
/// A number the machine does not have, like the power sensor on a Mac or a Pi without one, is None
pub fn read_system_info(cpu_meter: &mut CpuMeter) -> SystemInfo {
    let memory_text = read_text(MEMORY_PATH);

    SystemInfo {
        hostname: read_hostname(),
        cpu_used_percent: cpu_meter.read(),
        cpu_temperature_celsius: read_text(TEMPERATURE_PATH)
            .and_then(|text| parse_cpu_temperature(&text)),
        memory_used_percent: memory_text.as_deref().and_then(parse_memory_used_percent),
        memory_total_kilobytes: memory_text
            .as_deref()
            .and_then(parse_memory_total_kilobytes),
        load_average: read_text(LOAD_PATH).and_then(|text| parse_load_average(&text)),
        uptime: read_text(UPTIME_PATH).and_then(|text| parse_uptime(&text)),
        undervoltage: read_undervoltage(Path::new(HARDWARE_MONITORS_DIR)),
    }
}

// The text of a file, or None when it is missing or cannot be read
pub(crate) fn read_text(path: impl AsRef<Path>) -> Option<String> {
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

/// The memory this program holds in kilobytes (resident set size), from the text of /proc/self/status
pub fn parse_resident_kilobytes(text: &str) -> Option<u64> {
    find_kilobytes(text, "VmRSS:")
}

/// How many threads this program runs, from the text of /proc/self/status
pub fn parse_thread_count(text: &str) -> Option<u64> {
    find_kilobytes(text, "Threads:")
}

/// The text of /proc/self/status, what the system says about this program, `None` when it cannot be read
pub fn read_process_status() -> Option<String> {
    read_text(PROCESS_STATUS_PATH)
}

/// The memory of the machine in kilobytes, from the text of /proc/meminfo
pub fn parse_memory_total_kilobytes(text: &str) -> Option<u64> {
    find_kilobytes(text, "MemTotal:")
}

/// The name of this machine, `None` when it cannot be read
pub fn read_hostname() -> Option<String> {
    read_text(HOSTNAME_PATH).and_then(|text| parse_hostname(&text))
}

/// The name of the machine, from the text of /proc/sys/kernel/hostname
pub fn parse_hostname(text: &str) -> Option<String> {
    let hostname = text.trim();

    if hostname.is_empty() {
        None
    } else {
        Some(hostname.to_string())
    }
}

/// How many ticks the cpu has spent in total and how many of them idle
/// The ticks only ever count up, so what the cpu did in a time is the difference of two readings
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CpuTimes {
    pub total: u64,
    pub idle: u64,
}

/// The cpu times of all cores together, from the text of /proc/stat
/// The first line looks like "cpu  4705 150 1120 16250 520 0 17 0 0 0", the numbers are
/// user, nice, system, idle, iowait, irq, softirq, steal, guest and guest_nice
pub fn parse_cpu_times(text: &str) -> Option<CpuTimes> {
    let line = text.lines().next()?;
    let mut fields = line.split_whitespace();

    if fields.next()? != "cpu" {
        return None;
    }

    let ticks: Vec<u64> = fields
        .map(|field| field.parse().ok())
        .collect::<Option<_>>()?;

    // guest time is already part of user time, so only the first 8 numbers are added
    if ticks.len() < 5 {
        return None;
    }
    let total = ticks.iter().take(8).sum();
    let idle = ticks[3] + ticks[4];

    Some(CpuTimes { total, idle })
}

/// How busy the cpu was between two readings, from 0 to 100
/// None when no time passed, or when the counters went backwards
pub fn cpu_used_percent(previous: CpuTimes, current: CpuTimes) -> Option<f32> {
    let total = current.total.checked_sub(previous.total)?;
    let idle = current.idle.checked_sub(previous.idle)?;

    if total == 0 {
        return None;
    }

    let busy = total.saturating_sub(idle);

    Some((busy as f32 / total as f32 * 100.0).clamp(0.0, 100.0))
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
