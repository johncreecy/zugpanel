use std::error::Error;
use std::fs;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use zugpanel_config::{check_file, config_path, load, metrics_device_name};
use zugpanel_data::{FailureLog, Log, PanelEvent, poll_data_sources, run_tile_actions};
use zugpanel_engine::{
    BUILD_ID, BUILD_TIME, FrameStats, LOG_LINES_SHOWN, PageRotation, Presses, Screen, TextRenderer,
    Theme, Tile, Uptime, Widget, handle_event, render, render_config_error,
};
use zugpanel_linuxfb::{
    Action, Backlight, CpuMeter, Framebuffer, HELP, Touch, parse_arguments, read_hostname,
    wait_for_a_config_that_loads, watch_config,
};
use zugpanel_metrics::Metrics;

const ANIMATION_FRAME: Duration = Duration::from_millis(200); // entire screen redraws on each animation frame update
const DATA_SETTLE_TIME: Duration = Duration::from_secs(1); // new data waits this long for the other sources, then they are drawn as one frame
const LOG_CAPACITY: usize = 50; // how many problems the log keeps, the log tile shows the latest few
const DEVICE_TREE_MODEL_PATH: &str = "/sys/firmware/devicetree/base/model"; // the board name on a pi

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match parse_arguments(&arguments, &config_path()) {
        Action::Run => {}
        Action::ShowVersion => {
            println!("zugpanel-linuxfb {BUILD_ID} (built {BUILD_TIME})");
            return Ok(());
        }
        Action::ShowHelp => {
            print!("{HELP}");
            return Ok(());
        }
        Action::Check { path } => {
            // one line, so a person or a tool can read the answer
            match check_file(&path) {
                Ok(summary) => {
                    println!(
                        "ok: {path}: version={} tiles={} pages={} fingerprint={}",
                        summary.version, summary.tiles, summary.pages, summary.fingerprint
                    );
                    for warning in &summary.warnings {
                        eprintln!("warning: {warning}");
                    }
                    return Ok(());
                }
                Err(message) => {
                    eprintln!("{message}");
                    std::process::exit(1);
                }
            }
        }
        Action::Invalid(arguments) => {
            eprintln!("unknown arguments: {arguments}\n\n{HELP}");
            std::process::exit(2);
        }
    }

    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    // how long zugpanel has run, a config reload restarts the program but not this
    let uptime = Uptime::from_environment();

    // a config that does not load is shown on the screen, a black one cannot be told from a broken panel
    // the panel waits there, and runs the config when the file is fixed
    let config = match load() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("{message}");
            // the config is what names another screen, so the usual one is used
            let framebuffer = Framebuffer::default();
            wait_for_a_config_that_loads(config_path(), message, uptime, |reason| {
                show_config_error(&framebuffer, &theme, &mut text_renderer, reason);
            })
        }
    };

    // optional prom metrics server, start if configured
    let metrics = match &config.metrics {
        Some(settings) => {
            let device =
                metrics_device_name(settings.device.as_deref(), read_hostname().as_deref());
            let metrics = Metrics::new(&device, &read_board_model(), BUILD_ID, BUILD_TIME);
            metrics.serve(&settings.listen)?;
            metrics.set_config_loaded(&config.fingerprint);
            Some(metrics)
        }
        None => None,
    };

    // the screen to draw on, /dev/fb0 unless the config names another
    let framebuffer = match &config.display.framebuffer {
        Some(device_path) => Framebuffer::new(device_path)?,
        None => Framebuffer::default(),
    };

    let tile_labels = config.tile_labels;
    let has_system_tile = config.widgets.contains(&Widget::System);
    let has_network_tile = config.widgets.contains(&Widget::Network);
    let has_log_tile = config.widgets.contains(&Widget::Log);
    let has_hardware_tile = config.widgets.contains(&Widget::Hardware);
    let has_screen_tile = config.widgets.contains(&Widget::ScreenInfo);
    // a sleeping screen turns its backlight off, when it has one it may change
    let mut backlight = (config.widgets.contains(&Widget::Sleep) || has_screen_tile)
        .then(Backlight::find)
        .flatten();
    if let Some(backlight) = &mut backlight
        && let Err(message) = backlight.turn_on_if_dark()
    {
        eprintln!("{message}");
    }
    let mut backlight_is_off = false;

    // the problems of the panel, for the log tile and for the journal
    let mut failures = FailureLog::new(Log::new(LOG_CAPACITY), tile_labels.clone());
    // the panel runs a changed config file when it loads, and keeps the old one when it does not
    watch_config(
        config_path(),
        config.fingerprint.clone(),
        failures.log().clone(),
        metrics.clone(),
        uptime,
    );
    let history_requests = config.widgets.iter().map(Widget::history_request).collect();
    let mut tiles: Vec<Tile> = config
        .widgets
        .into_iter()
        .zip(config.tile_pages)
        .zip(tile_labels.iter().zip(config.tile_texts))
        .map(|((widget, page), (label, text))| {
            Tile::new(widget).with_page(page).with_text(label, text)
        })
        .collect();
    // which page is shown, and the nav bar when the config has pages
    let mut screen = Screen::with_grid(config.columns, config.rows, config.pages);
    // a panel that nobody touches can show its pages one after the other
    let mut rotation = PageRotation::new(config.rotate_every, Instant::now());

    // everything that happens arrives here: source answers, taps and finished toggles
    let (events_sender, events) = mpsc::channel();
    poll_data_sources(
        config.sources,
        history_requests,
        config.poll_intervals,
        events_sender.clone(),
    );
    let tile_requests =
        run_tile_actions(config.actions, config.target_actions, events_sender.clone());
    let mut presses = Presses::default();

    // a panel with no touchscreen still shows its tiles
    let tap_sender = events_sender.clone();
    let touch_started = zugpanel_linuxfb::watch_touch(framebuffer.clone(), move |touch| {
        let event = match touch {
            Touch::Down { x, y } => PanelEvent::Press { x, y },
            Touch::Up { x, y } => PanelEvent::Release { x, y },
        };
        // send fails only when the main loop has ended
        let _ = tap_sender.send(event);
    });
    if let Err(message) = touch_started {
        eprintln!("{message}");
    }

    let mut frame_stats = FrameStats::new(uptime, config.version.clone());

    // the cpu use is the change between two readings, so the first reading is taken here
    let mut cpu_meter = CpuMeter::default();
    if has_system_tile {
        cpu_meter.read();
    }
    // when the next frame is drawn, None when the screen is as it should be
    // the first frame is drawn right away, after that only when something on the screen changed
    let mut next_frame_at = Some(Instant::now());
    loop {
        if next_frame_at.is_some_and(|due| due <= Instant::now()) {
            // this frame has everything that came so far
            next_frame_at = None;

            // these tiles show how things are right now, so they are given their numbers before the frame is drawn
            if has_system_tile {
                let system_info = zugpanel_linuxfb::read_system_info(&mut cpu_meter);
                for tile in &mut tiles {
                    tile.set_system_info(system_info.clone());
                }
            }

            if has_network_tile {
                let network_info = zugpanel_linuxfb::read_network_info();
                for tile in &mut tiles {
                    tile.set_network_info(network_info.clone());
                }
            }

            if has_hardware_tile {
                let hardware_info = zugpanel_linuxfb::read_hardware_info();
                for tile in &mut tiles {
                    tile.set_hardware_info(hardware_info.clone());
                }
            }

            if has_screen_tile {
                let mut screen_info = framebuffer.read_screen_info(backlight.as_ref());
                // the grid depends on the size of the screen
                if let Some((width, height)) = screen_info.size {
                    screen.set_size(width as f32, height as f32);
                }
                screen_info.grid = Some(screen.grid());
                for tile in &mut tiles {
                    tile.set_screen_info(screen_info.clone());
                }
            }

            if has_log_tile {
                let entries = failures.log().latest(LOG_LINES_SHOWN);
                for tile in &mut tiles {
                    tile.set_log_entries(entries.clone());
                }
            }

            let mut render_duration = Duration::ZERO;

            let frame_started = Instant::now();
            let frame_times = zugpanel_linuxfb::render(&framebuffer, |width, height| {
                if let Some(metrics) = &metrics {
                    metrics.set_display_size(width, height);
                }

                // a screen narrower than the layout shows it made smaller
                screen.set_size(width as f32, height as f32);
                // the nav bar counts down to the next page, as of the moment of this frame
                screen.set_next_page_in(rotation.time_left(Instant::now()));

                let render_started = Instant::now();
                let frame = render(width, height, &theme, &mut text_renderer, &screen, &tiles);
                render_duration = render_started.elapsed();
                frame
            })?;

            // the Zugpanel info tiles show the numbers of this frame when they are next drawn
            let mut panel_info = frame_stats.finish_frame(render_duration);
            let process_status = zugpanel_linuxfb::read_process_status();
            panel_info.memory_kilobytes = process_status
                .as_deref()
                .and_then(zugpanel_linuxfb::parse_resident_kilobytes);
            panel_info.threads = process_status
                .as_deref()
                .and_then(zugpanel_linuxfb::parse_thread_count);
            for tile in &mut tiles {
                tile.set_panel_info(panel_info.clone());
            }

            if let Some(metrics) = &metrics {
                metrics.record_render(render_duration);
                // everything in the frame that was not drawing: reading the screen info, converting and writing
                metrics.record_frame_write(frame_started.elapsed().saturating_sub(render_duration));
                metrics.record_frame_write_parts(frame_times.convert, frame_times.device_write);
            }
        }

        // the light goes off after the black frame is drawn, and on after the frame that wakes the screen
        if next_frame_at.is_none()
            && screen.is_asleep() != backlight_is_off
            && let Some(backlight) = &mut backlight
        {
            let result = if screen.is_asleep() {
                backlight.turn_off()
            } else {
                backlight.turn_on()
            };
            if let Err(message) = result {
                eprintln!("{message}, the screen is only blanked");
            }
            backlight_is_off = screen.is_asleep();
        }

        let animating = screen.has_animation(&tiles);
        let now = Instant::now();
        let until_next_frame = next_frame_at.map(|due| due.saturating_duration_since(now));
        let wait_limit = longest_wait(animating, rotation.time_left(now), until_next_frame);

        // the event that ended the wait, and everything else that is already waiting
        // all of it is handled before the next frame, so a burst of answers is drawn once
        let mut arrived = Vec::new();
        match wait_for_event(&events, wait_limit)? {
            Some(first_event) => {
                arrived.push(first_event);
                while let Ok(event) = events.try_recv() {
                    arrived.push(event);
                }
            }
            // the wait ran out, an animation is due its next frame
            None => {
                if animating {
                    want_frame_by(&mut next_frame_at, Instant::now());
                }
            }
        }

        for event in arrived {
            let from_a_source = matches!(event, PanelEvent::Source(_));

            // someone is using the screen, the page they are on stays for a whole page time again
            if matches!(event, PanelEvent::Press { .. } | PanelEvent::Release { .. }) {
                rotation.restart(Instant::now());
            }

            let changed_the_screen = handle_event(
                event,
                &mut tiles,
                &mut screen,
                &mut presses,
                &metrics,
                &tile_requests,
                &mut failures,
            );

            if changed_the_screen {
                // new data waits for the other sources, a touch or a finished toggle is drawn right away
                let due = if from_a_source {
                    Instant::now() + DATA_SETTLE_TIME
                } else {
                    Instant::now()
                };
                want_frame_by(&mut next_frame_at, due);
            }
        }

        // the next page is checked after every wait, not only after one that ran out
        // a panel that is slow to draw always has an answer waiting, so its wait never runs out
        if rotation.flip_if_due(&mut screen, Instant::now()) {
            want_frame_by(&mut next_frame_at, Instant::now());
        }
    }
}

// Draws the reason the config did not load on the screen
// a screen that cannot be drawn on is told in the journal, the reason is there as well
fn show_config_error(
    framebuffer: &Framebuffer,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    reason: &str,
) {
    let drawn = zugpanel_linuxfb::render(framebuffer, |width, height| {
        render_config_error(width, height, theme, text_renderer, reason)
    });

    if let Err(error) = drawn {
        eprintln!("could not show the config error on the screen: {error}");
    }
}

// Makes sure a frame is drawn by this time, a frame that is already due sooner stays due then
// so the answers of a burst, which each ask for a frame a second from now, are drawn as one frame
fn want_frame_by(next_frame_at: &mut Option<Instant>, due: Instant) {
    let sooner = next_frame_at.map_or(due, |already_due| already_due.min(due));

    *next_frame_at = Some(sooner);
}

// How long the loop may wait for an event, None is for as long as it takes
// it waits for the soonest of: the next frame of an animation, the next page, and a frame that is due
fn longest_wait(
    animating: bool,
    time_until_next_page: Option<Duration>,
    time_until_frame_is_due: Option<Duration>,
) -> Option<Duration> {
    [
        animating.then_some(ANIMATION_FRAME),
        time_until_next_page,
        time_until_frame_is_due,
    ]
    .into_iter()
    .flatten()
    .min()
}

// wait here until a source answers, the screen is touched or a toggle finishes
// or until the longest wait is over
fn wait_for_event(
    events: &Receiver<PanelEvent>,
    longest_wait: Option<Duration>,
) -> Result<Option<PanelEvent>, Box<dyn Error>> {
    let Some(longest_wait) = longest_wait else {
        return Ok(Some(events.recv()?));
    };

    match events.recv_timeout(longest_wait) {
        Ok(event) => Ok(Some(event)),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(error @ RecvTimeoutError::Disconnected) => Err(error.into()),
    }
}

// The kernel reports the board name with a trailing zero byte
fn read_board_model() -> String {
    match fs::read_to_string(DEVICE_TREE_MODEL_PATH) {
        Ok(model) => model.trim_end_matches('\0').trim().to_string(),
        Err(_) => String::from("unknown"),
    }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_that_nobody_asked_for_is_asked_for_by_the_first_time() {
        let mut next_frame_at = None;
        let due = Instant::now() + Duration::from_secs(1);

        want_frame_by(&mut next_frame_at, due);

        assert_eq!(next_frame_at, Some(due));
    }

    #[test]
    fn a_burst_of_answers_is_drawn_when_the_first_of_them_is_due() {
        let start = Instant::now();
        let first = start + Duration::from_secs(1);
        let mut next_frame_at = None;

        want_frame_by(&mut next_frame_at, first);
        want_frame_by(&mut next_frame_at, start + Duration::from_millis(1_300));
        want_frame_by(&mut next_frame_at, start + Duration::from_millis(1_900));

        assert_eq!(next_frame_at, Some(first));
    }

    #[test]
    fn a_touch_is_drawn_before_data_that_is_waiting_for_the_others() {
        let start = Instant::now();
        let mut next_frame_at = None;
        want_frame_by(&mut next_frame_at, start + Duration::from_secs(1));

        want_frame_by(&mut next_frame_at, start + Duration::from_millis(100));

        assert_eq!(next_frame_at, Some(start + Duration::from_millis(100)));
    }

    #[test]
    fn an_idle_panel_that_does_not_rotate_waits_for_as_long_as_it_takes() {
        assert_eq!(longest_wait(false, None, None), None);
    }

    #[test]
    fn an_animation_waits_for_its_next_frame() {
        assert_eq!(longest_wait(true, None, None), Some(ANIMATION_FRAME));
    }

    #[test]
    fn a_rotating_panel_waits_for_its_next_page() {
        let until_next_page = Duration::from_secs(12);

        assert_eq!(
            longest_wait(false, Some(until_next_page), None),
            Some(until_next_page)
        );
    }

    #[test]
    fn an_animation_that_is_due_before_the_next_page_wins() {
        assert_eq!(
            longest_wait(true, Some(Duration::from_secs(12)), None),
            Some(ANIMATION_FRAME)
        );
    }

    #[test]
    fn a_page_that_is_due_before_the_next_frame_wins() {
        let almost_due = Duration::from_millis(50);

        assert_eq!(longest_wait(true, Some(almost_due), None), Some(almost_due));
    }

    #[test]
    fn a_panel_with_new_data_waits_for_the_frame_that_is_due() {
        let until_frame = Duration::from_millis(700);

        assert_eq!(
            longest_wait(false, None, Some(until_frame)),
            Some(until_frame)
        );
    }

    #[test]
    fn the_frame_that_is_due_soonest_wins() {
        let soon = Duration::from_millis(300);
        let later = Duration::from_secs(12);

        assert_eq!(longest_wait(false, Some(later), Some(soon)), Some(soon));
        assert_eq!(longest_wait(false, Some(soon), Some(later)), Some(soon));
    }

    #[test]
    fn a_frame_that_is_due_now_means_no_waiting_at_all() {
        assert_eq!(
            longest_wait(true, Some(Duration::from_secs(12)), Some(Duration::ZERO)),
            Some(Duration::ZERO)
        );
    }
}
