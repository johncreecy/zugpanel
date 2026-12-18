use tiny_skia::{Pixmap, Rect};

use super::fit::fit_text;
use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::{TextRenderer, Theme, Tile};

const NOT_KNOWN: &str = "n/a";

// the title of the tile
const TITLE: &str = "Hardware info";

// the lines of text, the first line is this far below the top of the tile
const LINES_TOP_OFFSET: f32 = 80.0;
const LINE_FONT_SIZE: f32 = 28.0;
const LINE_HEIGHT: f32 = 36.0;

/// What the hardware widget shows, the main loop fills it in before a frame
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HardwareInfo {
    /// The board, like "Raspberry Pi 5 Model B Rev 1.0"
    pub model: Option<String>,
    /// The kind of core the cpu has, like "Cortex-A76"
    pub cpu_name: Option<String>,
    /// How many cores the cpu has
    pub core_count: Option<usize>,
    /// How fast the cpu runs right now, in kilohertz
    pub clock_kilohertz: Option<u64>,
    /// The fastest the cpu is allowed to run, in kilohertz
    pub max_clock_kilohertz: Option<u64>,
    /// The kind of processor the program was built for, like aarch64
    pub architecture: Option<String>,
}

/// Draws a title with a line of text for each item
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) {
    let text_left = rect.left() + TILE_PADDING;
    let room_for_text = rect.width() - 2.0 * TILE_PADDING;

    text_renderer.draw(
        pixmap,
        TITLE,
        text_left,
        rect.top() + TILE_PADDING,
        LABEL_FONT_SIZE,
        theme.text,
    );

    let mut line_top = rect.top() + LINES_TOP_OFFSET;
    for line in lines(&tile.hardware_info) {
        // a board with a long name must not run out of the tile
        let line = fit_text(text_renderer, &line, LINE_FONT_SIZE, room_for_text);

        text_renderer.draw(
            pixmap,
            &line,
            text_left,
            line_top,
            LINE_FONT_SIZE,
            theme.text,
        );
        line_top += LINE_HEIGHT;
    }
}

// The text of the widget, one line for each item
fn lines(info: &HardwareInfo) -> Vec<String> {
    vec![
        format!("model: {}", model_text(info.model.as_deref())),
        format!(
            "cpu: {}",
            cpu_text(info.cpu_name.as_deref(), info.core_count)
        ),
        format!(
            "clock: {}",
            clock_text(info.clock_kilohertz, info.max_clock_kilohertz)
        ),
        format!("arch: {}", text_or_not_known(info.architecture.as_deref())),
    ]
}

// "Raspberry Pi 5 Model B Rev 1.0" is "Pi 5 Model B Rev 1.0", everyone knows whose board it is
fn model_text(model: Option<&str>) -> String {
    match model {
        Some(model) => model
            .strip_prefix("Raspberry ")
            .unwrap_or(model)
            .to_string(),
        None => NOT_KNOWN.to_string(),
    }
}

// Like "4 × Cortex-A76", whichever of the two is known
fn cpu_text(name: Option<&str>, core_count: Option<usize>) -> String {
    match (name, core_count) {
        (Some(name), Some(count)) => format!("{count} × {name}"),
        (Some(name), None) => name.to_string(),
        (None, Some(1)) => String::from("1 core"),
        (None, Some(count)) => format!("{count} cores"),
        (None, None) => NOT_KNOWN.to_string(),
    }
}

// Like "2.4 GHz (max 2.4 GHz)", or just "2.4 GHz" when it is not known how fast it could go
fn clock_text(current: Option<u64>, max: Option<u64>) -> String {
    match (current, max) {
        (Some(current), Some(max)) => {
            format!("{} (max {})", frequency_text(current), frequency_text(max))
        }
        (Some(current), None) => frequency_text(current),
        (None, Some(max)) => format!("max {}", frequency_text(max)),
        (None, None) => NOT_KNOWN.to_string(),
    }
}

// Like "2.4 GHz", or "600 MHz" below a gigahertz
fn frequency_text(kilohertz: u64) -> String {
    if kilohertz >= 1_000_000 {
        format!("{:.1} GHz", kilohertz as f64 / 1_000_000.0)
    } else {
        format!("{} MHz", kilohertz / 1_000)
    }
}

fn text_or_not_known(text: Option<&str>) -> String {
    match text {
        Some(text) => text.to_string(),
        None => NOT_KNOWN.to_string(),
    }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_that_tells_nothing_shows_not_known_on_every_line() {
        assert_eq!(
            lines(&HardwareInfo::default()),
            vec!["model: n/a", "cpu: n/a", "clock: n/a", "arch: n/a"]
        );
    }

    #[test]
    fn each_item_has_its_own_line() {
        let info = HardwareInfo {
            model: Some(String::from("Raspberry Pi 5 Model B Rev 1.0")),
            cpu_name: Some(String::from("Cortex-A76")),
            core_count: Some(4),
            clock_kilohertz: Some(2_400_000),
            max_clock_kilohertz: Some(2_400_000),
            architecture: Some(String::from("aarch64")),
        };

        assert_eq!(
            lines(&info),
            vec![
                "model: Pi 5 Model B Rev 1.0",
                "cpu: 4 × Cortex-A76",
                "clock: 2.4 GHz (max 2.4 GHz)",
                "arch: aarch64"
            ]
        );
    }

    #[test]
    fn the_name_of_a_pi_loses_the_word_raspberry() {
        assert_eq!(
            model_text(Some("Raspberry Pi 4 Model B Rev 1.2")),
            "Pi 4 Model B Rev 1.2"
        );
    }

    #[test]
    fn the_name_of_another_board_is_left_alone() {
        assert_eq!(model_text(Some("Radxa ROCK 5B")), "Radxa ROCK 5B");
        assert_eq!(model_text(None), "n/a");
    }

    #[test]
    fn the_cpu_shows_what_is_known_of_the_cores_and_their_number() {
        assert_eq!(cpu_text(Some("Cortex-A72"), Some(4)), "4 × Cortex-A72");
        assert_eq!(cpu_text(Some("Cortex-A72"), None), "Cortex-A72");
        assert_eq!(cpu_text(None, Some(4)), "4 cores");
        assert_eq!(cpu_text(None, Some(1)), "1 core");
        assert_eq!(cpu_text(None, None), "n/a");
    }

    #[test]
    fn the_clock_shows_how_fast_it_runs_and_how_fast_it_could() {
        assert_eq!(
            clock_text(Some(600_000), Some(1_500_000)),
            "600 MHz (max 1.5 GHz)"
        );
        assert_eq!(clock_text(Some(1_500_000), None), "1.5 GHz");
        assert_eq!(clock_text(None, Some(1_500_000)), "max 1.5 GHz");
        assert_eq!(clock_text(None, None), "n/a");
    }

    #[test]
    fn a_frequency_is_in_gigahertz_from_a_gigahertz_up_and_in_megahertz_below() {
        assert_eq!(frequency_text(2_400_000), "2.4 GHz");
        assert_eq!(frequency_text(1_000_000), "1.0 GHz");
        assert_eq!(frequency_text(999_999), "999 MHz");
        assert_eq!(frequency_text(600_000), "600 MHz");
        assert_eq!(frequency_text(0), "0 MHz");
    }
}
