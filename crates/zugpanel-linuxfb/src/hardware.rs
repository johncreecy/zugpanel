use zugpanel_engine::HardwareInfo;

use crate::system::read_text;

const MODEL_PATH: &str = "/proc/device-tree/model";
const CPU_INFO_PATH: &str = "/proc/cpuinfo";
const ONLINE_CORES_PATH: &str = "/sys/devices/system/cpu/online";
const CLOCK_PATH: &str = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq";
const MAX_CLOCK_PATH: &str = "/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq";

// the number that says a core was designed by Arm
const ARM_IMPLEMENTER: u32 = 0x41;

// the part numbers of the cores that Raspberry Pis have had, and a few more that are likely to come
const ARM_PARTS: [(u32, &str); 16] = [
    (0xb76, "ARM1176"),
    (0xc07, "Cortex-A7"),
    (0xd01, "Cortex-A32"),
    (0xd03, "Cortex-A53"),
    (0xd04, "Cortex-A35"),
    (0xd05, "Cortex-A55"),
    (0xd07, "Cortex-A57"),
    (0xd08, "Cortex-A72"),
    (0xd09, "Cortex-A73"),
    (0xd0a, "Cortex-A75"),
    (0xd0b, "Cortex-A76"),
    (0xd0c, "Neoverse-N1"),
    (0xd0d, "Cortex-A77"),
    (0xd41, "Cortex-A78"),
    (0xd44, "Cortex-X1"),
    (0xd4a, "Neoverse-E1"),
];

/// Reads what the machine knows about its board and its cpu
/// Anything it does not tell, like the clock of a machine that does not change it, is None
pub fn read_hardware_info() -> HardwareInfo {
    let cpu_info = read_text(CPU_INFO_PATH);

    HardwareInfo {
        model: read_text(MODEL_PATH).and_then(|text| parse_board_model(&text)),
        cpu_name: cpu_info.as_deref().and_then(parse_cpu_name),
        core_count: read_text(ONLINE_CORES_PATH).and_then(|text| parse_core_count(&text)),
        clock_kilohertz: read_text(CLOCK_PATH).and_then(|text| parse_kilohertz(&text)),
        max_clock_kilohertz: read_text(MAX_CLOCK_PATH).and_then(|text| parse_kilohertz(&text)),
        // what this program was built for, which is what the machine runs
        architecture: Some(std::env::consts::ARCH.to_string()),
    }
}

/// The board, from the text of /proc/device-tree/model
/// The kernel ends it with a zero byte
pub fn parse_board_model(text: &str) -> Option<String> {
    let model = text.trim_matches(|letter: char| letter == '\0' || letter.is_whitespace());

    if model.is_empty() {
        None
    } else {
        Some(model.to_string())
    }
}

/// The kind of core, from the text of /proc/cpuinfo
/// Some kernels name the cpu on a line like "model name : Intel(R) Core(TM) i5", that is used
/// An Arm cpu has only numbers, "CPU implementer : 0x41" and "CPU part : 0xd0b", which are looked up
pub fn parse_cpu_name(text: &str) -> Option<String> {
    if let Some(name) = value_of(text, "model name").filter(|name| !name.is_empty()) {
        return Some(name.to_string());
    }

    let implementer = parse_hexadecimal(value_of(text, "CPU implementer")?)?;
    let part = parse_hexadecimal(value_of(text, "CPU part")?)?;

    if implementer == ARM_IMPLEMENTER {
        let known = ARM_PARTS.iter().find(|(number, _)| *number == part);

        if let Some((_, name)) = known {
            return Some(name.to_string());
        }
    }

    Some(format!("unknown ({implementer:#x} {part:#x})"))
}

// The value of the first line that starts with a name, like "CPU part" in "CPU part\t: 0xd0b"
fn value_of<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;

        (key.trim() == name).then(|| value.trim())
    })
}

// A number like 0xd0b
fn parse_hexadecimal(text: &str) -> Option<u32> {
    let digits = text.trim().strip_prefix("0x")?;

    u32::from_str_radix(digits, 16).ok()
}

/// How many cores are on, from the text of /sys/devices/system/cpu/online
/// The file is a list of cores and ranges of cores, like "0-3" or "0-1,3"
pub fn parse_core_count(text: &str) -> Option<usize> {
    let mut count = 0;

    for part in text.trim().split(',') {
        match part.split_once('-') {
            Some((first, last)) => {
                let first: usize = first.trim().parse().ok()?;
                let last: usize = last.trim().parse().ok()?;

                if last < first {
                    return None;
                }
                count += last - first + 1;
            }
            None => {
                let _core: usize = part.trim().parse().ok()?;
                count += 1;
            }
        }
    }

    Some(count)
}

/// A clock in kilohertz, from the text of a file in /sys/devices/system/cpu/cpu0/cpufreq
/// The file looks like "2400000"
pub fn parse_kilohertz(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}
