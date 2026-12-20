use std::thread;
use std::time::{Duration, SystemTime};

use zugpanel_engine::{FrameStats, Uptime};

#[test]
fn the_render_time_is_passed_through() {
    let mut frame_stats = FrameStats::default();

    let info = frame_stats.finish_frame(Duration::from_millis(8));

    assert_eq!(info.render_time, Duration::from_millis(8));
}

#[test]
fn the_config_version_and_date_are_passed_through() {
    let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(1_766_000_000);
    let mut frame_stats = FrameStats::new(
        Uptime::after(Duration::ZERO),
        String::from("0.7"),
        Some(modified),
    );

    let info = frame_stats.finish_frame(Duration::from_millis(8));

    assert_eq!(info.config_version, "0.7");
    assert_eq!(info.config_modified, Some(modified));
}

#[test]
fn a_config_with_no_known_date_stays_without_one() {
    let mut frame_stats = FrameStats::new(Uptime::after(Duration::ZERO), String::from("0.7"), None);

    let info = frame_stats.finish_frame(Duration::from_millis(8));

    assert_eq!(info.config_modified, None);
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

#[test]
fn the_uptime_of_a_restarted_panel_includes_the_time_before_the_restart() {
    let uptime = Uptime::after(Duration::from_secs(7_200));
    let mut frame_stats = FrameStats::new(uptime, String::from("1"), None);

    let info = frame_stats.finish_frame(Duration::from_millis(8));

    assert!(info.uptime >= Duration::from_secs(7_200));
    assert!(info.uptime < Duration::from_secs(7_260));
}
