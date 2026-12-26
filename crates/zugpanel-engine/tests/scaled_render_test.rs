use std::time::Duration;

use tiny_skia::{Color, Pixmap};
use zugpanel_data::{Control, DEFAULT_NOTICE_PRIORITY, HistoryPoint, LogEntry, Notice, Reading};
use zugpanel_engine::{
    ClockInfo, GraphOptions, HardwareInfo, History, NetworkInfo, PanelInfo, Scale, Screen,
    SystemInfo, TextRenderer, Theme, Tile, Widget, render, toggle_tile_at,
};

// the screens these tests draw on, the names are for the messages when one fails
const RESOLUTIONS: [(&str, u32, u32); 6] = [
    ("640x480", 640, 480),
    ("800x480", 800, 480),
    ("1024x768", 1024, 768),
    ("1920x1080", 1920, 1080),
    ("2k, 2560x1440", 2560, 1440),
    ("4k, 3840x2160", 3840, 2160),
];

// every kind of widget gets a page of its own, so each one is drawn alone on every screen
const PAGE_WIDGETS: [(&str, Widget); 14] = [
    ("value", Widget::Value),
    ("graph", Widget::LineGraph(GRAPH_OPTIONS)),
    ("toggle", Widget::Toggle),
    ("climate", Widget::Climate),
    ("dimmer", Widget::Dimmer),
    ("system", Widget::System),
    ("network", Widget::Network),
    ("hardware", Widget::Hardware),
    ("zugpanel_info", Widget::ZugpanelInfo),
    ("log", Widget::Log),
    ("sleep", Widget::Sleep),
    ("screen", Widget::ScreenInfo),
    ("clock", Widget::Clock),
    ("events", Widget::Events),
];
const TOGGLE_PAGE: usize = 2;

const GRAPH_OPTIONS: GraphOptions = GraphOptions {
    history: History::Query,
    range: Duration::from_secs(900),
    min: Some(0.0),
    max: Some(100.0),
    scale: Scale::Linear,
};

// the edge of a card is blended with the background, so it is not exactly either color
const EDGE_BLEND_PIXELS: i64 = 3;
// how many pixels inside a card must differ from the card for there to be something written or drawn on it
const SOMETHING_DRAWN_AT_LEAST: usize = 30;
// a card is never smaller than this on any screen, in pixels
const SMALLEST_CARD_SIDE: u32 = 150;
// how many failures a message lists
const FAILURES_SHOWN: usize = 8;

// ---------------------------------------------------------------------------
// the tiles, the screen and the frame
// ---------------------------------------------------------------------------

fn reading(value: f64, control: Option<Control>) -> Reading {
    Reading {
        label: String::from("Living room lamp"),
        value,
        unit: Some(String::from("%")),
        control,
    }
}

fn control(target: f64, step: f64, min: f64, max: f64) -> Control {
    Control {
        target: Some(target),
        mode: String::from("heat"),
        action: Some(String::from("heating")),
        step,
        min,
        max,
    }
}

fn tile_for(widget: Widget, page: usize) -> Tile {
    let mut tile = Tile::new(widget).with_page(page);

    let reading = match widget {
        Widget::Climate => reading(20.5, Some(control(21.0, 0.5, 5.0, 30.0))),
        Widget::Dimmer => reading(70.0, Some(control(70.0, 10.0, 0.0, 100.0))),
        _ => reading(42.5, None),
    };
    tile.record(Ok(reading));

    match widget {
        Widget::LineGraph(_) => {
            let points = (0..60)
                .map(|index| HistoryPoint {
                    age: Duration::from_secs(15 * (60 - index)),
                    value: 50.0 + 30.0 * (index as f64 / 6.0).sin(),
                })
                .collect();
            tile.set_history(Ok(points));
        }
        Widget::System => tile.set_system_info(SystemInfo::default()),
        Widget::Network => tile.set_network_info(NetworkInfo::default()),
        Widget::Hardware => tile.set_hardware_info(HardwareInfo::default()),
        Widget::ZugpanelInfo => tile.set_panel_info(PanelInfo::default()),
        Widget::Clock => tile.set_clock_info(ClockInfo {
            hour: 9,
            minute: 41,
        }),
        Widget::Log => tile.set_log_entries(vec![LogEntry {
            age: Duration::from_secs(90),
            message: String::from("the source of a tile did not answer"),
        }]),
        Widget::Events => {
            tile.set_notices(Ok(notices_of_every_priority()));
        }
        _ => {}
    }

    tile
}

// a notice of each priority, one of them with a message that is far too long for any screen
fn notices_of_every_priority() -> Vec<Notice> {
    (1..=5)
        .map(|priority| Notice {
            id: format!("notice {priority}"),
            sent_at: 1_700_000_000 + i64::from(priority),
            title: String::from("Backup finished"),
            message: if priority == 3 {
                "the message of this notice is much longer than any tile is wide ".repeat(8)
            } else {
                String::from("nothing was wrong")
            },
            priority,
        })
        .chain(std::iter::once(Notice {
            id: String::from("usual"),
            sent_at: 1_700_000_100,
            title: String::new(),
            message: String::from("a usual notice"),
            priority: DEFAULT_NOTICE_PRIORITY,
        }))
        .collect()
}

fn tiles_of_every_widget() -> Vec<Tile> {
    PAGE_WIDGETS
        .iter()
        .enumerate()
        .map(|(page, (_, widget))| tile_for(*widget, page))
        .collect()
}

// A screen of this size with a page for each widget, the grid is left for the screen to pick
fn screen_of_size(width: u32, height: u32) -> Screen {
    let page_names = PAGE_WIDGETS
        .iter()
        .map(|(name, _)| name.to_string())
        .collect();

    let mut screen = Screen::with_grid(None, None, Some(page_names));
    screen.set_size(width as f32, height as f32);
    screen
}

fn draw_page(screen: &mut Screen, tiles: &[Tile], page: usize, width: u32, height: u32) -> Pixmap {
    screen.show_page(page);

    match render(
        width,
        height,
        &Theme::dark(),
        &mut TextRenderer::new(),
        screen,
        tiles,
    ) {
        Some(pixmap) => pixmap,
        None => panic!("the frame of {width}x{height} was not drawn"),
    }
}

// ---------------------------------------------------------------------------
// looking at pixels
// ---------------------------------------------------------------------------

fn pixel_is(pixmap: &Pixmap, x: u32, y: u32, color: Color) -> bool {
    let Some(pixel) = pixmap.pixel(x, y) else {
        return false;
    };
    let wanted = color.to_color_u8();

    pixel.red() == wanted.red() && pixel.green() == wanted.green() && pixel.blue() == wanted.blue()
}

// The first row, going down at the right edge, that is no longer the nav bar
// the tabs have no names, because the name of the last tab can reach the right edge and be taken for the end of the nav bar
fn bottom_of_nav_bar(width: u32, height: u32, tiles: &[Tile]) -> u32 {
    let theme = Theme::dark();
    let page_names = vec![String::new(); PAGE_WIDGETS.len()];
    let mut screen = Screen::with_grid(None, None, Some(page_names));
    screen.set_size(width as f32, height as f32);
    let frame = draw_page(&mut screen, tiles, 0, width, height);
    let right_edge = width - 1;

    (0..height)
        .find(|row| !pixel_is(&frame, right_edge, *row, theme.nav_bar))
        .unwrap_or(height)
}

// The smallest area, as left, top, right and bottom, that has every pixel below the nav bar that is the color of a card
// None when there is no such pixel
fn area_of_card(pixmap: &Pixmap, theme: &Theme, nav_bottom: u32) -> Option<(u32, u32, u32, u32)> {
    let mut area: Option<(u32, u32, u32, u32)> = None;

    for row in nav_bottom..pixmap.height() {
        for column in 0..pixmap.width() {
            if !pixel_is(pixmap, column, row, theme.card) {
                continue;
            }

            area = Some(match area {
                None => (column, row, column, row),
                Some((left, top, right, bottom)) => (
                    left.min(column),
                    top.min(row),
                    right.max(column),
                    bottom.max(row),
                ),
            });
        }
    }

    area
}

fn fail_if_any(failures: &[String]) {
    let shown: Vec<&String> = failures.iter().take(FAILURES_SHOWN).collect();
    assert!(
        failures.is_empty(),
        "{} failures, the first ones:\n{shown:#?}",
        failures.len()
    );
}

// ---------------------------------------------------------------------------
// the size of the frame and of the layout
// ---------------------------------------------------------------------------

#[test]
fn the_frame_is_as_big_as_the_screen() {
    let tiles = tiles_of_every_widget();
    let mut failures = Vec::new();

    for (name, width, height) in RESOLUTIONS {
        let mut screen = screen_of_size(width, height);
        let frame = draw_page(&mut screen, &tiles, 0, width, height);

        if frame.width() != width || frame.height() != height {
            failures.push(format!(
                "{name}: the frame is {}x{}",
                frame.width(),
                frame.height()
            ));
        }
    }

    fail_if_any(&failures);
}

#[test]
fn the_layout_is_made_smaller_for_a_small_screen_and_never_bigger() {
    let mut failures = Vec::new();

    for (name, width, height) in RESOLUTIONS {
        let screen = screen_of_size(width, height);
        let scale = screen.scale();

        if scale <= 0.0 || scale > 1.0 {
            failures.push(format!("{name}: the scale is {scale}"));
        }
    }

    fail_if_any(&failures);
}

// ---------------------------------------------------------------------------
// the nav bar
// ---------------------------------------------------------------------------

#[test]
fn the_nav_bar_reaches_the_right_edge_of_the_screen() {
    let theme = Theme::dark();
    let tiles = tiles_of_every_widget();
    let mut failures = Vec::new();

    for (name, width, height) in RESOLUTIONS {
        let mut screen = screen_of_size(width, height);
        let frame = draw_page(&mut screen, &tiles, 0, width, height);

        // a row near the top, above the text of the tabs
        if !pixel_is(&frame, width - 1, 2, theme.nav_bar) {
            failures.push(format!("{name}: the nav bar stops short of the right edge"));
        }
    }

    fail_if_any(&failures);
}

// ---------------------------------------------------------------------------
// every widget on every screen
// ---------------------------------------------------------------------------

#[test]
fn every_widget_draws_a_card_that_is_below_the_nav_bar_and_on_the_screen() {
    let theme = Theme::dark();
    let tiles = tiles_of_every_widget();
    let mut failures = Vec::new();

    for (name, width, height) in RESOLUTIONS {
        let mut screen = screen_of_size(width, height);
        let nav_bottom = bottom_of_nav_bar(width, height, &tiles);

        for (page, (widget_name, _)) in PAGE_WIDGETS.iter().enumerate() {
            let frame = draw_page(&mut screen, &tiles, page, width, height);

            let Some((left, top, right, bottom)) = area_of_card(&frame, &theme, nav_bottom) else {
                failures.push(format!("{name}, {widget_name}: no card was drawn"));
                continue;
            };

            let card_width = right - left;
            let card_height = bottom - top;
            if card_width < SMALLEST_CARD_SIDE || card_height < SMALLEST_CARD_SIDE {
                failures.push(format!(
                    "{name}, {widget_name}: the card is only {card_width}x{card_height}"
                ));
            }
        }
    }

    fail_if_any(&failures);
}

#[test]
fn every_widget_draws_something_on_its_card() {
    let theme = Theme::dark();
    let tiles = tiles_of_every_widget();
    let mut failures = Vec::new();

    for (name, width, height) in RESOLUTIONS {
        let mut screen = screen_of_size(width, height);
        let nav_bottom = bottom_of_nav_bar(width, height, &tiles);

        for (page, (widget_name, _)) in PAGE_WIDGETS.iter().enumerate() {
            let frame = draw_page(&mut screen, &tiles, page, width, height);
            let Some((left, top, right, bottom)) = area_of_card(&frame, &theme, nav_bottom) else {
                continue;
            };

            let mut drawn_pixels = 0;
            for row in top..=bottom {
                for column in left..=right {
                    if !pixel_is(&frame, column, row, theme.card) {
                        drawn_pixels += 1;
                    }
                }
            }

            if drawn_pixels < SOMETHING_DRAWN_AT_LEAST {
                failures.push(format!(
                    "{name}, {widget_name}: only {drawn_pixels} pixels on the card are not the card color"
                ));
            }
        }
    }

    fail_if_any(&failures);
}

// the one tile of a page has the card, so everything else below the nav bar has to be background
#[test]
fn nothing_is_drawn_outside_the_card() {
    let theme = Theme::dark();
    let tiles = tiles_of_every_widget();
    let mut failures = Vec::new();

    for (name, width, height) in RESOLUTIONS {
        let mut screen = screen_of_size(width, height);
        let nav_bottom = bottom_of_nav_bar(width, height, &tiles);

        for (page, (widget_name, _)) in PAGE_WIDGETS.iter().enumerate() {
            let frame = draw_page(&mut screen, &tiles, page, width, height);
            let Some((left, top, right, bottom)) = area_of_card(&frame, &theme, nav_bottom) else {
                continue;
            };

            let mut stray_pixels = 0;
            // the row where the nav bar ends is blended with what is below it when the bar is not a whole number of pixels tall
            for row in (nav_bottom + 1)..height {
                for column in 0..width {
                    let near_card = i64::from(column) >= i64::from(left) - EDGE_BLEND_PIXELS
                        && i64::from(column) <= i64::from(right) + EDGE_BLEND_PIXELS
                        && i64::from(row) >= i64::from(top) - EDGE_BLEND_PIXELS
                        && i64::from(row) <= i64::from(bottom) + EDGE_BLEND_PIXELS;

                    if !near_card && !pixel_is(&frame, column, row, theme.background) {
                        stray_pixels += 1;
                    }
                }
            }

            if stray_pixels > 0 {
                failures.push(format!(
                    "{name}, {widget_name}: {stray_pixels} pixels outside the card are drawn on"
                ));
            }
        }
    }

    fail_if_any(&failures);
}

// ---------------------------------------------------------------------------
// where a tap lands
// ---------------------------------------------------------------------------

// a toggle is found by its place in the layout, which must be where it is drawn on the screen
#[test]
fn a_tap_in_the_middle_of_the_drawn_toggle_finds_it() {
    let theme = Theme::dark();
    let tiles = tiles_of_every_widget();
    let mut failures = Vec::new();

    for (name, width, height) in RESOLUTIONS {
        let mut screen = screen_of_size(width, height);
        let frame = draw_page(&mut screen, &tiles, TOGGLE_PAGE, width, height);
        let nav_bottom = bottom_of_nav_bar(width, height, &tiles);
        let Some((left, top, right, bottom)) = area_of_card(&frame, &theme, nav_bottom) else {
            failures.push(format!("{name}: no card was drawn"));
            continue;
        };

        let middle = ((left + right) as f32 / 2.0, (top + bottom) as f32 / 2.0);
        let (layout_x, layout_y) = screen.to_layout(middle.0, middle.1);

        let found = toggle_tile_at(&screen, &tiles, layout_x, layout_y);
        if found != Some(TOGGLE_PAGE) {
            failures.push(format!(
                "{name}: a tap in the middle of the card found {found:?}"
            ));
        }
    }

    fail_if_any(&failures);
}

#[test]
fn a_tap_beside_the_drawn_toggle_finds_nothing() {
    let theme = Theme::dark();
    let tiles = tiles_of_every_widget();
    let mut failures = Vec::new();

    for (name, width, height) in RESOLUTIONS {
        let mut screen = screen_of_size(width, height);
        let frame = draw_page(&mut screen, &tiles, TOGGLE_PAGE, width, height);
        let nav_bottom = bottom_of_nav_bar(width, height, &tiles);
        let Some((left, top, _, bottom)) = area_of_card(&frame, &theme, nav_bottom) else {
            failures.push(format!("{name}: no card was drawn"));
            continue;
        };

        // just left of the card, and just above it where the nav bar is
        let beside = (left as f32 - 8.0, (top + bottom) as f32 / 2.0);
        let (layout_x, layout_y) = screen.to_layout(beside.0, beside.1);

        let found = toggle_tile_at(&screen, &tiles, layout_x, layout_y);
        if found.is_some() {
            failures.push(format!("{name}: a tap beside the card found {found:?}"));
        }
    }

    fail_if_any(&failures);
}
