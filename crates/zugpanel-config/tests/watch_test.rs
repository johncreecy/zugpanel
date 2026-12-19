use zugpanel_config::{ConfigWatch, WatchAction};

#[test]
fn a_file_that_is_as_it_was_needs_nothing() {
    let mut watch = ConfigWatch::new(String::from("aaaa"));

    assert_eq!(watch.look("aaaa"), WatchAction::Nothing);
    assert_eq!(watch.look("aaaa"), WatchAction::Nothing);
}

#[test]
fn a_changed_file_is_loaded_when_it_stays_the_same_for_two_looks() {
    let mut watch = ConfigWatch::new(String::from("aaaa"));

    assert_eq!(watch.look("bbbb"), WatchAction::Nothing);
    assert_eq!(watch.look("bbbb"), WatchAction::Reload);
}

#[test]
fn a_file_that_keeps_changing_is_left_alone() {
    // an editor that is still writing the file
    let mut watch = ConfigWatch::new(String::from("aaaa"));

    assert_eq!(watch.look("b1"), WatchAction::Nothing);
    assert_eq!(watch.look("b2"), WatchAction::Nothing);
    assert_eq!(watch.look("b3"), WatchAction::Nothing);
    assert_eq!(watch.look("b3"), WatchAction::Reload);
}

#[test]
fn a_file_that_did_not_load_is_not_tried_again() {
    let mut watch = ConfigWatch::new(String::from("aaaa"));
    watch.look("bad");
    assert_eq!(watch.look("bad"), WatchAction::Reload);

    watch.load_failed("bad");

    assert_eq!(watch.look("bad"), WatchAction::Nothing);
    assert_eq!(watch.look("bad"), WatchAction::Nothing);
    assert!(watch.last_load_failed());
}

#[test]
fn a_fixed_file_is_tried_after_a_bad_one() {
    let mut watch = ConfigWatch::new(String::from("aaaa"));
    watch.look("bad");
    watch.look("bad");
    watch.load_failed("bad");

    assert_eq!(watch.look("good"), WatchAction::Nothing);
    assert_eq!(watch.look("good"), WatchAction::Reload);
}

#[test]
fn putting_the_running_file_back_clears_the_failure() {
    let mut watch = ConfigWatch::new(String::from("aaaa"));
    watch.look("bad");
    watch.look("bad");
    watch.load_failed("bad");

    // the file is changed back to what the panel runs
    assert_eq!(watch.look("aaaa"), WatchAction::Nothing);

    assert!(!watch.last_load_failed());
}
