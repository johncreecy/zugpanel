use zugpanel_engine::{BUILD_ID, BUILD_TIME};

#[test]
fn a_build_has_an_id() {
    assert!(!BUILD_ID.is_empty());
}

#[test]
fn the_id_of_a_build_has_no_spaces_or_line_breaks() {
    assert!(!BUILD_ID.contains(char::is_whitespace), "got: {BUILD_ID}");
}

#[test]
fn the_time_of_a_build_is_a_date_then_hours_and_minutes_then_the_zone() {
    // like 2026-12-17 09:03 EST, or unknown when the build could not tell
    if BUILD_TIME == "unknown" {
        return;
    }

    let words: Vec<&str> = BUILD_TIME.split(' ').collect();
    let [date, time, zone] = words[..] else {
        panic!("expected a date, a time and a zone, got: {BUILD_TIME}");
    };
    let date_parts: Vec<&str> = date.split('-').collect();
    let time_parts: Vec<&str> = time.split(':').collect();

    assert_eq!(date_parts.len(), 3, "got: {BUILD_TIME}");
    assert_eq!(date_parts[0].len(), 4, "got: {BUILD_TIME}");
    assert_eq!(date_parts[1].len(), 2, "got: {BUILD_TIME}");
    assert_eq!(date_parts[2].len(), 2, "got: {BUILD_TIME}");
    assert_eq!(time_parts.len(), 2, "got: {BUILD_TIME}");
    assert_eq!(time_parts[0].len(), 2, "got: {BUILD_TIME}");
    assert_eq!(time_parts[1].len(), 2, "got: {BUILD_TIME}");
    assert!(
        zone == "EST" || zone == "EDT",
        "expected the Eastern Time zone, got: {BUILD_TIME}"
    );
    assert!(
        date_parts
            .iter()
            .chain(time_parts.iter())
            .all(|part| part.chars().all(|c| c.is_ascii_digit()))
    );
}
