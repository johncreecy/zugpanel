use tiny_skia::Pixmap;
use zugpanel_data::Reading;
use zugpanel_engine::{TextRenderer, Theme, Tile, Widget, render, toggle_tile_at};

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
    toggle_tile_at(tiles, position.0, position.1)
}

fn drawn(tiles: &[Tile]) -> Pixmap {
    match render(1024, 400, &Theme::dark(), &mut TextRenderer::new(), tiles) {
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
