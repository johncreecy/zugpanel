use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, fontdb};
use tiny_skia::{Color, Pixmap, PremultipliedColorU8};

const INTER_REGULAR: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");

// text is always drawn with the font above, so it looks the same on every machine
fn text_attributes() -> Attrs<'static> {
    Attrs::new().family(Family::Name("Inter"))
}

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
        // measured at the size it is drawn at, and given back in the units of the layout
        let scale = crate::scale::get();
        let font_size = font_size * scale;
        let line_height = font_size * 1.2;
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(font_size, line_height));

        buffer.set_size(None, None);
        buffer.set_text(text, &text_attributes(), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);

        let width_in_pixels = buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max);

        width_in_pixels / scale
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
        // the layout is drawn at the scale of the screen, glyphs are made at the size they are shown
        let scale = crate::scale::get();
        let (left, top, font_size) = (left * scale, top * scale, font_size * scale);
        let line_height = font_size * 1.2;
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(font_size, line_height));

        // TODO: add line wrapping logic later
        buffer.set_size(None, None);
        buffer.set_text(text, &text_attributes(), Shaping::Advanced, None);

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
                // glyphs sit on whole pixels, so the position is rounded to the nearest one
                let area_left = (left + glyph_x as f32).round() as i32;
                let area_top = (top + glyph_y as f32).round() as i32;

                blend_area(pixmap, area_left, area_top, width, height, pixel_color);
            },
        );
    }
}

// Mixes a color over an area of the pixmap, the more opaque the color the more of it shows
// This writes the pixels itself, asking tiny-skia to fill a rectangle for every pixel of every glyph was far too slow
// Parts of the area outside the pixmap are left out
fn blend_area(
    pixmap: &mut Pixmap,
    area_left: i32,
    area_top: i32,
    area_width: u32,
    area_height: u32,
    color: cosmic_text::Color,
) {
    let opacity = u32::from(color.a());
    if opacity == 0 {
        return;
    }

    let pixmap_width = pixmap.width() as i64;
    let pixmap_height = pixmap.height() as i64;

    let first_column = i64::from(area_left).max(0);
    let end_column = (i64::from(area_left) + i64::from(area_width)).min(pixmap_width);
    let first_row = i64::from(area_top).max(0);
    let end_row = (i64::from(area_top) + i64::from(area_height)).min(pixmap_height);

    // what the color adds to every pixel it covers, the pixmap holds colors already multiplied by their opacity
    let added_red = divide_by_255(u32::from(color.r()) * opacity);
    let added_green = divide_by_255(u32::from(color.g()) * opacity);
    let added_blue = divide_by_255(u32::from(color.b()) * opacity);
    let still_showing = 255 - opacity;

    let pixels = pixmap.pixels_mut();

    for row in first_row..end_row {
        for column in first_column..end_column {
            let index = (row * pixmap_width + column) as usize;
            let Some(below) = pixels.get_mut(index) else {
                continue;
            };

            let alpha = opacity + divide_by_255(u32::from(below.alpha()) * still_showing);
            let red =
                (added_red + divide_by_255(u32::from(below.red()) * still_showing)).min(alpha);
            let green =
                (added_green + divide_by_255(u32::from(below.green()) * still_showing)).min(alpha);
            let blue =
                (added_blue + divide_by_255(u32::from(below.blue()) * still_showing)).min(alpha);

            if let Some(mixed) =
                PremultipliedColorU8::from_rgba(red as u8, green as u8, blue as u8, alpha as u8)
            {
                *below = mixed;
            }
        }
    }
}

// a number divided by 255 and rounded, for mixing channels that go from 0 to 255
fn divide_by_255(value: u32) -> u32 {
    (value + 127) / 255
}

impl Default for TextRenderer {
    fn default() -> Self {
        Self::new()
    }
}
