use std::error::Error;
use std::fs;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use zugpanel_config::load;
use zugpanel_data::{
    FailureLog, Log, PanelEvent, SourceUpdate, TileRequest, poll_data_sources, run_tile_actions,
};
use zugpanel_engine::{
    FrameStats, LOG_LINES_SHOWN, PageRotation, Presses, Screen, TextRenderer, Theme, Tile, Widget,
    render,
};
use zugpanel_linuxfb::{CpuMeter, Framebuffer, Touch};
use zugpanel_metrics::{FetchKind, Metrics};

const POLL_INTERVAL: Duration = Duration::from_secs(5); // how often each source is asked for a value
const ANIMATION_FRAME: Duration = Duration::from_millis(200); // entire screen redraws on each animation frame update
const LOG_CAPACITY: usize = 50; // how many problems the log keeps, the log tile shows the latest few
const DEVICE_TREE_MODEL_PATH: &str = "/sys/firmware/devicetree/base/model"; // the board name on a pi

fn main() -> Result<(), Box<dyn Error>> {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    let config = load()?;

    // optional prom metrics server, start if configured
    let metrics = match &config.metrics {
        Some(settings) => {
            let metrics = Metrics::new(&settings.device, &read_board_model());
            metrics.serve(&settings.listen)?;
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

    // the problems of the panel, for the log tile and for the journal
    let mut failures = FailureLog::new(Log::new(LOG_CAPACITY), tile_labels);
    let history_requests = config.widgets.iter().map(Widget::history_request).collect();
    let mut tiles: Vec<Tile> = config
        .widgets
        .into_iter()
        .zip(config.tile_pages)
        .map(|(widget, page)| Tile::new(widget).with_page(page))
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
        POLL_INTERVAL,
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
        eprintln!("touch input is off: {message}");
    }

    let mut frame_stats = FrameStats::new(POLL_INTERVAL);

    // the cpu use is the change between two readings, so the first reading is taken here
    let mut cpu_meter = CpuMeter::default();
    if has_system_tile {
        cpu_meter.read();
    }
    // the first frame is always drawn, after that only when something on the screen changed
    let mut needs_redraw = true;
    loop {
        if needs_redraw {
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

            if has_log_tile {
                let entries = failures.log().latest(LOG_LINES_SHOWN);
                for tile in &mut tiles {
                    tile.set_log_entries(entries.clone());
                }
            }

            let mut render_duration = Duration::ZERO;

            let frame_started = Instant::now();
            zugpanel_linuxfb::render(&framebuffer, |width, height| {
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

            // the debug tiles show the numbers of this frame when they are next drawn
            let debug_info = frame_stats.finish_frame(render_duration, frame_started.elapsed());
            for tile in &mut tiles {
                tile.set_debug_info(debug_info);
            }

            if let Some(metrics) = &metrics {
                metrics.record_render(render_duration);
                // everything in the frame that was not drawing: reading the screen info, converting and writing
                metrics.record_frame_write(frame_started.elapsed().saturating_sub(render_duration));
            }
        }

        let animating = screen.has_animation(&tiles);
        let wait_limit = longest_wait(animating, rotation.time_left(Instant::now()));
        let event_needs_redraw = match wait_for_event(&events, wait_limit)? {
            Some(event) => {
                // someone is using the screen, the page they are on stays for a whole page time again
                if matches!(event, PanelEvent::Press { .. } | PanelEvent::Release { .. }) {
                    rotation.restart(Instant::now());
                }

                handle_event(
                    event,
                    &mut tiles,
                    &mut screen,
                    &mut presses,
                    &metrics,
                    &tile_requests,
                    &mut failures,
                )
            }
            // the wait ran out, an animation is due its next frame or the next page is due
            None => true,
        };

        // the next page is checked after every wait, not only after one that ran out
        // a panel that is slow to draw always has an answer waiting, so its wait never runs out
        let page_changed = rotation.flip_if_due(&mut screen, Instant::now());

        needs_redraw = event_needs_redraw || page_changed;
    }
}

// How long the loop may wait for an event, None is for as long as it takes
// an animation is due its next frame soon, and a rotating page is due when its time is up
fn longest_wait(animating: bool, time_until_next_page: Option<Duration>) -> Option<Duration> {
    let until_next_frame = animating.then_some(ANIMATION_FRAME);

    match (until_next_frame, time_until_next_page) {
        (Some(frame), Some(page)) => Some(frame.min(page)),
        (Some(wait), None) | (None, Some(wait)) => Some(wait),
        (None, None) => None,
    }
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

fn handle_event(
    event: PanelEvent,
    tiles: &mut [Tile],
    screen: &mut Screen,
    presses: &mut Presses,
    metrics: &Option<Metrics>,
    tile_requests: &Sender<TileRequest>,
    failures: &mut FailureLog,
) -> bool {
    // gives true when the screen has to be drawn again
    // an answer for a tile on another page changes nothing that can be seen
    match event {
        PanelEvent::Source(SourceUpdate::Value {
            source_index,
            result,
            fetch_duration,
        }) => {
            record_fetch(
                metrics,
                failures.tile_label(source_index),
                FetchKind::Value,
                fetch_duration,
                result.is_ok(),
            );
            // a new problem is something to see on a log tile, wherever the failing tile is
            let logged = failures.record_value(source_index, &result);
            let Some(tile) = tiles.get_mut(source_index) else {
                return false;
            };
            tile.record(result);
            screen.shows(tile) || (logged && screen.shows_log(tiles))
        }
        PanelEvent::Source(SourceUpdate::History {
            source_index,
            result,
            fetch_duration,
        }) => {
            record_fetch(
                metrics,
                failures.tile_label(source_index),
                FetchKind::History,
                fetch_duration,
                result.is_ok(),
            );
            let logged = failures.record_history(source_index, &result);
            let Some(tile) = tiles.get_mut(source_index) else {
                return false;
            };
            tile.set_history(result);
            screen.shows(tile) || (logged && screen.shows_log(tiles))
        }
        PanelEvent::Press { x, y } => {
            presses.press(screen, tiles, x, y);
            true
        }
        PanelEvent::Release { x, y } => {
            // a switch stays as it was and shows a spinner, until the answer comes back
            // a thermostat shows its new target at once, and the answer confirms it
            // the page, a pressed tab or a pressed tile may have changed, so the screen is drawn again
            let Some(request) = presses.release(screen, tiles, x, y) else {
                return true;
            };

            // without this the tile would wait for an answer that can never come
            if tile_requests.send(request).is_err() {
                let message = "the request was not sent, its thread has stopped";
                match request {
                    TileRequest::Toggle { tile_index } => {
                        failures.report(tile_index, message);
                        if let Some(tile) = tiles.get_mut(tile_index) {
                            tile.show_toggle_error("could not send the toggle");
                        }
                    }
                    TileRequest::SetTarget { tile_index, .. } => {
                        failures.report(tile_index, message);
                        if let Some(tile) = tiles.get_mut(tile_index) {
                            tile.show_target_error("could not send the temperature");
                        }
                    }
                }
            }
            true
        }
        PanelEvent::TargetFinished { tile_index, result } => {
            let logged = failures.record_target(tile_index, &result);
            let Some(tile) = tiles.get_mut(tile_index) else {
                return false;
            };
            tile.finish_target(result);
            screen.shows(tile) || (logged && screen.shows_log(tiles))
        }
        PanelEvent::ToggleFinished { tile_index, result } => {
            let logged = failures.record_toggle(tile_index, &result);
            let Some(tile) = tiles.get_mut(tile_index) else {
                return false;
            };

            match result {
                Ok(new_value) => tile.finish_toggle(new_value),
                Err(message) => tile.show_toggle_error(&message),
            }
            screen.shows(tile) || (logged && screen.shows_log(tiles))
        }
    }
}

fn record_fetch(
    metrics: &Option<Metrics>,
    label: Option<&str>,
    kind: FetchKind,
    fetch_duration: Duration,
    succeeded: bool,
) {
    let (Some(metrics), Some(label)) = (metrics, label) else {
        return;
    };

    metrics.record_fetch(label, kind, fetch_duration, succeeded);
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
    use zugpanel_data::Reading;

    #[test]
    fn an_idle_panel_that_does_not_rotate_waits_for_as_long_as_it_takes() {
        assert_eq!(longest_wait(false, None), None);
    }

    #[test]
    fn an_animation_waits_for_its_next_frame() {
        assert_eq!(longest_wait(true, None), Some(ANIMATION_FRAME));
    }

    #[test]
    fn a_rotating_panel_waits_for_its_next_page() {
        let until_next_page = Duration::from_secs(12);

        assert_eq!(
            longest_wait(false, Some(until_next_page)),
            Some(until_next_page)
        );
    }

    #[test]
    fn an_animation_that_is_due_before_the_next_page_wins() {
        assert_eq!(
            longest_wait(true, Some(Duration::from_secs(12))),
            Some(ANIMATION_FRAME)
        );
    }

    #[test]
    fn a_page_that_is_due_before_the_next_frame_wins() {
        let almost_due = Duration::from_millis(50);

        assert_eq!(longest_wait(true, Some(almost_due)), Some(almost_due));
    }

    // two pages with one tile each, the first page is shown
    struct Panel {
        tiles: Vec<Tile>,
        screen: Screen,
        presses: Presses,
        requests: Sender<TileRequest>,
        failures: FailureLog,
    }

    fn panel() -> Panel {
        let (requests, _incoming) = mpsc::channel();
        let page_names = Some(vec![String::from("One"), String::from("Two")]);

        Panel {
            tiles: vec![
                Tile::new(Widget::Value).with_page(0),
                Tile::new(Widget::Toggle).with_page(1),
            ],
            screen: Screen::new(2, page_names),
            presses: Presses::default(),
            requests,
            failures: FailureLog::new(
                Log::new(10),
                vec![String::from("first"), String::from("second")],
            ),
        }
    }

    fn handle(panel: &mut Panel, event: PanelEvent) -> bool {
        handle_event(
            event,
            &mut panel.tiles,
            &mut panel.screen,
            &mut panel.presses,
            &None,
            &panel.requests,
            &mut panel.failures,
        )
    }

    fn a_value_for(source_index: usize) -> PanelEvent {
        PanelEvent::Source(SourceUpdate::Value {
            source_index,
            result: Ok(Reading {
                label: String::from("tile"),
                value: 1.0,
                unit: None,
                climate: None,
            }),
            fetch_duration: Duration::ZERO,
        })
    }

    fn a_history_for(source_index: usize) -> PanelEvent {
        PanelEvent::Source(SourceUpdate::History {
            source_index,
            result: Ok(Vec::new()),
            fetch_duration: Duration::ZERO,
        })
    }

    fn a_failure_for(source_index: usize, message: &str) -> PanelEvent {
        PanelEvent::Source(SourceUpdate::Value {
            source_index,
            result: Err(message.to_string()),
            fetch_duration: Duration::ZERO,
        })
    }

    fn logged_messages(panel: &Panel) -> Vec<String> {
        panel
            .failures
            .log()
            .latest(10)
            .into_iter()
            .map(|entry| entry.message)
            .collect()
    }

    #[test]
    fn a_source_that_fails_is_logged_with_the_name_of_its_tile() {
        let mut panel = panel();

        handle(&mut panel, a_failure_for(0, "connection refused"));

        assert_eq!(logged_messages(&panel), vec!["first: connection refused"]);
    }

    #[test]
    fn a_source_that_keeps_failing_the_same_way_is_logged_once() {
        let mut panel = panel();

        handle(&mut panel, a_failure_for(0, "connection refused"));
        handle(&mut panel, a_failure_for(0, "connection refused"));

        assert_eq!(logged_messages(&panel).len(), 1);
    }

    #[test]
    fn a_source_that_answers_is_not_logged() {
        let mut panel = panel();

        handle(&mut panel, a_value_for(0));

        assert!(logged_messages(&panel).is_empty());
    }

    #[test]
    fn a_failure_on_another_page_redraws_when_a_log_tile_is_shown() {
        let mut panel = panel();
        panel.tiles.push(Tile::new(Widget::Log).with_page(0));

        assert!(handle(&mut panel, a_failure_for(1, "connection refused")));
    }

    #[test]
    fn a_failure_on_another_page_does_not_redraw_without_a_log_tile() {
        let mut panel = panel();

        assert!(!handle(&mut panel, a_failure_for(1, "connection refused")));
    }

    #[test]
    fn a_failure_that_was_logged_before_does_not_redraw_a_log_tile_again() {
        let mut panel = panel();
        panel.tiles.push(Tile::new(Widget::Log).with_page(0));
        handle(&mut panel, a_failure_for(1, "connection refused"));

        assert!(!handle(&mut panel, a_failure_for(1, "connection refused")));
    }

    #[test]
    fn a_toggle_that_failed_is_logged() {
        let mut panel = panel();
        let failed = PanelEvent::ToggleFinished {
            tile_index: 1,
            result: Err(String::from("http error 500")),
        };

        handle(&mut panel, failed);

        assert_eq!(
            logged_messages(&panel),
            vec!["second: toggle failed: http error 500"]
        );
    }

    #[test]
    fn a_target_that_failed_is_logged() {
        let mut panel = panel();
        let failed = PanelEvent::TargetFinished {
            tile_index: 0,
            result: Err(String::from("timed out")),
        };

        handle(&mut panel, failed);

        assert_eq!(
            logged_messages(&panel),
            vec!["first: setting the target failed: timed out"]
        );
    }

    #[test]
    fn a_value_for_a_tile_that_is_shown_redraws_the_screen() {
        let mut panel = panel();

        assert!(handle(&mut panel, a_value_for(0)));
    }

    #[test]
    fn a_value_for_a_tile_on_another_page_does_not() {
        let mut panel = panel();

        assert!(!handle(&mut panel, a_value_for(1)));
    }

    #[test]
    fn the_value_for_a_tile_on_another_page_is_still_kept() {
        let mut panel = panel();

        handle(&mut panel, a_value_for(1));

        assert!(panel.tiles[1].has_value());
    }

    #[test]
    fn a_value_for_a_tile_that_is_not_there_changes_nothing() {
        let mut panel = panel();

        assert!(!handle(&mut panel, a_value_for(7)));
    }

    #[test]
    fn history_follows_the_same_rule() {
        let mut panel = panel();

        assert!(handle(&mut panel, a_history_for(0)));
        assert!(!handle(&mut panel, a_history_for(1)));
    }

    #[test]
    fn a_tap_always_redraws_the_screen() {
        let mut panel = panel();

        assert!(handle(&mut panel, PanelEvent::Press { x: 10.0, y: 10.0 }));
        assert!(handle(&mut panel, PanelEvent::Release { x: 10.0, y: 10.0 }));
    }

    #[test]
    fn a_tap_on_a_tab_shows_the_page_and_the_values_for_it_then_redraw() {
        let mut panel = panel();

        // the second tab is at 220 to 440
        handle(&mut panel, PanelEvent::Press { x: 300.0, y: 10.0 });
        handle(&mut panel, PanelEvent::Release { x: 300.0, y: 10.0 });

        assert_eq!(panel.screen.active_page(), 1);
        assert!(handle(&mut panel, a_value_for(1)));
        assert!(!handle(&mut panel, a_value_for(0)));
    }

    #[test]
    fn a_finished_toggle_redraws_only_when_its_tile_is_shown() {
        let mut panel = panel();
        let finished = |tile_index| PanelEvent::ToggleFinished {
            tile_index,
            result: Ok(Some(1.0)),
        };

        assert!(!handle(&mut panel, finished(1)));

        panel.screen.show_page(1);

        assert!(handle(&mut panel, finished(1)));
        assert!(!handle(&mut panel, finished(0)));
    }

    #[test]
    fn a_finished_target_redraws_only_when_its_tile_is_shown() {
        let mut panel = panel();
        let finished = |tile_index| PanelEvent::TargetFinished {
            tile_index,
            result: Ok(Some(21.0)),
        };

        assert!(handle(&mut panel, finished(0)));
        assert!(!handle(&mut panel, finished(1)));
    }
}
