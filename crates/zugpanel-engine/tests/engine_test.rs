use std::time::Duration;

use tiny_skia::Pixmap;
use zugpanel_data::{Climate, Reading, TileRequest};
use zugpanel_engine::{
    DebugInfo, Presses, Screen, TextRenderer, Theme, Tile, Widget, render, toggle_tile_at,
};

// the tiles start at 32 pixels and are 440 wide and 300 tall, with 32 between them
const INSIDE_FIRST_TILE: (f32, f32) = (100.0, 100.0);
const INSIDE_SECOND_TILE: (f32, f32) = (600.0, 100.0);
const IN_THE_GAP_BETWEEN: (f32, f32) = (490.0, 100.0);
const IN_THE_MARGIN: (f32, f32) = (10.0, 10.0);
const BELOW_THE_TILES: (f32, f32) = (100.0, 500.0);

fn reading(value: f64) -> Reading {
    Reading {
        label: String::from("light"),
        value,
        unit: None,
        climate: None,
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
    let gap_left = 32 + 440;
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
        climate: None,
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
        climate: Some(Climate {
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

// The first tile is at 32, 32 and is 440 by 300, its buttons are 64 square on the row 204 down
const MINUS_OF_FIRST: (f32, f32) = (96.0, 268.0);
const PLUS_OF_FIRST: (f32, f32) = (408.0, 268.0);
// the second tile starts at 504
const MINUS_OF_SECOND: (f32, f32) = (568.0, 268.0);
const PLUS_OF_SECOND: (f32, f32) = (880.0, 268.0);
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

    // two buttons of 64 by 64, give or take the rounded corners and the signs on them
    let buttons = pixels_with_color(&frame, theme.card_pressed);
    assert!((6000..=9000).contains(&buttons), "got {buttons}");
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
// debug
// ---------------------------------------------------------------------------

// A debug tile that has been given numbers
fn debug_tile(render_micros: u64, write_micros: u64, frames_drawn: u64) -> Tile {
    let mut tile = Tile::new(Widget::Debug);
    tile.set_debug_info(DebugInfo {
        render_time: Duration::from_micros(render_micros),
        write_time: Duration::from_micros(write_micros),
        frames_drawn,
    });
    tile
}

#[test]
fn a_debug_tile_draws_its_title_and_numbers() {
    let theme = Theme::dark();
    let tiles = vec![debug_tile(8_200, 15_700, 4821)];

    let frame = drawn(&tiles);

    // a title and three lines of white text
    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn a_debug_tile_with_no_numbers_yet_still_draws_its_zeros() {
    let theme = Theme::dark();
    let tiles = vec![Tile::new(Widget::Debug)];

    let frame = drawn(&tiles);

    assert!(pixels_with_color(&frame, theme.text) > 500);
}

#[test]
fn new_numbers_change_what_a_debug_tile_draws() {
    let before = drawn(&[debug_tile(8_200, 15_700, 4821)]);
    let after = drawn(&[debug_tile(9_900, 15_700, 4822)]);

    assert_ne!(before.data(), after.data());
}

#[test]
fn the_same_numbers_draw_the_same_debug_tile() {
    let first = drawn(&[debug_tile(8_200, 15_700, 4821)]);
    let second = drawn(&[debug_tile(8_200, 15_700, 4821)]);

    assert_eq!(first.data(), second.data());
}

// ---------------------------------------------------------------------------
// screens narrower than the layout
// ---------------------------------------------------------------------------

// A screen of 800 by 480 shows the layout of 1024 made smaller, by 0.78125
fn small_screen(page_names: Option<Vec<String>>) -> Screen {
    let mut screen = Screen::new(2, page_names);
    screen.set_size(800.0, 480.0);
    screen
}

fn small_screen_frame(screen: &Screen, tiles: &[Tile]) -> Pixmap {
    let theme = Theme::dark();
    match render(800, 480, &theme, &mut TextRenderer::new(), screen, tiles) {
        Some(pixmap) => pixmap,
        None => panic!("the frame was not drawn"),
    }
}

// The color of a pixel, as red, green and blue
fn color_at(pixmap: &Pixmap, x: u32, y: u32) -> (u8, u8, u8) {
    match pixmap.pixel(x, y) {
        Some(pixel) => (pixel.red(), pixel.green(), pixel.blue()),
        None => panic!("no pixel at {x}, {y}"),
    }
}

const CARD: (u8, u8, u8) = (40, 40, 40);
const BLACK: (u8, u8, u8) = (0, 0, 0);

#[test]
fn a_small_screen_is_drawn_at_the_size_of_the_screen() {
    let screen = small_screen(None);
    let tiles = [toggle_tile(1.0)];

    let frame = small_screen_frame(&screen, &tiles);

    assert_eq!((frame.width(), frame.height()), (800, 480));
}

#[test]
fn a_small_screen_shows_both_columns_of_tiles() {
    let screen = small_screen(None);
    let tiles = [toggle_tile(1.0), toggle_tile(0.0)];

    let frame = small_screen_frame(&screen, &tiles);

    // the top right corner of each tile, where there is no text, in the layout (460, 60) and (900, 60)
    assert_eq!(color_at(&frame, 359, 47), CARD);
    assert_eq!(color_at(&frame, 703, 47), CARD);
}

#[test]
fn a_small_screen_leaves_the_margin_and_the_gap_black() {
    let screen = small_screen(None);
    let tiles = [toggle_tile(1.0), toggle_tile(0.0)];

    let frame = small_screen_frame(&screen, &tiles);

    // the gap between the tiles is at 472 to 504 in the layout, the margin on the right is past 944
    assert_eq!(color_at(&frame, 380, 100), BLACK);
    assert_eq!(color_at(&frame, 770, 100), BLACK);
}

#[test]
fn a_wide_screen_is_not_made_smaller() {
    let theme = Theme::dark();
    let mut screen = Screen::new(2, None);
    screen.set_size(1024.0, 768.0);
    let tiles = [toggle_tile(1.0), toggle_tile(0.0)];

    let frame = match render(1024, 768, &theme, &mut TextRenderer::new(), &screen, &tiles) {
        Some(pixmap) => pixmap,
        None => panic!("the frame was not drawn"),
    };

    // the second tile starts at 504 in the layout and on the screen
    assert_eq!(color_at(&frame, 503, 100), BLACK);
    assert_eq!(color_at(&frame, 505, 100), CARD);
}

#[test]
fn a_tap_on_a_small_screen_finds_the_tile_under_it() {
    let mut screen = small_screen(None);
    let mut tiles = [toggle_tile(1.0), toggle_tile(0.0)];
    let mut presses = Presses::default();

    // inside the second tile on the screen, the layout position is (900, 60)
    presses.press(&mut screen, &mut tiles, 703.0, 47.0);
    let sent = presses.release(&mut screen, &mut tiles, 703.0, 47.0);

    assert_eq!(sent, Some(TileRequest::Toggle { tile_index: 1 }));
}

#[test]
fn a_tap_on_a_small_screen_in_the_gap_finds_nothing() {
    let mut screen = small_screen(None);
    let mut tiles = [toggle_tile(1.0), toggle_tile(0.0)];
    let mut presses = Presses::default();

    presses.press(&mut screen, &mut tiles, 380.0, 100.0);
    let sent = presses.release(&mut screen, &mut tiles, 380.0, 100.0);

    assert_eq!(sent, None);
}

#[test]
fn a_tap_on_a_tab_of_a_small_screen_shows_that_page() {
    let mut screen = small_screen(page_names(&["One", "Two", "Three"]));
    let mut tiles: Vec<Tile> = Vec::new();
    let mut presses = Presses::default();

    // tabs are 220 wide in the layout, the second one is at 220 to 440, which is 172 to 344 on the screen
    presses.press(&mut screen, &mut tiles, 250.0, 20.0);
    presses.release(&mut screen, &mut tiles, 250.0, 20.0);

    assert_eq!(screen.active_page(), 1);
}

#[test]
fn a_thermostat_button_on_a_small_screen_can_be_tapped() {
    let mut screen = small_screen(None);
    let mut tiles = vec![thermostat(68.5, Some(70.0))];

    // the plus of the first tile is at (408, 268) in the layout, that is (319, 209) on the screen
    let sent = tap_thermostat(&mut screen, &mut tiles, (319.0, 209.0));

    assert_eq!(
        sent,
        Some(TileRequest::SetTarget {
            tile_index: 0,
            target: 71.0
        })
    );
}
