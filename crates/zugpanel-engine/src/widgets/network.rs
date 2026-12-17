use std::net::IpAddr;

use tiny_skia::{Pixmap, Rect};

use super::{LABEL_FONT_SIZE, TILE_PADDING};
use crate::{TextRenderer, Theme, Tile};

const NOT_KNOWN: &str = "n/a";

// the title of the tile
const TITLE: &str = "Network info";

// the lines of text, the first line is this far below the top of the tile
const LINES_TOP_OFFSET: f32 = 88.0;
const LINE_FONT_SIZE: f32 = 28.0;
const LINE_HEIGHT: f32 = 42.0;

/// What the network widget shows, the main loop fills it in before a frame
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkInfo {
    /// The network interface the panel reaches the network through, like eth0
    pub interface: Option<String>,
    /// The address of the panel on that interface
    pub address: Option<IpAddr>,
    /// The router the panel sends its traffic through
    pub gateway: Option<IpAddr>,
    /// The first name server the panel asks
    pub dns: Option<IpAddr>,
}

/// Draws a title with a line of text for each number
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) {
    let text_left = rect.left() + TILE_PADDING;

    text_renderer.draw(
        pixmap,
        TITLE,
        text_left,
        rect.top() + TILE_PADDING,
        LABEL_FONT_SIZE,
        theme.text,
    );

    let mut line_top = rect.top() + LINES_TOP_OFFSET;
    for line in lines(&tile.network_info) {
        text_renderer.draw(
            pixmap,
            &line,
            text_left,
            line_top,
            LINE_FONT_SIZE,
            theme.text,
        );
        line_top += LINE_HEIGHT;
    }
}

// The text of the widget, one line for each item
fn lines(info: &NetworkInfo) -> Vec<String> {
    vec![
        format!(
            "interface: {}",
            text_or_not_known(info.interface.as_deref())
        ),
        format!("ip: {}", address_text(info.address)),
        format!("gateway: {}", address_text(info.gateway)),
        format!("dns: {}", address_text(info.dns)),
    ]
}

fn text_or_not_known(text: Option<&str>) -> String {
    match text {
        Some(text) => text.to_string(),
        None => NOT_KNOWN.to_string(),
    }
}

fn address_text(address: Option<IpAddr>) -> String {
    match address {
        Some(address) => address.to_string(),
        None => NOT_KNOWN.to_string(),
    }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_that_knows_nothing_shows_not_known_on_every_line() {
        assert_eq!(
            lines(&NetworkInfo::default()),
            vec!["interface: n/a", "ip: n/a", "gateway: n/a", "dns: n/a"]
        );
    }

    #[test]
    fn each_item_has_its_own_line() {
        let info = NetworkInfo {
            interface: Some(String::from("eth0")),
            address: Some("192.168.1.20".parse().unwrap_or(IpAddr::from([0, 0, 0, 0]))),
            gateway: Some("192.168.1.1".parse().unwrap_or(IpAddr::from([0, 0, 0, 0]))),
            dns: Some("9.9.9.9".parse().unwrap_or(IpAddr::from([0, 0, 0, 0]))),
        };

        assert_eq!(
            lines(&info),
            vec![
                "interface: eth0",
                "ip: 192.168.1.20",
                "gateway: 192.168.1.1",
                "dns: 9.9.9.9"
            ]
        );
    }

    #[test]
    fn an_address_of_the_newer_kind_is_shown_too() {
        let address = IpAddr::from([0x2001, 0xdb8, 0, 0, 0, 0, 0, 1]);

        assert_eq!(address_text(Some(address)), "2001:db8::1");
    }

    #[test]
    fn an_address_that_is_not_known_says_so() {
        assert_eq!(address_text(None), "n/a");
    }
}
