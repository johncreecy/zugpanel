use crate::TextRenderer;

// a line that is too long for its room ends with this
const CUT_OFF: char = '…';

// The text as it is when it fits, otherwise as much of its start as fits with a cut off sign
pub(super) fn fit_text(
    text_renderer: &mut TextRenderer,
    text: &str,
    font_size: f32,
    room: f32,
) -> String {
    if text_renderer.measure(text, font_size) <= room {
        return text.to_string();
    }

    let characters: Vec<char> = text.chars().collect();

    // the most characters that fit, found by halving the range
    let mut fits = 0;
    let mut too_long = characters.len();
    while too_long - fits > 1 {
        let middle = (fits + too_long) / 2;
        let candidate = cut(&characters, middle);

        if text_renderer.measure(&candidate, font_size) <= room {
            fits = middle;
        } else {
            too_long = middle;
        }
    }

    cut(&characters, fits)
}

// The first characters with the cut off sign after them
fn cut(characters: &[char], count: usize) -> String {
    let mut text: String = characters[..count].iter().collect();
    text.push(CUT_OFF);
    text
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const LINE_FONT_SIZE: f32 = 26.0;

    #[test]
    fn text_that_fits_is_left_alone() {
        let mut text_renderer = TextRenderer::new();

        let fitted = fit_text(&mut text_renderer, "short", LINE_FONT_SIZE, 1000.0);

        assert_eq!(fitted, "short");
    }

    #[test]
    fn text_that_is_too_long_is_cut_and_fits() {
        let mut text_renderer = TextRenderer::new();
        let long_text = "a very long problem that cannot possibly fit ".repeat(20);

        let fitted = fit_text(&mut text_renderer, &long_text, LINE_FONT_SIZE, 300.0);

        assert!(fitted.ends_with(CUT_OFF));
        assert!(fitted.len() < long_text.len());
        assert!(text_renderer.measure(&fitted, LINE_FONT_SIZE) <= 300.0);
    }

    #[test]
    fn text_is_cut_as_late_as_possible() {
        let mut text_renderer = TextRenderer::new();
        let long_text = "abcdefghij ".repeat(40);

        let fitted = fit_text(&mut text_renderer, &long_text, LINE_FONT_SIZE, 300.0);

        // one more character would not have fitted
        let kept = fitted.chars().count() - 1;
        let one_more: String = long_text.chars().take(kept + 1).collect();
        let with_one_more = format!("{one_more}{CUT_OFF}");
        assert!(text_renderer.measure(&with_one_more, LINE_FONT_SIZE) > 300.0);
    }

    #[test]
    fn a_room_too_small_for_any_text_still_gives_the_cut_off_sign() {
        let mut text_renderer = TextRenderer::new();

        let fitted = fit_text(&mut text_renderer, "some text", LINE_FONT_SIZE, 1.0);

        assert_eq!(fitted, "…");
    }

    #[test]
    fn letters_that_are_more_than_a_byte_are_cut_between_letters() {
        let mut text_renderer = TextRenderer::new();
        let long_text = "ééééééééééééééééééééééééééééééééééééééééééééééééé".repeat(5);

        let fitted = fit_text(&mut text_renderer, &long_text, LINE_FONT_SIZE, 200.0);

        assert!(fitted.ends_with(CUT_OFF));
        assert!(
            fitted
                .chars()
                .all(|letter| letter == 'é' || letter == CUT_OFF)
        );
    }
}
