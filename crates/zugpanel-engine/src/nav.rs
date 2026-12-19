use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect};

use crate::screen::NAV_BAR_HEIGHT;
use crate::{Screen, TextRenderer, Theme};

const TAB_FONT_SIZE: f32 = 32.0;
// the line under the tab that is shown
const ACTIVE_LINE_HEIGHT: f32 = 4.0;

// the seconds until the next page are above the arrow
const COUNTDOWN_FONT_SIZE: f32 = 26.0;
const COUNTDOWN_TOP_OFFSET: f32 = 6.0;
// the arrow is below the number, its middle is this far down the nav bar
const ARROW_MIDDLE_OFFSET: f32 = 54.0;
const ARROW_LENGTH: f32 = 44.0;
const ARROW_SHAFT_HALF_THICKNESS: f32 = 2.5;
const ARROW_HEAD_LENGTH: f32 = 13.0;
const ARROW_HEAD_HALF_HEIGHT: f32 = 8.0;

// the version of the config, small and quiet next to the tabs
const VERSION_FONT_SIZE: f32 = 26.0;
// space kept free at both sides of the version, so it does not touch a tab or the arrow
const VERSION_SIDE_PADDING: f32 = 10.0;

/// Draws the nav bar across the top, nothing when the screen has no pages
pub(crate) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    screen: &Screen,
) -> Option<()> {
    let Some(page_names) = screen.page_names() else {
        return Some(());
    };

    let bar = Rect::from_xywh(
        0.0,
        0.0,
        pixmap.width() as f32 / crate::scale::get(),
        NAV_BAR_HEIGHT,
    )?;
    fill_rect(pixmap, bar, theme.nav_bar);

    for (tab, name) in page_names.iter().enumerate() {
        let area = screen.tab_rect(tab)?;
        let is_active = tab == screen.active_page();
        let is_pressed = screen.pressed_tab() == Some(tab);

        if is_pressed {
            fill_rect(pixmap, area, theme.card_pressed);
        } else if is_active {
            fill_rect(pixmap, area, theme.nav_active);
        }

        if is_active {
            let line = Rect::from_xywh(
                area.left(),
                area.bottom() - ACTIVE_LINE_HEIGHT,
                area.width(),
                ACTIVE_LINE_HEIGHT,
            )?;
            fill_rect(pixmap, line, theme.graph_line);
        }

        // the name is centered in its tab
        let name_width = text_renderer.measure(name, TAB_FONT_SIZE);
        let name_left = area.left() + ((area.width() - name_width) / 2.0).max(0.0);
        let name_top = area.top() + (NAV_BAR_HEIGHT - TAB_FONT_SIZE * 1.2) / 2.0;
        let name_color = if is_active {
            theme.text
        } else {
            theme.text_muted
        };
        text_renderer.draw(pixmap, name, name_left, name_top, TAB_FONT_SIZE, name_color);
    }

    draw_version(pixmap, theme, text_renderer, screen);
    draw_next_page_countdown(pixmap, theme, text_renderer, screen);

    Some(())
}

// Draws the version of the config, centered in its room, smaller when it would not fit
fn draw_version(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    screen: &Screen,
) -> Option<()> {
    let area = screen.version_label_rect()?;
    let version = screen.version_label()?;
    let room = area.width() - 2.0 * VERSION_SIDE_PADDING;

    // text is as wide as its size says, so a size in proportion makes it fit
    let width_at_full_size = text_renderer.measure(version, VERSION_FONT_SIZE);
    let font_size = if width_at_full_size > room {
        VERSION_FONT_SIZE * room / width_at_full_size
    } else {
        VERSION_FONT_SIZE
    };

    let width = text_renderer.measure(version, font_size);
    text_renderer.draw(
        pixmap,
        version,
        area.left() + (area.width() - width) / 2.0,
        area.top() + (NAV_BAR_HEIGHT - font_size * 1.2) / 2.0,
        font_size,
        theme.text_muted,
    );

    Some(())
}

// Draws the seconds until the next page above an arrow, when the pages rotate
// It shows the time of the moment the screen is drawn, it is not redrawn only to count down
fn draw_next_page_countdown(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    screen: &Screen,
) -> Option<()> {
    let area = screen.next_page_indicator_rect()?;
    let seconds = screen.seconds_to_next_page()?;
    let middle = area.left() + area.width() / 2.0;

    let number = seconds.to_string();
    let number_width = text_renderer.measure(&number, COUNTDOWN_FONT_SIZE);
    text_renderer.draw(
        pixmap,
        &number,
        middle - number_width / 2.0,
        area.top() + COUNTDOWN_TOP_OFFSET,
        COUNTDOWN_FONT_SIZE,
        theme.text_muted,
    );

    // a shaft with a head, pointing right, the way the pages go
    let left = middle - ARROW_LENGTH / 2.0;
    let right = middle + ARROW_LENGTH / 2.0;
    let head_start = right - ARROW_HEAD_LENGTH;
    let center = area.top() + ARROW_MIDDLE_OFFSET;

    let mut arrow = PathBuilder::new();
    arrow.move_to(left, center - ARROW_SHAFT_HALF_THICKNESS);
    arrow.line_to(head_start, center - ARROW_SHAFT_HALF_THICKNESS);
    arrow.line_to(head_start, center - ARROW_HEAD_HALF_HEIGHT);
    arrow.line_to(right, center);
    arrow.line_to(head_start, center + ARROW_HEAD_HALF_HEIGHT);
    arrow.line_to(head_start, center + ARROW_SHAFT_HALF_THICKNESS);
    arrow.line_to(left, center + ARROW_SHAFT_HALF_THICKNESS);
    arrow.close();
    let arrow = arrow.finish()?;

    let mut paint = Paint::default();
    paint.set_color(theme.text_muted);
    paint.anti_alias = true;
    pixmap.fill_path(
        &arrow,
        &paint,
        FillRule::Winding,
        crate::scale::transform(),
        None,
    );

    Some(())
}

fn fill_rect(pixmap: &mut Pixmap, area: Rect, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    pixmap.fill_rect(area, &paint, crate::scale::transform(), None);
}
