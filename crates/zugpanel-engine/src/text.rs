use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, SwashCache, fontdb};
use tiny_skia::{Color, Paint, Pixmap, Rect, Transform};

const INTER_REGULAR: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");

/// loading the font is slow and drawn glyphs are cached
pub struct TextRenderer {
    fonts: FontSystem,
    glyph_cache: SwashCache,
}

impl TextRenderer {
    pub fn new() -> Self {
        let font_source = fontdb::Source::Binary(std::sync::Arc::new(INTER_REGULAR));

        Self {
            fonts: FontSystem::new_with_fonts([font_source]),
            glyph_cache: SwashCache::new(),
        }
    }

    /// How wide one line of text is when drawn at this size, in pixels
    pub fn measure(&mut self, text: &str, font_size: f32) -> f32 {
        let line_height = font_size * 1.2;
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(font_size, line_height));

        buffer.set_size(None, None);
        buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);

        buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max)
    }

    /// Draws one line of text
    pub fn draw(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        left: f32,
        top: f32,
        font_size: f32,
        color: Color,
    ) {
        let line_height = font_size * 1.2;
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(font_size, line_height));

        // TODO: add line wrapping logic later
        buffer.set_size(None, None);
        buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);

        let color_bytes = color.to_color_u8();
        let text_color = cosmic_text::Color::rgba(
            color_bytes.red(),
            color_bytes.green(),
            color_bytes.blue(),
            color_bytes.alpha(),
        );

        buffer.draw(
            &mut self.fonts,
            &mut self.glyph_cache,
            text_color,
            |glyph_x, glyph_y, width, height, pixel_color| {
                let Some(rect) = Rect::from_xywh(
                    left + glyph_x as f32,
                    top + glyph_y as f32,
                    width as f32,
                    height as f32,
                ) else {
                    return;
                };

                let mut paint = Paint::default();
                paint.set_color_rgba8(
                    pixel_color.r(),
                    pixel_color.g(),
                    pixel_color.b(),
                    pixel_color.a(),
                );
                pixmap.fill_rect(rect, &paint, Transform::identity(), None);
            },
        );
    }
}

impl Default for TextRenderer {
    fn default() -> Self {
        Self::new()
    }
}
