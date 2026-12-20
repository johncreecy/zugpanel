// Touch input from a Linux touchscreen, a finger going down and coming up is reported as a position in screen pixels

use crate::screen::Framebuffer;

/// A finger on the touchscreen, in screen pixels
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    /// The finger just went down
    Down { x: f32, y: f32 },
    /// The finger just came up, where it was last
    Up { x: f32, y: f32 },
}

// One thing the touchscreen said, in the order it said them
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
enum Signal {
    // the finger is at this raw horizontal position
    X(i32),
    // the finger is at this raw vertical position
    Y(i32),
    // the touch button went down
    ButtonDown,
    // the touch button came up
    ButtonUp,
    // everything said so far belongs together, the screen sends this at the end of each report
    EndOfReport,
}

// A finger going down or up at a raw position
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
enum RawTouch {
    Down { x: i32, y: i32 },
    Up { x: i32, y: i32 },
}

// Turns what the touchscreen says into fingers going down and up
//
// Screens differ in whether the position or the button comes first in a report
// so a finger counts as down at the end of the report, when the position is known
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Default)]
struct TouchTracker {
    last_x: Option<i32>,
    last_y: Option<i32>,
    button_is_down: bool,
    down_was_sent: bool,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
impl TouchTracker {
    fn handle(&mut self, signal: Signal) -> Option<RawTouch> {
        match signal {
            Signal::X(x) => self.last_x = Some(x),
            Signal::Y(y) => self.last_y = Some(y),
            Signal::ButtonDown => self.button_is_down = true,
            Signal::EndOfReport => {
                if self.button_is_down && !self.down_was_sent {
                    let (Some(x), Some(y)) = (self.last_x, self.last_y) else {
                        return None;
                    };
                    self.down_was_sent = true;
                    return Some(RawTouch::Down { x, y });
                }
            }
            Signal::ButtonUp => {
                let was_down = self.down_was_sent;
                self.button_is_down = false;
                self.down_was_sent = false;

                // an up with no down before it has nothing to end
                if was_down {
                    let (Some(x), Some(y)) = (self.last_x, self.last_y) else {
                        return None;
                    };
                    return Some(RawTouch::Up { x, y });
                }
            }
        }

        None
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn scale_to_screen(raw: i32, raw_minimum: i32, raw_maximum: i32, screen_size: u32) -> f32 {
    let raw_span = i64::from(raw_maximum) - i64::from(raw_minimum);
    if raw_span <= 0 {
        return 0.0;
    }

    let fraction = (i64::from(raw) - i64::from(raw_minimum)) as f64 / raw_span as f64;
    (fraction.clamp(0.0, 1.0) * f64::from(screen_size)) as f32
}

// Says why no touchscreen was found
// A device that could not be read is a problem the user can fix, and no device at all is how a panel with a plain screen is
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn why_no_touchscreen(unreadable_devices: &[String]) -> String {
    match unreadable_devices.first() {
        Some(path) => format!(
            "touch input is off: could not read {path} to look for a touchscreen, the user needs to be in the input group"
        ),
        None => {
            String::from("no touchscreen found, so this panel shows values and cannot be tapped")
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::watch_touch;

#[cfg(not(target_os = "linux"))]
pub fn watch_touch(
    _framebuffer: Framebuffer,
    _on_touch: impl FnMut(Touch) + Send + 'static,
) -> Result<(), String> {
    Err(String::from("touch input is off: touch input needs linux"))
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::ErrorKind;
    use std::path::PathBuf;
    use std::thread;

    use evdev::{AbsoluteAxisCode, Device, EventSummary, KeyCode, SynchronizationCode};

    use super::{
        Framebuffer, RawTouch, Signal, Touch, TouchTracker, scale_to_screen, why_no_touchscreen,
    };

    // where one touch axis starts and ends, as the touchscreen reports it
    struct AxisRange {
        code: AbsoluteAxisCode,
        minimum: i32,
        maximum: i32,
    }

    /// Calls `on_touch` each time a finger goes down on the touchscreen or comes up again
    ///
    /// The positions are in screen pixels of the framebuffer
    /// The device is read on a background thread
    pub fn watch_touch(
        framebuffer: Framebuffer,
        mut on_touch: impl FnMut(Touch) + Send + 'static,
    ) -> Result<(), String> {
        let (mut device, x_axis, y_axis) = find_touchscreen()?;

        thread::spawn(move || {
            let mut tracker = TouchTracker::default();

            loop {
                let events = match device.fetch_events() {
                    Ok(events) => events,
                    Err(error) => {
                        eprintln!("touch input stopped: {error}");
                        return;
                    }
                };

                for event in events {
                    let Some(signal) = signal_from(event.destructure(), &x_axis, &y_axis) else {
                        continue;
                    };

                    if let Some(raw_touch) = tracker.handle(signal) {
                        report_touch(&framebuffer, &mut on_touch, raw_touch, &x_axis, &y_axis);
                    }
                }
            }
        });

        Ok(())
    }

    // The signals the tracker cares about, everything else the device says is skipped
    fn signal_from(
        summary: EventSummary,
        x_axis: &AxisRange,
        y_axis: &AxisRange,
    ) -> Option<Signal> {
        match summary {
            EventSummary::AbsoluteAxis(_, code, value) if code == x_axis.code => {
                Some(Signal::X(value))
            }
            EventSummary::AbsoluteAxis(_, code, value) if code == y_axis.code => {
                Some(Signal::Y(value))
            }
            EventSummary::Key(_, KeyCode::BTN_TOUCH, 1) => Some(Signal::ButtonDown),
            EventSummary::Key(_, KeyCode::BTN_TOUCH, 0) => Some(Signal::ButtonUp),
            EventSummary::Synchronization(_, SynchronizationCode::SYN_REPORT, _) => {
                Some(Signal::EndOfReport)
            }
            _ => None,
        }
    }

    fn report_touch(
        framebuffer: &Framebuffer,
        on_touch: &mut impl FnMut(Touch),
        raw_touch: RawTouch,
        x_axis: &AxisRange,
        y_axis: &AxisRange,
    ) {
        // read the screen size each time, so a change of display mode is followed
        let screen = match framebuffer.read_info() {
            Ok(screen) => screen,
            Err(error) => {
                eprintln!("a touch was ignored, could not read the screen size: {error}");
                return;
            }
        };

        let to_screen = |raw_x: i32, raw_y: i32| {
            (
                scale_to_screen(raw_x, x_axis.minimum, x_axis.maximum, screen.width),
                scale_to_screen(raw_y, y_axis.minimum, y_axis.maximum, screen.height),
            )
        };

        match raw_touch {
            RawTouch::Down { x, y } => {
                let (x, y) = to_screen(x, y);
                on_touch(Touch::Down { x, y });
            }
            RawTouch::Up { x, y } => {
                let (x, y) = to_screen(x, y);
                on_touch(Touch::Up { x, y });
            }
        }
    }

    // The input devices that can be opened, and the paths of the ones that cannot for lack of permission
    fn open_input_devices() -> (Vec<(PathBuf, Device)>, Vec<String>) {
        let mut devices = Vec::new();
        let mut unreadable = Vec::new();

        let Ok(entries) = std::fs::read_dir("/dev/input") else {
            return (devices, unreadable);
        };

        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("event"))
            })
            .collect();
        paths.sort();

        for path in paths {
            match Device::open(&path) {
                Ok(device) => devices.push((path, device)),
                Err(error) if error.kind() == ErrorKind::PermissionDenied => {
                    unreadable.push(path.display().to_string());
                }
                Err(_) => {}
            }
        }

        (devices, unreadable)
    }

    /// The first device that reports a position and a touch, with the ranges of its two axes
    fn find_touchscreen() -> Result<(Device, AxisRange, AxisRange), String> {
        let (devices, unreadable_devices) = open_input_devices();

        for (path, device) in devices {
            let has_touch_button = device
                .supported_keys()
                .is_some_and(|keys| keys.contains(KeyCode::BTN_TOUCH));
            if !has_touch_button {
                continue;
            }

            // a multi touch screen also reports the plain position, the multi touch one is the better of the two
            let axes = [
                (
                    AbsoluteAxisCode::ABS_MT_POSITION_X,
                    AbsoluteAxisCode::ABS_MT_POSITION_Y,
                ),
                (AbsoluteAxisCode::ABS_X, AbsoluteAxisCode::ABS_Y),
            ];

            for (x_code, y_code) in axes {
                if let Some((x_axis, y_axis)) = axis_ranges(&device, x_code, y_code) {
                    let name = device.name().unwrap_or("unnamed");
                    eprintln!("touch input from {name} ({})", path.display());
                    return Ok((device, x_axis, y_axis));
                }
            }
        }

        Err(why_no_touchscreen(&unreadable_devices))
    }

    fn axis_ranges(
        device: &Device,
        x_code: AbsoluteAxisCode,
        y_code: AbsoluteAxisCode,
    ) -> Option<(AxisRange, AxisRange)> {
        let mut x_axis = None;
        let mut y_axis = None;

        for (code, info) in device.get_absinfo().ok()? {
            let range = AxisRange {
                code,
                minimum: info.minimum(),
                maximum: info.maximum(),
            };

            if code == x_code {
                x_axis = Some(range);
            } else if code == y_code {
                y_axis = Some(range);
            }
        }

        Some((x_axis?, y_axis?))
    }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.01,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn the_start_of_the_range_is_the_start_of_the_screen() {
        assert_close(scale_to_screen(0, 0, 4095, 1920), 0.0);
    }

    #[test]
    fn the_end_of_the_range_is_the_end_of_the_screen() {
        assert_close(scale_to_screen(4095, 0, 4095, 1920), 1920.0);
    }

    #[test]
    fn the_middle_of_the_range_is_the_middle_of_the_screen() {
        assert_close(scale_to_screen(2048, 0, 4096, 1000), 500.0);
    }

    #[test]
    fn a_range_that_does_not_start_at_zero_is_shifted() {
        assert_close(scale_to_screen(150, 100, 200, 800), 400.0);
    }

    #[test]
    fn a_position_outside_the_range_stops_at_the_edge() {
        assert_close(scale_to_screen(-50, 0, 100, 640), 0.0);
        assert_close(scale_to_screen(500, 0, 100, 640), 640.0);
    }

    #[test]
    fn a_range_with_no_width_gives_zero() {
        assert_close(scale_to_screen(10, 5, 5, 640), 0.0);
        assert_close(scale_to_screen(10, 9, 5, 640), 0.0);
    }

    #[test]
    fn the_widest_possible_range_does_not_overflow() {
        assert_close(scale_to_screen(0, i32::MIN, i32::MAX, 1000), 500.0);
    }

    // feeds the signals to a new tracker and gives back every touch it reported
    fn run(signals: &[Signal]) -> Vec<RawTouch> {
        let mut tracker = TouchTracker::default();
        signals
            .iter()
            .filter_map(|signal| tracker.handle(*signal))
            .collect()
    }

    #[test]
    fn a_finger_is_down_at_the_end_of_the_report_that_has_the_button() {
        let touches = run(&[
            Signal::X(10),
            Signal::Y(20),
            Signal::ButtonDown,
            Signal::EndOfReport,
        ]);

        assert_eq!(touches, vec![RawTouch::Down { x: 10, y: 20 }]);
    }

    #[test]
    fn it_does_not_matter_if_the_button_comes_before_the_position() {
        let touches = run(&[
            Signal::ButtonDown,
            Signal::X(10),
            Signal::Y(20),
            Signal::EndOfReport,
        ]);

        assert_eq!(touches, vec![RawTouch::Down { x: 10, y: 20 }]);
    }

    #[test]
    fn nothing_happens_before_the_end_of_the_report() {
        let touches = run(&[Signal::X(10), Signal::Y(20), Signal::ButtonDown]);

        assert!(touches.is_empty());
    }

    #[test]
    fn a_finger_that_stays_down_is_only_reported_once() {
        let touches = run(&[
            Signal::X(10),
            Signal::Y(20),
            Signal::ButtonDown,
            Signal::EndOfReport,
            Signal::X(12),
            Signal::EndOfReport,
            Signal::X(14),
            Signal::EndOfReport,
        ]);

        assert_eq!(touches, vec![RawTouch::Down { x: 10, y: 20 }]);
    }

    #[test]
    fn lifting_the_finger_reports_where_it_last_was() {
        let touches = run(&[
            Signal::X(10),
            Signal::Y(20),
            Signal::ButtonDown,
            Signal::EndOfReport,
            Signal::X(50),
            Signal::Y(60),
            Signal::EndOfReport,
            Signal::ButtonUp,
        ]);

        assert_eq!(
            touches,
            vec![
                RawTouch::Down { x: 10, y: 20 },
                RawTouch::Up { x: 50, y: 60 },
            ]
        );
    }

    #[test]
    fn a_second_touch_is_reported_again() {
        let touches = run(&[
            Signal::X(10),
            Signal::Y(20),
            Signal::ButtonDown,
            Signal::EndOfReport,
            Signal::ButtonUp,
            Signal::X(30),
            Signal::Y(40),
            Signal::ButtonDown,
            Signal::EndOfReport,
            Signal::ButtonUp,
        ]);

        assert_eq!(
            touches,
            vec![
                RawTouch::Down { x: 10, y: 20 },
                RawTouch::Up { x: 10, y: 20 },
                RawTouch::Down { x: 30, y: 40 },
                RawTouch::Up { x: 30, y: 40 },
            ]
        );
    }

    #[test]
    fn a_touch_with_no_position_is_not_reported() {
        let touches = run(&[Signal::ButtonDown, Signal::EndOfReport, Signal::ButtonUp]);

        assert!(touches.is_empty());
    }

    #[test]
    fn a_touch_with_only_one_axis_is_not_reported() {
        let touches = run(&[
            Signal::X(10),
            Signal::ButtonDown,
            Signal::EndOfReport,
            Signal::ButtonUp,
        ]);

        assert!(touches.is_empty());
    }

    #[test]
    fn lifting_a_finger_that_never_went_down_reports_nothing() {
        let touches = run(&[Signal::X(10), Signal::Y(20), Signal::ButtonUp]);

        assert!(touches.is_empty());
    }

    #[test]
    fn moving_with_no_button_reports_nothing() {
        let touches = run(&[
            Signal::X(10),
            Signal::Y(20),
            Signal::EndOfReport,
            Signal::X(30),
            Signal::EndOfReport,
        ]);

        assert!(touches.is_empty());
    }

    #[test]
    fn a_panel_with_no_touchscreen_is_told_it_cannot_be_tapped_and_that_is_all() {
        let message = why_no_touchscreen(&[]);

        assert!(message.contains("cannot be tapped"), "got: {message}");
        assert!(!message.contains("input group"), "got: {message}");
    }

    #[test]
    fn a_device_that_cannot_be_read_is_named_with_the_group_to_join() {
        let unreadable = [
            String::from("/dev/input/event4"),
            String::from("/dev/input/event5"),
        ];

        let message = why_no_touchscreen(&unreadable);

        assert!(message.contains("/dev/input/event4"), "got: {message}");
        assert!(message.contains("input group"), "got: {message}");
    }
}
