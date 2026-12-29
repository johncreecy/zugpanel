use std::time::{Duration, Instant};

use zugpanel_engine::{IdleSleep, Screen};

const IDLE_TIME: Duration = Duration::from_secs(600);

#[test]
fn a_screen_that_never_sleeps_by_itself_never_says_when_it_is_due() {
    let start = Instant::now();
    let idle_sleep = IdleSleep::new(None, start);
    let screen = Screen::new(2, None);

    assert_eq!(idle_sleep.time_left(&screen, start), None);
}

#[test]
fn a_screen_that_never_sleeps_by_itself_stays_awake() {
    let start = Instant::now();
    let mut idle_sleep = IdleSleep::new(None, start);
    let mut screen = Screen::new(2, None);

    let slept = idle_sleep.sleep_if_due(&mut screen, start + Duration::from_secs(86_400));

    assert!(!slept);
    assert!(!screen.is_asleep());
}

#[test]
fn the_time_left_counts_down_from_the_start() {
    let start = Instant::now();
    let idle_sleep = IdleSleep::new(Some(IDLE_TIME), start);
    let screen = Screen::new(2, None);

    let later = start + Duration::from_secs(100);

    assert_eq!(idle_sleep.time_left(&screen, start), Some(IDLE_TIME));
    assert_eq!(
        idle_sleep.time_left(&screen, later),
        Some(Duration::from_secs(500))
    );
}

#[test]
fn the_screen_stays_awake_until_the_idle_time_is_over() {
    let start = Instant::now();
    let mut idle_sleep = IdleSleep::new(Some(IDLE_TIME), start);
    let mut screen = Screen::new(2, None);

    let slept = idle_sleep.sleep_if_due(&mut screen, start + Duration::from_secs(599));

    assert!(!slept);
    assert!(!screen.is_asleep());
}

#[test]
fn the_screen_sleeps_when_the_idle_time_is_over() {
    let start = Instant::now();
    let mut idle_sleep = IdleSleep::new(Some(IDLE_TIME), start);
    let mut screen = Screen::new(2, None);

    let slept = idle_sleep.sleep_if_due(&mut screen, start + IDLE_TIME);

    assert!(slept);
    assert!(screen.is_asleep());
}

#[test]
fn a_touch_gives_the_screen_a_whole_idle_time_again() {
    let start = Instant::now();
    let mut idle_sleep = IdleSleep::new(Some(IDLE_TIME), start);
    let mut screen = Screen::new(2, None);
    let touched_at = start + Duration::from_secs(500);

    idle_sleep.restart(touched_at);

    assert!(!idle_sleep.sleep_if_due(&mut screen, start + IDLE_TIME));
    assert!(idle_sleep.sleep_if_due(&mut screen, touched_at + IDLE_TIME));
}

#[test]
fn a_sleeping_screen_has_no_deadline_so_the_loop_does_not_spin() {
    let start = Instant::now();
    let idle_sleep = IdleSleep::new(Some(IDLE_TIME), start);
    let mut screen = Screen::new(2, None);
    screen.sleep();

    assert_eq!(idle_sleep.time_left(&screen, start + IDLE_TIME * 2), None);
}

#[test]
fn a_screen_that_sleeps_already_is_not_put_to_sleep_again() {
    let start = Instant::now();
    let mut idle_sleep = IdleSleep::new(Some(IDLE_TIME), start);
    let mut screen = Screen::new(2, None);
    screen.sleep();

    assert!(!idle_sleep.sleep_if_due(&mut screen, start + IDLE_TIME * 2));
}

#[test]
fn a_touch_that_wakes_the_screen_starts_the_idle_time_again() {
    let start = Instant::now();
    let mut idle_sleep = IdleSleep::new(Some(IDLE_TIME), start);
    let mut screen = Screen::new(2, None);
    assert!(idle_sleep.sleep_if_due(&mut screen, start + IDLE_TIME));
    let woken_at = start + IDLE_TIME * 3;

    screen.wake();
    idle_sleep.restart(woken_at);

    assert_eq!(idle_sleep.time_left(&screen, woken_at), Some(IDLE_TIME));
    assert!(!idle_sleep.sleep_if_due(&mut screen, woken_at + Duration::from_secs(599)));
    assert!(idle_sleep.sleep_if_due(&mut screen, woken_at + IDLE_TIME));
}
