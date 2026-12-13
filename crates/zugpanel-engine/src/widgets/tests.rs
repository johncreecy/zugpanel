use super::*;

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

    let points = graph_points(&history, now, &options(100, None, None), graph_area());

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
    let points = graph_points(&history, now, &options(100, None, None), graph_area());

    assert_eq!(points.len(), 1);
    assert_close(points[0].0, 75.0);
}

#[test]
fn values_older_than_the_range_are_left_out() {
    let start = Instant::now();
    let history = history_from(start, &[(0, 1.0), (150, 2.0), (200, 3.0)]);
    let now = start + Duration::from_secs(200);

    let points = graph_points(&history, now, &options(100, None, None), graph_area());

    assert_eq!(points.len(), 2);
}

#[test]
fn without_min_and_max_the_shown_values_fill_the_height() {
    let start = Instant::now();
    let history = history_from(start, &[(0, 10.0), (50, 15.0), (100, 20.0)]);
    let now = start + Duration::from_secs(100);

    let points = graph_points(&history, now, &options(100, None, None), graph_area());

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

    let points = graph_points(
        &history,
        now,
        &options(100, Some(0.0), Some(100.0)),
        graph_area(),
    );

    assert_close(points[0].1, 75.0);
    assert_close(points[1].1, 50.0);
}

#[test]
fn values_outside_min_and_max_stop_at_the_edge() {
    let start = Instant::now();
    let history = history_from(start, &[(0, -20.0), (100, 150.0)]);
    let now = start + Duration::from_secs(100);

    let points = graph_points(
        &history,
        now,
        &options(100, Some(0.0), Some(100.0)),
        graph_area(),
    );

    assert_close(points[0].1, 100.0);
    assert_close(points[1].1, 0.0);
}

#[test]
fn a_flat_history_is_drawn_across_the_middle() {
    let start = Instant::now();
    let history = history_from(start, &[(0, 7.0), (100, 7.0)]);
    let now = start + Duration::from_secs(100);

    let points = graph_points(&history, now, &options(100, None, None), graph_area());

    assert_close(points[0].1, 50.0);
    assert_close(points[1].1, 50.0);
}

#[test]
fn an_empty_history_has_no_points() {
    let history = VecDeque::new();

    let points = graph_points(
        &history,
        Instant::now(),
        &options(100, None, None),
        graph_area(),
    );

    assert!(points.is_empty());
}
