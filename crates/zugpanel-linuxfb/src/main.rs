use std::error::Error;
use std::fs;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use zugpanel_config::load;
use zugpanel_data::{PanelEvent, SourceUpdate, TileRequest, poll_data_sources, run_tile_actions};
use zugpanel_engine::{FrameStats, Presses, Screen, TextRenderer, Theme, Tile, Widget, render};
use zugpanel_linuxfb::{CpuMeter, Framebuffer, Touch};
use zugpanel_metrics::{FetchKind, Metrics};

const POLL_INTERVAL: Duration = Duration::from_secs(5); // how often each source is asked for a value
const ANIMATION_FRAME: Duration = Duration::from_millis(200); // entire screen redraws on each animation frame update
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
    let history_requests = config.widgets.iter().map(Widget::history_request).collect();
    let mut tiles: Vec<Tile> = config
        .widgets
        .into_iter()
        .zip(config.tile_pages)
        .map(|(widget, page)| Tile::new(widget).with_page(page))
        .collect();
    // which page is shown, and the nav bar when the config has pages
    let mut screen = Screen::with_grid(config.columns, config.rows, config.pages);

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
            let mut render_duration = Duration::ZERO;

            let frame_started = Instant::now();
            zugpanel_linuxfb::render(&framebuffer, |width, height| {
                if let Some(metrics) = &metrics {
                    metrics.set_display_size(width, height);
                }

                // a screen narrower than the layout shows it made smaller
                screen.set_size(width as f32, height as f32);

                let render_started = Instant::now();
                let frame = render(width, height, &theme, &mut text_renderer, &screen, &tiles);
                render_duration = render_started.elapsed();
                frame
            })?;

            // system tile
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
        needs_redraw = match wait_for_event(&events, animating)? {
            Some(event) => handle_event(
                event,
                &mut tiles,
                &mut screen,
                &mut presses,
                &metrics,
                &tile_labels,
                &tile_requests,
            ),
            // the wait ran out, an animation is due its next frame
            None => true,
        };
    }
}

// wait here until a source answers, the screen is touched or a toggle finishes
fn wait_for_event(
    events: &Receiver<PanelEvent>,
    animating: bool,
) -> Result<Option<PanelEvent>, Box<dyn Error>> {
    if !animating {
        return Ok(Some(events.recv()?));
    }

    match events.recv_timeout(ANIMATION_FRAME) {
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
    tile_labels: &[String],
    tile_requests: &Sender<TileRequest>,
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
                tile_labels,
                source_index,
                FetchKind::Value,
                fetch_duration,
                result.is_ok(),
            );
            let Some(tile) = tiles.get_mut(source_index) else {
                return false;
            };
            tile.record(result);
            screen.shows(tile)
        }
        PanelEvent::Source(SourceUpdate::History {
            source_index,
            result,
            fetch_duration,
        }) => {
            record_fetch(
                metrics,
                tile_labels,
                source_index,
                FetchKind::History,
                fetch_duration,
                result.is_ok(),
            );
            let Some(tile) = tiles.get_mut(source_index) else {
                return false;
            };
            tile.set_history(result);
            screen.shows(tile)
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
                eprintln!("the request was not sent, its thread has stopped");
                match request {
                    TileRequest::Toggle { tile_index } => {
                        if let Some(tile) = tiles.get_mut(tile_index) {
                            tile.show_toggle_error("could not send the toggle");
                        }
                    }
                    TileRequest::SetTarget { tile_index, .. } => {
                        if let Some(tile) = tiles.get_mut(tile_index) {
                            tile.show_target_error("could not send the temperature");
                        }
                    }
                }
            }
            true
        }
        PanelEvent::TargetFinished { tile_index, result } => {
            let Some(tile) = tiles.get_mut(tile_index) else {
                return false;
            };
            tile.finish_target(result);
            screen.shows(tile)
        }
        PanelEvent::ToggleFinished { tile_index, result } => {
            let Some(tile) = tiles.get_mut(tile_index) else {
                return false;
            };

            match result {
                Ok(new_value) => tile.finish_toggle(new_value),
                Err(message) => tile.show_toggle_error(&message),
            }
            screen.shows(tile)
        }
    }
}

fn record_fetch(
    metrics: &Option<Metrics>,
    tile_labels: &[String],
    source_index: usize,
    kind: FetchKind,
    fetch_duration: Duration,
    succeeded: bool,
) {
    let (Some(metrics), Some(label)) = (metrics, tile_labels.get(source_index)) else {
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

    // two pages with one tile each, the first page is shown
    struct Panel {
        tiles: Vec<Tile>,
        screen: Screen,
        presses: Presses,
        requests: Sender<TileRequest>,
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
        }
    }

    fn handle(panel: &mut Panel, event: PanelEvent) -> bool {
        handle_event(
            event,
            &mut panel.tiles,
            &mut panel.screen,
            &mut panel.presses,
            &None,
            &[],
            &panel.requests,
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
