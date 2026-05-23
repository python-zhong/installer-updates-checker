use std::cmp::Ordering;

use instckr_core::{
    SourceKind, TOMLTable, TYPE_DATE, TYPE_DATETIME, TYPE_DOTTED, TYPE_TEXT, all_same_type,
    compare_dotted_semantic, default_version_type, is_greater, pick_latest, validate_version,
};

// -- Semantic comparison (is_greater) ---------------------------------

#[test]
fn test_semantic_basic() {
    assert!(is_greater("1.2.3", "1.2.2", TYPE_DOTTED));
    assert!(!is_greater("1.2.2", "1.2.3", TYPE_DOTTED));
    assert!(!is_greater("1.2.3", "1.2.3", TYPE_DOTTED));
}

#[test]
fn test_semantic_different_len() {
    assert!(is_greater("1.2.3", "1.2", TYPE_DOTTED));
    assert!(!is_greater("1.2", "1.2.0", TYPE_DOTTED));
    assert!(!is_greater("1.2", "1.2.1", TYPE_DOTTED));
}

#[test]
fn test_semantic_pre_release() {
    assert!(!is_greater("1.2.3-beta1", "1.2.3", TYPE_DOTTED));
    assert!(is_greater("1.2.3", "1.2.3-beta1", TYPE_DOTTED));
    assert!(!is_greater("1.2.3-alpha", "1.2.3-beta", TYPE_DOTTED));
}

#[test]
fn test_semantic_rc1_with_serial() {
    assert!(is_greater("1.2.3-rc1", "1.2.3-rc", TYPE_DOTTED));
    assert!(!is_greater("1.2.3-rc", "1.2.3-rc2", TYPE_DOTTED));
}

#[test]
fn test_semantic_pre_release_serial() {
    assert!(!is_greater("1.2.3-beta1", "1.2.3-beta2", TYPE_DOTTED));
    assert!(is_greater("1.2.3-beta2", "1.2.3-beta1", TYPE_DOTTED));
}

#[test]
fn test_semantic_pre_release_with_serial() {
    assert!(is_greater("1.0.0-beta1.2", "1.0.0-beta1.1", TYPE_DOTTED));
    assert!(!is_greater("1.0.0-beta1.1", "1.0.0-beta1.2", TYPE_DOTTED));
}

#[test]
fn test_semantic_metadata_greater() {
    assert!(is_greater("1.2.3+git2", "1.2.3", TYPE_DOTTED));
    assert!(!is_greater("1.2.3", "1.2.3+git2", TYPE_DOTTED));
}

#[test]
fn test_semantic_metadata_text_compare() {
    assert!(is_greater("1.2.3+zzz", "1.2.3+aaa", TYPE_DOTTED));
    assert!(!is_greater("1.2.3+aaa", "1.2.3+zzz", TYPE_DOTTED));
}

#[test]
fn test_semantic_tilde_metadata() {
    assert!(is_greater("1.2.3~rc2", "1.2.3", TYPE_DOTTED));
    assert!(is_greater("1.2.3~zzz", "1.2.3~aaa", TYPE_DOTTED));
}

#[test]
fn test_semantic_dash_metadata() {
    assert!(is_greater("1.2.3-abc", "1.2.3", TYPE_DOTTED));
}

#[test]
fn test_semantic_pre_release_vs_metadata_ordering() {
    assert!(is_greater("1.2.3+git2", "1.2.3-beta1", TYPE_DOTTED));
}

#[test]
fn test_semantic_pre_release_dash_vs_underscore() {
    assert!(!is_greater("1.2.3-rc1", "1.2.3", TYPE_DOTTED));
    assert!(!is_greater("1.2.3_rc1", "1.2.3", TYPE_DOTTED));
    assert_eq!(
        compare_dotted_semantic("1.2.3-rc1", "1.2.3_rc1"),
        Ordering::Equal
    );
}

#[test]
fn test_semantic_underscore_patch() {
    assert!(!is_greater("1.2.3_4", "1.2.3.4", TYPE_DOTTED));
    assert!(is_greater("1.2.3_5", "1.2.3_4", TYPE_DOTTED));
}

#[test]
fn test_semantic_underscore_pre_release() {
    assert!(!is_greater("1.2.3_beta1", "1.2.3", TYPE_DOTTED));
    assert!(is_greater("1.2.3", "1.2.3_beta1", TYPE_DOTTED));
}

#[test]
fn test_semantic_unparseable_as_dotted() {
    assert!(!is_greater("nightly-456", "nightly-123", TYPE_DOTTED));
    assert!(!is_greater("nightly-123", "nightly-456", TYPE_DOTTED));
}

#[test]
fn test_semantic_leading_zeros() {
    assert!(!is_greater("3.10.303.10", "3.010.0303.0010", TYPE_DOTTED));
}

// -- Rank-based pre-release comparison ---------------------------------

#[test]
fn test_semantic_same_rank_aliases_equal() {
    assert_eq!(
        compare_dotted_semantic("1.2.3-beta", "1.2.3-pre"),
        Ordering::Equal
    );
    assert_eq!(
        compare_dotted_semantic("1.2.3-pre", "1.2.3-preview"),
        Ordering::Equal
    );
}

#[test]
fn test_semantic_final_equals_no_pre_release() {
    assert_eq!(
        compare_dotted_semantic("1.2.3-final", "1.2.3"),
        Ordering::Equal
    );
    assert_eq!(
        compare_dotted_semantic("1.2.3-release", "1.2.3"),
        Ordering::Equal
    );
    assert!(!is_greater("1.2.3-final", "1.2.3", TYPE_DOTTED));
    assert!(!is_greater("1.2.3", "1.2.3-final", TYPE_DOTTED));
}

#[test]
fn test_semantic_post_vs_rc() {
    assert!(is_greater("1.2.3-post", "1.2.3", TYPE_DOTTED));
    assert!(is_greater("1.2.3", "1.2.3-rc1", TYPE_DOTTED));
    assert!(is_greater("1.2.3-post", "1.2.3-rc1", TYPE_DOTTED));
    assert!(!is_greater("1.2.3-rc1", "1.2.3-post", TYPE_DOTTED));
}

#[test]
fn test_semantic_alpha_vs_beta_ranked() {
    assert!(!is_greater("1.2.3-alpha", "1.2.3-beta", TYPE_DOTTED));
    assert!(is_greater("1.2.3-beta", "1.2.3-alpha", TYPE_DOTTED));
}

#[test]
fn test_semantic_unknown_keyword_is_metadata() {
    assert!(is_greater("1.2.3-custom", "1.2.3", TYPE_DOTTED));
}

#[test]
fn test_semantic_git2_as_metadata() {
    assert!(is_greater("3.1.4-git2", "3.1.4", TYPE_DOTTED));
    assert!(is_greater("3.1.4-git2", "3.1.4-alpha", TYPE_DOTTED));
}

// -- Complex formats --------------------------------------------------

#[test]
fn test_complex_full() {
    assert!(!is_greater("0.1.3.4-beta1+git2", "0.1.3.4", TYPE_DOTTED));
    assert!(is_greater(
        "0.1.3.4-beta1+git2",
        "0.1.3.4-beta1",
        TYPE_DOTTED
    ));
    assert!(is_greater("0.1.3.4", "0.1.3.4-beta1", TYPE_DOTTED));
    assert!(is_greater(
        "0.1.3.4+git2",
        "0.1.3.4-beta1+git2",
        TYPE_DOTTED
    ));
}

// -- Tie-breaks (pick_latest) ----------------------------------------

#[test]
fn test_pick_latest_dotted() {
    let v = [
        ("1.2.0", TYPE_DOTTED),
        ("2.0.0", TYPE_DOTTED),
        ("1.5.0", TYPE_DOTTED),
    ];
    assert_eq!(pick_latest(&v), Some("2.0.0"));
}

#[test]
fn test_pick_latest_prefer_more_segments() {
    let v = [("5.3", TYPE_DOTTED), ("5.3.0", TYPE_DOTTED)];
    assert_eq!(pick_latest(&v), Some("5.3.0"));
}

#[test]
fn test_pick_latest_same_segments_prefer_clean() {
    let v = [
        ("3.010.0303.0010", TYPE_DOTTED),
        ("3.10.303.10", TYPE_DOTTED),
    ];
    assert_eq!(pick_latest(&v), Some("3.10.303.10"));
}

// -- Date -------------------------------------------------------------

#[test]
fn test_compare_date_basic() {
    assert!(is_greater("2024-06-01", "2024-01-15", TYPE_DATE));
    assert!(!is_greater("2024-01-15", "2024-06-01", TYPE_DATE));
}

#[test]
fn test_compare_datetime() {
    assert!(is_greater(
        "2024-06-01 12:00:00",
        "2024-06-01 10:00:00",
        TYPE_DATE
    ));
    assert!(is_greater("2024-06-02", "2024-06-01 23:59:59", TYPE_DATE));
}

#[test]
fn test_compare_date_dot_separated() {
    assert!(is_greater("2026.04.20", "2025.12.31", TYPE_DATE));
    assert!(!is_greater("2025.12.31", "2026.04.20", TYPE_DATE));
    assert!(is_greater("2026.04.20", "2026.04.19", TYPE_DATE));
    assert!(!is_greater("2026.04.20", "2026.04.20", TYPE_DATE));
}

#[test]
fn test_compare_date_mixed_separators() {
    assert!(is_greater("2026-06-01", "2026.04.20", TYPE_DATE));
}

#[test]
fn test_validate_date_dot_separated() {
    assert!(validate_version("2026.04.20", TYPE_DATE).is_ok());
    assert!(validate_version("2025.01.01", TYPE_DATE).is_ok());
}

#[test]
fn test_compare_date_equal() {
    assert!(!is_greater("2024-01-15", "2024-01-15", TYPE_DATE));
}

#[test]
fn test_compare_date_fallback() {
    assert!(is_greater("zzz", "aaa", TYPE_DATE));
}

#[test]
fn test_pick_latest_date() {
    let v = [("2024-01-15", TYPE_DATE), ("2024-06-01", TYPE_DATE)];
    assert_eq!(pick_latest(&v), Some("2024-06-01"));
}

// -- Text -------------------------------------------------------------

#[test]
fn test_pick_latest_text() {
    let v = [("hello", TYPE_TEXT), ("world", TYPE_TEXT)];
    assert_eq!(pick_latest(&v), Some("world"));
}

#[test]
fn test_pick_latest_empty() {
    let v: [(&str, &str); 0] = [];
    assert_eq!(pick_latest(&v), None);
}

#[test]
fn test_pick_latest_mixed_type() {
    let v = [("2024-01-15", TYPE_DATE), ("1.2.3", TYPE_DOTTED)];
    assert!(pick_latest(&v).is_some());
}

// -- Default version type -------------------------------------------

#[test]
fn test_default_winget() {
    let params = TOMLTable::new();
    assert_eq!(
        default_version_type(&SourceKind::WinGet, &params),
        TYPE_DOTTED
    );
}

#[test]
fn test_default_fixed_link_no_extractor() {
    let params = TOMLTable::new();
    assert_eq!(
        default_version_type(&SourceKind::FixedLink, &params),
        TYPE_DATETIME
    );
}

#[test]
fn test_default_fixed_link_with_url_extractor() {
    let mut params = TOMLTable::new();
    params.insert(
        "version-in-url".to_string(),
        toml::Value::String(r"v(?P<version>[0-9.]+)".to_string()),
    );
    assert_eq!(
        default_version_type(&SourceKind::FixedLink, &params),
        TYPE_DOTTED
    );
}

#[test]
fn test_default_fixed_link_with_filename_extractor() {
    let mut params = TOMLTable::new();
    params.insert(
        "version-in-filename".to_string(),
        toml::Value::String(r"(?P<version>[0-9.]+)".to_string()),
    );
    assert_eq!(
        default_version_type(&SourceKind::FixedLink, &params),
        TYPE_DOTTED
    );
}

#[test]
fn test_default_github_release_is_dotted() {
    let params = TOMLTable::new();
    assert_eq!(
        default_version_type(&SourceKind::GitHubRelease, &params),
        TYPE_DOTTED
    );
}

// -- All same type ---------------------------------------------------

#[test]
fn test_all_same_type() {
    assert!(all_same_type(&[TYPE_DOTTED, TYPE_DOTTED]));
    assert!(!all_same_type(&[TYPE_DOTTED, TYPE_TEXT]));
    assert!(all_same_type(&[]));
    assert!(all_same_type(&[TYPE_TEXT]));
}
