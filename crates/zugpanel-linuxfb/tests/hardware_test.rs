use zugpanel_linuxfb::{parse_board_model, parse_core_count, parse_cpu_name, parse_kilohertz};

// the real text of /proc/cpuinfo on a Raspberry Pi 5, only the first of its four cores
const PI_5_CPU_INFO: &str = "processor\t: 0\n\
BogoMIPS\t: 108.00\n\
Features\t: fp asimd evtstrm aes pmull sha1 sha2 crc32 atomics fphp asimdhp cpuid asimdrdm lrcpc dcpop asimddp\n\
CPU implementer\t: 0x41\n\
CPU architecture: 8\n\
CPU variant\t: 0x4\n\
CPU part\t: 0xd0b\n\
CPU revision\t: 1\n\
\n\
Revision\t: d04170\n\
Model\t\t: Raspberry Pi 5 Model B Rev 1.0\n";

fn pi_4_cpu_info() -> String {
    PI_5_CPU_INFO
        .replace("0xd0b", "0xd08")
        .replace("0x4\n", "0x0\n")
}

// board model

#[test]
fn the_board_model_loses_the_zero_byte_the_kernel_ends_it_with() {
    assert_eq!(
        parse_board_model("Raspberry Pi 5 Model B Rev 1.0\0"),
        Some(String::from("Raspberry Pi 5 Model B Rev 1.0"))
    );
}

#[test]
fn a_board_model_with_a_newline_is_read_too() {
    assert_eq!(
        parse_board_model("Radxa ROCK 5B\n"),
        Some(String::from("Radxa ROCK 5B"))
    );
}

#[test]
fn an_empty_board_model_is_not_known() {
    assert_eq!(parse_board_model(""), None);
    assert_eq!(parse_board_model("\0"), None);
    assert_eq!(parse_board_model("  \n"), None);
}

// cpu name

#[test]
fn the_part_of_a_pi_5_is_a_cortex_a76() {
    assert_eq!(
        parse_cpu_name(PI_5_CPU_INFO),
        Some(String::from("Cortex-A76"))
    );
}

#[test]
fn the_part_of_a_pi_4_is_a_cortex_a72() {
    assert_eq!(
        parse_cpu_name(&pi_4_cpu_info()),
        Some(String::from("Cortex-A72"))
    );
}

#[test]
fn a_part_number_in_capitals_is_read_too() {
    let text = "CPU implementer\t: 0x41\nCPU part\t: 0xD03\n";

    assert_eq!(parse_cpu_name(text), Some(String::from("Cortex-A53")));
}

#[test]
fn a_cpu_that_names_itself_is_called_by_its_name() {
    let text = "processor\t: 0\nmodel name\t: Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz\n";

    assert_eq!(
        parse_cpu_name(text),
        Some(String::from("Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz"))
    );
}

#[test]
fn an_arm_part_that_is_not_in_the_list_shows_its_numbers() {
    let text = "CPU implementer\t: 0x41\nCPU part\t: 0xfff\n";

    assert_eq!(
        parse_cpu_name(text),
        Some(String::from("unknown (0x41 0xfff)"))
    );
}

#[test]
fn a_core_from_another_maker_shows_its_numbers_and_is_not_taken_for_arm() {
    // a part number that is a Cortex-A76 for Arm means something else for another maker
    let text = "CPU implementer\t: 0x42\nCPU part\t: 0xd0b\n";

    assert_eq!(
        parse_cpu_name(text),
        Some(String::from("unknown (0x42 0xd0b)"))
    );
}

#[test]
fn a_cpuinfo_with_no_part_or_name_is_not_known() {
    assert_eq!(parse_cpu_name(""), None);
    assert_eq!(parse_cpu_name("processor\t: 0\n"), None);
    assert_eq!(parse_cpu_name("CPU implementer\t: 0x41\n"), None);
}

#[test]
fn numbers_that_are_not_hexadecimal_are_not_known() {
    let text = "CPU implementer\t: 0x41\nCPU part\t: banana\n";

    assert_eq!(parse_cpu_name(text), None);
}

// core count

#[test]
fn a_range_of_cores_is_counted() {
    assert_eq!(parse_core_count("0-3\n"), Some(4));
    assert_eq!(parse_core_count("0-7"), Some(8));
}

#[test]
fn a_single_core_is_one() {
    assert_eq!(parse_core_count("0\n"), Some(1));
}

#[test]
fn a_list_of_cores_and_ranges_is_counted() {
    assert_eq!(parse_core_count("0-1,3"), Some(3));
    assert_eq!(parse_core_count("0,2,4-5"), Some(4));
}

#[test]
fn a_list_that_is_not_cores_is_not_known() {
    assert_eq!(parse_core_count(""), None);
    assert_eq!(parse_core_count("none"), None);
    assert_eq!(parse_core_count("3-1"), None);
    assert_eq!(parse_core_count("0-"), None);
}

// clocks

#[test]
fn a_clock_is_a_number_of_kilohertz() {
    assert_eq!(parse_kilohertz("2400000\n"), Some(2_400_000));
    assert_eq!(parse_kilohertz("600000"), Some(600_000));
}

#[test]
fn a_clock_that_is_not_a_number_is_not_known() {
    assert_eq!(parse_kilohertz(""), None);
    assert_eq!(parse_kilohertz("fast"), None);
    assert_eq!(parse_kilohertz("2.4"), None);
}
