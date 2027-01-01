use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use zugpanel_data::{
    DEFAULT_NOTICE_PRIORITY, FailureLog, Log, Notice, PanelEvent, Reading, SourceUpdate,
    TileRequest,
};
use zugpanel_engine::{Presses, Screen, Tile, Widget, handle_event};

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
            control: None,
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

// ---------------------------------------------------------------------------
// the clock never makes the screen draw more often
// ---------------------------------------------------------------------------

#[test]
fn an_answer_for_a_tile_on_the_shown_page_redraws() {
    let mut panel = panel();

    assert!(handle(&mut panel, a_value_for(0)));
}

#[test]
fn an_answer_for_a_clock_on_the_shown_page_does_not_redraw() {
    let mut panel = panel();
    panel.tiles.push(Tile::new(Widget::Clock).with_page(0));

    assert!(!handle(&mut panel, a_value_for(2)));
}

#[test]
fn a_clock_beside_other_tiles_leaves_their_answers_redrawing() {
    let mut panel = panel();
    panel.tiles.push(Tile::new(Widget::Clock).with_page(0));

    assert!(handle(&mut panel, a_value_for(0)));
}

// ---------------------------------------------------------------------------
// notices only redraw the screen when they are new
// ---------------------------------------------------------------------------

fn a_notice(id: &str) -> Notice {
    Notice {
        id: id.to_string(),
        sent_at: 1_000,
        title: String::new(),
        message: format!("message {id}"),
        priority: DEFAULT_NOTICE_PRIORITY,
    }
}

fn notices_for(source_index: usize, notices: Vec<Notice>) -> PanelEvent {
    PanelEvent::Source(SourceUpdate::Notices {
        source_index,
        result: Ok(notices),
        fetch_duration: Duration::ZERO,
    })
}

fn notices_failing_for(source_index: usize, message: &str) -> PanelEvent {
    PanelEvent::Source(SourceUpdate::Notices {
        source_index,
        result: Err(message.to_string()),
        fetch_duration: Duration::ZERO,
    })
}

// the panel of the tests above, with an events tile on the shown page
fn panel_with_events_on_the_shown_page() -> Panel {
    let mut panel = panel();
    panel.tiles.push(Tile::new(Widget::Events).with_page(0));
    panel.failures = FailureLog::new(
        Log::new(10),
        vec![
            String::from("first"),
            String::from("second"),
            String::from("alerts"),
        ],
    );
    panel
}

#[test]
fn the_first_notices_on_the_shown_page_redraw() {
    let mut panel = panel_with_events_on_the_shown_page();

    assert!(handle(&mut panel, notices_for(2, vec![a_notice("a")])));
}

#[test]
fn the_same_notices_again_do_not_redraw() {
    let mut panel = panel_with_events_on_the_shown_page();
    handle(&mut panel, notices_for(2, vec![a_notice("a")]));

    assert!(!handle(&mut panel, notices_for(2, vec![a_notice("a")])));
}

#[test]
fn a_new_notice_redraws() {
    let mut panel = panel_with_events_on_the_shown_page();
    handle(&mut panel, notices_for(2, vec![a_notice("a")]));

    assert!(handle(
        &mut panel,
        notices_for(2, vec![a_notice("b"), a_notice("a")])
    ));
}

#[test]
fn no_notices_at_all_redraws_once_and_then_not() {
    let mut panel = panel_with_events_on_the_shown_page();

    assert!(handle(&mut panel, notices_for(2, Vec::new())));
    assert!(!handle(&mut panel, notices_for(2, Vec::new())));
}

#[test]
fn notices_for_a_tile_on_another_page_do_not_redraw() {
    let mut panel = panel();
    panel.tiles.push(Tile::new(Widget::Events).with_page(1));

    assert!(!handle(&mut panel, notices_for(2, vec![a_notice("a")])));
}

#[test]
fn notices_for_a_tile_on_another_page_are_kept_for_when_it_is_shown() {
    let mut panel = panel();
    panel.tiles.push(Tile::new(Widget::Events).with_page(1));
    handle(&mut panel, notices_for(2, vec![a_notice("a")]));

    // the same notices again are not new, they were kept
    assert!(!panel.tiles[2].set_notices(Ok(vec![a_notice("a")])));
}

#[test]
fn a_failing_ntfy_server_is_logged_once_with_the_name_of_its_tile() {
    let mut panel = panel_with_events_on_the_shown_page();

    handle(
        &mut panel,
        notices_failing_for(2, "ntfy request failed: refused"),
    );
    handle(
        &mut panel,
        notices_failing_for(2, "ntfy request failed: refused"),
    );

    assert_eq!(
        logged_messages(&panel),
        vec!["alerts: ntfy request failed: refused"]
    );
}

#[test]
fn a_new_failure_redraws_and_the_same_failure_again_does_not() {
    let mut panel = panel_with_events_on_the_shown_page();

    assert!(handle(
        &mut panel,
        notices_failing_for(2, "ntfy said unauthorized (http 401)")
    ));
    assert!(!handle(
        &mut panel,
        notices_failing_for(2, "ntfy said unauthorized (http 401)")
    ));
}

#[test]
fn notices_after_a_failure_redraw() {
    let mut panel = panel_with_events_on_the_shown_page();
    handle(
        &mut panel,
        notices_failing_for(2, "ntfy request failed: refused"),
    );

    assert!(handle(&mut panel, notices_for(2, vec![a_notice("a")])));
}

#[test]
fn notices_for_a_tile_that_does_not_exist_are_ignored() {
    let mut panel = panel();

    assert!(!handle(&mut panel, notices_for(9, vec![a_notice("a")])));
}

// ---------------------------------------------------------------------------
// the talking of an intercom tile
// ---------------------------------------------------------------------------

fn panel_with_an_intercom_tile() -> Panel {
    let (requests, _incoming) = mpsc::channel();

    Panel {
        tiles: vec![Tile::new(Widget::Intercom).with_text("Kitchen", "")],
        screen: Screen::new(2, None),
        presses: Presses::default(),
        requests,
        failures: FailureLog::new(Log::new(10), vec![String::from("first")]),
    }
}

#[test]
fn the_end_of_the_talking_redraws_the_tile_once_the_finger_is_up() {
    let mut panel = panel_with_an_intercom_tile();
    handle(&mut panel, PanelEvent::Press { x: 100.0, y: 100.0 });
    handle(&mut panel, PanelEvent::Release { x: 100.0, y: 100.0 });

    assert!(handle(
        &mut panel,
        PanelEvent::IntercomTalkEnded { tile_index: 0 }
    ));
}

#[test]
fn the_end_of_the_talking_changes_nothing_while_a_finger_is_down_on_the_tile_again() {
    let mut panel = panel_with_an_intercom_tile();
    handle(&mut panel, PanelEvent::Press { x: 100.0, y: 100.0 });
    handle(&mut panel, PanelEvent::Release { x: 100.0, y: 100.0 });
    handle(&mut panel, PanelEvent::Press { x: 100.0, y: 100.0 });

    assert!(!handle(
        &mut panel,
        PanelEvent::IntercomTalkEnded { tile_index: 0 }
    ));
    assert!(panel.presses.is_on_talk_tile(0));
}

#[test]
fn the_end_of_the_talking_of_a_tile_that_does_not_exist_is_ignored() {
    let mut panel = panel_with_an_intercom_tile();

    assert!(!handle(
        &mut panel,
        PanelEvent::IntercomTalkEnded { tile_index: 9 }
    ));
}

// ---------------------------------------------------------------------------
// the buzzing of another panel
// ---------------------------------------------------------------------------

fn kitchen() -> Option<String> {
    Some(String::from("Kitchen"))
}

#[test]
fn a_buzz_puts_the_name_on_the_screen_and_redraws_it() {
    let mut panel = panel();

    let redraw = handle(&mut panel, PanelEvent::IntercomBuzzing(kitchen()));

    assert!(redraw);
    assert_eq!(panel.screen.buzzed_by(), Some("Kitchen"));
}

#[test]
fn a_buzz_that_goes_on_has_nothing_new_to_draw() {
    let mut panel = panel();
    handle(&mut panel, PanelEvent::IntercomBuzzing(kitchen()));

    let redraw = handle(&mut panel, PanelEvent::IntercomBuzzing(kitchen()));

    assert!(!redraw);
}

#[test]
fn the_end_of_the_buzzing_takes_the_name_off_the_screen_and_redraws_it() {
    let mut panel = panel();
    handle(&mut panel, PanelEvent::IntercomBuzzing(kitchen()));

    let redraw = handle(&mut panel, PanelEvent::IntercomBuzzing(None));

    assert!(redraw);
    assert_eq!(panel.screen.buzzed_by(), None);
}

#[test]
fn the_end_of_a_buzzing_that_was_not_shown_has_nothing_to_draw() {
    let mut panel = panel();

    assert!(!handle(&mut panel, PanelEvent::IntercomBuzzing(None)));
}

#[test]
fn a_buzz_wakes_a_sleeping_screen() {
    let mut panel = panel();
    panel.screen.sleep();

    let redraw = handle(&mut panel, PanelEvent::IntercomBuzzing(kitchen()));

    assert!(redraw);
    assert!(!panel.screen.is_asleep());
    assert_eq!(panel.screen.buzzed_by(), Some("Kitchen"));
}

#[test]
fn the_end_of_a_buzzing_does_not_wake_a_sleeping_screen() {
    let mut panel = panel();
    panel.screen.sleep();

    handle(&mut panel, PanelEvent::IntercomBuzzing(None));

    assert!(panel.screen.is_asleep());
}

#[test]
fn a_tap_while_the_buzz_is_shown_presses_nothing_and_sends_nothing() {
    let (requests, incoming) = mpsc::channel();
    let mut panel = Panel {
        tiles: vec![Tile::new(Widget::Buzz).with_text("Kitchen", "")],
        screen: Screen::new(2, None),
        presses: Presses::default(),
        requests,
        failures: FailureLog::new(Log::new(10), vec![String::from("first")]),
    };
    handle(&mut panel, PanelEvent::IntercomBuzzing(kitchen()));

    handle(&mut panel, PanelEvent::Press { x: 100.0, y: 100.0 });
    handle(&mut panel, PanelEvent::Release { x: 100.0, y: 100.0 });

    // the buzz tile is under the buzz screen, and must not start a buzz of its own
    assert!(incoming.try_recv().is_err());
}

// ---------------------------------------------------------------------------
// the talking of another panel
// ---------------------------------------------------------------------------

#[test]
fn talking_puts_the_name_on_the_screen_and_redraws_it() {
    let mut panel = panel();

    let redraw = handle(&mut panel, PanelEvent::IntercomReceiving(kitchen()));

    assert!(redraw);
    assert_eq!(panel.screen.talking_from(), Some("Kitchen"));
}

#[test]
fn talking_that_goes_on_has_nothing_new_to_draw() {
    let mut panel = panel();
    handle(&mut panel, PanelEvent::IntercomReceiving(kitchen()));

    let redraw = handle(&mut panel, PanelEvent::IntercomReceiving(kitchen()));

    assert!(!redraw);
}

#[test]
fn the_end_of_the_talking_takes_the_name_off_the_screen_and_redraws_it() {
    let mut panel = panel();
    handle(&mut panel, PanelEvent::IntercomReceiving(kitchen()));

    let redraw = handle(&mut panel, PanelEvent::IntercomReceiving(None));

    assert!(redraw);
    assert_eq!(panel.screen.talking_from(), None);
}

#[test]
fn the_end_of_a_talking_that_was_not_shown_has_nothing_to_draw() {
    let mut panel = panel();

    assert!(!handle(&mut panel, PanelEvent::IntercomReceiving(None)));
}

#[test]
fn talking_wakes_a_sleeping_screen() {
    let mut panel = panel();
    panel.screen.sleep();

    let redraw = handle(&mut panel, PanelEvent::IntercomReceiving(kitchen()));

    assert!(redraw);
    assert!(!panel.screen.is_asleep());
    assert_eq!(panel.screen.talking_from(), Some("Kitchen"));
}

#[test]
fn the_end_of_a_talking_does_not_wake_a_sleeping_screen() {
    let mut panel = panel();
    panel.screen.sleep();

    handle(&mut panel, PanelEvent::IntercomReceiving(None));

    assert!(panel.screen.is_asleep());
}

#[test]
fn a_tap_while_the_intercom_screen_is_shown_presses_nothing_and_sends_nothing() {
    let (requests, incoming) = mpsc::channel();
    let mut panel = Panel {
        tiles: vec![Tile::new(Widget::Intercom).with_text("Kitchen", "")],
        screen: Screen::new(2, None),
        presses: Presses::default(),
        requests,
        failures: FailureLog::new(Log::new(10), vec![String::from("first")]),
    };
    handle(&mut panel, PanelEvent::IntercomReceiving(kitchen()));

    handle(&mut panel, PanelEvent::Press { x: 100.0, y: 100.0 });
    handle(&mut panel, PanelEvent::Release { x: 100.0, y: 100.0 });

    // the intercom tile is under the intercom screen, and must not start a talk of its own
    assert!(incoming.try_recv().is_err());
}

#[test]
fn a_tap_on_the_intercom_screen_does_not_change_the_page() {
    let mut panel = panel();
    handle(&mut panel, PanelEvent::IntercomReceiving(kitchen()));
    let page_before = panel.screen.active_page();

    handle(&mut panel, PanelEvent::Press { x: 100.0, y: 10.0 });
    handle(&mut panel, PanelEvent::Release { x: 100.0, y: 10.0 });

    assert_eq!(panel.screen.active_page(), page_before);
}

#[test]
fn the_talking_is_on_the_screen_until_its_own_end_even_after_a_tap() {
    let mut panel = panel();
    handle(&mut panel, PanelEvent::IntercomReceiving(kitchen()));

    handle(&mut panel, PanelEvent::Press { x: 100.0, y: 100.0 });
    handle(&mut panel, PanelEvent::Release { x: 100.0, y: 100.0 });

    assert_eq!(panel.screen.talking_from(), Some("Kitchen"));
}

#[test]
fn a_buzz_tile_asks_to_start_and_to_stop_like_an_intercom_tile() {
    let (requests, incoming) = mpsc::channel();
    let mut panel = Panel {
        tiles: vec![Tile::new(Widget::Buzz).with_text("Kitchen", "")],
        screen: Screen::new(2, None),
        presses: Presses::default(),
        requests,
        failures: FailureLog::new(Log::new(10), vec![String::from("first")]),
    };

    handle(&mut panel, PanelEvent::Press { x: 100.0, y: 100.0 });
    handle(&mut panel, PanelEvent::Release { x: 100.0, y: 100.0 });

    assert_eq!(
        incoming.try_recv(),
        Ok(TileRequest::StartTalking { tile_index: 0 })
    );
    assert_eq!(
        incoming.try_recv(),
        Ok(TileRequest::StopTalking { tile_index: 0 })
    );
}
