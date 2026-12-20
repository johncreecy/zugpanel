use tiny_skia::Pixmap;
use zugpanel_engine::{TextRenderer, Theme, render_config_error};

fn screen_for(width: u32, height: u32, message: &str) -> Pixmap {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    match render_config_error(width, height, &theme, &mut text_renderer, message) {
        Some(pixmap) => pixmap,
        None => panic!("no frame was drawn"),
    }
}

// the number of pixels that are not black
fn lit_pixels(pixmap: &Pixmap) -> usize {
    pixmap
        .pixels()
        .iter()
        .filter(|pixel| pixel.red() > 0 || pixel.green() > 0 || pixel.blue() > 0)
        .count()
}

// the number of pixel rows, from the top of the screen, that have something drawn in them
fn rows_with_text(pixmap: &Pixmap) -> u32 {
    let width = pixmap.width();
    let mut last_row_with_text = 0;

    for (index, pixel) in pixmap.pixels().iter().enumerate() {
        let lit = pixel.red() > 0 || pixel.green() > 0 || pixel.blue() > 0;
        if lit {
            last_row_with_text = index as u32 / width + 1;
        }
    }

    last_row_with_text
}

// the first pixel with more red than blue, the title is red
fn has_red_title(pixmap: &Pixmap) -> bool {
    pixmap
        .pixels()
        .iter()
        .any(|pixel| pixel.red() > 150 && pixel.green() < 140 && pixel.blue() < 140)
}

#[test]
fn the_screen_has_the_size_asked_for() {
    let pixmap = screen_for(1920, 1080, "version is missing");

    assert_eq!((pixmap.width(), pixmap.height()), (1920, 1080));
}

#[test]
fn the_error_is_drawn_not_a_black_screen() {
    let pixmap = screen_for(1280, 720, "version is missing");

    assert!(lit_pixels(&pixmap) > 1000);
    assert!(has_red_title(&pixmap));
}

#[test]
fn a_longer_message_covers_more_of_the_screen() {
    let short = screen_for(1280, 720, "version is missing");
    let long = screen_for(
        1280,
        720,
        "tile 3 (water, last hour): the query is not valid\ntile 4 (water, last day): the query is not valid\ntile 5: the source is not named",
    );

    assert!(rows_with_text(&long) > rows_with_text(&short));
}

#[test]
fn a_message_too_long_for_the_screen_stays_on_the_screen() {
    let message = "this does not load ".repeat(2000);

    let pixmap = screen_for(1280, 720, &message);

    // the last rows of the screen are the margin
    assert!(rows_with_text(&pixmap) <= 720 - 32);
}

#[test]
fn a_small_screen_is_drawn_too() {
    let pixmap = screen_for(640, 480, "tile 1 (cpu): the url is not valid");

    assert!(lit_pixels(&pixmap) > 500);
    assert!(rows_with_text(&pixmap) <= 480);
}

#[test]
fn a_screen_with_no_size_gives_no_frame() {
    let theme = Theme::dark();
    let mut text_renderer = TextRenderer::new();

    assert!(render_config_error(0, 0, &theme, &mut text_renderer, "x").is_none());
}
