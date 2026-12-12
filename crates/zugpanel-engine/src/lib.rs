use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Pixmap, Rect, Transform};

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
            background: Color::from_rgba8(8, 8, 8, 255),
            card: Color::from_rgba8(32, 32, 32, 255),
            text: Color::from_rgba8(64, 64, 64, 255),
        }
    }
}

fn rounded_rect(rect: Rect, radius: f32) -> Option<Path> {
    let (left, top, right, bottom) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);

    let mut pb = PathBuilder::new();
    pb.move_to(left + radius, top);
    pb.line_to(right - radius, top); // top
    pb.quad_to(right, top, right, top + radius); // top right corner
    pb.line_to(right, bottom - radius); // right side
    pb.quad_to(right, bottom, right - radius, bottom); // bottomright corner
    pb.line_to(left + radius, bottom); // bottom 
    pb.quad_to(left, bottom, left, bottom - radius); // bottom lef corner
    pb.line_to(left, top + radius); // left 
    pb.quad_to(left, top, left + radius, top); // top left corner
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
