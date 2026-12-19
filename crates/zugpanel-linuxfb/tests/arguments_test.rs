use zugpanel_linuxfb::{Action, HELP, parse_arguments};

const DEFAULT_PATH: &str = "config/local.yaml";

fn arguments(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

#[test]
fn no_arguments_runs_the_panel() {
    assert_eq!(parse_arguments(&[], DEFAULT_PATH), Action::Run);
}

#[test]
fn version_is_asked_with_a_long_or_a_short_flag() {
    assert_eq!(
        parse_arguments(&arguments(&["--version"]), DEFAULT_PATH),
        Action::ShowVersion
    );
    assert_eq!(
        parse_arguments(&arguments(&["-V"]), DEFAULT_PATH),
        Action::ShowVersion
    );
}

#[test]
fn help_is_asked_with_a_long_or_a_short_flag() {
    assert_eq!(
        parse_arguments(&arguments(&["--help"]), DEFAULT_PATH),
        Action::ShowHelp
    );
    assert_eq!(
        parse_arguments(&arguments(&["-h"]), DEFAULT_PATH),
        Action::ShowHelp
    );
}

#[test]
fn check_with_a_file_checks_that_file() {
    assert_eq!(
        parse_arguments(&arguments(&["--check", "other.yaml"]), DEFAULT_PATH),
        Action::Check {
            path: String::from("other.yaml")
        }
    );
}

#[test]
fn check_without_a_file_checks_the_one_the_panel_would_load() {
    assert_eq!(
        parse_arguments(&arguments(&["--check"]), DEFAULT_PATH),
        Action::Check {
            path: String::from(DEFAULT_PATH)
        }
    );
}

#[test]
fn anything_else_is_invalid() {
    assert_eq!(
        parse_arguments(&arguments(&["--bogus"]), DEFAULT_PATH),
        Action::Invalid(String::from("--bogus"))
    );
    assert_eq!(
        parse_arguments(&arguments(&["--check", "a.yaml", "b.yaml"]), DEFAULT_PATH),
        Action::Invalid(String::from("--check a.yaml b.yaml"))
    );
    assert_eq!(
        parse_arguments(&arguments(&["--version", "extra"]), DEFAULT_PATH),
        Action::Invalid(String::from("--version extra"))
    );
}

#[test]
fn the_help_text_names_every_flag() {
    for flag in [
        "--check",
        "--version",
        "--help",
        "zugpanel_config_reload_failed",
    ] {
        assert!(HELP.contains(flag), "the help does not mention {flag}");
    }
}
