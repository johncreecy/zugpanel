use tiny_skia::{Color, Paint, Pixmap, Rect, Transform};

use crate::screen::{NAV_BAR_HEIGHT, TAB_WIDTH};
use crate::{Screen, TextRenderer, Theme};

const TAB_FONT_SIZE: f32 = 32.0;
// the line under the tab that is shown
const ACTIVE_LINE_HEIGHT: f32 = 4.0;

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

    let bar = Rect::from_xywh(0.0, 0.0, pixmap.width() as f32, NAV_BAR_HEIGHT)?;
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
        let name_left = area.left() + ((TAB_WIDTH - name_width) / 2.0).max(0.0);
        let name_top = area.top() + (NAV_BAR_HEIGHT - TAB_FONT_SIZE * 1.2) / 2.0;
        let name_color = if is_active {
            theme.text
        } else {
            theme.text_muted
        };
        text_renderer.draw(pixmap, name, name_left, name_top, TAB_FONT_SIZE, name_color);
    }

    Some(())
}

fn fill_rect(pixmap: &mut Pixmap, area: Rect, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    pixmap.fill_rect(area, &paint, Transform::identity(), None);
}
