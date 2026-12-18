use zugpanel_engine::{BUILD_DATE, BUILD_ID};

#[test]
fn a_build_has_an_id() {
    assert!(!BUILD_ID.is_empty());
}

#[test]
fn the_id_of_a_build_has_no_spaces_or_line_breaks() {
    assert!(!BUILD_ID.contains(char::is_whitespace), "got: {BUILD_ID}");
}

#[test]
fn the_date_of_a_build_is_a_year_a_month_and_a_day() {
    // like 2026-12-17, or unknown when the build could not tell
    if BUILD_DATE == "unknown" {
        return;
    }

    let parts: Vec<&str> = BUILD_DATE.split('-').collect();

    assert_eq!(parts.len(), 3, "got: {BUILD_DATE}");
    assert_eq!(parts[0].len(), 4, "got: {BUILD_DATE}");
    assert_eq!(parts[1].len(), 2, "got: {BUILD_DATE}");
    assert_eq!(parts[2].len(), 2, "got: {BUILD_DATE}");
    assert!(
        parts
            .iter()
            .all(|part| part.chars().all(|c| c.is_ascii_digit()))
    );
}
