// Touch input from a Linux touchscreen, each tap is reported as a position in screen pixels

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn scale_to_screen(raw: i32, raw_minimum: i32, raw_maximum: i32, screen_size: u32) -> f32 {
    let raw_span = i64::from(raw_maximum) - i64::from(raw_minimum);
    if raw_span <= 0 {
        return 0.0;
    }

    let fraction = (i64::from(raw) - i64::from(raw_minimum)) as f64 / raw_span as f64;
    (fraction.clamp(0.0, 1.0) * f64::from(screen_size)) as f32
}

#[cfg(target_os = "linux")]
pub use linux::watch_touch;

#[cfg(not(target_os = "linux"))]
pub fn watch_touch(_on_tap: impl FnMut(f32, f32) + Send + 'static) -> Result<(), String> {
    Err(String::from("touch input needs linux"))
}

#[cfg(target_os = "linux")]
mod linux {
    use std::thread;

    use evdev::{AbsoluteAxisCode, Device, EventSummary, KeyCode};

    use super::scale_to_screen;
    use crate::screen::read_info;

    // where one touch axis starts and ends, as the touchscreen reports it
    struct AxisRange {
        code: AbsoluteAxisCode,
        minimum: i32,
        maximum: i32,
    }

    /// Calls `on_tap` with a screen pixel each time the touchscreen is tapped
    ///
    /// A tap is counted when the finger lifts, at the place where it last was
    /// The device is read on a background thread
    pub fn watch_touch(mut on_tap: impl FnMut(f32, f32) + Send + 'static) -> Result<(), String> {
        let (mut device, x_axis, y_axis) = find_touchscreen()?;

        thread::spawn(move || {
            let mut last_x = None;
            let mut last_y = None;
            let mut touching = false;

            loop {
                let events = match device.fetch_events() {
                    Ok(events) => events,
                    Err(error) => {
                        eprintln!("touch input stopped: {error}");
                        return;
                    }
                };

                for event in events {
                    match event.destructure() {
                        EventSummary::AbsoluteAxis(_, code, value) => {
                            if code == x_axis.code {
                                last_x = Some(value);
                            } else if code == y_axis.code {
                                last_y = Some(value);
                            }
                        }
                        EventSummary::Key(_, KeyCode::BTN_TOUCH, 1) => touching = true,
                        EventSummary::Key(_, KeyCode::BTN_TOUCH, 0) if touching => {
                            touching = false;

                            if let (Some(raw_x), Some(raw_y)) = (last_x, last_y) {
                                report_tap(&mut on_tap, raw_x, raw_y, &x_axis, &y_axis);
                            }
                        }
                        _ => {}
                    }
                }
            }
        });

        Ok(())
    }

    fn report_tap(
        on_tap: &mut impl FnMut(f32, f32),
        raw_x: i32,
        raw_y: i32,
        x_axis: &AxisRange,
        y_axis: &AxisRange,
    ) {
        // read the screen size each time, so a change of display mode is followed
        let screen = match read_info() {
            Ok(screen) => screen,
            Err(error) => {
                eprintln!("a tap was ignored, could not read the screen size: {error}");
                return;
            }
        };

        let x = scale_to_screen(raw_x, x_axis.minimum, x_axis.maximum, screen.width);
        let y = scale_to_screen(raw_y, y_axis.minimum, y_axis.maximum, screen.height);
        on_tap(x, y);
    }

    /// The first device that reports a position and a touch, with the ranges of its two axes
    fn find_touchscreen() -> Result<(Device, AxisRange, AxisRange), String> {
        for (path, device) in evdev::enumerate() {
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

        Err(String::from(
            "no touchscreen found, or no permission to read /dev/input (the user needs to be in the input group)",
        ))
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
}
