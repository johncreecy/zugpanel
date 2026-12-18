use std::time::{Duration, Instant};

use zugpanel_data::{FailureLog, Log};

fn messages(log: &Log, count: usize) -> Vec<String> {
    log.latest(count)
        .into_iter()
        .map(|entry| entry.message)
        .collect()
}

// the log

#[test]
fn a_new_log_has_nothing() {
    let log = Log::new(10);

    assert!(log.latest(5).is_empty());
}

#[test]
fn the_newest_problem_comes_first() {
    let log = Log::new(10);

    log.error("first");
    log.error("second");
    log.error("third");

    assert_eq!(messages(&log, 5), vec!["third", "second", "first"]);
}

#[test]
fn only_the_asked_number_of_problems_is_given() {
    let log = Log::new(10);
    for number in 1..=8 {
        log.error(format!("problem {number}"));
    }

    assert_eq!(
        messages(&log, 3),
        vec!["problem 8", "problem 7", "problem 6"]
    );
}

#[test]
fn a_full_log_drops_its_oldest_problem() {
    let log = Log::new(3);

    for number in 1..=5 {
        log.error(format!("problem {number}"));
    }

    assert_eq!(
        messages(&log, 10),
        vec!["problem 5", "problem 4", "problem 3"]
    );
}

#[test]
fn a_log_with_a_capacity_of_zero_still_keeps_one_problem() {
    let log = Log::new(0);

    log.error("first");
    log.error("second");

    assert_eq!(messages(&log, 10), vec!["second"]);
}

#[test]
fn a_clone_is_the_same_log() {
    let log = Log::new(10);
    let other_handle = log.clone();

    other_handle.error("written through the clone");

    assert_eq!(messages(&log, 5), vec!["written through the clone"]);
}

#[test]
fn another_thread_can_write_to_the_log() {
    let log = Log::new(10);
    let other_handle = log.clone();

    let writer = std::thread::spawn(move || other_handle.error("from a thread"));
    writer.join().unwrap_or_default();

    assert_eq!(messages(&log, 5), vec!["from a thread"]);
}

#[test]
fn the_age_is_counted_to_the_time_that_is_given() {
    let log = Log::new(10);
    log.error("a problem");

    let ninety_seconds_later = Instant::now() + Duration::from_secs(90);
    let entries = log.latest_at(5, ninety_seconds_later);

    assert!(entries[0].age >= Duration::from_secs(90));
    assert!(entries[0].age < Duration::from_secs(95));
}

#[test]
fn a_time_before_the_problem_gives_an_age_of_zero() {
    let log = Log::new(10);
    let before = Instant::now();
    log.error("a problem");

    let entries = log.latest_at(5, before);

    assert_eq!(entries[0].age, Duration::ZERO);
}

// the failures of the sources

fn failures_for(names: &[&str]) -> FailureLog {
    let labels = names.iter().map(|name| name.to_string()).collect();

    FailureLog::new(Log::new(10), labels)
}

fn failing() -> Result<(), String> {
    Err(String::from("connection refused"))
}

#[test]
fn a_failing_source_is_logged_with_the_name_of_its_tile() {
    let mut failures = failures_for(&["Garage"]);

    let added = failures.record_value(0, &failing());

    assert!(added);
    assert_eq!(
        messages(failures.log(), 5),
        vec!["Garage: connection refused"]
    );
}

#[test]
fn a_failing_history_says_so() {
    let mut failures = failures_for(&["Garage"]);

    failures.record_history(0, &failing());

    assert_eq!(
        messages(failures.log(), 5),
        vec!["Garage: history: connection refused"]
    );
}

#[test]
fn a_tile_that_has_no_name_is_called_by_its_number() {
    let mut failures = failures_for(&["Garage"]);

    failures.record_value(4, &failing());

    assert_eq!(
        messages(failures.log(), 5),
        vec!["tile 5: connection refused"]
    );
}

#[test]
fn a_source_that_answers_is_not_logged() {
    let mut failures = failures_for(&["Garage"]);
    let answer: Result<u32, String> = Ok(5);

    let added = failures.record_value(0, &answer);

    assert!(!added);
    assert!(failures.log().latest(5).is_empty());
}

#[test]
fn the_same_failure_at_every_poll_is_logged_once() {
    let mut failures = failures_for(&["Garage"]);

    let first = failures.record_value(0, &failing());
    let second = failures.record_value(0, &failing());
    let third = failures.record_value(0, &failing());

    assert!(first);
    assert!(!second);
    assert!(!third);
    assert_eq!(failures.log().latest(5).len(), 1);
}

#[test]
fn a_different_failure_of_the_same_source_is_logged_again() {
    let mut failures = failures_for(&["Garage"]);

    failures.record_value(0, &failing());
    failures.record_value(0, &Err::<(), String>(String::from("http error 401")));

    assert_eq!(
        messages(failures.log(), 5),
        vec!["Garage: http error 401", "Garage: connection refused"]
    );
}

#[test]
fn a_failure_after_an_answer_is_logged_again() {
    let mut failures = failures_for(&["Garage"]);
    let answer: Result<(), String> = Ok(());

    failures.record_value(0, &failing());
    failures.record_value(0, &answer);
    let added = failures.record_value(0, &failing());

    assert!(added);
    assert_eq!(failures.log().latest(5).len(), 2);
}

#[test]
fn two_sources_failing_the_same_way_are_both_logged() {
    let mut failures = failures_for(&["Garage", "Porch"]);

    failures.record_value(0, &failing());
    failures.record_value(1, &failing());

    assert_eq!(
        messages(failures.log(), 5),
        vec!["Porch: connection refused", "Garage: connection refused"]
    );
}

#[test]
fn the_value_and_the_history_of_a_source_are_tracked_apart() {
    let mut failures = failures_for(&["Garage"]);

    failures.record_value(0, &failing());
    let history_added = failures.record_history(0, &failing());

    assert!(history_added);
    assert_eq!(failures.log().latest(5).len(), 2);
}

#[test]
fn an_answer_for_the_value_does_not_forget_a_failing_history() {
    let mut failures = failures_for(&["Garage"]);
    let answer: Result<(), String> = Ok(());

    failures.record_history(0, &failing());
    failures.record_value(0, &answer);
    let added = failures.record_history(0, &failing());

    assert!(!added);
}

// what the tiles ask for

#[test]
fn a_toggle_that_failed_is_logged_every_time() {
    let failures = failures_for(&["Garage"]);

    let first = failures.record_toggle(0, &failing());
    let second = failures.record_toggle(0, &failing());

    assert!(first);
    assert!(second);
    assert_eq!(
        messages(failures.log(), 5),
        vec![
            "Garage: toggle failed: connection refused",
            "Garage: toggle failed: connection refused"
        ]
    );
}

#[test]
fn a_toggle_that_worked_is_not_logged() {
    let failures = failures_for(&["Garage"]);
    let answer: Result<Option<f64>, String> = Ok(Some(1.0));

    assert!(!failures.record_toggle(0, &answer));
    assert!(failures.log().latest(5).is_empty());
}

#[test]
fn a_target_that_failed_is_logged_with_the_name_of_its_tile() {
    let failures = failures_for(&["Hall"]);

    failures.record_target(0, &failing());

    assert_eq!(
        messages(failures.log(), 5),
        vec!["Hall: setting the target failed: connection refused"]
    );
}

#[test]
fn a_problem_that_is_reported_has_the_name_of_its_tile_in_front() {
    let failures = failures_for(&["Garage"]);

    failures.report(0, "the request was not sent");

    assert_eq!(
        messages(failures.log(), 5),
        vec!["Garage: the request was not sent"]
    );
}

#[test]
fn the_name_of_a_tile_is_known_and_a_missing_tile_has_none() {
    let failures = failures_for(&["Garage", "Porch"]);

    assert_eq!(failures.tile_label(1), Some("Porch"));
    assert_eq!(failures.tile_label(2), None);
}

#[test]
fn a_message_that_already_has_the_name_of_the_tile_does_not_get_it_twice() {
    let mut failures = failures_for(&["CPU temp"]);
    let failed = Err::<(), String>(String::from("CPU temp: query returned no data"));

    failures.record_value(0, &failed);

    assert_eq!(
        messages(failures.log(), 5),
        vec!["CPU temp: query returned no data"]
    );
}

#[test]
fn a_message_that_starts_with_the_name_and_a_space_is_left_as_it_is() {
    let mut failures = failures_for(&["CPU temp"]);
    let failed = Err::<(), String>(String::from("CPU temp is NaN"));

    failures.record_value(0, &failed);

    assert_eq!(messages(failures.log(), 5), vec!["CPU temp is NaN"]);
}

#[test]
fn a_name_that_only_starts_another_word_does_not_count() {
    let mut failures = failures_for(&["Garage"]);
    let failed = Err::<(), String>(String::from("Garagedoor failed"));

    failures.record_value(0, &failed);

    assert_eq!(
        messages(failures.log(), 5),
        vec!["Garage: Garagedoor failed"]
    );
}

#[test]
fn a_history_failure_with_the_name_in_its_message_has_it_once() {
    let mut failures = failures_for(&["CPU temp"]);
    let failed = Err::<(), String>(String::from("CPU temp: query returned no data"));

    failures.record_history(0, &failed);

    assert_eq!(
        messages(failures.log(), 5),
        vec!["CPU temp: history: query returned no data"]
    );
}
