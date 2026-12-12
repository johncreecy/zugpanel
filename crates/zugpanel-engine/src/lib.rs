use tiny_skia::{
    Color, FillRule, Paint, Path, PathBuilder, Pixmap, PremultipliedColorU8, Rect, Transform,
};

pub struct Theme {
    pub background: Color,
    pub card: Color,
    pub text: Color,
}

pub struct View {
    pub background: Rect,
}

impl View {
    pub fn big() -> Option<Self> {
        Some(Self {
            background: Rect::from_xywh(64.0, 64.0, 512.0, 512.0)?,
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

pub fn render(width: u32, height: u32, theme: &Theme) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    pixmap.fill(theme.background);

    let mut paint = Paint::default();
    paint.set_color(theme.card);

    let view = View::big()?;
    let path = rounded_rect(view.background, 12.0)?;
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    Some(pixmap)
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
