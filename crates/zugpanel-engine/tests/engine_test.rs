use std::net::IpAddr;
use std::time::Duration;

use tiny_skia::Pixmap;
use zugpanel_data::{Control, DEFAULT_NOTICE_PRIORITY, LogEntry, Notice, Reading, TileRequest};
use zugpanel_engine::{
    ClockInfo, GraphOptions, HardwareInfo, History, NetworkInfo, PanelInfo, Presses, Screen,
    SystemInfo, TextRenderer, Theme, Tile, Widget, render, toggle_tile_at,
};

// on a screen of 1024 by 768 the tiles start at 32 pixels and share the room, so they are 464 wide and 336 tall
// with 32 between them, the first is at 32 to 496 and the second at 528 to 992
const INSIDE_FIRST_TILE: (f32, f32) = (100.0, 100.0);
const INSIDE_SECOND_TILE: (f32, f32) = (600.0, 100.0);
const IN_THE_GAP_BETWEEN: (f32, f32) = (512.0, 100.0);
const IN_THE_MARGIN: (f32, f32) = (10.0, 10.0);
const BELOW_THE_TILES: (f32, f32) = (100.0, 500.0);

fn reading(value: f64) -> Reading {
    Reading {
        label: String::from("light"),
        value,
        unit: None,
        control: None,
    }
}

fn toggle_tile(value: f64) -> Tile {
    let mut tile = Tile::new(Widget::Toggle);
    tile.record(Ok(reading(value)));
    tile
}

fn value_tile() -> Tile {
    let mut tile = Tile::new(Widget::Value);
    tile.record(Ok(reading(1.0)));
    tile
}

fn tap(tiles: &[Tile], position: (f32, f32)) -> Option<usize> {
    toggle_tile_at(&Screen::new(2, None), tiles, position.0, position.1)
}

fn drawn(tiles: &[Tile]) -> Pixmap {
    drawn_with(&Screen::new(2, None), tiles)
}

fn drawn_with(screen: &Screen, tiles: &[Tile]) -> Pixmap {
    let theme = Theme::dark();
    match render(1024, 700, &theme, &mut TextRenderer::new(), screen, tiles) {
        Some(pixmap) => pixmap,
        None => panic!("the frame was not drawn"),
    }
}

// How many pixels are exactly this color
fn pixels_with_color(pixmap: &Pixmap, color: tiny_skia::Color) -> usize {
    let wanted = color.to_color_u8();

    pixmap
        .pixels()
        .iter()
        .filter(|pixel| {
            pixel.red() == wanted.red()
                && pixel.green() == wanted.green()
                && pixel.blue() == wanted.blue()
        })
        .count()
}

// the switch track is 160 by 80 pixels, so it fills thousands of pixels
// blended edges of text can land on the same color by chance, but only a handful of pixels
const A_SWITCH_TRACK_AT_LEAST: usize = 5000;
const BLENDED_EDGES_AT_MOST: usize = 500;

#[test]
fn a_tap_inside_a_toggle_tile_finds_that_tile() {
    let tiles = [toggle_tile(1.0), toggle_tile(0.0)];

    assert_eq!(tap(&tiles, INSIDE_FIRST_TILE), Some(0));
    assert_eq!(tap(&tiles, INSIDE_SECOND_TILE), Some(1));
}

#[test]
fn a_tap_in_the_gap_between_tiles_finds_nothing() {
    let tiles = [toggle_tile(1.0), toggle_tile(0.0)];

    assert_eq!(tap(&tiles, IN_THE_GAP_BETWEEN), None);
}

#[test]
fn a_tap_outside_every_tile_finds_nothing() {
    let tiles = [toggle_tile(1.0)];

    assert_eq!(tap(&tiles, IN_THE_MARGIN), None);
    assert_eq!(tap(&tiles, BELOW_THE_TILES), None);
}

#[test]
fn a_tap_on_a_tile_that_is_not_a_toggle_finds_nothing() {
    let tiles = [value_tile(), toggle_tile(0.0)];

    assert_eq!(tap(&tiles, INSIDE_FIRST_TILE), None);
    assert_eq!(tap(&tiles, INSIDE_SECOND_TILE), Some(1));
}

#[test]
fn a_tap_with_no_tiles_finds_nothing() {
    assert_eq!(tap(&[], INSIDE_FIRST_TILE), None);
}

#[test]
fn a_toggle_tile_that_has_not_answered_yet_can_still_be_tapped() {
    let tiles = [Tile::new(Widget::Toggle)];

    assert_eq!(tap(&tiles, INSIDE_FIRST_TILE), Some(0));
}

#[test]
fn an_on_toggle_is_drawn_with_the_on_color() {
    let theme = Theme::dark();

    let on = drawn(&[toggle_tile(1.0)]);
    let off = drawn(&[toggle_tile(0.0)]);

    assert!(pixels_with_color(&on, theme.toggle_on) >= A_SWITCH_TRACK_AT_LEAST);
    assert_eq!(pixels_with_color(&off, theme.toggle_on), 0);
}

#[test]
fn an_off_toggle_is_drawn_with_the_off_color() {
    let theme = Theme::dark();

    let on = drawn(&[toggle_tile(1.0)]);
    let off = drawn(&[toggle_tile(0.0)]);

    assert!(pixels_with_color(&off, theme.toggle_off) >= A_SWITCH_TRACK_AT_LEAST);
    assert!(pixels_with_color(&on, theme.toggle_off) <= BLENDED_EDGES_AT_MOST);
}

#[test]
fn a_toggle_that_has_not_answered_has_no_switch() {
    let theme = Theme::dark();

    let waiting = drawn(&[Tile::new(Widget::Toggle)]);

    assert_eq!(pixels_with_color(&waiting, theme.toggle_on), 0);
    assert!(pixels_with_color(&waiting, theme.toggle_off) <= BLENDED_EDGES_AT_MOST);
}

fn lock_tile(value: f64) -> Tile {
    let mut tile = Tile::new(Widget::Lock);
    tile.record(Ok(reading(value)));
    tile
}

#[test]
fn a_tap_inside_a_lock_tile_finds_that_tile() {
    let tiles = [lock_tile(1.0)];

    assert_eq!(tap(&tiles, INSIDE_FIRST_TILE), Some(0));
}

#[test]
fn an_unlocked_lock_is_drawn_with_the_active_color() {
    let theme = Theme::dark();

    let unlocked = drawn(&[lock_tile(0.0)]);
    let locked = drawn(&[lock_tile(1.0)]);

    assert!(pixels_with_color(&unlocked, theme.toggle_on) >= A_SWITCH_TRACK_AT_LEAST);
    assert_eq!(pixels_with_color(&locked, theme.toggle_on), 0);
}

#[test]
fn a_locked_lock_is_drawn_with_the_off_color() {
    let theme = Theme::dark();

    let locked = drawn(&[lock_tile(1.0)]);
    let unlocked = drawn(&[lock_tile(0.0)]);

    assert!(pixels_with_color(&locked, theme.toggle_off) >= A_SWITCH_TRACK_AT_LEAST);
    assert!(pixels_with_color(&unlocked, theme.toggle_off) <= BLENDED_EDGES_AT_MOST);
}

#[test]
fn a_lock_that_has_not_answered_yet_can_still_be_tapped() {
    let tiles = [Tile::new(Widget::Lock)];

    assert_eq!(tap(&tiles, INSIDE_FIRST_TILE), Some(0));
}

// the card is 440 by 300 pixels, nearly all of it is the card color
const MOST_OF_A_CARD: usize = 100_000;

#[test]
fn a_pressed_toggle_has_a_lighter_card() {
    let theme = Theme::dark();
    let mut pressed = toggle_tile(1.0);
    pressed.set_pressed(true);

    let resting = drawn(&[toggle_tile(1.0)]);
    let held = drawn(&[pressed]);

    assert!(pixels_with_color(&resting, theme.card) >= MOST_OF_A_CARD);
    assert!(pixels_with_color(&resting, theme.card_pressed) <= BLENDED_EDGES_AT_MOST);
    assert!(pixels_with_color(&held, theme.card_pressed) >= MOST_OF_A_CARD);
    assert!(pixels_with_color(&held, theme.card) <= BLENDED_EDGES_AT_MOST);
}

#[test]
fn a_waiting_toggle_looks_different_from_a_resting_one() {
    let mut waiting = toggle_tile(1.0);
    waiting.start_toggle();

    let resting_frame = drawn(&[toggle_tile(1.0)]);
    let waiting_frame = drawn(&[waiting]);

    assert_ne!(resting_frame.data(), waiting_frame.data());
}

#[test]
fn a_waiting_toggle_keeps_its_switch_where_it_was() {
    let theme = Theme::dark();
    let mut waiting_on = toggle_tile(1.0);
    waiting_on.start_toggle();
    let mut waiting_off = toggle_tile(0.0);
    waiting_off.start_toggle();

    let on = drawn(&[waiting_on]);
    let off = drawn(&[waiting_off]);

    assert!(pixels_with_color(&on, theme.toggle_on) >= A_SWITCH_TRACK_AT_LEAST);
    assert!(pixels_with_color(&off, theme.toggle_off) >= A_SWITCH_TRACK_AT_LEAST);
}

#[test]
fn a_waiting_toggle_is_animating_and_a_resting_one_is_not() {
    let mut waiting = toggle_tile(1.0);
    waiting.start_toggle();

    assert!(waiting.is_animating());
    assert!(!toggle_tile(1.0).is_animating());
    assert!(!value_tile().is_animating());
}

// ---------------------------------------------------------------------------
// a finger going down and coming up
// ---------------------------------------------------------------------------

fn is_pressed(tiles: &[Tile], tile_index: usize) -> bool {
    match tiles.get(tile_index) {
        Some(tile) => drawn_with_card_pressed(tile),
        None => panic!("no tile {tile_index}"),
    }
}

// a pressed tile is drawn on a lighter card
fn drawn_with_card_pressed(tile: &Tile) -> bool {
    let theme = Theme::dark();
    let frame = drawn(std::slice::from_ref(tile));

    pixels_with_color(&frame, theme.card_pressed) >= MOST_OF_A_CARD
}

#[test]
fn a_finger_on_a_toggle_presses_it() {
    let mut tiles = [toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert!(is_pressed(&tiles, 0));
}

#[test]
fn a_finger_on_a_tile_that_is_not_a_toggle_presses_nothing() {
    let mut tiles = [value_tile(), toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert!(!is_pressed(&tiles, 0));
    assert!(!is_pressed(&tiles, 1));
}

#[test]
fn lifting_the_finger_on_the_same_toggle_sends_it() {
    let mut tiles = [toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    let sent = presses.release(&mut screen, &mut tiles, 120.0, 140.0);

    assert_eq!(sent, Some(TileRequest::Toggle { tile_index: 0 }));
}

#[test]
fn lifting_the_finger_ends_the_press_and_starts_the_wait() {
    let mut tiles = [toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert!(!is_pressed(&tiles, 0));
    assert!(tiles[0].is_animating());
}

#[test]
fn sliding_off_the_toggle_cancels_it() {
    let mut tiles = [toggle_tile(1.0), toggle_tile(0.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    let sent = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_SECOND_TILE.0,
        INSIDE_SECOND_TILE.1,
    );

    assert_eq!(sent, None);
    assert!(!is_pressed(&tiles, 0));
    assert!(!tiles[0].is_animating());
    assert!(!tiles[1].is_animating());
}

#[test]
fn sliding_off_every_tile_cancels_it() {
    let mut tiles = [toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    let sent = presses.release(
        &mut screen,
        &mut tiles,
        BELOW_THE_TILES.0,
        BELOW_THE_TILES.1,
    );

    assert_eq!(sent, None);
    assert!(!tiles[0].is_animating());
}

#[test]
fn lifting_a_finger_that_went_down_off_the_tiles_sends_nothing() {
    let mut tiles = [toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(&mut screen, &mut tiles, IN_THE_MARGIN.0, IN_THE_MARGIN.1);
    let sent = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert_eq!(sent, None);
}

#[test]
fn lifting_a_finger_with_no_press_sends_nothing() {
    let mut tiles = [toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    let sent = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert_eq!(sent, None);
}

#[test]
fn a_toggle_that_is_waiting_is_not_sent_again() {
    let mut tiles = [toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    let first = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    let second = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert_eq!(first, Some(TileRequest::Toggle { tile_index: 0 }));
    assert_eq!(second, None);
}

#[test]
fn a_toggle_can_be_sent_again_once_it_finished() {
    let mut tiles = [toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    tiles[0].finish_toggle(Some(0.0));
    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    let sent = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert_eq!(sent, Some(TileRequest::Toggle { tile_index: 0 }));
}

#[test]
fn a_new_press_clears_the_old_one() {
    let mut tiles = [toggle_tile(1.0), toggle_tile(0.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_SECOND_TILE.0,
        INSIDE_SECOND_TILE.1,
    );

    assert!(!is_pressed(&tiles, 0));
    assert!(is_pressed(&tiles, 1));
}

// ---------------------------------------------------------------------------
// pages and the nav bar
// ---------------------------------------------------------------------------

fn page_names(names: &[&str]) -> Option<Vec<String>> {
    Some(names.iter().map(|name| name.to_string()).collect())
}

// Two pages, a toggle on each, and a screen showing the first
fn two_pages() -> (Screen, Vec<Tile>) {
    let screen = Screen::new(2, page_names(&["One", "Two"]));
    let tiles = vec![
        Tile::new(Widget::Toggle).with_page(0),
        Tile::new(Widget::Toggle).with_page(1),
    ];
    (screen, tiles)
}

// A spot on the first tile of a page, below the nav bar
const FIRST_TILE_WITH_BAR: (f32, f32) = (120.0, 200.0);
const FIRST_TAB: (f32, f32) = (50.0, 30.0);
const SECOND_TAB: (f32, f32) = (300.0, 30.0);

#[test]
fn the_nav_bar_is_drawn_when_there_are_pages() {
    let (screen, tiles) = two_pages();
    let theme = Theme::dark();

    let with_bar = drawn_with(&screen, &tiles);
    let without_bar = drawn(&tiles);

    assert!(pixels_with_color(&with_bar, theme.nav_bar) > 1000);
    assert_eq!(pixels_with_color(&without_bar, theme.nav_bar), 0);
}

#[test]
fn the_tab_that_is_shown_is_highlighted() {
    let (mut screen, tiles) = two_pages();
    let theme = Theme::dark();

    let on_first = pixels_with_color(&drawn_with(&screen, &tiles), theme.nav_active);
    screen.show_page(1);
    let on_second = pixels_with_color(&drawn_with(&screen, &tiles), theme.nav_active);

    // one tab is highlighted either way, same size, give or take the blended edges of the text
    assert!(on_first > 1000);
    assert!(on_first.abs_diff(on_second) < BLENDED_EDGES_AT_MOST);
}

#[test]
fn only_the_tiles_of_the_page_are_drawn() {
    let (mut screen, mut tiles) = two_pages();
    let theme = Theme::dark();
    // only the toggle on the second page is on
    tiles[1].record(Ok(reading(1.0)));

    let first_page = drawn_with(&screen, &tiles);
    screen.show_page(1);
    let second_page = drawn_with(&screen, &tiles);

    let switch_on = |pixmap: &Pixmap| pixels_with_color(pixmap, theme.toggle_on);
    assert_eq!(switch_on(&first_page), 0);
    assert!(switch_on(&second_page) > 100);
}

#[test]
fn a_tap_only_finds_toggles_on_the_page_that_is_shown() {
    let (mut screen, tiles) = two_pages();

    // both pages have a toggle at the same place, the tap finds the one of the page shown
    assert_eq!(
        toggle_tile_at(
            &screen,
            &tiles,
            FIRST_TILE_WITH_BAR.0,
            FIRST_TILE_WITH_BAR.1
        ),
        Some(0)
    );

    screen.show_page(1);

    assert_eq!(
        toggle_tile_at(
            &screen,
            &tiles,
            FIRST_TILE_WITH_BAR.0,
            FIRST_TILE_WITH_BAR.1
        ),
        Some(1)
    );
}

#[test]
fn tapping_a_tab_shows_its_page() {
    let (mut screen, mut tiles) = two_pages();
    let mut presses = Presses::default();

    presses.press(&mut screen, &mut tiles, SECOND_TAB.0, SECOND_TAB.1);
    let sent = presses.release(&mut screen, &mut tiles, SECOND_TAB.0, SECOND_TAB.1);

    assert_eq!(screen.active_page(), 1);
    assert_eq!(sent, None);
}

#[test]
fn a_tab_is_only_pressed_while_the_finger_is_down() {
    let (mut screen, mut tiles) = two_pages();
    let theme = Theme::dark();
    let mut presses = Presses::default();
    let resting = pixels_with_color(&drawn_with(&screen, &tiles), theme.card_pressed);

    presses.press(&mut screen, &mut tiles, SECOND_TAB.0, SECOND_TAB.1);
    let down = pixels_with_color(&drawn_with(&screen, &tiles), theme.card_pressed);
    presses.release(&mut screen, &mut tiles, SECOND_TAB.0, SECOND_TAB.1);
    let up = pixels_with_color(&drawn_with(&screen, &tiles), theme.card_pressed);

    assert!(down > resting + 1000);
    assert!(up.abs_diff(resting) < BLENDED_EDGES_AT_MOST);
}

#[test]
fn sliding_off_a_tab_does_not_change_the_page() {
    let (mut screen, mut tiles) = two_pages();
    let mut presses = Presses::default();

    presses.press(&mut screen, &mut tiles, SECOND_TAB.0, SECOND_TAB.1);
    presses.release(&mut screen, &mut tiles, FIRST_TAB.0, FIRST_TAB.1);

    assert_eq!(screen.active_page(), 0);
}

#[test]
fn sliding_from_a_tile_onto_a_tab_does_nothing() {
    let (mut screen, mut tiles) = two_pages();
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        FIRST_TILE_WITH_BAR.0,
        FIRST_TILE_WITH_BAR.1,
    );
    let sent = presses.release(&mut screen, &mut tiles, SECOND_TAB.0, SECOND_TAB.1);

    assert_eq!(screen.active_page(), 0);
    assert_eq!(sent, None);
    assert!(!is_pressed(&tiles, 0));
}

#[test]
fn a_toggle_on_another_page_is_sent_with_its_place_in_the_list_of_all_tiles() {
    let (mut screen, mut tiles) = two_pages();
    let mut presses = Presses::default();
    screen.show_page(1);

    presses.press(
        &mut screen,
        &mut tiles,
        FIRST_TILE_WITH_BAR.0,
        FIRST_TILE_WITH_BAR.1,
    );
    let sent = presses.release(
        &mut screen,
        &mut tiles,
        FIRST_TILE_WITH_BAR.0,
        FIRST_TILE_WITH_BAR.1,
    );

    assert_eq!(sent, Some(TileRequest::Toggle { tile_index: 1 }));
}

#[test]
fn without_pages_a_tap_in_the_bar_area_is_not_a_tab() {
    let mut screen = Screen::new(2, None);
    let mut tiles = vec![Tile::new(Widget::Toggle)];
    let mut presses = Presses::default();

    presses.press(&mut screen, &mut tiles, FIRST_TAB.0, FIRST_TAB.1);
    presses.release(&mut screen, &mut tiles, FIRST_TAB.0, FIRST_TAB.1);

    assert_eq!(screen.active_page(), 0);
}

#[test]
fn a_third_tile_wraps_to_a_second_row() {
    let screen = Screen::new(2, None);
    let tiles = vec![
        Tile::new(Widget::Toggle),
        Tile::new(Widget::Toggle),
        Tile::new(Widget::Toggle),
    ];

    // the third tile is under the first, which the old layout put off the screen
    let under_first = (120.0, 32.0 + 300.0 + 32.0 + 40.0);
    assert_eq!(
        toggle_tile_at(&screen, &tiles, under_first.0, under_first.1),
        Some(2)
    );
}

// ---------------------------------------------------------------------------
// long values
// ---------------------------------------------------------------------------

// Counts the pixels in the gap between the first two tiles that are not the background
fn pixels_in_the_gap(pixmap: &Pixmap) -> usize {
    let gap_left = 32 + 464;
    let gap_right = gap_left + 32;
    let mut found = 0;

    for y in 32..332 {
        for x in gap_left..gap_right {
            let pixel = match pixmap.pixel(x, y) {
                Some(pixel) => pixel,
                None => continue,
            };
            if pixel.red() != 0 || pixel.green() != 0 || pixel.blue() != 0 {
                found += 1;
            }
        }
    }

    found
}

fn tile_with_unit(unit: &str) -> Tile {
    let mut tile = Tile::new(Widget::Value);
    tile.record(Ok(Reading {
        label: String::from("flow"),
        value: 0.0,
        unit: Some(unit.to_string()),
        control: None,
    }));
    tile
}

#[test]
fn a_long_unit_shrinks_the_value_to_stay_inside_its_tile() {
    let tiles = [tile_with_unit("gal/min"), tile_with_unit("gal/min")];

    assert_eq!(pixels_in_the_gap(&drawn(&tiles)), 0);
}

// ---------------------------------------------------------------------------
// thermostats
// ---------------------------------------------------------------------------

fn thermostat(current: f64, target: Option<f64>) -> Tile {
    let mut tile = Tile::new(Widget::Climate);
    tile.record(Ok(Reading {
        label: String::from("thermostat"),
        value: current,
        unit: Some(String::from("°F")),
        control: Some(Control {
            target,
            mode: String::from("heat"),
            action: Some(String::from("heating")),
            step: 1.0,
            min: 55.0,
            max: 85.0,
        }),
    }));
    tile
}

// The first tile is at 32, 32 and is 464 wide, its buttons are 64 square on the row 204 down
const MINUS_OF_FIRST: (f32, f32) = (96.0, 268.0);
const PLUS_OF_FIRST: (f32, f32) = (432.0, 268.0);
// the second tile starts at 528
const MINUS_OF_SECOND: (f32, f32) = (592.0, 268.0);
const PLUS_OF_SECOND: (f32, f32) = (928.0, 268.0);
const TEMPERATURE_OF_FIRST: (f32, f32) = (120.0, 120.0);

// Taps a spot, down and up
fn tap_thermostat(
    screen: &mut Screen,
    tiles: &mut [Tile],
    spot: (f32, f32),
) -> Option<TileRequest> {
    let mut presses = Presses::default();

    presses.press(screen, tiles, spot.0, spot.1);
    presses.release(screen, tiles, spot.0, spot.1)
}

#[test]
fn a_plus_button_sends_the_next_target_up() {
    let mut screen = Screen::new(2, None);
    let mut tiles = vec![thermostat(68.5, Some(70.0))];

    let sent = tap_thermostat(&mut screen, &mut tiles, PLUS_OF_FIRST);

    assert_eq!(
        sent,
        Some(TileRequest::SetTarget {
            tile_index: 0,
            target: 71.0
        })
    );
}

#[test]
fn a_minus_button_sends_the_next_target_down() {
    let mut screen = Screen::new(2, None);
    let mut tiles = vec![thermostat(68.5, Some(70.0))];

    let sent = tap_thermostat(&mut screen, &mut tiles, MINUS_OF_FIRST);

    assert_eq!(
        sent,
        Some(TileRequest::SetTarget {
            tile_index: 0,
            target: 69.0
        })
    );
}

#[test]
fn taps_in_a_row_keep_going_from_the_target_shown() {
    let mut screen = Screen::new(2, None);
    let mut tiles = vec![thermostat(68.5, Some(70.0))];

    let first = tap_thermostat(&mut screen, &mut tiles, PLUS_OF_FIRST);
    let second = tap_thermostat(&mut screen, &mut tiles, PLUS_OF_FIRST);

    assert_eq!(
        first,
        Some(TileRequest::SetTarget {
            tile_index: 0,
            target: 71.0
        })
    );
    assert_eq!(
        second,
        Some(TileRequest::SetTarget {
            tile_index: 0,
            target: 72.0
        })
    );
}

#[test]
fn the_second_thermostat_sets_its_own_target() {
    let mut screen = Screen::new(2, None);
    let mut tiles = vec![thermostat(68.0, Some(70.0)), thermostat(72.0, Some(74.0))];

    let sent = tap_thermostat(&mut screen, &mut tiles, PLUS_OF_SECOND);

    assert_eq!(
        sent,
        Some(TileRequest::SetTarget {
            tile_index: 1,
            target: 75.0
        })
    );
    // the first was not touched
    assert_eq!(
        tap_thermostat(&mut screen, &mut tiles, MINUS_OF_FIRST),
        Some(TileRequest::SetTarget {
            tile_index: 0,
            target: 69.0
        })
    );

    // the minus of the second goes down from where its plus left it
    assert_eq!(
        tap_thermostat(&mut screen, &mut tiles, MINUS_OF_SECOND),
        Some(TileRequest::SetTarget {
            tile_index: 1,
            target: 74.0
        })
    );
}

#[test]
fn a_tap_on_the_temperature_or_in_the_gap_does_nothing() {
    let mut screen = Screen::new(2, None);
    let mut tiles = vec![thermostat(68.5, Some(70.0))];

    assert_eq!(
        tap_thermostat(&mut screen, &mut tiles, TEMPERATURE_OF_FIRST),
        None
    );
    assert_eq!(
        tap_thermostat(&mut screen, &mut tiles, IN_THE_GAP_BETWEEN),
        None
    );
    // nothing was left pending, the next real tap starts from 70
    assert_eq!(
        tap_thermostat(&mut screen, &mut tiles, PLUS_OF_FIRST),
        Some(TileRequest::SetTarget {
            tile_index: 0,
            target: 71.0
        })
    );
}

#[test]
fn sliding_off_a_button_cancels_the_tap() {
    let mut screen = Screen::new(2, None);
    let mut tiles = vec![thermostat(68.5, Some(70.0))];
    let mut presses = Presses::default();

    presses.press(&mut screen, &mut tiles, PLUS_OF_FIRST.0, PLUS_OF_FIRST.1);
    let sent = presses.release(&mut screen, &mut tiles, MINUS_OF_FIRST.0, MINUS_OF_FIRST.1);

    assert_eq!(sent, None);
}

#[test]
fn a_button_at_its_limit_does_nothing() {
    let mut screen = Screen::new(2, None);
    let mut at_max = vec![thermostat(68.5, Some(85.0))];
    let mut at_min = vec![thermostat(68.5, Some(55.0))];

    assert_eq!(
        tap_thermostat(&mut screen, &mut at_max, PLUS_OF_FIRST),
        None
    );
    assert_eq!(
        tap_thermostat(&mut screen, &mut at_min, MINUS_OF_FIRST),
        None
    );
    // the other direction still works
    assert!(tap_thermostat(&mut screen, &mut at_max, MINUS_OF_FIRST).is_some());
}

#[test]
fn a_thermostat_with_no_target_has_buttons_that_do_nothing() {
    let mut screen = Screen::new(2, None);
    let mut tiles = vec![thermostat(68.5, None)];

    assert_eq!(tap_thermostat(&mut screen, &mut tiles, PLUS_OF_FIRST), None);
    assert_eq!(
        tap_thermostat(&mut screen, &mut tiles, MINUS_OF_FIRST),
        None
    );
}

#[test]
fn a_thermostat_on_another_page_cannot_be_tapped() {
    let mut screen = Screen::new(2, page_names(&["One", "Two"]));
    let mut tiles = vec![thermostat(68.5, Some(70.0)).with_page(1)];

    // the buttons are lower on a page with a nav bar, tap where they would be
    let below_the_bar = (PLUS_OF_FIRST.0, PLUS_OF_FIRST.1 + 104.0);

    assert_eq!(tap_thermostat(&mut screen, &mut tiles, below_the_bar), None);

    screen.show_page(1);

    assert_eq!(
        tap_thermostat(&mut screen, &mut tiles, below_the_bar),
        Some(TileRequest::SetTarget {
            tile_index: 0,
            target: 71.0
        })
    );
}

#[test]
fn a_pressed_button_is_drawn_lighter_only_while_the_finger_is_down() {
    let mut screen = Screen::new(2, None);
    let mut tiles = vec![thermostat(68.5, Some(70.0))];
    let mut presses = Presses::default();
    let theme = Theme::dark();
    let lighter = |tiles: &[Tile]| pixels_with_color(&drawn(tiles), theme.toggle_off);

    let resting = lighter(&tiles);
    presses.press(&mut screen, &mut tiles, PLUS_OF_FIRST.0, PLUS_OF_FIRST.1);
    let down = lighter(&tiles);
    presses.release(&mut screen, &mut tiles, PLUS_OF_FIRST.0, PLUS_OF_FIRST.1);
    let up = lighter(&tiles);

    // a whole button of 64 by 64 changes color
    assert!(down > resting + 2000, "resting {resting}, down {down}");
    assert!(up.abs_diff(resting) < BLENDED_EDGES_AT_MOST);
}

// How many pixels are clearly amber, with much more red than blue
// The text is thin and drawn with blended edges, so hardly any pixel is exactly the color
// The grays and whites of everything else have as much blue as red
fn amber_pixels(pixmap: &Pixmap) -> usize {
    pixmap
        .pixels()
        .iter()
        .filter(|pixel| pixel.red() > pixel.blue().saturating_add(60))
        .count()
}

#[test]
fn a_target_that_is_not_confirmed_yet_is_drawn_in_color() {
    let mut screen = Screen::new(2, None);
    let mut tiles = vec![thermostat(68.5, Some(70.0))];
    let in_color = |tiles: &[Tile]| amber_pixels(&drawn(tiles));

    let before = in_color(&tiles);
    tap_thermostat(&mut screen, &mut tiles, PLUS_OF_FIRST);
    let waiting = in_color(&tiles);
    tiles[0].finish_target(Ok(Some(71.0)));
    let confirmed = in_color(&tiles);

    // the text of the target is drawn in color while waiting, and in white again after
    assert!(waiting > before + 100, "before {before}, waiting {waiting}");
    assert!(confirmed.abs_diff(before) < BLENDED_EDGES_AT_MOST);
}

#[test]
fn a_thermostat_is_drawn_with_its_buttons_and_text() {
    let tiles = vec![thermostat(68.5, Some(70.0))];
    let theme = Theme::dark();

    let frame = drawn(&tiles);

    // two buttons of 84 by 84, give or take the rounded corners and the signs on them
    let buttons = pixels_with_color(&frame, theme.card_pressed);
    assert!((10000..=13000).contains(&buttons), "got {buttons}");
    // the temperature and the target are white
    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_thermostat_that_has_not_answered_is_drawn_like_any_tile_waiting() {
    let tiles = vec![Tile::new(Widget::Climate)];
    let theme = Theme::dark();

    let frame = drawn(&tiles);

    // no buttons yet, only blended edge pixels of the text can have their color
    assert!(pixels_with_color(&frame, theme.card_pressed) <= BLENDED_EDGES_AT_MOST);
}

// ---------------------------------------------------------------------------
// zugpanel info
// ---------------------------------------------------------------------------

// A Zugpanel info tile that has been given numbers
fn zugpanel_info_tile(render_micros: u64, uptime_seconds: u64) -> Tile {
    let mut tile = Tile::new(Widget::ZugpanelInfo);
    tile.set_panel_info(PanelInfo {
        config_version: String::from("0.7"),
        render_time: Duration::from_micros(render_micros),
        uptime: Duration::from_secs(uptime_seconds),
        memory_kilobytes: Some(20_048),
        threads: Some(40),
    });
    tile
}

#[test]
fn a_zugpanel_info_tile_draws_its_title_and_numbers() {
    let theme = Theme::dark();
    let tiles = vec![zugpanel_info_tile(8_200, 4_821)];

    let frame = drawn(&tiles);

    // a title and six lines of white text
    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_zugpanel_info_tile_with_no_numbers_yet_still_draws_its_zeros() {
    let theme = Theme::dark();
    let tiles = vec![Tile::new(Widget::ZugpanelInfo)];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn new_numbers_change_what_a_zugpanel_info_tile_draws() {
    let before = drawn(&[zugpanel_info_tile(8_200, 4_821)]);
    let after = drawn(&[zugpanel_info_tile(9_900, 4_822)]);

    assert_ne!(before.data(), after.data());
}

#[test]
fn the_same_numbers_draw_the_same_zugpanel_info_tile() {
    let first = drawn(&[zugpanel_info_tile(8_200, 4_821)]);
    let second = drawn(&[zugpanel_info_tile(8_200, 4_821)]);

    assert_eq!(first.data(), second.data());
}

// ---------------------------------------------------------------------------
// clock
// ---------------------------------------------------------------------------

// A clock tile with this label that shows this time
fn clock_tile(label: &str, hour: u8, minute: u8) -> Tile {
    let mut tile = Tile::new(Widget::Clock).with_text(label, "");
    tile.set_clock_info(ClockInfo { hour, minute });
    tile
}

#[test]
fn a_clock_tile_draws_its_label_and_the_time() {
    let theme = Theme::dark();
    let tiles = vec![clock_tile("Time", 9, 41)];

    let frame = drawn(&tiles);

    // a label and four big digits of white text
    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_clock_tile_nobody_has_set_still_draws_midnight() {
    let theme = Theme::dark();
    let tiles = vec![Tile::new(Widget::Clock)];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 300);
}

#[test]
fn a_new_minute_changes_what_a_clock_tile_draws() {
    let before = drawn(&[clock_tile("Time", 9, 41)]);
    let after = drawn(&[clock_tile("Time", 9, 42)]);

    assert_ne!(before.data(), after.data());
}

#[test]
fn a_new_hour_changes_what_a_clock_tile_draws() {
    let before = drawn(&[clock_tile("Time", 9, 41)]);
    let after = drawn(&[clock_tile("Time", 10, 41)]);

    assert_ne!(before.data(), after.data());
}

// The same clock tile as `clock_tile`, on a 12 hour clock
fn twelve_hour_clock_tile(label: &str, hour: u8, minute: u8) -> Tile {
    let mut tile = clock_tile(label, hour, minute);
    tile.set_twelve_hour_clock(true);
    tile
}

#[test]
fn a_12_hour_clock_tile_draws_its_label_and_the_time() {
    let theme = Theme::dark();
    let tiles = vec![twelve_hour_clock_tile("Time", 15, 30)];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_12_hour_clock_draws_differently_from_a_24_hour_one() {
    let twenty_four = drawn(&[clock_tile("Time", 15, 30)]);
    let twelve = drawn(&[twelve_hour_clock_tile("Time", 15, 30)]);

    assert_ne!(twenty_four.data(), twelve.data());
}

#[test]
fn a_clock_tile_is_a_24_hour_clock_until_it_is_told_otherwise() {
    let mut told = clock_tile("Time", 15, 30);
    told.set_twelve_hour_clock(false);

    assert_eq!(
        drawn(&[clock_tile("Time", 15, 30)]).data(),
        drawn(&[told]).data()
    );
}

#[test]
fn a_12_hour_clock_shows_am_and_pm_apart() {
    let morning = drawn(&[twelve_hour_clock_tile("Time", 3, 30)]);
    let afternoon = drawn(&[twelve_hour_clock_tile("Time", 15, 30)]);

    assert_ne!(morning.data(), afternoon.data());
}

#[test]
fn a_12_hour_clock_shows_the_same_time_in_the_morning_and_afternoon_the_same_except_for_am_and_pm()
{
    // 3:30 and 15:30 are the same hour on the clock face, so only the AM and PM differ
    let morning = drawn(&[twelve_hour_clock_tile("Time", 3, 30)]);
    let afternoon = drawn(&[twelve_hour_clock_tile("Time", 15, 30)]);
    let different_time = drawn(&[twelve_hour_clock_tile("Time", 4, 30)]);

    let differing_bytes = |first: &Pixmap, second: &Pixmap| {
        first
            .data()
            .iter()
            .zip(second.data())
            .filter(|(first, second)| first != second)
            .count()
    };
    assert!(differing_bytes(&morning, &afternoon) < differing_bytes(&morning, &different_time));
}

#[test]
fn the_same_time_draws_the_same_clock_tile() {
    let first = drawn(&[clock_tile("Time", 9, 41)]);
    let second = drawn(&[clock_tile("Time", 9, 41)]);

    assert_eq!(first.data(), second.data());
}

#[test]
fn the_label_of_a_clock_tile_is_drawn() {
    let named = drawn(&[clock_tile("Time", 9, 41)]);
    let unnamed = drawn(&[clock_tile("", 9, 41)]);

    assert_ne!(named.data(), unnamed.data());
}

#[test]
fn a_clock_tile_has_nothing_to_tap() {
    let tiles = [clock_tile("Time", 9, 41)];

    assert_eq!(tap(&tiles, INSIDE_FIRST_TILE), None);
}

// ---------------------------------------------------------------------------
// events
// ---------------------------------------------------------------------------

fn urgent_red() -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(255, 90, 90, 255)
}

fn high_amber() -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(255, 170, 60, 255)
}

fn notice_with(priority: u8, title: &str, message: &str) -> Notice {
    Notice {
        id: format!("{priority}{title}{message}"),
        sent_at: 1_000,
        title: title.to_string(),
        message: message.to_string(),
        priority,
    }
}

// An events tile with this label that shows these notices
fn events_tile(label: &str, notices: Vec<Notice>) -> Tile {
    let mut tile = Tile::new(Widget::Events).with_text(label, "");
    tile.set_notices(Ok(notices));
    tile
}

fn usual_notices(count: usize) -> Vec<Notice> {
    (0..count)
        .map(|number| notice_with(DEFAULT_NOTICE_PRIORITY, "Disk", &format!("full {number}")))
        .collect()
}

#[test]
fn an_events_tile_draws_its_title_and_a_row_for_each_notice() {
    let theme = Theme::dark();
    let tiles = vec![events_tile("Alerts", usual_notices(3))];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 1_000);
}

#[test]
fn an_urgent_notice_is_red_and_a_usual_one_is_not() {
    let urgent = drawn(&[events_tile("Alerts", vec![notice_with(5, "Disk", "full")])]);
    let usual = drawn(&[events_tile("Alerts", vec![notice_with(3, "Disk", "full")])]);

    assert!(pixels_with_color(&urgent, urgent_red()) > 50);
    assert_eq!(pixels_with_color(&usual, urgent_red()), 0);
}

#[test]
fn a_high_notice_is_amber_and_a_usual_one_is_not() {
    let high = drawn(&[events_tile("Alerts", vec![notice_with(4, "Disk", "full")])]);
    let usual = drawn(&[events_tile("Alerts", vec![notice_with(3, "Disk", "full")])]);

    assert!(pixels_with_color(&high, high_amber()) > 50);
    assert_eq!(pixels_with_color(&usual, high_amber()), 0);
}

#[test]
fn a_quiet_notice_is_faded() {
    let theme = Theme::dark();
    let quiet = drawn(&[events_tile("Alerts", vec![notice_with(1, "Disk", "full")])]);
    let usual = drawn(&[events_tile("Alerts", vec![notice_with(3, "Disk", "full")])]);

    // the soft edges of white text have a few pixels of the same gray, so the usual one is not exactly 0
    let quiet_pixels = pixels_with_color(&quiet, theme.text_muted);
    let usual_pixels = pixels_with_color(&usual, theme.text_muted);
    assert!(
        quiet_pixels > 10 * usual_pixels,
        "{quiet_pixels} against {usual_pixels}"
    );
}

#[test]
fn an_events_tile_with_no_notices_says_so_and_is_not_the_one_still_waiting() {
    let waiting = drawn(&[Tile::new(Widget::Events).with_text("Alerts", "")]);
    let empty = drawn(&[events_tile("Alerts", Vec::new())]);

    assert_ne!(waiting.data(), empty.data());
}

#[test]
fn an_events_tile_that_failed_shows_the_reason() {
    let mut failed = Tile::new(Widget::Events).with_text("Alerts", "");
    failed.set_notices(Err(String::from("ntfy said unauthorized (http 401)")));
    let waiting = Tile::new(Widget::Events).with_text("Alerts", "");

    assert_ne!(drawn(&[failed]).data(), drawn(&[waiting]).data());
}

#[test]
fn a_new_notice_changes_what_an_events_tile_draws() {
    let before = drawn(&[events_tile("Alerts", usual_notices(2))]);
    let after = drawn(&[events_tile("Alerts", usual_notices(3))]);

    assert_ne!(before.data(), after.data());
}

#[test]
fn the_same_notices_draw_the_same_events_tile() {
    let first = drawn(&[events_tile("Alerts", usual_notices(3))]);
    let second = drawn(&[events_tile("Alerts", usual_notices(3))]);

    assert_eq!(first.data(), second.data());
}

#[test]
fn the_title_of_an_events_tile_is_drawn() {
    let named = drawn(&[events_tile("Alerts", usual_notices(1))]);
    let unnamed = drawn(&[events_tile("", usual_notices(1))]);

    assert_ne!(named.data(), unnamed.data());
}

#[test]
fn notices_that_do_not_fit_the_tile_are_not_drawn() {
    // far more notices than any tile has room for, the extra ones change nothing
    let many = drawn(&[events_tile("Alerts", usual_notices(60))]);
    let fewer = drawn(&[events_tile("Alerts", usual_notices(40))]);

    assert_eq!(many.data(), fewer.data());
}

#[test]
fn a_taller_screen_shows_more_notices() {
    let theme = Theme::dark();
    let tiles = vec![events_tile("Alerts", usual_notices(60))];
    let drawn_at = |height: u32| match render(
        1024,
        height,
        &theme,
        &mut TextRenderer::new(),
        &Screen::new(2, None),
        &tiles,
    ) {
        Some(pixmap) => pixels_with_color(&pixmap, theme.text),
        None => panic!("the frame was not drawn"),
    };

    assert!(drawn_at(1_100) > drawn_at(500));
}

#[test]
fn an_events_tile_has_nothing_to_tap() {
    let tiles = [events_tile("Alerts", usual_notices(3))];

    assert_eq!(tap(&tiles, INSIDE_FIRST_TILE), None);
}

// ---------------------------------------------------------------------------
// screens of other sizes than the layout
// ---------------------------------------------------------------------------

// A screen of 800 by 480 shows a grid of 2 by 2 made smaller, by 0.625 when there is a nav bar
fn small_screen(page_names: Option<Vec<String>>) -> Screen {
    let mut screen = Screen::with_grid(None, None, page_names);
    screen.set_size(800.0, 480.0);
    screen
}

fn frame_of(screen: &Screen, width: u32, height: u32, tiles: &[Tile]) -> Pixmap {
    let theme = Theme::dark();
    match render(
        width,
        height,
        &theme,
        &mut TextRenderer::new(),
        screen,
        tiles,
    ) {
        Some(pixmap) => pixmap,
        None => panic!("the frame was not drawn"),
    }
}

fn small_screen_frame(screen: &Screen, tiles: &[Tile]) -> Pixmap {
    frame_of(screen, 800, 480, tiles)
}

// Where a position of the layout is on the screen, rounded to a pixel
fn on_screen(screen: &Screen, layout_x: f32, layout_y: f32) -> (u32, u32) {
    let scale = screen.scale();

    (
        (layout_x * scale).round() as u32,
        (layout_y * scale).round() as u32,
    )
}

// The color of a pixel, as red, green and blue
fn color_at(pixmap: &Pixmap, x: u32, y: u32) -> (u8, u8, u8) {
    match pixmap.pixel(x, y) {
        Some(pixel) => (pixel.red(), pixel.green(), pixel.blue()),
        None => panic!("no pixel at {x}, {y}"),
    }
}

// The color of the pixel a position of the layout lands on
fn color_at_layout(pixmap: &Pixmap, screen: &Screen, layout_x: f32, layout_y: f32) -> (u8, u8, u8) {
    let (x, y) = on_screen(screen, layout_x, layout_y);
    color_at(pixmap, x, y)
}

const CARD: (u8, u8, u8) = (40, 40, 40);
const BLACK: (u8, u8, u8) = (0, 0, 0);

// on the small screen without a nav bar the layout is 1160 by 696 and the tiles share it, 532 wide
// the first is at 32 to 564 and the second at 596, so the gap between the columns is from 564 to 596
const GAP_BETWEEN_COLUMNS: f32 = 580.0;

fn value_tiles(count: usize) -> Vec<Tile> {
    (0..count).map(|_| toggle_tile(1.0)).collect()
}

#[test]
fn a_small_screen_is_drawn_at_the_size_of_the_screen() {
    let screen = small_screen(None);

    let frame = small_screen_frame(&screen, &value_tiles(1));

    assert_eq!((frame.width(), frame.height()), (800, 480));
}

#[test]
fn a_small_screen_shows_both_columns_of_tiles() {
    let screen = small_screen(None);

    let frame = small_screen_frame(&screen, &value_tiles(2));

    // the top right corner of each tile has no text
    assert_eq!(color_at_layout(&frame, &screen, 540.0, 60.0), CARD);
    assert_eq!(color_at_layout(&frame, &screen, 1100.0, 60.0), CARD);
}

#[test]
fn a_small_screen_leaves_the_margin_and_the_gap_black() {
    let screen = small_screen(None);

    let frame = small_screen_frame(&screen, &value_tiles(2));

    assert_eq!(
        color_at_layout(&frame, &screen, GAP_BETWEEN_COLUMNS, 100.0),
        BLACK
    );
    assert_eq!(color_at_layout(&frame, &screen, 10.0, 100.0), BLACK);
}

#[test]
fn a_small_screen_with_a_nav_bar_shows_the_second_row_too() {
    let screen = small_screen(page_names(&["One", "Two"]));
    let tiles = value_tiles(4);

    let frame = small_screen_frame(&screen, &tiles);

    // the second row is at 436 to 736 in the layout, and the whole screen is 768 high in it
    assert_eq!(color_at_layout(&frame, &screen, 540.0, 520.0), CARD);
    assert_eq!(color_at_layout(&frame, &screen, 1100.0, 520.0), CARD);
    // the bottom of the second row is on the screen, it is not cut off
    assert_eq!(color_at_layout(&frame, &screen, 540.0, 725.0), CARD);
}

#[test]
fn a_full_hd_screen_shows_four_columns_and_three_rows() {
    let mut screen = Screen::with_grid(None, None, page_names(&["One", "Two"]));
    screen.set_size(1920.0, 1080.0);
    let tiles = value_tiles(12);

    let frame = frame_of(&screen, 1920, 1080, &tiles);

    // the layout is 1955 wide on this screen, so the tiles are 449 wide and the fourth is at 1475 to 1924
    // this is near the top right corner of the fourth tile in the third row, which is at 768 down
    let (corner_x, corner_y) = (1895.0, 790.0);
    assert_eq!(color_at_layout(&frame, &screen, corner_x, corner_y), CARD);
}

#[test]
fn a_tile_past_the_last_row_is_not_drawn() {
    let screen = small_screen(None);

    let with_four = small_screen_frame(&screen, &value_tiles(4));
    let with_six = small_screen_frame(&screen, &value_tiles(6));

    // a grid of 2 by 2 holds four, the fifth and sixth tiles would be in a third row
    assert_eq!(with_four.data(), with_six.data());
}

#[test]
fn a_wide_screen_is_not_made_smaller() {
    let mut screen = Screen::new(2, None);
    screen.set_size(1024.0, 768.0);

    let frame = frame_of(&screen, 1024, 768, &value_tiles(2));

    // the second tile starts at 528 in the layout and on the screen
    assert_eq!(color_at(&frame, 527, 100), BLACK);
    assert_eq!(color_at(&frame, 529, 100), CARD);
}

fn tap_on_screen(
    screen: &mut Screen,
    tiles: &mut [Tile],
    position: (f32, f32),
) -> Option<TileRequest> {
    let mut presses = Presses::default();

    presses.press(screen, tiles, position.0, position.1);
    presses.release(screen, tiles, position.0, position.1)
}

fn screen_position(screen: &Screen, layout_x: f32, layout_y: f32) -> (f32, f32) {
    let scale = screen.scale();

    (layout_x * scale, layout_y * scale)
}

#[test]
fn a_tap_on_a_small_screen_finds_the_tile_under_it() {
    let mut screen = small_screen(None);
    let mut tiles = vec![toggle_tile(1.0), toggle_tile(0.0)];

    // inside the second tile
    let position = screen_position(&screen, 700.0, 100.0);
    let sent = tap_on_screen(&mut screen, &mut tiles, position);

    assert_eq!(sent, Some(TileRequest::Toggle { tile_index: 1 }));
}

#[test]
fn a_tap_on_a_small_screen_in_the_gap_finds_nothing() {
    let mut screen = small_screen(None);
    let mut tiles = vec![toggle_tile(1.0), toggle_tile(0.0)];

    let position = screen_position(&screen, GAP_BETWEEN_COLUMNS, 100.0);
    let sent = tap_on_screen(&mut screen, &mut tiles, position);

    assert_eq!(sent, None);
}

#[test]
fn a_tap_on_a_tab_of_a_small_screen_shows_that_page() {
    let mut screen = small_screen(page_names(&["One", "Two", "Three"]));
    let mut tiles: Vec<Tile> = Vec::new();

    // tabs are 220 wide in the layout, the second one is at 220 to 440
    let position = screen_position(&screen, 330.0, 30.0);
    tap_on_screen(&mut screen, &mut tiles, position);

    assert_eq!(screen.active_page(), 1);
}

#[test]
fn a_thermostat_button_on_a_small_screen_can_be_tapped() {
    let mut screen = small_screen(None);
    let mut tiles = vec![thermostat(68.5, Some(70.0))];

    // the first tile ends at 564, and its plus is 64 in from there
    let position = screen_position(&screen, 500.0, PLUS_OF_FIRST.1);
    let sent = tap_on_screen(&mut screen, &mut tiles, position);

    assert_eq!(
        sent,
        Some(TileRequest::SetTarget {
            tile_index: 0,
            target: 71.0
        })
    );
}

#[test]
fn a_tap_on_a_tile_past_the_last_row_finds_nothing() {
    let mut screen = small_screen(None);
    let mut tiles = value_tiles(6);

    // where the fifth tile would be, in the third row
    let position = screen_position(&screen, 100.0, 32.0 + 2.0 * 332.0 + 20.0);
    let sent = tap_on_screen(&mut screen, &mut tiles, position);

    assert_eq!(sent, None);
}

// ---------------------------------------------------------------------------
// system
// ---------------------------------------------------------------------------

// A system tile that has been given what the machine reports
fn system_tile(temperature: f32, memory_percent: f32) -> Tile {
    let mut tile = Tile::new(Widget::System);
    tile.set_system_info(SystemInfo {
        cpu_used_percent: Some(23.0),
        cpu_temperature_celsius: Some(temperature),
        memory_used_percent: Some(memory_percent),
        memory_total_kilobytes: Some(3_886_760),
        load_average: Some(0.45),
        uptime: Some(Duration::from_secs(3 * 3_600)),
        undervoltage: Some(false),
        hostname: Some(String::from("panel")),
    });
    tile
}

#[test]
fn a_system_tile_draws_its_title_and_numbers() {
    let theme = Theme::dark();
    let tiles = vec![system_tile(42.6, 13.0)];

    let frame = drawn(&tiles);

    // a title and five lines of white text
    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_system_tile_that_knows_nothing_yet_still_draws_its_lines() {
    let theme = Theme::dark();
    let tiles = vec![Tile::new(Widget::System)];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn new_numbers_change_what_a_system_tile_draws() {
    let before = drawn(&[system_tile(42.6, 13.0)]);
    let after = drawn(&[system_tile(58.1, 13.0)]);

    assert_ne!(before.data(), after.data());
}

#[test]
fn the_same_numbers_draw_the_same_system_tile() {
    let first = drawn(&[system_tile(42.6, 13.0)]);
    let second = drawn(&[system_tile(42.6, 13.0)]);

    assert_eq!(first.data(), second.data());
}

#[test]
fn a_system_tile_does_not_draw_like_a_zugpanel_info_tile() {
    let system = drawn(&[Tile::new(Widget::System)]);
    let zugpanel_info = drawn(&[Tile::new(Widget::ZugpanelInfo)]);

    assert_ne!(system.data(), zugpanel_info.data());
}

// ---------------------------------------------------------------------------
// network
// ---------------------------------------------------------------------------

// A network tile that has been given what the panel knows about its network
fn network_tile(address: [u8; 4]) -> Tile {
    let mut tile = Tile::new(Widget::Network);
    tile.set_network_info(NetworkInfo {
        interface: Some(String::from("eth0")),
        address: Some(IpAddr::from(address)),
        gateway: Some(IpAddr::from([192, 168, 1, 1])),
        dns: Some(IpAddr::from([9, 9, 9, 9])),
    });
    tile
}

#[test]
fn a_network_tile_draws_its_title_and_lines() {
    let theme = Theme::dark();
    let tiles = vec![network_tile([192, 168, 1, 20])];

    let frame = drawn(&tiles);

    // a title and four lines of white text
    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_network_tile_that_knows_nothing_yet_still_draws_its_lines() {
    let theme = Theme::dark();
    let tiles = vec![Tile::new(Widget::Network)];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_new_address_changes_what_a_network_tile_draws() {
    let before = drawn(&[network_tile([192, 168, 1, 20])]);
    let after = drawn(&[network_tile([10, 0, 0, 7])]);

    assert_ne!(before.data(), after.data());
}

#[test]
fn the_same_network_draws_the_same_network_tile() {
    let first = drawn(&[network_tile([192, 168, 1, 20])]);
    let second = drawn(&[network_tile([192, 168, 1, 20])]);

    assert_eq!(first.data(), second.data());
}

#[test]
fn a_network_tile_does_not_draw_like_a_system_tile() {
    let network = drawn(&[Tile::new(Widget::Network)]);
    let system = drawn(&[Tile::new(Widget::System)]);

    assert_ne!(network.data(), system.data());
}

// ---------------------------------------------------------------------------
// log
// ---------------------------------------------------------------------------

fn log_entry(seconds_ago: u64, message: &str) -> LogEntry {
    LogEntry {
        age: Duration::from_secs(seconds_ago),
        message: message.to_string(),
    }
}

// A log tile that has been given problems
fn log_tile(entries: Vec<LogEntry>) -> Tile {
    let mut tile = Tile::new(Widget::Log);
    tile.set_log_entries(entries);
    tile
}

#[test]
fn a_log_tile_draws_its_title_and_problems() {
    let theme = Theme::dark();
    let tiles = vec![log_tile(vec![
        log_entry(5, "Garage: connection refused"),
        log_entry(95, "Porch: http error 401"),
    ])];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_log_tile_with_no_problems_still_draws_its_title() {
    let theme = Theme::dark();
    let tiles = vec![log_tile(Vec::new())];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 200);
}

#[test]
fn a_new_problem_changes_what_a_log_tile_draws() {
    let before = drawn(&[log_tile(vec![log_entry(5, "Garage: connection refused")])]);
    let after = drawn(&[log_tile(vec![
        log_entry(1, "Porch: http error 401"),
        log_entry(6, "Garage: connection refused"),
    ])]);

    assert_ne!(before.data(), after.data());
}

#[test]
fn the_same_problems_draw_the_same_log_tile() {
    let first = drawn(&[log_tile(vec![log_entry(5, "Garage: connection refused")])]);
    let second = drawn(&[log_tile(vec![log_entry(5, "Garage: connection refused")])]);

    assert_eq!(first.data(), second.data());
}

#[test]
fn a_problem_that_is_far_too_long_does_not_make_the_frame_fail() {
    let message = "connection refused ".repeat(500);
    let tiles = vec![log_tile(vec![log_entry(5, &message)])];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, Theme::dark().text) > 500);
}

#[test]
fn a_log_tile_covers_more_of_the_screen_than_another_tile() {
    let theme = Theme::dark();

    let with_log = drawn(&[Tile::new(Widget::Log)]);
    let with_value = drawn(&[Tile::new(Widget::Value)]);

    // two columns, so the log tile is about twice as wide
    let log_card = pixels_with_color(&with_log, theme.card);
    let value_card = pixels_with_color(&with_value, theme.card);
    assert!(
        log_card > value_card * 3 / 2,
        "{log_card} against {value_card}"
    );
}

#[test]
fn a_log_tile_pushes_the_tiles_after_it_to_the_next_row() {
    let screen = Screen::new(2, None);
    let tiles = [log_tile(Vec::new()), toggle_tile(1.0)];
    assert_eq!(screen.grid(), (2, 2));

    // the first row is all the log tile, which is nothing to tap
    assert_eq!(toggle_tile_at(&screen, &tiles, 100.0, 100.0), None);
    assert_eq!(toggle_tile_at(&screen, &tiles, 900.0, 100.0), None);
    // the toggle is the first tile of the second row
    assert_eq!(toggle_tile_at(&screen, &tiles, 100.0, 500.0), Some(1));
    // and there is nothing next to it
    assert_eq!(toggle_tile_at(&screen, &tiles, 900.0, 500.0), None);
}

#[test]
fn a_log_tile_after_a_toggle_leaves_the_rest_of_the_first_row_empty() {
    let screen = Screen::new(2, None);
    let tiles = [toggle_tile(1.0), log_tile(Vec::new())];

    assert_eq!(toggle_tile_at(&screen, &tiles, 100.0, 100.0), Some(0));
    assert_eq!(toggle_tile_at(&screen, &tiles, 900.0, 100.0), None);
}

// ---------------------------------------------------------------------------
// hardware
// ---------------------------------------------------------------------------

// A hardware tile that has been given what the panel knows about its board
fn hardware_tile(clock_kilohertz: u64) -> Tile {
    let mut tile = Tile::new(Widget::Hardware);
    tile.set_hardware_info(HardwareInfo {
        model: Some(String::from("Raspberry Pi 5 Model B Rev 1.0")),
        cpu_name: Some(String::from("Cortex-A76")),
        core_count: Some(4),
        clock_kilohertz: Some(clock_kilohertz),
        max_clock_kilohertz: Some(2_400_000),
        architecture: Some(String::from("aarch64")),
    });
    tile
}

#[test]
fn a_hardware_tile_draws_its_title_and_lines() {
    let theme = Theme::dark();
    let tiles = vec![hardware_tile(2_400_000)];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_hardware_tile_that_knows_nothing_yet_still_draws_its_lines() {
    let theme = Theme::dark();
    let tiles = vec![Tile::new(Widget::Hardware)];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_new_clock_changes_what_a_hardware_tile_draws() {
    let before = drawn(&[hardware_tile(2_400_000)]);
    let after = drawn(&[hardware_tile(1_500_000)]);

    assert_ne!(before.data(), after.data());
}

#[test]
fn the_same_hardware_draws_the_same_hardware_tile() {
    let first = drawn(&[hardware_tile(2_400_000)]);
    let second = drawn(&[hardware_tile(2_400_000)]);

    assert_eq!(first.data(), second.data());
}

#[test]
fn a_board_with_a_very_long_name_does_not_make_the_frame_fail() {
    let mut tile = Tile::new(Widget::Hardware);
    tile.set_hardware_info(HardwareInfo {
        model: Some("A board with a name that goes on and on ".repeat(20)),
        ..HardwareInfo::default()
    });

    let frame = drawn(&[tile]);

    assert!(pixels_with_color(&frame, Theme::dark().text) > 500);
}

#[test]
fn a_hardware_tile_does_not_draw_like_a_network_tile() {
    let hardware = drawn(&[Tile::new(Widget::Hardware)]);
    let network = drawn(&[Tile::new(Widget::Network)]);

    assert_ne!(hardware.data(), network.data());
}

// ---------------------------------------------------------------------------
// the countdown to the next page
// ---------------------------------------------------------------------------

// Two pages with one tile each, and the time until the next page, `None` for pages that do not rotate
fn drawn_with_countdown(time_left: Option<Duration>) -> Pixmap {
    let page_names = vec![String::from("One"), String::from("Two")];
    let mut screen = Screen::with_grid(Some(2), Some(1), Some(page_names));
    screen.set_size(1024.0, 700.0);
    screen.set_next_page_in(time_left);

    let tiles = vec![
        Tile::new(Widget::Value),
        Tile::new(Widget::Value).with_page(1),
    ];

    drawn_with(&screen, &tiles)
}

// How many pixels in the top right corner of the frame have the muted text color
// that is where the nav bar has the arrow and the seconds, and no tab gets that far on this screen
fn muted_pixels_in_the_corner(frame: &Pixmap) -> usize {
    let wanted = Theme::dark().text_muted.to_color_u8();
    let width = frame.width() as usize;
    let first_column = width - 100;

    frame
        .pixels()
        .iter()
        .enumerate()
        .filter(|(index, pixel)| {
            let (column, row) = (index % width, index / width);

            column >= first_column
                && row < 60
                && pixel.red() == wanted.red()
                && pixel.green() == wanted.green()
                && pixel.blue() == wanted.blue()
        })
        .count()
}

#[test]
fn pages_that_do_not_rotate_have_no_arrow_in_the_corner() {
    let frame = drawn_with_countdown(None);

    assert_eq!(muted_pixels_in_the_corner(&frame), 0);
}

#[test]
fn pages_that_rotate_have_an_arrow_and_a_number_in_the_corner() {
    let frame = drawn_with_countdown(Some(Duration::from_secs(12)));

    assert!(muted_pixels_in_the_corner(&frame) > 100);
}

#[test]
fn a_different_number_of_seconds_is_drawn_differently() {
    let twelve = drawn_with_countdown(Some(Duration::from_secs(12)));
    let eleven = drawn_with_countdown(Some(Duration::from_secs(11)));

    assert_ne!(twelve.data(), eleven.data());
}

#[test]
fn a_part_of_a_second_is_drawn_as_the_second_it_is_counted_as() {
    let early = drawn_with_countdown(Some(Duration::from_millis(11_100)));
    let late = drawn_with_countdown(Some(Duration::from_millis(11_900)));

    assert_eq!(early.data(), late.data());
}

#[test]
fn a_number_with_more_digits_is_drawn_too() {
    let two_digits = drawn_with_countdown(Some(Duration::from_secs(20)));
    let three_digits = drawn_with_countdown(Some(Duration::from_secs(120)));

    assert!(muted_pixels_in_the_corner(&three_digits) > 100);
    assert_ne!(two_digits.data(), three_digits.data());
}

#[test]
fn the_countdown_does_not_change_the_tiles() {
    let with_countdown = drawn_with_countdown(Some(Duration::from_secs(12)));
    let without = drawn_with_countdown(None);
    let width = with_countdown.width() as usize;
    let below_the_nav_bar = 100 * width;

    let with_pixels = &with_countdown.data()[below_the_nav_bar * 4..];
    let without_pixels = &without.data()[below_the_nav_bar * 4..];

    assert_eq!(with_pixels, without_pixels);
}

// ---------------------------------------------------------------------------
// sleep
// ---------------------------------------------------------------------------

fn sleep_tile() -> Tile {
    Tile::new(Widget::Sleep).with_text("Sleep", "")
}

fn finger_tap(presses: &mut Presses, screen: &mut Screen, tiles: &mut [Tile], at: (f32, f32)) {
    presses.press(screen, tiles, at.0, at.1);
    presses.release(screen, tiles, at.0, at.1);
}

#[test]
fn a_tap_on_a_sleep_tile_puts_the_screen_to_sleep() {
    let mut tiles = [sleep_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    finger_tap(&mut presses, &mut screen, &mut tiles, INSIDE_FIRST_TILE);

    assert!(screen.is_asleep());
}

#[test]
fn a_tap_beside_a_sleep_tile_does_not_put_the_screen_to_sleep() {
    let mut tiles = [sleep_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    finger_tap(&mut presses, &mut screen, &mut tiles, IN_THE_GAP_BETWEEN);

    assert!(!screen.is_asleep());
}

#[test]
fn sliding_off_a_sleep_tile_does_not_put_the_screen_to_sleep() {
    let mut tiles = [sleep_tile(), value_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_SECOND_TILE.0,
        INSIDE_SECOND_TILE.1,
    );

    assert!(!screen.is_asleep());
}

#[test]
fn a_sleeping_screen_is_black() {
    let mut screen = Screen::new(2, None);
    let tiles = [value_tile()];
    screen.sleep();

    let frame = drawn_with(&screen, &tiles);

    assert!(
        frame
            .pixels()
            .iter()
            .all(|pixel| { pixel.red() == 0 && pixel.green() == 0 && pixel.blue() == 0 })
    );
}

#[test]
fn a_tap_wakes_a_sleeping_screen_and_touches_nothing_under_it() {
    let mut tiles = [toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();
    screen.sleep();

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    let request = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert!(!screen.is_asleep());
    assert!(request.is_none());
    assert!(!is_pressed(&tiles, 0));
}

#[test]
fn the_tap_after_the_one_that_woke_the_screen_works_again() {
    let mut tiles = [toggle_tile(1.0)];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();
    screen.sleep();
    finger_tap(&mut presses, &mut screen, &mut tiles, INSIDE_FIRST_TILE);

    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    let request = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert!(request.is_some());
}

#[test]
fn a_sleep_tile_is_drawn() {
    let screen = Screen::new(2, None);
    let frame = drawn_with(&screen, &[sleep_tile()]);

    assert!(frame.pixels().iter().any(|pixel| pixel.red() > 0));
}

// ---------------------------------------------------------------------------
// theme colors
// ---------------------------------------------------------------------------

#[test]
fn with_color_changes_one_color_and_keeps_the_rest() {
    let Ok(theme) = Theme::dark().with_color("text", "#102030") else {
        panic!("a good color was refused");
    };

    assert_eq!(theme.text.to_color_u8().red(), 16);
    assert_eq!(theme.text.to_color_u8().green(), 32);
    assert_eq!(theme.text.to_color_u8().blue(), 48);
    assert_eq!(theme.card, Theme::dark().card);
}

#[test]
fn with_color_refuses_a_name_that_is_not_a_color_of_the_theme() {
    let message = Theme::dark().with_color("sparkle", "#ffffff").err();

    assert_eq!(message.as_deref(), Some("theme has no color named sparkle"));
}

#[test]
fn every_color_name_is_accepted() {
    for color_name in Theme::COLOR_NAMES {
        assert!(
            Theme::dark().with_color(color_name, "#010203").is_ok(),
            "{color_name}"
        );
    }
}

// ---------------------------------------------------------------------------
// graph time range
// ---------------------------------------------------------------------------

// A graph tile with a label, a value and a time range of this many seconds
fn graph_tile(label: &str, range_seconds: u64) -> Tile {
    let options = GraphOptions {
        history: History::Local,
        range: Duration::from_secs(range_seconds),
        ..GraphOptions::default()
    };
    let mut tile = Tile::new(Widget::LineGraph(options));
    tile.record(Ok(Reading {
        label: String::from(label),
        value: 21.5,
        unit: None,
        control: None,
    }));
    tile
}

#[test]
fn a_graph_shows_its_time_range_in_the_color_of_the_theme() {
    let theme = Theme::dark();

    let frame = drawn(&[graph_tile("Temp", 900)]);

    // a few letters of yellow text
    assert!(pixels_with_color(&frame, theme.graph_range) > 30);
}

#[test]
fn a_graph_time_range_has_the_color_the_theme_gives_it() {
    let Ok(theme) = Theme::dark().with_color("graph_range", "#00ff99") else {
        panic!("a good color was refused");
    };

    let frame = match render(
        1024,
        700,
        &theme,
        &mut TextRenderer::new(),
        &Screen::new(2, None),
        &[graph_tile("Temp", 900)],
    ) {
        Some(pixmap) => pixmap,
        None => panic!("the frame was not drawn"),
    };

    assert!(pixels_with_color(&frame, theme.graph_range) > 30);
    assert_eq!(pixels_with_color(&frame, Theme::dark().graph_range), 0);
}

#[test]
fn a_tile_that_is_not_a_graph_has_no_time_range() {
    let theme = Theme::dark();

    let frame = drawn(&[value_tile()]);

    assert_eq!(pixels_with_color(&frame, theme.graph_range), 0);
}

// Where the pixels of exactly this color are, as positions in the frame
fn positions_with_color(pixmap: &Pixmap, color: tiny_skia::Color) -> Vec<usize> {
    let wanted = color.to_color_u8();

    pixmap
        .pixels()
        .iter()
        .enumerate()
        .filter(|(_, pixel)| {
            pixel.red() == wanted.red()
                && pixel.green() == wanted.green()
                && pixel.blue() == wanted.blue()
        })
        .map(|(position, _)| position)
        .collect()
}

#[test]
fn a_longer_time_range_writes_other_text_in_the_range_color() {
    let theme = Theme::dark();

    let quarter_hour = positions_with_color(&drawn(&[graph_tile("Temp", 900)]), theme.graph_range);
    let day = positions_with_color(&drawn(&[graph_tile("Temp", 24 * 3600)]), theme.graph_range);

    // both have text in the range color, and it is not the same text
    assert!(quarter_hour.len() > 30);
    assert!(day.len() > 30);
    assert_ne!(quarter_hour, day);
}

#[test]
fn a_label_so_long_it_would_touch_the_time_range_leaves_the_range_out() {
    let theme = Theme::dark();
    let long_label = "A very long label that runs across the whole tile and more";

    // the two have the same reading, so the same axes, and only the short one has the range in the corner
    let short = pixels_with_color(&drawn(&[graph_tile("Temp", 900)]), theme.graph_range);
    let long = pixels_with_color(&drawn(&[graph_tile(long_label, 900)]), theme.graph_range);

    assert!(long > 0, "the axes are in the color of the range");
    assert!(short > long + 20, "short {short}, long {long}");
}

// A graph tile with a label that is so long its time range is left out, so the only text in the
// color of the range is the axes, and with these readings one after the other
fn graph_tile_with_readings(range_seconds: u64, values: &[f64]) -> Tile {
    let label = "A very long label that runs across the whole tile and more";
    let mut tile = graph_tile(label, range_seconds);
    for value in values {
        tile.record(Ok(Reading {
            label: String::from(label),
            value: *value,
            unit: None,
            control: None,
        }));
    }
    tile
}

#[test]
fn a_graph_writes_its_axes_in_the_range_color() {
    let theme = Theme::dark();

    let frame = drawn(&[graph_tile_with_readings(900, &[1.0, 9.0])]);

    // the highest and lowest value and the time under the graph, a few letters each
    assert!(pixels_with_color(&frame, theme.graph_range) > 100);
}

#[test]
fn the_values_of_the_axis_follow_the_readings() {
    let theme = Theme::dark();

    let small = positions_with_color(
        &drawn(&[graph_tile_with_readings(900, &[1.0, 9.0])]),
        theme.graph_range,
    );
    let big = positions_with_color(
        &drawn(&[graph_tile_with_readings(900, &[1.0, 90.0])]),
        theme.graph_range,
    );

    assert_ne!(small, big);
}

#[test]
fn the_time_of_the_axis_follows_the_range() {
    let theme = Theme::dark();

    let quarter_hour = positions_with_color(
        &drawn(&[graph_tile_with_readings(900, &[1.0, 9.0])]),
        theme.graph_range,
    );
    let day = positions_with_color(
        &drawn(&[graph_tile_with_readings(24 * 3600, &[1.0, 9.0])]),
        theme.graph_range,
    );

    assert_ne!(quarter_hour, day);
}

#[test]
fn a_graph_with_one_reading_still_has_its_axes() {
    let theme = Theme::dark();

    let frame = drawn(&[graph_tile_with_readings(900, &[5.0])]);

    assert!(pixels_with_color(&frame, theme.graph_range) > 60);
}

#[test]
fn a_graph_that_has_no_reading_yet_has_no_axes() {
    let theme = Theme::dark();
    let tile = Tile::new(Widget::LineGraph(GraphOptions::default()));

    let frame = drawn(&[tile]);

    assert_eq!(pixels_with_color(&frame, theme.graph_range), 0);
}

#[test]
fn the_axes_do_not_cover_the_line() {
    let theme = Theme::dark();
    let with_axes = drawn(&[graph_tile_with_readings(900, &[1.0, 9.0])]);

    // the line of a graph with two readings is still drawn, in its own color
    assert!(pixels_with_color(&with_axes, theme.graph_line) > 20);
}

// ---------------------------------------------------------------------------
// intercom
// ---------------------------------------------------------------------------

fn intercom_tile() -> Tile {
    Tile::new(Widget::Intercom).with_text("Kitchen", "")
}

#[test]
fn a_finger_on_an_intercom_tile_starts_the_talking_at_once() {
    let mut tiles = [value_tile(), intercom_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    let request = presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_SECOND_TILE.0,
        INSIDE_SECOND_TILE.1,
    );

    assert_eq!(request, Some(TileRequest::StartTalking { tile_index: 1 }));
    assert!(is_pressed(&tiles, 1));
}

#[test]
fn lifting_the_finger_stops_the_talking() {
    let mut tiles = [intercom_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();
    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    let request = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert_eq!(request, Some(TileRequest::StopTalking { tile_index: 0 }));
    // the tile stays pressed through the hold over, IntercomTalkEnded clears it
    assert!(is_pressed(&tiles, 0));
}

#[test]
fn a_finger_that_slides_off_an_intercom_tile_still_stops_the_talking() {
    let mut tiles = [intercom_tile(), value_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();
    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    let request = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_SECOND_TILE.0,
        INSIDE_SECOND_TILE.1,
    );

    assert_eq!(request, Some(TileRequest::StopTalking { tile_index: 0 }));
}

#[test]
fn a_finger_that_comes_back_on_the_intercom_tile_asks_to_talk_again() {
    let mut tiles = [intercom_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();
    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    let request = presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    // the tile that does the talking knows to carry on when the first stop has not happened yet
    assert_eq!(request, Some(TileRequest::StartTalking { tile_index: 0 }));
    assert!(is_pressed(&tiles, 0));
    assert!(presses.is_on_talk_tile(0));
}

#[test]
fn a_finger_that_never_came_up_stops_the_talking_when_the_next_one_goes_down() {
    let mut tiles = [intercom_tile(), value_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();
    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    let request = presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_SECOND_TILE.0,
        INSIDE_SECOND_TILE.1,
    );

    assert_eq!(request, Some(TileRequest::StopTalking { tile_index: 0 }));
    // the first tile stays pressed until its talking has ended
    assert!(is_pressed(&tiles, 0));
}

#[test]
fn a_finger_that_never_came_up_does_not_leave_its_intercom_tile_pressed_when_another_one_is_held() {
    let mut tiles = [intercom_tile(), intercom_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();
    presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    let request = presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_SECOND_TILE.0,
        INSIDE_SECOND_TILE.1,
    );

    // the second talking takes over the microphone, nothing else will ever clear the first tile
    assert_eq!(request, Some(TileRequest::StartTalking { tile_index: 1 }));
    assert!(!is_pressed(&tiles, 0));
    assert!(is_pressed(&tiles, 1));
}

#[test]
fn a_tap_on_a_sleeping_screen_wakes_it_and_does_not_start_the_talking() {
    let mut tiles = [intercom_tile()];
    let mut screen = Screen::new(2, None);
    screen.sleep();
    let mut presses = Presses::default();

    let request = presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert_eq!(request, None);
    assert!(!screen.is_asleep());
}

#[test]
fn a_finger_on_a_tile_that_is_not_an_intercom_starts_no_talking() {
    let mut tiles = [value_tile(), intercom_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    let request = presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert_eq!(request, None);
}

#[test]
fn only_an_intercom_tile_listens() {
    let mut intercom = intercom_tile();
    let mut value = value_tile();

    assert!(intercom.set_receiving(true));
    assert!(!value.set_receiving(true));
}

#[test]
fn an_intercom_tile_that_already_listens_has_nothing_new_to_show() {
    let mut tile = intercom_tile();
    tile.set_receiving(true);

    assert!(!tile.set_receiving(true));
    assert!(tile.set_receiving(false));
}

#[test]
fn a_pressed_intercom_tile_is_drawn_on_a_lighter_card() {
    let mut tile = intercom_tile();
    tile.set_pressed(true);

    assert!(drawn_with_card_pressed(&tile));
}

// ---------------------------------------------------------------------------
// buzz
// ---------------------------------------------------------------------------

fn buzz_tile() -> Tile {
    Tile::new(Widget::Buzz).with_text("Kitchen", "")
}

fn buzz_screen_color() -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(255, 190, 60, 255)
}

#[test]
fn a_finger_on_a_buzz_tile_starts_and_stops_like_one_on_an_intercom_tile() {
    let mut tiles = [buzz_tile()];
    let mut screen = Screen::new(2, None);
    let mut presses = Presses::default();

    let start = presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );
    let stop = presses.release(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert_eq!(start, Some(TileRequest::StartTalking { tile_index: 0 }));
    assert_eq!(stop, Some(TileRequest::StopTalking { tile_index: 0 }));
}

#[test]
fn a_buzz_tile_does_not_listen() {
    let mut tile = buzz_tile();

    assert!(!tile.set_receiving(true));
}

#[test]
fn a_pressed_buzz_tile_is_drawn_on_a_lighter_card() {
    let mut tile = buzz_tile();
    tile.set_pressed(true);

    assert!(drawn_with_card_pressed(&tile));
}

#[test]
fn a_tap_on_the_screen_while_it_is_buzzed_presses_nothing() {
    let mut tiles = [buzz_tile()];
    let mut screen = Screen::new(2, None);
    screen.set_buzzed_by(Some(String::from("Garage")));
    let mut presses = Presses::default();

    let request = presses.press(
        &mut screen,
        &mut tiles,
        INSIDE_FIRST_TILE.0,
        INSIDE_FIRST_TILE.1,
    );

    assert_eq!(request, None);
    assert!(!is_pressed(&tiles, 0));
}

#[test]
fn the_screen_says_who_buzzes_and_forgets_it_when_the_buzzing_ends() {
    let mut screen = Screen::new(2, None);

    assert!(screen.set_buzzed_by(Some(String::from("Garage"))));
    assert_eq!(screen.buzzed_by(), Some("Garage"));
    assert!(!screen.set_buzzed_by(Some(String::from("Garage"))));
    assert!(screen.set_buzzed_by(None));
    assert_eq!(screen.buzzed_by(), None);
}

#[test]
fn a_buzzed_screen_is_all_buzz_color_with_the_words_on_it() {
    let mut screen = Screen::new(2, None);
    screen.set_buzzed_by(Some(String::from("Garage")));

    let pixmap = drawn_with(&screen, &[buzz_tile()]);

    let all_pixels = (pixmap.width() * pixmap.height()) as usize;
    let buzz_color = pixels_with_color(&pixmap, buzz_screen_color());
    // most of it is the background, and the rest is the letters
    assert!(
        buzz_color > all_pixels * 8 / 10,
        "{buzz_color} of {all_pixels}"
    );
    assert!(buzz_color < all_pixels, "no words were drawn");
}

#[test]
fn a_buzzed_screen_hides_the_tiles_and_the_nav_bar() {
    let mut screen = Screen::new(2, page_names(&["One", "Two"]));
    let normal = pixels_with_color(&drawn_with(&screen, &[buzz_tile()]), buzz_screen_color());
    screen.set_buzzed_by(Some(String::from("Garage")));

    let buzzed = pixels_with_color(&drawn_with(&screen, &[buzz_tile()]), buzz_screen_color());

    assert_eq!(normal, 0);
    assert!(buzzed > 0);
}

#[test]
fn a_name_as_long_as_a_buzz_may_carry_is_drawn_inside_the_screen() {
    let mut screen = Screen::new(2, None);
    screen.set_buzzed_by(Some("W".repeat(32)));

    let pixmap = drawn_with(&screen, &[buzz_tile()]);

    // the widest letters, shrunk to fit, so nothing of it is cut at the left or right edge of the picture
    let width = pixmap.width() as usize;
    let background = tiny_skia::Color::from_rgba8(255, 190, 60, 255).to_color_u8();
    let mut touches_an_edge = false;
    for (index, pixel) in pixmap.pixels().iter().enumerate() {
        let column = index % width;
        let is_letter = pixel.red() != background.red() || pixel.green() != background.green();
        if is_letter && (column == 0 || column == width - 1) {
            touches_an_edge = true;
        }
    }
    assert!(!touches_an_edge);
}

#[test]
fn a_sleeping_screen_stays_black_even_when_a_name_is_set() {
    let mut screen = Screen::new(2, None);
    screen.set_buzzed_by(Some(String::from("Garage")));
    screen.sleep();

    let pixmap = drawn_with(&screen, &[buzz_tile()]);

    assert_eq!(pixels_with_color(&pixmap, buzz_screen_color()), 0);
}

#[test]
fn a_pressed_buzz_or_intercom_tile_is_animating_so_the_window_shows_the_end_soon() {
    for mut tile in [
        buzz_tile(),
        Tile::new(Widget::Intercom).with_text("Kitchen", ""),
    ] {
        assert!(!tile.is_animating());

        tile.set_pressed(true);
        assert!(tile.is_animating());

        tile.set_pressed(false);
        assert!(!tile.is_animating());
    }
}

#[test]
fn the_buzzed_screen_is_drawn_in_the_colors_of_the_theme() {
    let Ok(theme) = Theme::dark().with_color("buzz_background", "#cc0000") else {
        panic!("a good color was refused");
    };
    let Ok(theme) = theme.with_color("buzz_text", "#00ccff") else {
        panic!("a good color was refused");
    };
    let mut screen = Screen::new(2, None);
    screen.set_buzzed_by(Some(String::from("Garage")));

    let drawn = render(
        1024,
        700,
        &theme,
        &mut TextRenderer::new(),
        &screen,
        &[buzz_tile()],
    );
    let Some(pixmap) = drawn else {
        panic!("the frame was not drawn");
    };

    let all_pixels = (pixmap.width() * pixmap.height()) as usize;
    let background = pixels_with_color(&pixmap, theme.buzz_background);
    let words = pixels_with_color(&pixmap, theme.buzz_text);
    assert!(
        background > all_pixels * 8 / 10,
        "{background} of {all_pixels}"
    );
    assert!(words > 0, "no words in the color of the theme");
    // nothing is left of the amber of the dark theme
    assert_eq!(pixels_with_color(&pixmap, buzz_screen_color()), 0);
}

// ---------------------------------------------------------------------------
// the intercom screen
// ---------------------------------------------------------------------------

fn intercom_screen_color() -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(60, 200, 120, 255)
}

#[test]
fn a_screen_remembers_who_talks_to_it() {
    let mut screen = Screen::new(2, None);
    assert_eq!(screen.talking_from(), None);
    assert!(!screen.is_covered());

    assert!(screen.set_talking_from(Some(String::from("Garage"))));
    assert_eq!(screen.talking_from(), Some("Garage"));
    assert!(screen.is_covered());
    assert!(!screen.set_talking_from(Some(String::from("Garage"))));
    assert!(screen.set_talking_from(None));
    assert_eq!(screen.talking_from(), None);
    assert!(!screen.is_covered());
}

#[test]
fn a_screen_is_covered_by_a_buzz_too() {
    let mut screen = Screen::new(2, None);

    screen.set_buzzed_by(Some(String::from("Garage")));

    assert!(screen.is_covered());
}

#[test]
fn the_intercom_screen_is_all_intercom_color_with_the_words_on_it() {
    let mut screen = Screen::new(2, None);
    screen.set_talking_from(Some(String::from("Garage")));

    let pixmap = drawn_with(&screen, &[buzz_tile()]);

    let all_pixels = (pixmap.width() * pixmap.height()) as usize;
    let color = pixels_with_color(&pixmap, intercom_screen_color());
    assert!(color > all_pixels * 8 / 10, "{color} of {all_pixels}");
    assert!(color < all_pixels, "no words were drawn");
    // it is not the amber of the buzz screen
    assert_eq!(pixels_with_color(&pixmap, buzz_screen_color()), 0);
}

#[test]
fn the_intercom_screen_hides_the_tiles_and_the_nav_bar() {
    let mut screen = Screen::new(2, page_names(&["One", "Two"]));
    let normal = pixels_with_color(
        &drawn_with(&screen, &[buzz_tile()]),
        intercom_screen_color(),
    );
    screen.set_talking_from(Some(String::from("Garage")));

    let talked_to = pixels_with_color(
        &drawn_with(&screen, &[buzz_tile()]),
        intercom_screen_color(),
    );

    assert_eq!(normal, 0);
    assert!(talked_to > 0);
}

#[test]
fn the_intercom_screen_says_who_is_talking() {
    let mut garage = Screen::new(2, None);
    garage.set_talking_from(Some(String::from("Garage")));
    let mut kitchen = Screen::new(2, None);
    kitchen.set_talking_from(Some(String::from("Kitchen")));

    let garage_frame = drawn_with(&garage, &[]);
    let kitchen_frame = drawn_with(&kitchen, &[]);

    assert_ne!(garage_frame.data(), kitchen_frame.data());
}

#[test]
fn the_intercom_screen_is_not_the_buzz_screen() {
    let mut buzzed = Screen::new(2, None);
    buzzed.set_buzzed_by(Some(String::from("Garage")));
    let mut talked_to = Screen::new(2, None);
    talked_to.set_talking_from(Some(String::from("Garage")));

    assert_ne!(
        drawn_with(&buzzed, &[]).data(),
        drawn_with(&talked_to, &[]).data()
    );
}

#[test]
fn a_buzz_is_shown_before_the_talking_when_both_are_set() {
    let mut screen = Screen::new(2, None);
    screen.set_talking_from(Some(String::from("Garage")));
    screen.set_buzzed_by(Some(String::from("Kitchen")));

    let pixmap = drawn_with(&screen, &[]);

    assert!(pixels_with_color(&pixmap, buzz_screen_color()) > 0);
    assert_eq!(pixels_with_color(&pixmap, intercom_screen_color()), 0);
}

#[test]
fn a_sleeping_screen_stays_black_while_it_is_talked_to() {
    let mut screen = Screen::new(2, None);
    screen.set_talking_from(Some(String::from("Garage")));
    screen.sleep();

    let pixmap = drawn_with(&screen, &[]);

    assert_eq!(pixels_with_color(&pixmap, intercom_screen_color()), 0);
}

#[test]
fn the_intercom_screen_is_drawn_in_the_colors_of_the_theme() {
    let Ok(theme) = Theme::dark().with_color("intercom_background", "#0033cc") else {
        panic!("a good color was refused");
    };
    let Ok(theme) = theme.with_color("intercom_text", "#ffee00") else {
        panic!("a good color was refused");
    };
    let mut screen = Screen::new(2, None);
    screen.set_talking_from(Some(String::from("Garage")));

    let drawn = render(1024, 700, &theme, &mut TextRenderer::new(), &screen, &[]);
    let Some(pixmap) = drawn else {
        panic!("the frame was not drawn");
    };

    let all_pixels = (pixmap.width() * pixmap.height()) as usize;
    assert!(pixels_with_color(&pixmap, theme.intercom_background) > all_pixels * 8 / 10);
    assert!(pixels_with_color(&pixmap, theme.intercom_text) > 0);
    assert_eq!(pixels_with_color(&pixmap, intercom_screen_color()), 0);
}

#[test]
fn a_name_that_is_wider_than_the_screen_is_drawn_smaller_on_the_intercom_screen() {
    let mut screen = Screen::new(2, None);
    screen.set_talking_from(Some("W".repeat(60)));

    let pixmap = drawn_with(&screen, &[]);

    assert!(pixels_with_color(&pixmap, intercom_screen_color()) > 0);
}

#[test]
fn the_dark_theme_has_the_green_intercom_screen() {
    let theme = Theme::dark();

    assert_eq!(theme.intercom_background, intercom_screen_color());
}

#[test]
fn the_dark_theme_has_the_amber_buzz_screen() {
    let theme = Theme::dark();

    assert_eq!(theme.buzz_background, buzz_screen_color());
}
