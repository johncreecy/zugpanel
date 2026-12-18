use std::time::{Duration, Instant};

use zugpanel_engine::{PageRotation, Screen};

const PAGE_TIME: Duration = Duration::from_secs(20);

fn screen_with_pages(page_count: usize) -> Screen {
    let names: Vec<String> = (1..=page_count)
        .map(|number| format!("Page {number}"))
        .collect();

    Screen::with_grid(None, None, Some(names))
}

#[test]
fn pages_that_do_not_rotate_never_say_when_they_are_due() {
    let start = Instant::now();
    let rotation = PageRotation::new(None, start);

    assert_eq!(rotation.time_left(start), None);
}

#[test]
fn pages_that_do_not_rotate_never_change() {
    let start = Instant::now();
    let mut rotation = PageRotation::new(None, start);
    let mut screen = screen_with_pages(3);

    let changed = rotation.flip_if_due(&mut screen, start + Duration::from_secs(10_000));

    assert!(!changed);
    assert_eq!(screen.active_page(), 0);
}

#[test]
fn the_first_page_is_shown_for_a_whole_page_time() {
    let start = Instant::now();
    let rotation = PageRotation::new(Some(PAGE_TIME), start);

    assert_eq!(rotation.time_left(start), Some(PAGE_TIME));
}

#[test]
fn the_time_left_counts_down() {
    let start = Instant::now();
    let rotation = PageRotation::new(Some(PAGE_TIME), start);

    let later = start + Duration::from_secs(5);

    assert_eq!(rotation.time_left(later), Some(Duration::from_secs(15)));
}

#[test]
fn a_page_that_is_not_due_stays() {
    let start = Instant::now();
    let mut rotation = PageRotation::new(Some(PAGE_TIME), start);
    let mut screen = screen_with_pages(3);

    let changed = rotation.flip_if_due(&mut screen, start + Duration::from_secs(19));

    assert!(!changed);
    assert_eq!(screen.active_page(), 0);
}

#[test]
fn the_next_page_is_shown_when_it_is_due() {
    let start = Instant::now();
    let mut rotation = PageRotation::new(Some(PAGE_TIME), start);
    let mut screen = screen_with_pages(3);

    let changed = rotation.flip_if_due(&mut screen, start + PAGE_TIME);

    assert!(changed);
    assert_eq!(screen.active_page(), 1);
}

#[test]
fn after_a_flip_the_next_page_has_a_whole_page_time() {
    let start = Instant::now();
    let mut rotation = PageRotation::new(Some(PAGE_TIME), start);
    let mut screen = screen_with_pages(3);
    let flipped_at = start + PAGE_TIME;

    rotation.flip_if_due(&mut screen, flipped_at);

    assert_eq!(rotation.time_left(flipped_at), Some(PAGE_TIME));
}

#[test]
fn the_pages_go_round_and_the_first_follows_the_last() {
    let start = Instant::now();
    let mut rotation = PageRotation::new(Some(PAGE_TIME), start);
    let mut screen = screen_with_pages(3);
    let mut seen = vec![screen.active_page()];

    for flip in 1..=4 {
        rotation.flip_if_due(&mut screen, start + PAGE_TIME * flip);
        seen.push(screen.active_page());
    }

    assert_eq!(seen, vec![0, 1, 2, 0, 1]);
}

#[test]
fn a_loop_that_was_late_moves_on_by_one_page_only() {
    let start = Instant::now();
    let mut rotation = PageRotation::new(Some(PAGE_TIME), start);
    let mut screen = screen_with_pages(4);

    rotation.flip_if_due(&mut screen, start + PAGE_TIME * 10);

    assert_eq!(screen.active_page(), 1);
}

#[test]
fn a_touch_gives_the_page_a_whole_page_time_again() {
    let start = Instant::now();
    let mut rotation = PageRotation::new(Some(PAGE_TIME), start);
    let mut screen = screen_with_pages(3);
    let touched_at = start + Duration::from_secs(15);

    rotation.restart(touched_at);

    assert_eq!(rotation.time_left(touched_at), Some(PAGE_TIME));
    assert!(!rotation.flip_if_due(&mut screen, start + PAGE_TIME));
    assert_eq!(screen.active_page(), 0);
}

#[test]
fn a_touch_on_pages_that_do_not_rotate_changes_nothing() {
    let start = Instant::now();
    let mut rotation = PageRotation::new(None, start);

    rotation.restart(start + Duration::from_secs(5));

    assert_eq!(rotation.time_left(start), None);
}

#[test]
fn a_screen_with_no_pages_stays_on_its_page() {
    let start = Instant::now();
    let mut rotation = PageRotation::new(Some(PAGE_TIME), start);
    let mut screen = Screen::with_grid(None, None, None);

    rotation.flip_if_due(&mut screen, start + PAGE_TIME);

    assert_eq!(screen.active_page(), 0);
}
