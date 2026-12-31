// The screen that is shown over everything while another panel buzzes this one
// It is loud on purpose, somebody wants this panel's attention

use tiny_skia::Pixmap;

use crate::{TextRenderer, Theme, scale};

// the width of the screen this is laid out for, a narrower screen gets everything made smaller
const LAYOUT_WIDTH: f32 = 1280.0;
const SIDE_MARGIN: f32 = 64.0;
const LINE_HEIGHT_FACTOR: f32 = 1.3;
const GAP: f32 = 24.0;

const TITLE: &str = "BUZZ";
const TITLE_SIZE: f32 = 72.0;
const NAME_SIZE: f32 = 128.0;
const FROM: &str = "From ";

/// Draws "From" and the name of the panel that buzzes, centered on the whole screen
///
/// A name that is too wide for the screen is drawn smaller until it fits
/// The colors are those of the theme, amber with dark words unless the config changes them
pub fn render_buzz(
    width: u32,
    height: u32,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    name: &str,
) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    pixmap.fill(theme.buzz_background);

    // a narrow screen is drawn at its own size with everything made smaller, like the other screens
    let screen_scale = (width as f32 / LAYOUT_WIDTH).min(1.0);
    scale::set(screen_scale);

    let width_in_layout = width as f32 / screen_scale;
    let height_in_layout = height as f32 / screen_scale;
    let room_for_text = width_in_layout - 2.0 * SIDE_MARGIN;

    let words = format!("{FROM}{name}");
    let words_size = size_that_fits(text_renderer, &words, NAME_SIZE, room_for_text);

    let title_height = TITLE_SIZE * LINE_HEIGHT_FACTOR;
    let words_height = words_size * LINE_HEIGHT_FACTOR;
    let mut top = (height_in_layout - (title_height + GAP + words_height)) / 2.0;
    top = top.max(0.0);

    let title_left = centered_left(text_renderer, TITLE, TITLE_SIZE, width_in_layout);
    text_renderer.draw(
        &mut pixmap,
        TITLE,
        title_left,
        top,
        TITLE_SIZE,
        theme.buzz_text,
    );
    top += title_height + GAP;

    let words_left = centered_left(text_renderer, &words, words_size, width_in_layout);
    text_renderer.draw(
        &mut pixmap,
        &words,
        words_left,
        top,
        words_size,
        theme.buzz_text,
    );

    scale::set(1.0);

    Some(pixmap)
}

// the font size to draw the text at so it is no wider than the room, no bigger than `wanted`
fn size_that_fits(text_renderer: &mut TextRenderer, text: &str, wanted: f32, room: f32) -> f32 {
    let wide = text_renderer.measure(text, wanted);
    if wide <= room || wide <= 0.0 {
        return wanted;
    }

    wanted * room / wide
}

fn centered_left(
    text_renderer: &mut TextRenderer,
    text: &str,
    size: f32,
    width_in_layout: f32,
) -> f32 {
    let wide = text_renderer.measure(text, size);
    ((width_in_layout - wide) / 2.0).max(0.0)
}
