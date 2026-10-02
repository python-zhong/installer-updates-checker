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

// ── version-type: the effective (heuristic) type vs a declared one ──

fn software_with(id: &str, params: instckr_core::TOMLTable) -> instckr_core::Software {
    instckr_core::Software {
        id: id.to_string(),
        name: id.to_string(),
        description: None,
        channels: vec![std::sync::Arc::new(instckr_core::Channel {
            name: "stable".to_string(),
            description: None,
            sources: [(instckr_core::SourceKind::GitHubRelease, params)]
                .into_iter()
                .collect(),
        })],
        source_configs: Default::default(),
    }
}

/// An unset `version-type` still resolves to the heuristic default, because
/// merging and comparison depend on it (`dotted` merges sources of a channel
/// into one row). Only *validation* must skip such a source.
#[test]
fn unset_version_type_resolves_to_the_heuristic_default() {
    let sw = software_with("a", instckr_core::TOMLTable::new());
    assert_eq!(
        instckr_core::db_query::lookup_version_type(
            &sw,
            "stable",
            &instckr_core::SourceKind::GitHubRelease
        ),
        "dotted",
        "merging still needs a concrete type even when the user declared none"
    );
}

/// A declared type wins over the heuristic.
#[test]
fn declared_version_type_wins_over_the_heuristic() {
    let params: instckr_core::TOMLTable = [(
        "version-type".to_string(),
        toml::Value::String("date".to_string()),
    )]
    .into_iter()
    .collect();
    let sw = software_with("a", params);
    assert_eq!(
        instckr_core::db_query::lookup_version_type(
            &sw,
            "stable",
            &instckr_core::SourceKind::GitHubRelease
        ),
        "date"
    );
}
