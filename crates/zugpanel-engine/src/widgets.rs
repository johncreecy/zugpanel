mod graph;
mod toggle;

use std::time::Duration;

use tiny_skia::{Pixmap, Rect};
use zugpanel_data::{HistoryRequest, Reading};

use crate::{TextRenderer, Theme, Tile};

pub use graph::{GraphOptions, History, Scale};

// layout of the text inside a tile
const TILE_PADDING: f32 = 32.0;
const VALUE_TOP_OFFSET: f32 = 120.0;

const LABEL_FONT_SIZE: f32 = 32.0;
const VALUE_FONT_SIZE: f32 = 96.0;
const ERROR_FONT_SIZE: f32 = 24.0;

// how many values a queried history asks for across the whole graph
const HISTORY_POINTS: u32 = 150;

/// How a tile shows its data
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Widget {
    /// The current value as big text
    Value,
    /// The current value as text with a line of recent values below it
    LineGraph(GraphOptions),
    /// An on and off switch, tapping it flips the light or switch it controls
    Toggle,
}

impl Widget {
    /// The history this widget needs loaded from its source, `None` if it needs none
    pub fn history_request(&self) -> Option<HistoryRequest> {
        let Widget::LineGraph(options) = self else {
            return None;
        };
        if options.history != History::Query {
            return None;
        }

        // one value per step, but never closer than a second
        let step = (options.range / HISTORY_POINTS).max(Duration::from_secs(1));

        Some(HistoryRequest {
            range: options.range,
            step,
        })
    }
}

/// Draws the tile's widget inside `rect`
pub(crate) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
) -> Option<()> {
    match tile.widget {
        Widget::Value => {
            draw_value(pixmap, theme, text_renderer, rect, tile.latest.as_ref());
            Some(())
        }
        Widget::LineGraph(options) => {
            graph::draw(pixmap, theme, text_renderer, rect, tile, &options)
        }
        Widget::Toggle => toggle::draw(pixmap, theme, text_renderer, rect, tile),
    }
}

fn draw_value(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    latest: Option<&Result<Reading, String>>,
) {
    let (label_text, value_text, value_font_size) = match latest {
        None => (String::new(), String::from("..."), VALUE_FONT_SIZE),
        Some(Ok(reading)) => (reading.label.clone(), reading.value_text(), VALUE_FONT_SIZE),
        Some(Err(message)) => (
            String::from("Unavailable"),
            message.clone(),
            ERROR_FONT_SIZE,
        ),
    };

    let text_left = rect.left() + TILE_PADDING;
    let label_top = rect.top() + TILE_PADDING;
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
}
