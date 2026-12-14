mod presses;
mod text;
mod tile;
mod widgets;

pub use presses::Presses;
pub use text::TextRenderer;
pub use tile::Tile;
pub use widgets::{GraphOptions, History, Scale, Widget};

use tiny_skia::{
    Color, FillRule, Paint, Path, PathBuilder, Pixmap, PremultipliedColorU8, Rect, Transform,
};

// a toggle reads as on when its value is at least this, off is 0 and on is 1
pub(crate) const TOGGLE_ON_THRESHOLD: f64 = 0.5;

// layout of the tiles on the screen
const SCREEN_MARGIN: f32 = 32.0;
const TILE_GAP: f32 = 32.0;
const TILE_WIDTH: f32 = 440.0;
const TILE_HEIGHT: f32 = 300.0;
const TILE_CORNER_RADIUS: f32 = 12.0;

pub struct Theme {
    pub background: Color,
    pub card: Color,
    // the card of a toggle while a finger is on it
    pub card_pressed: Color,
    pub text: Color,
    pub graph_line: Color,
    // the track of a toggle switch when it is on, and when it is off
    pub toggle_on: Color,
    pub toggle_off: Color,
}

pub struct View {
    pub background: Rect,
}

impl View {
    /// Tiles sit side by side, left to right, in the order of their index
    pub fn tile(tile_index: usize) -> Option<Self> {
        let tile_left = SCREEN_MARGIN + tile_index as f32 * (TILE_WIDTH + TILE_GAP);

        Some(Self {
            background: Rect::from_xywh(tile_left, SCREEN_MARGIN, TILE_WIDTH, TILE_HEIGHT)?,
        })
    }
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            background: Color::from_rgba8(0, 0, 0, 255),      // black
            card: Color::from_rgba8(40, 40, 40, 255),         // gray
            card_pressed: Color::from_rgba8(66, 66, 66, 255), // lighter gray
            text: Color::from_rgba8(255, 255, 255, 255),      // white
            graph_line: Color::from_rgba8(80, 170, 255, 255), // blue
            toggle_on: Color::from_rgba8(255, 190, 60, 255),  // amber
            toggle_off: Color::from_rgba8(90, 90, 90, 255),   // dark gray
        }
    }
}

/// The tile a tap landed on, if that tile is a toggle
pub fn toggle_tile_at(tiles: &[Tile], x: f32, y: f32) -> Option<usize> {
    for (tile_index, tile) in tiles.iter().enumerate() {
        let Some(view) = View::tile(tile_index) else {
            continue;
        };
        let area = view.background;

        let inside = x >= area.left() && x < area.right() && y >= area.top() && y < area.bottom();
        if inside {
            return tile.is_toggle().then_some(tile_index);
        }
    }

    None
}

fn rounded_rect(rect: Rect, radius: f32) -> Option<Path> {
    let (left, top, right, bottom) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);

    let mut pb = PathBuilder::new();
    pb.move_to(left + radius, top);

    // top edge
    pb.line_to(right - radius, top);
    // top right corner
    pb.quad_to(right, top, right, top + radius);
    // right edge
    pb.line_to(right, bottom - radius);
    // bottom right corner
    pb.quad_to(right, bottom, right - radius, bottom);
    // bottom edge
    pb.line_to(left + radius, bottom);
    // bottom left corner
    pb.quad_to(left, bottom, left, bottom - radius);
    // left edge
    pb.line_to(left, top + radius);
    // top left corner
    pb.quad_to(left, top, left + radius, top);

    pb.close();
    pb.finish()
}

/// Draws every tile with its widget
pub fn render(
    width: u32,
    height: u32,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    tiles: &[Tile],
) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    pixmap.fill(theme.background);

    for (tile_index, tile) in tiles.iter().enumerate() {
        draw_tile(&mut pixmap, theme, text_renderer, tile_index, tile)?;
    }

    Some(pixmap)
}

fn draw_tile(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    tile_index: usize,
    tile: &Tile,
) -> Option<()> {
    let mut paint = Paint::default();
    paint.set_color(if tile.pressed {
        theme.card_pressed
    } else {
        theme.card
    });

    let view = View::tile(tile_index)?;
    let path = rounded_rect(view.background, TILE_CORNER_RADIUS)?;
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    widgets::draw(pixmap, theme, text_renderer, view.background, tile)
}

/// Packs a pixel into 32 bits
/// Used by the Mac window and 32-bit Linux framebuffers
/// Layout: 8 unused bits, then 8 bits each of red, green and blue
pub fn pixel_to_0rgb(px: PremultipliedColorU8) -> u32 {
    let red = u32::from(px.red());
    let green = u32::from(px.green());
    let blue = u32::from(px.blue());

    let red_slot = red << 16;
    let green_slot = green << 8;
    let blue_slot = blue;

    red_slot | green_slot | blue_slot
}

/// Packs a pixel into 16 bits
/// Used by 16-bit Linux framebuffers (the pis I've tested so far)
/// Layout: 5 bits of red, 6 of green, 5 of blue
pub fn pixel_to_rgb565(px: PremultipliedColorU8) -> u16 {
    let red_5_bits = u16::from(px.red()) >> 3;
    let green_6_bits = u16::from(px.green()) >> 2;
    let blue_5_bits = u16::from(px.blue()) >> 3;

    let red_slot = red_5_bits << 11;
    let green_slot = green_6_bits << 5;
    let blue_slot = blue_5_bits;

    red_slot | green_slot | blue_slot
}
