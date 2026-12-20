use std::env;
use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::thread;
use std::time::Duration;

use zugpanel_config::{ConfigWatch, WatchAction, fingerprint, load};
use zugpanel_data::Log;
use zugpanel_engine::Uptime;
use zugpanel_metrics::Metrics;

// how often the config file is looked at
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Watches the config file, and restarts the panel when it changed to something that loads
///
/// A changed file has to stay the same for two looks, so one that is still being written is not loaded
/// A file that does not load is left alone: the panel keeps running the old config, the reason goes to
/// the journal and the log tile, and zugpanel_config_reload_failed is 1 until the file is fixed
///
/// The panel restarts by running its own program again in the same process, so systemd sees nothing
/// and the next frame comes from the new config. If the program was replaced in the meantime,
/// the new one is the one that starts. The uptime carries over to it.
pub fn watch_config(
    config_path: String,
    loaded_fingerprint: String,
    log: Log,
    metrics: Option<Metrics>,
    uptime: Uptime,
) {
    thread::spawn(move || {
        let mut watch = ConfigWatch::new(loaded_fingerprint);
        let mut reported_failed = false;

        loop {
            thread::sleep(LOOK_EVERY);

            // a file that is being replaced may be missing for a moment
            let Ok(text) = fs::read_to_string(&config_path) else {
                continue;
            };
            let current_fingerprint = fingerprint(&text);

            if watch.look(&current_fingerprint) == WatchAction::Reload {
                match load() {
                    Ok(_) => {
                        eprintln!("config changed and loads, restarting to run it");
                        let error = restart_in_place(uptime);
                        // only reached when the restart did not happen
                        log.error(format!("config reload: could not restart: {error}"));
                        watch.load_failed(&current_fingerprint);
                    }
                    Err(message) => {
                        log.error(format!(
                            "config not reloaded, the old one keeps running: {message}"
                        ));
                        watch.load_failed(&current_fingerprint);
                    }
                }
            }

            let failed = watch.last_load_failed();
            if failed != reported_failed {
                if let Some(metrics) = &metrics {
                    metrics.set_config_reload_failed(failed);
                }
                reported_failed = failed;
            }
        }
    });
}

/// For a panel whose config did not load when it started: waits for the file to be fixed
///
/// `show` is given the reason the config does not load, now and again each time the file
/// changes to something else that does not load, so the screen always says what is wrong now
/// When the file loads the panel restarts to run it, the way `watch_config` does, and this never returns
pub fn wait_for_a_config_that_loads(
    config_path: String,
    reason: String,
    uptime: Uptime,
    mut show: impl FnMut(&str),
) -> ! {
    show(&reason);

    // what is in the file now is what did not load, a file that cannot be read has no fingerprint
    let failed_fingerprint = fs::read_to_string(&config_path)
        .map(|text| fingerprint(&text))
        .unwrap_or_default();
    let mut watch = ConfigWatch::new(failed_fingerprint);

    loop {
        thread::sleep(LOOK_EVERY);

        // a file that is being replaced may be missing for a moment
        let Ok(text) = fs::read_to_string(&config_path) else {
            continue;
        };
        let current_fingerprint = fingerprint(&text);

        if watch.look(&current_fingerprint) != WatchAction::Reload {
            continue;
        }

        match load() {
            Ok(_) => {
                eprintln!("config loads now, restarting to run it");
                let error = restart_in_place(uptime);
                // only reached when the restart did not happen
                show(&format!(
                    "the config loads now, but the panel could not restart: {error}"
                ));
            }
            Err(message) => {
                eprintln!("{message}");
                show(&message);
            }
        }
        watch.load_failed(&current_fingerprint);
    }
}

// Runs the program again in this same process, with the same arguments
// The program is told how long zugpanel has run, so its uptime does not start over
// This only returns when that did not work
fn restart_in_place(uptime: Uptime) -> io::Error {
    // the name the program was started with, a program that was replaced while it ran has no usable
    // name from the system, and the name it was started with is the new one
    let program = env::args_os().next().ok_or(io::ErrorKind::NotFound);

    match program {
        Ok(program) => {
            let mut command = Command::new(program);
            command.args(env::args_os().skip(1));
            uptime.hand_over_to(&mut command);
            command.exec()
        }
        Err(kind) => io::Error::from(kind),
    }
}
