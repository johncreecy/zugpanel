use std::time::Duration;

use zugpanel_engine::FrameStats;

#[test]
fn the_first_frame_is_counted() {
    let mut frame_stats = FrameStats::default();

    let info = frame_stats.finish_frame(Duration::from_millis(8), Duration::from_millis(20));

    assert_eq!(info.frames_drawn, 1);
}

#[test]
fn each_frame_adds_one_to_the_count() {
    let mut frame_stats = FrameStats::default();

    frame_stats.finish_frame(Duration::from_millis(8), Duration::from_millis(20));
    frame_stats.finish_frame(Duration::from_millis(8), Duration::from_millis(20));
    let info = frame_stats.finish_frame(Duration::from_millis(8), Duration::from_millis(20));

    assert_eq!(info.frames_drawn, 3);
}

#[test]
fn the_render_time_is_passed_through() {
    let mut frame_stats = FrameStats::default();

    let info = frame_stats.finish_frame(Duration::from_millis(8), Duration::from_millis(20));

    assert_eq!(info.render_time, Duration::from_millis(8));
}

#[test]
fn the_write_time_is_what_the_frame_took_besides_drawing() {
    let mut frame_stats = FrameStats::default();

    let info = frame_stats.finish_frame(Duration::from_millis(8), Duration::from_millis(20));

    assert_eq!(info.write_time, Duration::from_millis(12));
}

#[test]
fn a_frame_that_seems_shorter_than_its_drawing_has_no_write_time() {
    let mut frame_stats = FrameStats::default();

    let info = frame_stats.finish_frame(Duration::from_millis(20), Duration::from_millis(8));

    assert_eq!(info.write_time, Duration::ZERO);
}
