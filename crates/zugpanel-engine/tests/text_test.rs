use tiny_skia::{Color, Pixmap};
use zugpanel_engine::TextRenderer;

const SIZE: u32 = 200;

fn black_pixmap() -> Pixmap {
    let mut pixmap = match Pixmap::new(SIZE, SIZE) {
        Some(pixmap) => pixmap,
        None => panic!("the pixmap was not made"),
    };
    pixmap.fill(Color::BLACK);
    pixmap
}

// a capital i is a plain bar, so its middle is covered all the way
fn draw_bar(pixmap: &mut Pixmap, left: f32, top: f32, color: Color) {
    TextRenderer::new().draw(pixmap, "I", left, top, 100.0, color);
}

fn color_at(pixmap: &Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
    match pixmap.pixel(x, y) {
        Some(pixel) => (pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()),
        None => panic!("no pixel at {x}, {y}"),
    }
}

fn brightest_red(pixmap: &Pixmap) -> u8 {
    pixmap
        .pixels()
        .iter()
        .map(|pixel| pixel.red())
        .max()
        .unwrap_or(0)
}

fn pixels_that_are_not_black(pixmap: &Pixmap) -> usize {
    pixmap
        .pixels()
        .iter()
        .filter(|pixel| pixel.red() > 0 || pixel.green() > 0 || pixel.blue() > 0)
        .count()
}

#[test]
fn text_is_drawn_in_its_color() {
    let mut pixmap = black_pixmap();

    draw_bar(&mut pixmap, 50.0, 20.0, Color::WHITE);

    // somewhere in the bar every pixel is covered all the way
    assert_eq!(brightest_red(&pixmap), 255);
    assert!(pixels_that_are_not_black(&pixmap) > 100);
}

#[test]
fn text_leaves_the_rest_of_the_pixmap_alone() {
    let mut pixmap = black_pixmap();

    draw_bar(&mut pixmap, 50.0, 20.0, Color::WHITE);

    assert_eq!(color_at(&pixmap, 190, 190), (0, 0, 0, 255));
    assert_eq!(color_at(&pixmap, 5, 5), (0, 0, 0, 255));
}

#[test]
fn text_keeps_a_pixmap_that_was_fully_opaque_fully_opaque() {
    let mut pixmap = black_pixmap();

    draw_bar(
        &mut pixmap,
        50.0,
        20.0,
        Color::from_rgba8(200, 100, 50, 255),
    );

    assert!(pixmap.pixels().iter().all(|pixel| pixel.alpha() == 255));
}

#[test]
fn text_in_a_color_shows_that_color() {
    let mut pixmap = black_pixmap();

    draw_bar(&mut pixmap, 50.0, 20.0, Color::from_rgba8(255, 0, 0, 255));

    let has_pure_red = pixmap
        .pixels()
        .iter()
        .any(|pixel| pixel.red() == 255 && pixel.green() == 0 && pixel.blue() == 0);
    assert!(has_pure_red);
}

#[test]
fn the_edges_of_text_are_blended_not_cut() {
    let mut pixmap = black_pixmap();

    draw_bar(&mut pixmap, 50.0, 20.0, Color::WHITE);

    // pixels the glyph only partly covers show as grays between black and white
    let blended = pixmap
        .pixels()
        .iter()
        .filter(|pixel| (20..235).contains(&pixel.red()))
        .count();
    assert!(blended > 10, "only {blended} blended pixels");
}

#[test]
fn text_mixes_with_a_background_that_is_not_black() {
    let mut pixmap = black_pixmap();
    pixmap.fill(Color::from_rgba8(40, 40, 40, 255));

    draw_bar(&mut pixmap, 50.0, 20.0, Color::WHITE);

    assert_eq!(brightest_red(&pixmap), 255);
    assert_eq!(color_at(&pixmap, 190, 190), (40, 40, 40, 255));
}

#[test]
fn text_that_starts_left_of_the_pixmap_is_cut_off_and_does_not_fail() {
    let mut pixmap = black_pixmap();
    let mut text_renderer = TextRenderer::new();

    text_renderer.draw(&mut pixmap, "Water", -60.0, 20.0, 100.0, Color::WHITE);

    assert!(pixels_that_are_not_black(&pixmap) > 0);
}

#[test]
fn text_that_starts_above_the_pixmap_is_cut_off_and_does_not_fail() {
    let mut pixmap = black_pixmap();
    let mut text_renderer = TextRenderer::new();

    text_renderer.draw(&mut pixmap, "Water", 20.0, -60.0, 100.0, Color::WHITE);

    assert!(pixels_that_are_not_black(&pixmap) > 0);
}

#[test]
fn text_that_runs_past_the_edges_is_cut_off_and_does_not_fail() {
    let mut pixmap = black_pixmap();
    let mut text_renderer = TextRenderer::new();

    text_renderer.draw(
        &mut pixmap,
        "a long line of text",
        150.0,
        150.0,
        100.0,
        Color::WHITE,
    );

    assert!(pixels_that_are_not_black(&pixmap) > 0);
}

#[test]
fn text_far_outside_the_pixmap_draws_nothing() {
    let mut pixmap = black_pixmap();
    let mut text_renderer = TextRenderer::new();

    text_renderer.draw(&mut pixmap, "Water", 5000.0, 5000.0, 100.0, Color::WHITE);
    text_renderer.draw(&mut pixmap, "Water", -5000.0, -5000.0, 100.0, Color::WHITE);

    assert_eq!(pixels_that_are_not_black(&pixmap), 0);
}

#[test]
fn the_same_text_drawn_twice_in_the_same_place_is_the_same_as_once_when_opaque() {
    let mut once = black_pixmap();
    let mut twice = black_pixmap();

    draw_bar(&mut once, 50.0, 20.0, Color::WHITE);
    draw_bar(&mut twice, 50.0, 20.0, Color::WHITE);
    draw_bar(&mut twice, 50.0, 20.0, Color::WHITE);

    // the edges are partly covered, so they get brighter, the middle of the bar is the same
    assert_eq!(color_at(&once, 55, 80), color_at(&twice, 55, 80));
}
