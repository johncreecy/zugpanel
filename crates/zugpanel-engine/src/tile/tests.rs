use std::time::Duration;

use super::*;
use crate::GraphOptions;

fn reading(value: f64) -> Reading {
    Reading {
        label: String::from("test"),
        value,
        unit: None,
    }
}

fn graph_tile(range_seconds: u64) -> Tile {
    let options = GraphOptions {
        range: Duration::from_secs(range_seconds),
        ..GraphOptions::default()
    };
    Tile::new(Widget::LineGraph(options))
}

#[test]
fn value_tile_keeps_no_history() {
    let mut tile = Tile::new(Widget::Value);

    tile.record(Ok(reading(1.0)));
    tile.record(Ok(reading(2.0)));

    assert!(tile.history.is_empty());
    assert!(tile.latest.is_some());
}

#[test]
fn graph_tile_keeps_good_readings_in_order() {
    let mut tile = graph_tile(100);
    let start = Instant::now();

    tile.record_at(start, Ok(reading(1.0)));
    tile.record_at(start + Duration::from_secs(5), Ok(reading(2.0)));

    let values: Vec<f64> = tile.history.iter().map(|(_, value)| *value).collect();
    assert_eq!(values, vec![1.0, 2.0]);
}

#[test]
fn an_error_replaces_the_latest_but_not_the_history() {
    let mut tile = graph_tile(100);
    let start = Instant::now();

    tile.record_at(start, Ok(reading(1.0)));
    tile.record_at(start + Duration::from_secs(5), Err(String::from("down")));

    assert_eq!(tile.history.len(), 1);
    assert!(matches!(tile.latest, Some(Err(_))));
}

#[test]
fn readings_older_than_the_range_are_forgotten() {
    let mut tile = graph_tile(10);
    let start = Instant::now();

    tile.record_at(start, Ok(reading(1.0)));
    tile.record_at(start + Duration::from_secs(5), Ok(reading(2.0)));
    tile.record_at(start + Duration::from_secs(20), Ok(reading(3.0)));

    let values: Vec<f64> = tile.history.iter().map(|(_, value)| *value).collect();
    assert_eq!(values, vec![3.0]);
}
