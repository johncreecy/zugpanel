use std::sync::mpsc::Sender;
use std::time::Duration;

use zugpanel_data::{FailureLog, PanelEvent, SourceUpdate, TileRequest};
use zugpanel_metrics::{FetchKind, Metrics};

use crate::{Presses, Screen, Tile};

/// Hands an event to the tile or the screen it is for, gives true when the screen has to be drawn again
pub fn handle_event(
    event: PanelEvent,
    tiles: &mut [Tile],
    screen: &mut Screen,
    presses: &mut Presses,
    metrics: &Option<Metrics>,
    tile_requests: &Sender<TileRequest>,
    failures: &mut FailureLog,
) -> bool {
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
            // a clock has nothing new in an answer, it shows the time of whatever frame is drawn
            // so it never makes the screen draw more often
            (screen.shows(tile) && !tile.is_clock()) || (logged && screen.shows_log(tiles))
        }
        PanelEvent::Source(SourceUpdate::Notices {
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
            let logged = failures.record_value(source_index, &result);
            let Some(tile) = tiles.get_mut(source_index) else {
                return false;
            };
            // the same notices as before are nothing new, so a quiet server never makes the screen draw again
            let is_new = tile.set_notices(result);
            (is_new && screen.shows(tile)) || (logged && screen.shows_log(tiles))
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
            // holding an intercom tile starts the talking at once
            if let Some(request) = presses.press(screen, tiles, x, y) {
                send_request(request, tiles, tile_requests, failures);
            }
            true
        }
        PanelEvent::Release { x, y } => {
            // a switch stays as it was and shows a spinner, until the answer comes back
            // a thermostat shows its new target at once, and the answer confirms it
            // the page, a pressed tab or a pressed tile may have changed, so the screen is drawn again
            let Some(request) = presses.release(screen, tiles, x, y) else {
                return true;
            };

            send_request(request, tiles, tile_requests, failures);
            true
        }
        PanelEvent::IntercomReceiving(name) => {
            let receiving = name.is_some();

            // a sleeping screen is woken, somebody is talking to this panel
            let woke = receiving && screen.is_asleep();
            if woke {
                screen.wake();
            }

            let mut changed = false;
            for tile in tiles.iter_mut() {
                if tile.set_receiving(receiving) && screen.shows(tile) {
                    changed = true;
                }
            }

            // the screen shows who is talking, over everything, like it does for a buzz
            let overlay_changed = screen.set_talking_from(name);
            changed || woke || overlay_changed
        }
        PanelEvent::IntercomBuzzing(name) => {
            // a sleeping screen is woken, somebody wants this panel
            let woke = name.is_some() && screen.is_asleep();
            if woke {
                screen.wake();
            }

            screen.set_buzzed_by(name) || woke
        }
        PanelEvent::IntercomTalkEnded { tile_index } => {
            // the tile stays pressed for the hold over after the finger came up
            // a finger that is down on it again keeps it pressed
            if presses.is_on_talk_tile(tile_index) {
                return false;
            }
            let Some(tile) = tiles.get_mut(tile_index) else {
                return false;
            };
            tile.set_pressed(false);
            screen.shows(tile)
        }
        PanelEvent::IntercomProblem(message) => {
            failures.log().error(message);
            screen.shows_log(tiles)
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

// Sends a request to the thread that does it, and shows it on the tile when that thread is gone
fn send_request(
    request: TileRequest,
    tiles: &mut [Tile],
    tile_requests: &Sender<TileRequest>,
    failures: &mut FailureLog,
) {
    // without this the tile would wait for an answer that can never come
    if tile_requests.send(request).is_ok() {
        return;
    }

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
                tile.show_target_error("could not send the new value");
            }
        }
        TileRequest::StartTalking { tile_index } | TileRequest::StopTalking { tile_index } => {
            failures.report(tile_index, message);
        }
    }
}
