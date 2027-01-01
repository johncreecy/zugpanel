mod build_id;
mod buzz_screen;
mod error_screen;
mod events;
mod frame_stats;
mod idle_sleep;
mod nav;
mod presses;
mod rotation;
mod scale;
mod screen;
mod text;
mod tile;
mod uptime;
mod widgets;

pub use build_id::{BUILD_ID, BUILD_TIME};
pub use error_screen::render_config_error;
pub use events::handle_event;
pub use frame_stats::FrameStats;
pub use idle_sleep::IdleSleep;
pub use presses::Presses;
pub use rotation::PageRotation;
pub use screen::{Screen, tiles_past_the_grid};
pub use text::TextRenderer;
pub use tile::Tile;
pub use uptime::Uptime;
pub use widgets::{
    ClockInfo, GraphOptions, HardwareInfo, History, LOG_LINES_SHOWN, NetworkInfo, PanelInfo, Scale,
    ScreenInfo, SystemInfo, Widget,
};

use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Pixmap, PremultipliedColorU8, Rect};

// a toggle reads as on when its value is at least this, off is 0 and on is 1
pub(crate) const TOGGLE_ON_THRESHOLD: f64 = 0.5;

const TILE_CORNER_RADIUS: f32 = 12.0;

pub struct Theme {
    pub background: Color,
    pub card: Color,
    // the card of a toggle while a finger is on it
    pub card_pressed: Color,
    pub text: Color,
    // the text of tabs that are not shown
    pub text_muted: Color,
    // the nav bar, and its tab that is shown
    pub nav_bar: Color,
    pub nav_active: Color,
    pub graph_line: Color,
    // the track of a toggle switch when it is on, and when it is off
    pub toggle_on: Color,
    pub toggle_off: Color,
    // the screen that is shown while another panel buzzes this one, and the color of its words
    pub buzz_background: Color,
    pub buzz_text: Color,
    // the screen that is shown while another panel talks to this one, and the color of its words
    pub intercom_background: Color,
    pub intercom_text: Color,
    // the time range of a graph, like 15m, in the top right corner of its tile
    pub graph_range: Color,
}

pub struct View {
    pub background: Rect,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            background: Color::from_rgba8(0, 0, 0, 255),      // black
            card: Color::from_rgba8(40, 40, 40, 255),         // gray
            card_pressed: Color::from_rgba8(66, 66, 66, 255), // lighter gray
            text: Color::from_rgba8(255, 255, 255, 255),      // white
            text_muted: Color::from_rgba8(150, 150, 150, 255), // light gray
            nav_bar: Color::from_rgba8(20, 20, 20, 255),      // almost black
            nav_active: Color::from_rgba8(40, 40, 40, 255),   // gray, like a card
            graph_line: Color::from_rgba8(80, 170, 255, 255), // blue
            toggle_on: Color::from_rgba8(255, 190, 60, 255),  // amber
            toggle_off: Color::from_rgba8(90, 90, 90, 255),   // dark gray
            buzz_background: Color::from_rgba8(255, 190, 60, 255), // amber
            buzz_text: Color::from_rgba8(30, 20, 0, 255),     // almost black, dark on amber
            intercom_background: Color::from_rgba8(60, 200, 120, 255), // green
            intercom_text: Color::from_rgba8(0, 30, 15, 255), // almost black, dark on green
            graph_range: Color::from_rgba8(255, 225, 77, 255), // yellow
        }
    }

    /// The names a config can give a color, in the order of the fields
    pub const COLOR_NAMES: [&'static str; 15] = [
        "background",
        "card",
        "card_pressed",
        "text",
        "text_muted",
        "nav_bar",
        "nav_active",
        "graph_line",
        "toggle_on",
        "toggle_off",
        "buzz_background",
        "buzz_text",
        "intercom_background",
        "intercom_text",
        "graph_range",
    ];

    /// This theme with one color changed, `color_name` is one of `COLOR_NAMES` and `hex` is like #ffbe3c
    pub fn with_color(mut self, color_name: &str, hex: &str) -> Result<Self, String> {
        let Some(color) = parse_hex_color(hex) else {
            return Err(format!(
                "theme {color_name} is \"{hex}\", write a color like #ffbe3c (# and 6 hex digits)"
            ));
        };

        match color_name {
            "background" => self.background = color,
            "card" => self.card = color,
            "card_pressed" => self.card_pressed = color,
            "text" => self.text = color,
            "text_muted" => self.text_muted = color,
            "nav_bar" => self.nav_bar = color,
            "nav_active" => self.nav_active = color,
            "graph_line" => self.graph_line = color,
            "toggle_on" => self.toggle_on = color,
            "toggle_off" => self.toggle_off = color,
            "buzz_background" => self.buzz_background = color,
            "buzz_text" => self.buzz_text = color,
            "intercom_background" => self.intercom_background = color,
            "intercom_text" => self.intercom_text = color,
            "graph_range" => self.graph_range = color,
            _ => return Err(format!("theme has no color named {color_name}")),
        }
        Ok(self)
    }
}

// #rrggbb, nothing else, so a typo is caught and not guessed at
fn parse_hex_color(text: &str) -> Option<Color> {
    let digits = text.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }

    let red = u8::from_str_radix(&digits[0..2], 16).ok()?;
    let green = u8::from_str_radix(&digits[2..4], 16).ok()?;
    let blue = u8::from_str_radix(&digits[4..6], 16).ok()?;
    Some(Color::from_rgba8(red, green, blue, 255))
}

/// The tile a tap landed on, if that tile is on the page that is shown and is a toggle
/// The position is in the layout space of the screen, `Screen::to_layout` turns a position on the screen into one
/// Gives the place of the tile in the list of all tiles
pub fn toggle_tile_at(screen: &Screen, tiles: &[Tile], x: f32, y: f32) -> Option<usize> {
    let (tile_index, tile) = tile_at(screen, tiles, x, y)?;
    tile.is_toggle().then_some(tile_index)
}

/// Like `toggle_tile_at`, for a tile that puts the screen to sleep
pub fn sleep_tile_at(screen: &Screen, tiles: &[Tile], x: f32, y: f32) -> Option<usize> {
    let (tile_index, tile) = tile_at(screen, tiles, x, y)?;
    tile.is_sleep().then_some(tile_index)
}

/// Like `toggle_tile_at`, for a tile that sends the microphone to another panel
pub fn talk_tile_at(screen: &Screen, tiles: &[Tile], x: f32, y: f32) -> Option<usize> {
    let (tile_index, tile) = tile_at(screen, tiles, x, y)?;
    tile.is_talk().then_some(tile_index)
}

// The tile a tap landed on, if it is on the page that is shown, with its place in the list of all tiles
fn tile_at<'a>(screen: &Screen, tiles: &'a [Tile], x: f32, y: f32) -> Option<(usize, &'a Tile)> {
    for (tile_index, position, tile) in screen.placed_tiles(tiles) {
        let Some(view) = screen.tile_view_for(position, tile) else {
            continue;
        };
        let area = view.background;

        let inside = x >= area.left() && x < area.right() && y >= area.top() && y < area.bottom();
        if inside {
            return Some((tile_index, tile));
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

/// The button of a thermostat or a dimmer a tap landed on, with the place of the tile in the list of all tiles
/// Only on the page that is shown, and only a button that would change the target
pub(crate) fn target_button_at(
    screen: &Screen,
    tiles: &[Tile],
    x: f32,
    y: f32,
) -> Option<(usize, widgets::Button)> {
    for (tile_index, position, tile) in screen.placed_tiles(tiles) {
        if !tile.has_target_buttons() {
            continue;
        }
        let Some(view) = screen.tile_view_for(position, tile) else {
            continue;
        };

        let Some(button) = widgets::target_button_at(view.background, x, y) else {
            continue;
        };
        return tile.button_works(button).then_some((tile_index, button));
    }

    None
}

/// Draws the nav bar, if there is one, and the tiles of the page that is shown
/// While another panel buzzes this one it draws that in place of all of it
pub fn render(
    width: u32,
    height: u32,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    screen: &Screen,
    tiles: &[Tile],
) -> Option<Pixmap> {
    // a sleeping screen is all black, nothing else is drawn
    if screen.is_asleep() {
        let mut pixmap = Pixmap::new(width, height)?;
        pixmap.fill(Color::BLACK);
        return Some(pixmap);
    }

    // another panel is buzzing this one, that is all the screen shows until it stops
    if let Some(name) = screen.buzzed_by() {
        return buzz_screen::render_buzz(width, height, theme, text_renderer, name);
    }

    // another panel is talking to this one, the screen shows who until it stops
    if let Some(name) = screen.talking_from() {
        return buzz_screen::render_intercom(width, height, theme, text_renderer, name);
    }

    // a narrow screen is drawn at its own size, everything in the layout is made smaller as it is drawn
    // that costs less than drawing the layout whole and then making the picture smaller
    scale::set(screen.scale().min(1.0));
    let pixmap = draw_layout(width, height, theme, text_renderer, screen, tiles);
    scale::set(1.0);

    pixmap
}

// Draws the nav bar and the tiles of the page that is shown, at the scale that is set
fn draw_layout(
    width: u32,
    height: u32,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    screen: &Screen,
    tiles: &[Tile],
) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    pixmap.fill(theme.background);

    nav::draw(&mut pixmap, theme, text_renderer, screen)?;

    for (_, position, tile) in screen.placed_tiles(tiles) {
        // a tile past the last row is not shown
        let Some(view) = screen.tile_view_for(position, tile) else {
            continue;
        };
        draw_tile(&mut pixmap, theme, text_renderer, &view, tile)?;
    }

    Some(pixmap)
}

fn draw_tile(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    view: &View,
    tile: &Tile,
) -> Option<()> {
    let mut paint = Paint::default();
    paint.set_color(if tile.pressed {
        theme.card_pressed
    } else {
        theme.card
    });

    let path = rounded_rect(view.background, TILE_CORNER_RADIUS)?;
    pixmap.fill_path(&path, &paint, FillRule::Winding, scale::transform(), None);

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
