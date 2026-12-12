mod text;

pub use text::TextRenderer;

use tiny_skia::{
    Color, FillRule, Paint, Path, PathBuilder, Pixmap, PremultipliedColorU8, Rect, Transform,
};
use zugpanel_data::Reading;

// layout of the tiles on the screen
const SCREEN_MARGIN: f32 = 32.0;
const TILE_GAP: f32 = 32.0;
const TILE_WIDTH: f32 = 440.0;
const TILE_HEIGHT: f32 = 300.0;
const TILE_CORNER_RADIUS: f32 = 12.0;

// layout of the text inside a tile
const TILE_PADDING: f32 = 32.0;
const VALUE_TOP_OFFSET: f32 = 120.0;

const LABEL_FONT_SIZE: f32 = 32.0;
const VALUE_FONT_SIZE: f32 = 96.0;
const ERROR_FONT_SIZE: f32 = 24.0;

pub struct Theme {
    pub background: Color,
    pub card: Color,
    pub text: Color,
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
            background: Color::from_rgba8(0, 0, 0, 255), // black
            card: Color::from_rgba8(40, 40, 40, 255),    // gray
            text: Color::from_rgba8(255, 255, 255, 255), // white
        }
    }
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

/// Draws one tile for each entry in `latest_by_tile`
///
/// Each entry is the latest reading or error for that tile, `None` means nothing has arrived yet
pub fn render(
    width: u32,
    height: u32,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    latest_by_tile: &[Option<Result<Reading, String>>],
) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    pixmap.fill(theme.background);

    for (tile_index, latest) in latest_by_tile.iter().enumerate() {
        draw_tile(
            &mut pixmap,
            theme,
            text_renderer,
            tile_index,
            latest.as_ref(),
        )?;
    }

    Some(pixmap)
}

fn draw_tile(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    tile_index: usize,
    latest: Option<&Result<Reading, String>>,
) -> Option<()> {
    let mut paint = Paint::default();
    paint.set_color(theme.card);

    let view = View::tile(tile_index)?;
    let path = rounded_rect(view.background, TILE_CORNER_RADIUS)?;
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    let (label_text, value_text, value_font_size) = match latest {
        None => (String::new(), String::from("..."), VALUE_FONT_SIZE),
        Some(Ok(reading)) => (reading.label.clone(), reading.value_text(), VALUE_FONT_SIZE),
        Some(Err(message)) => (
            String::from("Unavailable"),
            message.clone(),
            ERROR_FONT_SIZE,
        ),
    };

    let text_left = view.background.left() + TILE_PADDING;
    let label_top = view.background.top() + TILE_PADDING;
    let value_top = label_top + VALUE_TOP_OFFSET;

    text_renderer.draw(
        pixmap,
        &label_text,
        text_left,
        label_top,
        LABEL_FONT_SIZE,
        theme.text,
    );
    text_renderer.draw(
        pixmap,
        &value_text,
        text_left,
        value_top,
        value_font_size,
        theme.text,
    );

    Some(())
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
