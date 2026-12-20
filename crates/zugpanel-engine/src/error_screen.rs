// The screen that is shown instead of the tiles when the config does not load at startup
// Without it the panel stays black, and nobody can tell a bad config from a broken panel

use tiny_skia::{Color, Pixmap};

use crate::{TextRenderer, Theme, scale};

// the width of the screen this is laid out for, a narrower screen gets everything made smaller
const LAYOUT_WIDTH: f32 = 1280.0;
const MARGIN: f32 = 64.0;
const GAP: f32 = 32.0;
const LINE_HEIGHT_FACTOR: f32 = 1.3;

const TITLE_SIZE: f32 = 56.0;
const MESSAGE_SIZE: f32 = 32.0;
const HINT_SIZE: f32 = 28.0;

const TITLE: &str = "Config error";
const HINT: &str =
    "The panel looks at the config file every second, and starts by itself when it loads";

const ELLIPSIS: &str = "...";

// the title of the problem, red on black
fn error_color() -> Color {
    Color::from_rgba8(255, 90, 80, 255)
}

/// Draws the reason a config did not load, in place of the tiles
///
/// A message that is longer than the screen is cut off with ... after the last line that fits
pub fn render_config_error(
    width: u32,
    height: u32,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    message: &str,
) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    pixmap.fill(theme.background);

    // the same as for the tiles, a narrow screen is drawn at its own size with everything made smaller
    let screen_scale = (width as f32 / LAYOUT_WIDTH).min(1.0);
    scale::set(screen_scale);

    let height_in_layout = height as f32 / screen_scale;
    let text_width = width as f32 / screen_scale - 2.0 * MARGIN;

    let mut top = MARGIN;
    text_renderer.draw(&mut pixmap, TITLE, MARGIN, top, TITLE_SIZE, error_color());
    top += TITLE_SIZE * LINE_HEIGHT_FACTOR + GAP;

    // the hint goes below the message, so the room for the message is what is left after it
    let hint_lines = wrap_text(text_renderer, HINT, HINT_SIZE, text_width);
    let hint_height = hint_lines.len() as f32 * HINT_SIZE * LINE_HEIGHT_FACTOR;
    let message_room = height_in_layout - top - GAP - hint_height - MARGIN;
    let message_line_height = MESSAGE_SIZE * LINE_HEIGHT_FACTOR;
    let lines_that_fit = (message_room / message_line_height).floor().max(1.0) as usize;

    let message_lines = fit_lines(
        wrap_text(text_renderer, message, MESSAGE_SIZE, text_width),
        lines_that_fit,
    );
    for line in &message_lines {
        text_renderer.draw(&mut pixmap, line, MARGIN, top, MESSAGE_SIZE, theme.text);
        top += message_line_height;
    }

    top += GAP;
    for line in &hint_lines {
        text_renderer.draw(&mut pixmap, line, MARGIN, top, HINT_SIZE, theme.text_muted);
        top += HINT_SIZE * LINE_HEIGHT_FACTOR;
    }

    scale::set(1.0);

    Some(pixmap)
}

// Breaks text into lines that are no wider than `max_width`, at spaces where it can
// A line break in the text stays one, and a word wider than a line is broken where it has to be
pub(crate) fn wrap_text(
    text_renderer: &mut TextRenderer,
    text: &str,
    font_size: f32,
    max_width: f32,
) -> Vec<String> {
    let mut lines = Vec::new();

    for paragraph in text.lines() {
        let mut line = String::new();

        for word in paragraph.split_whitespace() {
            let with_word = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };

            if text_renderer.measure(&with_word, font_size) <= max_width {
                line = with_word;
                continue;
            }

            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }

            // the word alone may still be too wide, like a long path
            line = break_word(text_renderer, word, font_size, max_width, &mut lines);
        }

        lines.push(line);
    }

    lines
}

// Puts the whole lines of a word that is too wide into `lines`, and gives back the part that is left
fn break_word(
    text_renderer: &mut TextRenderer,
    word: &str,
    font_size: f32,
    max_width: f32,
    lines: &mut Vec<String>,
) -> String {
    let mut piece = String::new();

    for character in word.chars() {
        let mut longer = piece.clone();
        longer.push(character);

        // a piece always takes one character, or a screen too narrow for one would never finish
        if !piece.is_empty() && text_renderer.measure(&longer, font_size) > max_width {
            lines.push(std::mem::take(&mut piece));
        }
        piece.push(character);
    }

    piece
}

// Keeps the first `room` lines, with ... at the end of the last one when lines were left out
pub(crate) fn fit_lines(mut lines: Vec<String>, room: usize) -> Vec<String> {
    if lines.len() <= room {
        return lines;
    }

    lines.truncate(room);
    if let Some(last) = lines.last_mut() {
        last.push_str(ELLIPSIS);
    }

    lines
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f32 = 300.0;

    fn wrapped(text: &str) -> Vec<String> {
        let mut text_renderer = TextRenderer::new();

        wrap_text(&mut text_renderer, text, MESSAGE_SIZE, WIDTH)
    }

    fn width_of(line: &str) -> f32 {
        TextRenderer::new().measure(line, MESSAGE_SIZE)
    }

    #[test]
    fn short_text_stays_on_one_line() {
        assert_eq!(wrapped("a short one"), vec!["a short one"]);
    }

    #[test]
    fn long_text_breaks_at_spaces_and_every_line_fits() {
        let lines = wrapped(
            "tile 3 (water, last hour): the query has a word that is not in the list of words",
        );

        assert!(lines.len() > 1);
        for line in &lines {
            assert!(width_of(line) <= WIDTH, "too wide: {line}");
        }
        // nothing is lost
        assert_eq!(
            lines.join(" "),
            "tile 3 (water, last hour): the query has a word that is not in the list of words"
        );
    }

    #[test]
    fn a_line_break_in_the_text_stays_one() {
        assert_eq!(wrapped("first\nsecond"), vec!["first", "second"]);
    }

    #[test]
    fn a_word_wider_than_a_line_is_broken_and_every_line_fits() {
        let path =
            "/home/zugpanel/config/a-very-long-folder-name/another-long-folder-name/local.yaml";

        let lines = wrapped(path);

        assert!(lines.len() > 1);
        for line in &lines {
            assert!(width_of(line) <= WIDTH, "too wide: {line}");
        }
        assert_eq!(lines.concat(), path);
    }

    #[test]
    fn a_blank_line_in_the_text_is_kept() {
        assert_eq!(wrapped("first\n\nsecond"), vec!["first", "", "second"]);
    }

    #[test]
    fn lines_that_fit_are_left_alone() {
        let lines = vec![String::from("one"), String::from("two")];

        assert_eq!(fit_lines(lines.clone(), 2), lines);
    }

    #[test]
    fn lines_that_do_not_fit_are_cut_with_dots_on_the_last_one() {
        let lines = vec![
            String::from("one"),
            String::from("two"),
            String::from("three"),
        ];

        assert_eq!(fit_lines(lines, 2), vec!["one", "two..."]);
    }
}
