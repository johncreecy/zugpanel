use std::collections::VecDeque;
use std::time::{Duration, Instant};

use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke};
use zugpanel_data::Reading;

use super::{TILE_PADDING, draw_value};
use crate::{TextRenderer, Theme, Tile};

// layout of the text above the graph, measured from the top of the tile
const LABEL_TOP_OFFSET: f32 = 28.0;
const LABEL_FONT_SIZE: f32 = 24.0;
const VALUE_TOP_OFFSET: f32 = 50.0;
const VALUE_FONT_SIZE: f32 = 104.0;
const UNIT_FONT_SIZE: f32 = 40.0;
// the smaller unit sits lower so it lines up with the bottom of the big number
const UNIT_TOP_OFFSET: f32 = 66.0;
const UNIT_LEFT_GAP: f32 = 6.0;

// layout of the graph, measured from the tile
// it starts high so the line can run behind the current value
const GRAPH_TOP_OFFSET: f32 = 96.0;
// room under the graph for the label of the lowest point
const GRAPH_BOTTOM_PADDING: f32 = 40.0;
const GRAPH_LINE_WIDTH: f32 = 3.0;
const GRAPH_FILL_ALPHA: f32 = 0.18;

// the message that takes the place of a graph that has nothing to show
const NOTE_FONT_SIZE: f32 = 22.0;
const NOTE_HEIGHT: f32 = NOTE_FONT_SIZE * 1.2;
const END_MARKER_RADIUS: f32 = 5.0;

// the axes: the highest and lowest value at the right of the graph, and the time under it
// they are written in the font of the time range in the corner
const AXIS_FONT_SIZE: f32 = LABEL_FONT_SIZE;
const AXIS_LABEL_HEIGHT: f32 = AXIS_FONT_SIZE * 1.2;
// room between the graph and the values to its right
const VALUE_AXIS_GAP: f32 = 16.0;
// room between the bottom of the graph and the time under it
const TIME_AXIS_TOP_GAP: f32 = 6.0;
// the two times under the graph keep at least this far apart
const TIME_AXIS_MIN_GAP: f32 = 12.0;
// a graph that would be narrower than this with its axes is drawn without them
const MIN_GRAPH_WIDTH_WITH_AXES: f32 = 120.0;
// what the time under the right end of the graph says
const TIME_AXIS_NEWEST: &str = "now";
// the thin lines of the axes, one along the bottom of the graph and one up its right edge
const GUIDE_LINE_WIDTH: f32 = 1.5;
const GUIDE_ALPHA: f32 = 0.5;

// the time range shown in the top right corner keeps at least this far from the label
const RANGE_GAP_FROM_LABEL: f32 = 16.0;

// how far back a graph goes unless the config says otherwise
const DEFAULT_GRAPH_RANGE: Duration = Duration::from_secs(15 * 60);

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
    /// The data source is asked for the past values, so the graph is full right away
    Query,
}

/// How values between min and max are spread up the graph
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Linear,
}

/// Draws the tile as a current value over a line
///
/// The highest and lowest value are written at the right of the graph, and the time under it
pub(super) fn draw(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    tile: &Tile,
    options: &GraphOptions,
) -> Option<()> {
    // before the first reading, or when the source fails, show the same thing as the value widget
    let Some(Ok(reading)) = &tile.latest else {
        draw_value(
            pixmap,
            theme,
            text_renderer,
            rect,
            &tile.label,
            tile.latest.as_ref(),
        );
        return Some(());
    };

    let shown = shown_values(&tile.history, Instant::now(), options.range);

    let graph_area = Rect::from_ltrb(
        rect.left() + TILE_PADDING,
        rect.top() + GRAPH_TOP_OFFSET,
        rect.right() - TILE_PADDING,
        rect.bottom() - GRAPH_BOTTOM_PADDING,
    )?;

    if shown.is_empty() {
        let message = match (&tile.history_error, options.history) {
            (Some(error), _) => Some(format!("history: {error}")),
            (None, History::Query) => Some(String::from("loading history...")),
            (None, History::Local) => None,
        };

        draw_heading(pixmap, theme, text_renderer, rect, reading, options.range);

        if let Some(message) = message {
            text_renderer.draw(
                pixmap,
                &message,
                graph_area.left(),
                graph_area.bottom() - NOTE_HEIGHT,
                NOTE_FONT_SIZE,
                theme.text,
            );
        }
        return Some(());
    }

    let (lowest, highest) = value_span(&shown, options);

    // the values take room at the right, so the graph is narrower, a tile too small for that has no axes
    let value_labels = axis_values(lowest, highest);
    let area_with_axes = graph_area_with_axes(text_renderer, graph_area, &value_labels);
    let line_area = area_with_axes.unwrap_or(graph_area);

    let points = graph_points(&shown, lowest, highest, options.scale, line_area);

    // the lines of the axes go behind the graph
    if area_with_axes.is_some() {
        draw_guides(pixmap, theme, line_area);
    }

    draw_fill(pixmap, theme, &points, line_area.bottom());
    draw_line(pixmap, theme, &points);
    if area_with_axes.is_some() {
        draw_value_axis(
            pixmap,
            theme,
            text_renderer,
            line_area,
            graph_area.right(),
            &value_labels,
        );
        draw_time_axis(pixmap, theme, text_renderer, line_area, options.range);
    }

    // a dot on the newest value, drawn last so it sits on top of the line
    if let Some(&(x, y)) = points.last() {
        fill_circle(pixmap, x, y, END_MARKER_RADIUS + 2.0, theme.card);
        fill_circle(pixmap, x, y, END_MARKER_RADIUS, theme.graph_line);
    }

    // the text is drawn last so it stays readable where the line runs behind it
    draw_heading(pixmap, theme, text_renderer, rect, reading, options.range);

    Some(())
}

/// The label, the time range in the top right corner, and the current value with its unit
fn draw_heading(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    reading: &Reading,
    range: Duration,
) {
    let text_left = rect.left() + TILE_PADDING;

    text_renderer.draw(
        pixmap,
        &reading.label,
        text_left,
        rect.top() + LABEL_TOP_OFFSET,
        LABEL_FONT_SIZE,
        theme.text,
    );

    draw_range(pixmap, theme, text_renderer, rect, &reading.label, range);

    let value_top = rect.top() + VALUE_TOP_OFFSET;
    let number = format!("{:.1}", reading.value);
    text_renderer.draw(
        pixmap,
        &number,
        text_left,
        value_top,
        VALUE_FONT_SIZE,
        theme.text,
    );

    if let Some(unit) = &reading.unit {
        let number_width = text_renderer.measure(&number, VALUE_FONT_SIZE);
        text_renderer.draw(
            pixmap,
            unit,
            text_left + number_width + UNIT_LEFT_GAP,
            value_top + UNIT_TOP_OFFSET,
            UNIT_FONT_SIZE,
            theme.text,
        );
    }
}

/// The time range of the graph, like 15m, in its own color at the right end of the label row
/// It is left out when the label is so long that the two would touch
fn draw_range(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    rect: Rect,
    label: &str,
    range: Duration,
) {
    let range_text = range_text(range);
    let range_width = text_renderer.measure(&range_text, LABEL_FONT_SIZE);
    let label_width = text_renderer.measure(label, LABEL_FONT_SIZE);

    let text_left = rect.left() + TILE_PADDING;
    let range_left = rect.right() - TILE_PADDING - range_width;
    if text_left + label_width + RANGE_GAP_FROM_LABEL > range_left {
        return;
    }

    text_renderer.draw(
        pixmap,
        &range_text,
        range_left,
        rect.top() + LABEL_TOP_OFFSET,
        LABEL_FONT_SIZE,
        theme.graph_range,
    );
}

/// A time range the way the config writes it, in the biggest unit that has no rest
/// like 30s, 15m, 90m (1h 30m is not a whole number of hours), 1h or 24h
fn range_text(range: Duration) -> String {
    let seconds = range.as_secs();

    if seconds != 0 && seconds.is_multiple_of(3600) {
        format!("{}h", seconds / 3600)
    } else if seconds != 0 && seconds.is_multiple_of(60) {
        format!("{}m", seconds / 60)
    } else {
        format!("{seconds}s")
    }
}

/// A value written at the right of the graph, and how far up the graph it belongs
/// 0 is the bottom edge and 1 the top
struct AxisValue {
    text: String,
    fraction_up: f32,
}

/// The values to write at the right of the graph: the highest at the top and the lowest at the bottom
/// a graph with nothing to spread out has one value, across the middle where the line is drawn
fn axis_values(lowest: f64, highest: f64) -> Vec<AxisValue> {
    if highest - lowest <= 0.0 {
        return vec![AxisValue {
            text: format!("{highest:.1}"),
            fraction_up: 0.5,
        }];
    }

    vec![
        AxisValue {
            text: format!("{highest:.1}"),
            fraction_up: 1.0,
        },
        AxisValue {
            text: format!("{lowest:.1}"),
            fraction_up: 0.0,
        },
    ]
}

/// The graph area with room at the right for the values, or `None` when that would leave too little graph
fn graph_area_with_axes(
    text_renderer: &mut TextRenderer,
    graph_area: Rect,
    axis_values: &[AxisValue],
) -> Option<Rect> {
    let mut widest_value = 0.0_f32;
    for axis_value in axis_values {
        let width = text_renderer.measure(&axis_value.text, AXIS_FONT_SIZE);
        widest_value = widest_value.max(width);
    }

    let right = graph_area.right() - widest_value - VALUE_AXIS_GAP;
    if right - graph_area.left() < MIN_GRAPH_WIDTH_WITH_AXES {
        return None;
    }

    Rect::from_ltrb(
        graph_area.left(),
        graph_area.top(),
        right,
        graph_area.bottom(),
    )
}

/// How far down the screen a height of the graph is, 0 is the bottom edge and 1 the top
fn height_on_graph(line_area: Rect, fraction_up: f32) -> f32 {
    line_area.bottom() - fraction_up * line_area.height()
}

/// Where the top of a value's text is, so its middle is level with the height it belongs to
fn value_label_top(line_area: Rect, fraction_up: f32) -> f32 {
    height_on_graph(line_area, fraction_up) - AXIS_LABEL_HEIGHT / 2.0
}

/// Thin lines for the axes: one along the bottom of the graph, for the time, and one up its right edge, for the values
/// they are drawn before the line of the graph, so the line stays on top
fn draw_guides(pixmap: &mut Pixmap, theme: &Theme, line_area: Rect) {
    let mut path_builder = PathBuilder::new();
    path_builder.move_to(line_area.left(), line_area.bottom());
    path_builder.line_to(line_area.right(), line_area.bottom());
    path_builder.move_to(line_area.right(), line_area.top());
    path_builder.line_to(line_area.right(), line_area.bottom());
    let Some(path) = path_builder.finish() else {
        return;
    };

    let mut color = theme.text_muted;
    color.set_alpha(GUIDE_ALPHA);
    let mut paint = Paint::default();
    paint.set_color(color);

    let stroke = Stroke {
        width: GUIDE_LINE_WIDTH,
        ..Stroke::default()
    };

    pixmap.stroke_path(&path, &paint, &stroke, crate::scale::transform(), None);
}

/// The values at the right of the graph, each ends at `right_edge`
fn draw_value_axis(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    line_area: Rect,
    right_edge: f32,
    axis_values: &[AxisValue],
) {
    for axis_value in axis_values {
        let width = text_renderer.measure(&axis_value.text, AXIS_FONT_SIZE);

        text_renderer.draw(
            pixmap,
            &axis_value.text,
            right_edge - width,
            value_label_top(line_area, axis_value.fraction_up),
            AXIS_FONT_SIZE,
            theme.graph_range,
        );
    }
}

/// The time at the left end of the graph, like -15m
fn oldest_time_text(range: Duration) -> String {
    format!("-{}", range_text(range))
}

/// How far back the graph goes under its left end, and now under its right end
/// they are left out when the graph is too narrow for both
fn draw_time_axis(
    pixmap: &mut Pixmap,
    theme: &Theme,
    text_renderer: &mut TextRenderer,
    line_area: Rect,
    range: Duration,
) {
    let oldest_text = oldest_time_text(range);
    let oldest_width = text_renderer.measure(&oldest_text, AXIS_FONT_SIZE);
    let newest_width = text_renderer.measure(TIME_AXIS_NEWEST, AXIS_FONT_SIZE);
    if oldest_width + TIME_AXIS_MIN_GAP + newest_width > line_area.width() {
        return;
    }

    let top = line_area.bottom() + TIME_AXIS_TOP_GAP;
    text_renderer.draw(
        pixmap,
        &oldest_text,
        line_area.left(),
        top,
        AXIS_FONT_SIZE,
        theme.graph_range,
    );
    text_renderer.draw(
        pixmap,
        TIME_AXIS_NEWEST,
        line_area.right() - newest_width,
        top,
        AXIS_FONT_SIZE,
        theme.graph_range,
    );
}

/// A soft shade between the line and the bottom of the graph
fn draw_fill(pixmap: &mut Pixmap, theme: &Theme, points: &[(f32, f32)], bottom: f32) {
    let (Some(first_point), Some(last_point)) = (points.first(), points.last()) else {
        return;
    };
    if points.len() < 2 {
        return;
    }

    let mut path_builder = PathBuilder::new();
    path_builder.move_to(first_point.0, first_point.1);
    for point in &points[1..] {
        path_builder.line_to(point.0, point.1);
    }
    path_builder.line_to(last_point.0, bottom);
    path_builder.line_to(first_point.0, bottom);
    path_builder.close();
    let Some(path) = path_builder.finish() else {
        return;
    };

    let mut shade = theme.graph_line;
    shade.set_alpha(GRAPH_FILL_ALPHA);
    let mut paint = Paint::default();
    paint.set_color(shade);

    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        crate::scale::transform(),
        None,
    );
}

fn draw_line(pixmap: &mut Pixmap, theme: &Theme, points: &[(f32, f32)]) {
    // one point cannot make a line, so wait for a second reading
    let Some((first_point, other_points)) = points.split_first() else {
        return;
    };
    if other_points.is_empty() {
        return;
    }

    let mut path_builder = PathBuilder::new();
    path_builder.move_to(first_point.0, first_point.1);
    for point in other_points {
        path_builder.line_to(point.0, point.1);
    }
    let Some(path) = path_builder.finish() else {
        return;
    };

    let mut paint = Paint::default();
    paint.set_color(theme.graph_line);

    let stroke = Stroke {
        width: GRAPH_LINE_WIDTH,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    pixmap.stroke_path(&path, &paint, &stroke, crate::scale::transform(), None);
}

fn fill_circle(pixmap: &mut Pixmap, center_x: f32, center_y: f32, radius: f32, color: Color) {
    let mut path_builder = PathBuilder::new();
    path_builder.push_circle(center_x, center_y, radius);
    let Some(path) = path_builder.finish() else {
        return;
    };

    let mut paint = Paint::default();
    paint.set_color(color);
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        crate::scale::transform(),
        None,
    );
}

/// The values inside the time range, each with how far across the graph it goes
///
/// 0 is the left edge and 1 the right edge, a value's distance from the right edge is its age
/// as a share of `range`, values older than the range are left out
fn shown_values(
    history: &VecDeque<(Instant, f64)>,
    now: Instant,
    range: Duration,
) -> Vec<(f64, f64)> {
    let range_seconds = range.as_secs_f64();
    if range_seconds <= 0.0 {
        return Vec::new();
    }

    let mut shown = Vec::with_capacity(history.len());

    for (taken_at, value) in history {
        let age_seconds = now.saturating_duration_since(*taken_at).as_secs_f64();
        if age_seconds > range_seconds {
            continue;
        }
        shown.push((1.0 - age_seconds / range_seconds, *value));
    }

    shown
}

/// The values at the bottom and top of the graph
///
/// A missing min or max falls back to the lowest or highest value that is shown
fn value_span(shown: &[(f64, f64)], options: &GraphOptions) -> (f64, f64) {
    let lowest_shown = shown
        .iter()
        .map(|(_, value)| *value)
        .fold(f64::INFINITY, f64::min);
    let highest_shown = shown
        .iter()
        .map(|(_, value)| *value)
        .fold(f64::NEG_INFINITY, f64::max);

    (
        options.min.unwrap_or(lowest_shown),
        options.max.unwrap_or(highest_shown),
    )
}

/// Turns the shown values into x, y positions inside `area`
fn graph_points(
    shown: &[(f64, f64)],
    lowest: f64,
    highest: f64,
    scale: Scale,
    area: Rect,
) -> Vec<(f32, f32)> {
    let mut points = Vec::with_capacity(shown.len());

    for (fraction_across, value) in shown {
        let fraction_up = fraction_up(scale, *value, lowest, highest);

        let x = area.left() + *fraction_across as f32 * area.width();
        let y = area.bottom() - fraction_up as f32 * area.height();
        points.push((x, y));
    }

    points
}

/// How far up the graph a value goes, 0 is the bottom edge and 1 the top
/// Values outside the lowest to highest span stop at the edge
fn fraction_up(scale: Scale, value: f64, lowest: f64, highest: f64) -> f64 {
    let value_range = highest - lowest;

    // nothing to spread out, so draw a flat history across the middle
    if value_range <= 0.0 {
        return 0.5;
    }

    let fraction = match scale {
        Scale::Linear => (value - lowest) / value_range,
    };

    fraction.clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_of_whole_hours_is_written_in_hours() {
        assert_eq!(range_text(Duration::from_secs(3600)), "1h");
        assert_eq!(range_text(Duration::from_secs(24 * 3600)), "24h");
        assert_eq!(range_text(Duration::from_secs(7 * 24 * 3600)), "168h");
    }

    #[test]
    fn a_range_of_whole_minutes_is_written_in_minutes() {
        assert_eq!(range_text(Duration::from_secs(15 * 60)), "15m");
        assert_eq!(range_text(Duration::from_secs(90 * 60)), "90m");
        assert_eq!(range_text(Duration::from_secs(60)), "1m");
    }

    #[test]
    fn a_range_that_is_not_whole_minutes_is_written_in_seconds() {
        assert_eq!(range_text(Duration::from_secs(30)), "30s");
        assert_eq!(range_text(Duration::from_secs(90)), "90s");
        assert_eq!(range_text(Duration::from_secs(1)), "1s");
    }

    // a tile 440 wide and 200 tall, like the one the width tests of the other widgets use
    fn tile_rect() -> Rect {
        match Rect::from_xywh(0.0, 0.0, 440.0, 200.0) {
            Some(rect) => rect,
            None => panic!("test tile rect is not a valid rect"),
        }
    }

    // does a tile with a label of this many letters show its time range
    fn range_is_drawn(theme: &Theme, text_renderer: &mut TextRenderer, letters: usize) -> bool {
        let label = "a".repeat(letters);
        let mut pixmap = match Pixmap::new(440, 200) {
            Some(pixmap) => pixmap,
            None => panic!("test pixmap is not a valid size"),
        };

        draw_range(
            &mut pixmap,
            theme,
            text_renderer,
            tile_rect(),
            &label,
            DEFAULT_GRAPH_RANGE,
        );

        let wanted = theme.graph_range.to_color_u8();
        pixmap.pixels().iter().any(|pixel| {
            pixel.red() == wanted.red()
                && pixel.green() == wanted.green()
                && pixel.blue() == wanted.blue()
        })
    }

    // how wide a label of this many letters is
    fn label_width(text_renderer: &mut TextRenderer, letters: usize) -> f32 {
        text_renderer.measure(&"a".repeat(letters), LABEL_FONT_SIZE)
    }

    #[test]
    fn the_range_goes_when_the_label_is_about_to_touch_it_and_not_before() {
        let theme = Theme::dark();
        let mut text_renderer = TextRenderer::new();

        // the most letters a label can have and still leave the range in
        let mut most_letters_with_the_range = 0;
        for letters in 1..200 {
            if range_is_drawn(&theme, &mut text_renderer, letters) {
                most_letters_with_the_range = letters;
            } else {
                break;
            }
        }

        // a short label keeps it, and a label of 200 letters could never have kept it
        assert!(most_letters_with_the_range > 3);
        assert!(most_letters_with_the_range < 199);
        assert!(!range_is_drawn(
            &theme,
            &mut text_renderer,
            most_letters_with_the_range + 1
        ));

        // the label that keeps it leaves the gap, and the one more letter would take the gap
        let range_width = text_renderer.measure(&range_text(DEFAULT_GRAPH_RANGE), LABEL_FONT_SIZE);
        let range_left = 440.0 - TILE_PADDING - range_width;
        let label_right =
            TILE_PADDING + label_width(&mut text_renderer, most_letters_with_the_range);
        let label_right_with_one_more =
            TILE_PADDING + label_width(&mut text_renderer, most_letters_with_the_range + 1);
        assert!(range_left - label_right >= RANGE_GAP_FROM_LABEL);
        assert!(range_left - label_right_with_one_more < RANGE_GAP_FROM_LABEL);
    }

    #[test]
    fn the_default_range_is_written_as_15m() {
        assert_eq!(range_text(DEFAULT_GRAPH_RANGE), "15m");
    }

    // the graph area is 100 by 100 so x and y read as percentages
    fn graph_area() -> Rect {
        match Rect::from_xywh(0.0, 0.0, 100.0, 100.0) {
            Some(rect) => rect,
            None => panic!("test graph area is not a valid rect"),
        }
    }

    fn options(range_seconds: u64, min: Option<f64>, max: Option<f64>) -> GraphOptions {
        GraphOptions {
            history: History::Local,
            range: Duration::from_secs(range_seconds),
            min,
            max,
            scale: Scale::Linear,
        }
    }

    // builds a history from (seconds after start, value) pairs
    fn history_from(start: Instant, entries: &[(u64, f64)]) -> VecDeque<(Instant, f64)> {
        let mut history = VecDeque::new();
        for (seconds_after_start, value) in entries {
            history.push_back((start + Duration::from_secs(*seconds_after_start), *value));
        }
        history
    }

    // the positions the graph would draw for a history
    fn plot(
        history: &VecDeque<(Instant, f64)>,
        now: Instant,
        options: &GraphOptions,
    ) -> Vec<(f32, f32)> {
        let shown = shown_values(history, now, options.range);
        let (lowest, highest) = value_span(&shown, options);

        graph_points(&shown, lowest, highest, options.scale, graph_area())
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.01,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn newest_value_is_on_the_right_edge_and_oldest_in_range_on_the_left() {
        let start = Instant::now();
        let history = history_from(start, &[(0, 10.0), (100, 20.0)]);
        let now = start + Duration::from_secs(100);

        let points = plot(&history, now, &options(100, None, None));

        assert_eq!(points.len(), 2);
        assert_close(points[0].0, 0.0);
        assert_close(points[1].0, 100.0);
    }

    #[test]
    fn a_value_sits_across_the_graph_by_its_age() {
        let start = Instant::now();
        let history = history_from(start, &[(75, 1.0)]);
        let now = start + Duration::from_secs(100);

        // 25 seconds old out of a 100 second range, so three quarters across
        let points = plot(&history, now, &options(100, None, None));

        assert_eq!(points.len(), 1);
        assert_close(points[0].0, 75.0);
    }

    #[test]
    fn values_older_than_the_range_are_left_out() {
        let start = Instant::now();
        let history = history_from(start, &[(0, 1.0), (150, 2.0), (200, 3.0)]);
        let now = start + Duration::from_secs(200);

        let points = plot(&history, now, &options(100, None, None));

        assert_eq!(points.len(), 2);
    }

    #[test]
    fn a_range_of_zero_shows_nothing() {
        let start = Instant::now();
        let history = history_from(start, &[(0, 1.0)]);

        let shown = shown_values(&history, start, Duration::ZERO);

        assert!(shown.is_empty());
    }

    #[test]
    fn without_min_and_max_the_shown_values_fill_the_height() {
        let start = Instant::now();
        let history = history_from(start, &[(0, 10.0), (50, 15.0), (100, 20.0)]);
        let now = start + Duration::from_secs(100);

        let points = plot(&history, now, &options(100, None, None));

        // lowest at the bottom, highest at the top, the middle one halfway
        assert_close(points[0].1, 100.0);
        assert_close(points[1].1, 50.0);
        assert_close(points[2].1, 0.0);
    }

    #[test]
    fn min_and_max_set_the_height_range() {
        let start = Instant::now();
        let history = history_from(start, &[(0, 25.0), (100, 50.0)]);
        let now = start + Duration::from_secs(100);

        let points = plot(&history, now, &options(100, Some(0.0), Some(100.0)));

        assert_close(points[0].1, 75.0);
        assert_close(points[1].1, 50.0);
    }

    #[test]
    fn values_outside_min_and_max_stop_at_the_edge() {
        let start = Instant::now();
        let history = history_from(start, &[(0, -20.0), (100, 150.0)]);
        let now = start + Duration::from_secs(100);

        let points = plot(&history, now, &options(100, Some(0.0), Some(100.0)));

        assert_close(points[0].1, 100.0);
        assert_close(points[1].1, 0.0);
    }

    #[test]
    fn a_flat_history_is_drawn_across_the_middle() {
        let start = Instant::now();
        let history = history_from(start, &[(0, 7.0), (100, 7.0)]);
        let now = start + Duration::from_secs(100);

        let points = plot(&history, now, &options(100, None, None));

        assert_close(points[0].1, 50.0);
        assert_close(points[1].1, 50.0);
    }

    #[test]
    fn an_empty_history_has_no_points() {
        let history = VecDeque::new();

        let points = plot(&history, Instant::now(), &options(100, None, None));

        assert!(points.is_empty());
    }

    #[test]
    fn the_highest_value_is_written_at_the_top_and_the_lowest_at_the_bottom() {
        let values = axis_values(3.0, 9.0);

        assert_eq!(values.len(), 2);
        assert_eq!(values[0].text, "9.0");
        assert_close(values[0].fraction_up, 1.0);
        assert_eq!(values[1].text, "3.0");
        assert_close(values[1].fraction_up, 0.0);
    }

    #[test]
    fn the_values_of_the_axis_have_one_decimal() {
        let values = axis_values(-0.25, 100.0);

        assert_eq!(values[0].text, "100.0");
        assert_eq!(values[1].text, "-0.2");
    }

    #[test]
    fn a_flat_graph_has_one_value_across_the_middle() {
        let values = axis_values(7.0, 7.0);

        assert_eq!(values.len(), 1);
        assert_eq!(values[0].text, "7.0");
        assert_close(values[0].fraction_up, 0.5);
    }

    #[test]
    fn min_and_max_of_the_config_are_the_values_of_the_axis() {
        let now = Instant::now();
        let history = history_from(now, &[(0, 40.0), (10, 60.0)]);
        let options = options(100, Some(0.0), Some(100.0));
        let shown = shown_values(&history, now + Duration::from_secs(10), options.range);

        let (lowest, highest) = value_span(&shown, &options);
        let values = axis_values(lowest, highest);

        assert_eq!(values[0].text, "100.0");
        assert_eq!(values[1].text, "0.0");
    }

    // the room the graph has before its axes take some, like a tile of 440 wide
    fn graph_room() -> Rect {
        match Rect::from_ltrb(16.0, 96.0, 424.0, 260.0) {
            Some(rect) => rect,
            None => panic!("test graph room is not a valid rect"),
        }
    }

    #[test]
    fn the_axes_take_room_only_from_the_right_of_the_graph() {
        let mut text_renderer = TextRenderer::new();
        let room = graph_room();
        let values = axis_values(0.0, 100.0);

        let Some(area) = graph_area_with_axes(&mut text_renderer, room, &values) else {
            panic!("a wide graph lost its axes");
        };

        assert_close(area.left(), room.left());
        assert_close(area.top(), room.top());
        assert_close(area.bottom(), room.bottom());
        let widest = text_renderer.measure("100.0", AXIS_FONT_SIZE);
        assert_close(area.right(), room.right() - widest - VALUE_AXIS_GAP);
    }

    #[test]
    fn longer_values_take_more_room() {
        let mut text_renderer = TextRenderer::new();
        let short = axis_values(0.0, 9.0);
        let long = axis_values(0.0, 99999.0);

        let short_area = graph_area_with_axes(&mut text_renderer, graph_room(), &short);
        let long_area = graph_area_with_axes(&mut text_renderer, graph_room(), &long);

        let (Some(short_area), Some(long_area)) = (short_area, long_area) else {
            panic!("a wide graph lost its axes");
        };
        assert!(long_area.right() < short_area.right());
    }

    #[test]
    fn a_graph_too_narrow_for_its_axes_has_none() {
        let mut text_renderer = TextRenderer::new();
        let narrow = match Rect::from_ltrb(0.0, 0.0, 150.0, 100.0) {
            Some(rect) => rect,
            None => panic!("test rect is not valid"),
        };

        let area = graph_area_with_axes(&mut text_renderer, narrow, &axis_values(0.0, 100.0));

        assert!(area.is_none());
    }

    #[test]
    fn a_value_is_level_with_the_height_it_belongs_to() {
        let area = graph_area();
        let half_a_label = AXIS_LABEL_HEIGHT / 2.0;

        // the graph area is 100 tall, so the top edge is 0 and the bottom edge 100
        assert_close(value_label_top(area, 1.0), -half_a_label);
        assert_close(value_label_top(area, 0.5), 50.0 - half_a_label);
        assert_close(value_label_top(area, 0.0), 100.0 - half_a_label);
    }

    // is anything drawn at this pixel of the pixmap
    fn is_drawn_at(pixmap: &Pixmap, x: u32, y: u32) -> bool {
        match pixmap.pixel(x, y) {
            Some(pixel) => pixel.alpha() > 0,
            None => panic!("pixel {x},{y} is outside the pixmap"),
        }
    }

    // a transparent pixmap with the guides of a graph in the room of `graph_room`
    fn guides() -> Pixmap {
        let mut pixmap = match Pixmap::new(440, 300) {
            Some(pixmap) => pixmap,
            None => panic!("test pixmap is not a valid size"),
        };

        draw_guides(&mut pixmap, &Theme::dark(), graph_room());
        pixmap
    }

    #[test]
    fn there_is_a_line_along_the_bottom_of_the_graph() {
        let pixmap = guides();

        // the graph room is 96 to 260 tall, and 16 to 424 wide
        assert!(is_drawn_at(&pixmap, 200, 260));
        assert!(is_drawn_at(&pixmap, 20, 260));
    }

    #[test]
    fn there_is_no_line_across_the_top_or_the_middle() {
        let pixmap = guides();

        assert!(!is_drawn_at(&pixmap, 200, 96));
        assert!(!is_drawn_at(&pixmap, 200, 178));
    }

    #[test]
    fn there_is_a_line_up_the_right_edge_of_the_graph() {
        let pixmap = guides();

        assert!(is_drawn_at(&pixmap, 424, 178));
        assert!(is_drawn_at(&pixmap, 424, 100));
        assert!(!is_drawn_at(&pixmap, 200, 178));
    }

    #[test]
    fn the_lines_stay_inside_the_graph() {
        let pixmap = guides();

        // left of the graph, right of it, above it and below it
        assert!(!is_drawn_at(&pixmap, 8, 260));
        assert!(!is_drawn_at(&pixmap, 432, 178));
        assert!(!is_drawn_at(&pixmap, 424, 80));
        assert!(!is_drawn_at(&pixmap, 200, 276));
    }

    #[test]
    fn the_lines_are_faint() {
        let pixmap = guides();

        let Some(pixel) = pixmap.pixel(200, 260) else {
            panic!("pixel is outside the pixmap");
        };
        assert!(pixel.alpha() < 200, "alpha {}", pixel.alpha());
    }

    #[test]
    fn the_left_end_of_the_time_axis_says_how_far_back_it_goes() {
        assert_eq!(oldest_time_text(DEFAULT_GRAPH_RANGE), "-15m");
        assert_eq!(oldest_time_text(Duration::from_secs(24 * 3600)), "-24h");
        assert_eq!(oldest_time_text(Duration::from_secs(30)), "-30s");
    }
}
