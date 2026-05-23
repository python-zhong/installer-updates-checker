use instckr_core::is_update_available;

// ── is_update_available (pure, no DB needed) ──

#[test]
fn update_available_newer_dotted() {
    assert!(is_update_available(Some("2.0.0"), Some("1.0.0"), "dotted"));
}

#[test]
fn update_not_available_same_dotted() {
    assert!(!is_update_available(Some("1.0.0"), Some("1.0.0"), "dotted"));
}

#[test]
fn update_not_available_older_dotted() {
    assert!(!is_update_available(Some("1.0.0"), Some("2.0.0"), "dotted"));
}

#[test]
fn update_available_newer_date() {
    assert!(is_update_available(
        Some("2025-03-01"),
        Some("2024-12-31"),
        "date"
    ));
}

#[test]
fn update_not_available_same_date() {
    assert!(!is_update_available(
        Some("2025-01-01"),
        Some("2025-01-01"),
        "date"
    ));
}

#[test]
fn update_available_when_no_local() {
    assert!(is_update_available(Some("1.0.0"), None, "dotted"));
}

#[test]
fn update_not_available_when_no_remote() {
    assert!(!is_update_available(None, Some("1.0.0"), "dotted"));
}

#[test]
fn update_not_available_when_both_none() {
    assert!(!is_update_available(None, None, "dotted"));
}

#[test]
fn update_available_newer_datetime() {
    assert!(is_update_available(
        Some("2025-06-15 10:00:00"),
        Some("2025-06-14 08:30:00"),
        "datetime",
    ));
}

#[test]
fn update_not_available_text_type() {
    assert!(!is_update_available(Some("a"), Some("b"), "text"));
}

#[test]
fn update_available_text_type() {
    assert!(is_update_available(Some("b"), Some("a"), "text"));
}
