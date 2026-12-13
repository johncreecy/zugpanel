use std::collections::VecDeque;
use std::time::{Duration, Instant};

use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};
use zugpanel_data::Reading;

use crate::{TextRenderer, Theme, Tile};

// layout of the text inside a tile
const TILE_PADDING: f32 = 32.0;
const VALUE_TOP_OFFSET: f32 = 120.0;

const LABEL_FONT_SIZE: f32 = 32.0;
const VALUE_FONT_SIZE: f32 = 96.0;
const ERROR_FONT_SIZE: f32 = 24.0;

// layout of the line graph tile
const GRAPH_VALUE_TOP_OFFSET: f32 = 40.0;
const GRAPH_VALUE_FONT_SIZE: f32 = 48.0;
const GRAPH_TOP_OFFSET: f32 = 140.0;
const GRAPH_LINE_WIDTH: f32 = 3.0;

// how far back a graph goes unless the config says otherwise
const DEFAULT_GRAPH_RANGE: Duration = Duration::from_secs(15 * 60);

/// How a tile shows its data
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Widget {
    /// The current value as big text
    Value,
    /// The current value as text with a line of recent values below it
    LineGraph(GraphOptions),
}

/// How a line graph picks its time span and value range
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphOptions {
    /// Where the graph's values come from
    pub history: History,
    /// How far back the graph goes, the newest value is on the right edge
    pub range: Duration,
    /// The value at the bottom edge, `None` uses the lowest value in the range
    pub min: Option<f64>,
    /// The value at the top edge, `None` uses the highest value in the range
    pub max: Option<f64>,
    pub scale: Scale,
}

impl Default for GraphOptions {
    fn default() -> Self {
        Self {
            history: History::Local,
            range: DEFAULT_GRAPH_RANGE,
            min: None,
            max: None,
            scale: Scale::Linear,
        }
    }
}

/// Where a graph's values come from
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum History {
    /// The panel records each value as it arrives, so the graph starts empty after a restart
    Local,
}

/// How values between min and max are spread up the graph
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Linear,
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
            draw_line_graph(pixmap, theme, text_renderer, rect, tile, &options)
        }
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

fn draw_line_graph(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
    options: &GraphOptions,
) -> Option<()> {
    // before the first reading, or when the source fails, show the same thing as the value widget
    let Some(Ok(reading)) = &tile.latest else {
        draw_value(pixmap, theme, text_renderer, rect, tile.latest.as_ref());
        return Some(());
    };

    let text_left = rect.left() + TILE_PADDING;
    let label_top = rect.top() + TILE_PADDING;
    let value_top = label_top + GRAPH_VALUE_TOP_OFFSET;

    text_renderer.draw(
        pixmap,
        &reading.label,
        text_left,
        label_top,
        LABEL_FONT_SIZE,
        theme.text,
    );
    text_renderer.draw(
        pixmap,
        &reading.value_text(),
        text_left,
        value_top,
        GRAPH_VALUE_FONT_SIZE,
        theme.text,
    );

    let graph_area = Rect::from_ltrb(
        rect.left() + TILE_PADDING,
        rect.top() + GRAPH_TOP_OFFSET,
        rect.right() - TILE_PADDING,
        rect.bottom() - TILE_PADDING,
    )?;

    let points = graph_points(&tile.history, Instant::now(), options, graph_area);

    // one point cannot make a line, so wait for a second reading
    let Some((first_point, other_points)) = points.split_first() else {
        return Some(());
    };
    if other_points.is_empty() {
        return Some(());
    }

    let mut path_builder = PathBuilder::new();
    path_builder.move_to(first_point.0, first_point.1);
    for point in other_points {
        path_builder.line_to(point.0, point.1);
    }
    let path = path_builder.finish()?;

    let mut paint = Paint::default();
    paint.set_color(theme.graph_line);

    let stroke = Stroke {
        width: GRAPH_LINE_WIDTH,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);

    Some(())
}

/// Turns the history into x, y positions inside `area`
///
/// A value's distance from the right edge is its age as a share of `options.range`
/// Values older than the range are left out
/// The value at `options.min` sits at the bottom and `options.max` at the top,
/// a missing min or max falls back to the lowest or highest value that is shown
fn graph_points(
    history: &VecDeque<(Instant, f64)>,
    now: Instant,
    options: &GraphOptions,
    area: Rect,
) -> Vec<(f32, f32)> {
    let range_seconds = options.range.as_secs_f64();

    // each shown value with how far across the graph it goes, 0 is the left edge and 1 the right
    let mut shown: Vec<(f64, f64)> = Vec::with_capacity(history.len());
    for (taken_at, value) in history {
        let age_seconds = now.saturating_duration_since(*taken_at).as_secs_f64();
        if age_seconds > range_seconds {
            continue;
        }
        shown.push((1.0 - age_seconds / range_seconds, *value));
    }

    let lowest_shown = shown
        .iter()
        .map(|(_, value)| *value)
        .fold(f64::INFINITY, f64::min);
    let highest_shown = shown
        .iter()
        .map(|(_, value)| *value)
        .fold(f64::NEG_INFINITY, f64::max);

    let lowest = options.min.unwrap_or(lowest_shown);
    let highest = options.max.unwrap_or(highest_shown);

    let mut points = Vec::with_capacity(shown.len());

    for (fraction_across, value) in shown {
        let fraction_up = fraction_up(options.scale, value, lowest, highest);

        let x = area.left() + fraction_across as f32 * area.width();
        let y = area.bottom() - fraction_up as f32 * area.height();
        points.push((x, y));
    }

    points
}

/// How far up the graph a value goes, 0 is the bottom edge and 1 the top
fn fraction_up(scale: Scale, value: f64, lowest: f64, highest: f64) -> f64 {
    let value_range = highest - lowest;

    // nothing to spread out
    if value_range <= 0.0 {
        return 0.5;
    }

    let fraction = match scale {
        Scale::Linear => (value - lowest) / value_range,
    };

    fraction.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests;
