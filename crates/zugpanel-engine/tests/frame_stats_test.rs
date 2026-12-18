use std::thread;
use std::time::Duration;

use zugpanel_engine::FrameStats;

#[test]
fn the_first_frame_is_counted() {
    let mut frame_stats = FrameStats::default();

    let info = frame_stats.finish_frame(Duration::from_millis(8));

    assert_eq!(info.frames_drawn, 1);
}

#[test]
fn each_frame_adds_one_to_the_count() {
    let mut frame_stats = FrameStats::default();

    frame_stats.finish_frame(Duration::from_millis(8));
    frame_stats.finish_frame(Duration::from_millis(8));
    let info = frame_stats.finish_frame(Duration::from_millis(8));

    assert_eq!(info.frames_drawn, 3);
}

#[test]
fn the_render_time_is_passed_through() {
    let mut frame_stats = FrameStats::default();

    let info = frame_stats.finish_frame(Duration::from_millis(8));

    assert_eq!(info.render_time, Duration::from_millis(8));
}

#[test]
fn the_poll_intervals_are_passed_on_to_the_numbers() {
    let intervals = vec![Duration::from_secs(5), Duration::from_secs(30)];
    let mut frame_stats = FrameStats::new(intervals.clone());

    let info = frame_stats.finish_frame(Duration::from_millis(8));

    assert_eq!(info.poll_intervals, intervals);
}

#[test]
fn a_frame_counter_made_with_new_starts_at_zero() {
    let mut frame_stats = FrameStats::new(vec![Duration::from_secs(5)]);

    let info = frame_stats.finish_frame(Duration::from_millis(8));

    assert_eq!(info.frames_drawn, 1);
}

#[test]
fn the_uptime_counts_from_when_the_stats_were_made() {
    let mut frame_stats = FrameStats::default();

    thread::sleep(Duration::from_millis(30));
    let info = frame_stats.finish_frame(Duration::from_millis(8));

    assert!(
        info.uptime >= Duration::from_millis(30),
        "got: {:?}",
        info.uptime
    );
    assert!(
        info.uptime < Duration::from_secs(10),
        "got: {:?}",
        info.uptime
    );
}

#[test]
fn the_uptime_keeps_growing_from_frame_to_frame() {
    let mut frame_stats = FrameStats::default();

    let first = frame_stats.finish_frame(Duration::from_millis(8));
    thread::sleep(Duration::from_millis(20));
    let second = frame_stats.finish_frame(Duration::from_millis(8));

    assert!(second.uptime > first.uptime);
}
