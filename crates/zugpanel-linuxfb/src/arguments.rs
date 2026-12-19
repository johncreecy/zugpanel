/// What the program was asked to do on the command line
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// No arguments: run the panel
    Run,
    /// Print the version and stop
    ShowVersion,
    /// Print the help and stop
    ShowHelp,
    /// Check this config file and stop
    Check { path: String },
    /// An argument that is not known
    Invalid(String),
}

/// The text of --help
pub const HELP: &str = "zugpanel-linuxfb: a touch panel for Home Assistant, Prometheus and PostgreSQL

Usage:
  zugpanel-linuxfb                  run the panel
  zugpanel-linuxfb --check [FILE]   check a config file and stop, FILE is ZUGPANEL_CONFIG or config/local.yaml by default
  zugpanel-linuxfb --version        print the version and stop
  zugpanel-linuxfb --help           print this and stop

--check loads the file the way the panel does, without running the panel, and does not look at your
tokens and passwords. It prints one line and exits with 0 when the file is good, 1 when it is not.

The panel looks at its config file every second. When the file changes and is good, the panel
restarts itself to run it. When it is not good, the panel keeps running the old config, writes the
reason to the journal and the log tile, and sets zugpanel_config_reload_failed to 1 on /metrics.
";

/// Reads the arguments after the name of the program
/// `default_config_path` is the file --check looks at when it is not given one
pub fn parse_arguments(arguments: &[String], default_config_path: &str) -> Action {
    let Some(first) = arguments.first() else {
        return Action::Run;
    };

    match (first.as_str(), arguments.len()) {
        ("--version" | "-V", 1) => Action::ShowVersion,
        ("--help" | "-h", 1) => Action::ShowHelp,
        ("--check", 1) => Action::Check {
            path: default_config_path.to_string(),
        },
        ("--check", 2) => Action::Check {
            path: arguments[1].clone(),
        },
        _ => Action::Invalid(arguments.join(" ")),
    }
}
