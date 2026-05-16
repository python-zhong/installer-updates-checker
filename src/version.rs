use std::cmp::Ordering;
use std::collections::HashMap;

use chrono::NaiveDateTime;

use crate::repo::SourceKind;

/// A raw TOML parameters table.
type TOMLTable = HashMap<String, toml::Value>;

/// The recognized version types a user can assign to a source.
pub const TYPE_TEXT: &str = "text";
pub const TYPE_DOTTED: &str = "dotted";
pub const TYPE_DATE: &str = "date";
pub const TYPE_DATETIME: &str = "datetime";

/// Return the default version type for a source kind, given its raw configuration parameters.
///
/// - `WinGet` → `"dotted"` (WinGet inherently returns dotted versions)
/// - `FixedLink` without `version-in-url` or `version-in-filename` → `"datetime"`
///   (falls back to `Last-Modified`/`Date` header timestamps)
/// - All others → `"text"`
pub fn default_version_type(kind: &SourceKind, params: &TOMLTable) -> &'static str {
    match kind {
        SourceKind::WinGet => TYPE_DOTTED,
        SourceKind::FixedLink => {
            if !params.contains_key("version-in-url") && !params.contains_key("version-in-filename")
            {
                TYPE_DATETIME
            } else {
                TYPE_DOTTED
            }
        }
        _ => TYPE_DOTTED,
    }
}

/// Check whether all given version types are the same.
pub fn all_same_type(types: &[&str]) -> bool {
    types
        .first()
        .is_none_or(|first| types.iter().all(|t| t == first))
}

/// Semantic "greater than" — respects the version format grammar:
///
/// ```text
/// <major>['.'<minor>['.'<micro>[<'.'/'_'><patch>]]]
///        [['_'/'-']<releaselevel>['.']<serial_number>]
///        ['+'/'-'/'~'][<metadata>]
/// ```
///
/// Ordering rules (lowest to highest):
///
/// 1. Numeric segments (positional, zero-padded).
/// 2. With pre-release < without pre-release.
/// 3. If both have pre-release, compare release-level text, then serial.
/// 4. Without metadata < with metadata.
/// 5. If both have metadata, compare metadata as text.
pub fn is_greater(a: &str, b: &str, version_type: &str) -> bool {
    match version_type {
        TYPE_DOTTED => compare_dotted_semantic(a, b).is_gt(),
        TYPE_DATE | TYPE_DATETIME => compare_date(a, b).is_gt(),
        _ => a > b,
    }
}

/// Pick the "latest" value from a list of (version, version_type) pairs.
/// When versions are semantically equal this applies tie-breaks:
///
/// 1. Prefer more segments (e.g. `"5.3.0" > "5.3"`).
/// 2. Prefer shorter text / no leading zeros
///    (e.g. `"3.10.303.10" > "3.010.0303.0010"`).
pub fn pick_latest<'a>(versions: &[(&'a str, &str)]) -> Option<&'a str> {
    versions
        .iter()
        .copied()
        .max_by(|(a, ta), (b, tb)| compare_pair_for_pick(a, ta, b, tb))
        .map(|(v, _)| v)
}

fn compare_pair_for_pick(a: &str, ta: &str, b: &str, tb: &str) -> Ordering {
    if ta != tb {
        return a.cmp(b);
    }
    match ta {
        TYPE_DOTTED => compare_dotted_display(a, b),
        TYPE_DATE | TYPE_DATETIME => compare_date(a, b),
        _ => a.cmp(b),
    }
}

// ── DottedVersion ───────────────────────────────────────────────────────

struct DottedVersion<'a> {
    segments: Vec<u32>,
    pre_release: Option<&'a str>,
    serial: Option<u32>,
    metadata: Option<&'a str>,
    display: &'a str,
}

/// Map pre-release text to a numeric rank for comparison.
///
/// Built-in ranks (gaps allow callers to insert custom levels):
///    0: dev / nightly / snapshot
///   10: a / alpha
///   20: b / beta / pre / preview / p
///   30: rc / candidate
///   40: (final / release = no pre-release)
///   50: post / patch
///
/// Returns `None` for "final"/"release" (equivalent to no pre-release).
fn pre_release_rank(s: &str) -> Option<u32> {
    let lower = s.to_lowercase();
    if lower == "final" || lower == "release" {
        return None;
    }
    if lower.starts_with("dev")
        || lower.starts_with("nightly")
        || lower.starts_with("snapshot")
        || lower.starts_with("test")
    {
        return Some(0);
    }
    if lower == "a" || lower.starts_with("alpha") {
        return Some(10);
    }
    if lower == "b" || lower.starts_with("beta") || lower.starts_with("pre") || lower == "p" {
        return Some(20);
    }
    if lower.starts_with("rc") || lower.starts_with("candidate") {
        return Some(30);
    }
    if lower.starts_with("post") || lower.starts_with("patch") {
        return Some(50);
    }
    None
}

/// Check whether `s` starts with a known pre-release keyword.
fn is_release_keyword(s: &str) -> bool {
    pre_release_rank(s).is_some() || {
        let lower = s.to_lowercase();
        lower == "final" || lower == "release"
    }
}

/// Extract (pre_release_text, optional_serial) from the raw pre-release string.
///
/// Serial can appear in two forms:
///   - Dot-separated: `"rc.1"` → `("rc", Some(1))`
///   - Trailing digits: `"rc1"`  → `("rc", Some(1))`
fn parse_pr_with_serial(s: &str) -> (&str, Option<u32>) {
    // 1. Dot-separated serial (e.g. "rc.1" -> ("rc", Some(1)))
    if let Some(dot_pos) = s.rfind('.')
        && let Ok(n) = s[dot_pos + 1..].parse::<u32>()
    {
        return (&s[..dot_pos], Some(n));
    }
    // 2. Trailing-digit serial (e.g. "rc1" -> ("rc", Some(1)))
    let alpha_end = s
        .bytes()
        .position(|b| !b.is_ascii_alphabetic())
        .unwrap_or(s.len());
    if alpha_end > 0
        && alpha_end < s.len()
        && let Ok(n) = s[alpha_end..].parse::<u32>()
    {
        return (&s[..alpha_end], Some(n));
    }
    (s, None)
}

impl<'a> DottedVersion<'a> {
    /// Parse a version string.
    ///
    /// Grammar (numeric core):
    /// ```text
    /// core = <major> [ '.' <minor> [ '.' <micro> [ ('.' | '_') <patch> ] ] ]
    /// ```
    ///
    /// After the core, in order:
    /// - Pre-release: `('_' | '-') <releaselevel> ['.' <serial>]`
    /// - Metadata:    `('+' | '-' | '~') <text>`
    ///
    /// When `-` is ambiguous (pre-release vs metadata separator), a
    /// keyword heuristic decides: if the following content starts with a
    /// known release-level keyword it is treated as pre-release; otherwise
    /// as metadata.
    fn parse(s: &'a str) -> Option<Self> {
        // version-regex is expected to have already stripped any v/V prefix.
        if !s.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }

        // ---- 1. Locate end of numeric core ------------------------------
        let bytes = s.as_bytes();
        let mut core_end = (0..bytes.len())
            .find(|&i| !bytes[i].is_ascii_digit() && bytes[i] != b'.' && bytes[i] != b'_')
            .unwrap_or(bytes.len());

        // When '_' sits between numeric core and a non-digit pre-release keyword
        // (e.g. "1.2.3_rc1"), it acts as a pre-release separator, not a segment
        // separator. Back up to exclude it from the core.
        if core_end < bytes.len()
            && core_end > 0
            && bytes[core_end - 1] == b'_'
            && !bytes[core_end].is_ascii_digit()
        {
            core_end -= 1;
        }

        let core_str = &s[..core_end];

        // ---- 2. Split core into numeric segments ------------------------
        let segments: Vec<u32> = core_str
            .split(['.', '_'])
            .map(|part| part.parse::<u32>().ok())
            .collect::<Option<_>>()?;

        if segments.is_empty() {
            return None;
        }

        // ---- 3. Parse tail: pre-release then metadata -------------------
        let tail = &s[core_end..];
        let mut pre_release: Option<&str> = None;
        let mut serial: Option<u32> = None;
        let mut metadata: Option<&str> = None;

        if !tail.is_empty() {
            let t = tail.as_bytes();

            if t[0] == b'_' || t[0] == b'-' {
                let content = &tail[1..];
                // '-' is ambiguous: check keyword heuristic
                if t[0] == b'-' && !is_release_keyword(content) {
                    metadata = Some(content);
                } else {
                    // Scan to end of pre-release block.
                    let pr_end = (1..t.len())
                        .find(|&i| t[i] == b'+' || t[i] == b'~' || (t[i] == b'-' && i > 1))
                        .unwrap_or(tail.len());

                    let pr_raw = &tail[1..pr_end];
                    let (pr_text, parsed_serial) = parse_pr_with_serial(pr_raw);
                    pre_release = Some(pr_text);
                    serial = parsed_serial;

                    // Metadata after pre-release
                    let after_pr = &tail[pr_end..];
                    if !after_pr.is_empty() {
                        metadata = Some(&after_pr[1..]);
                    }
                }
            } else if t[0] == b'+' || t[0] == b'~' {
                metadata = Some(&tail[1..]);
            }
        }

        Some(DottedVersion {
            segments,
            pre_release,
            serial,
            metadata,
            display: core_str,
        })
    }
}

// ── Comparison helpers ──────────────────────────────────────────────────

/// Semantic dotted-version comparison.
fn compare_dotted_semantic(a: &str, b: &str) -> Ordering {
    let da = DottedVersion::parse(a);
    let db = DottedVersion::parse(b);

    match (da, db) {
        (Some(x), Some(y)) => dotted_semantic_core(&x, &y),
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        (None, None) => Ordering::Equal,
    }
}

/// Display-oriented comparison — semantic first, then tie-breaks.
fn compare_dotted_display(a: &str, b: &str) -> Ordering {
    let da = DottedVersion::parse(a);
    let db = DottedVersion::parse(b);

    let (va, vb) = match (da, db) {
        (Some(x), Some(y)) => (x, y),
        (Some(_), None) => return Ordering::Greater,
        (None, Some(_)) => return Ordering::Less,
        (None, None) => return Ordering::Equal,
    };

    let sem = dotted_semantic_core(&va, &vb);
    if sem != Ordering::Equal {
        return sem;
    }

    match va.segments.len().cmp(&vb.segments.len()) {
        Ordering::Equal => va.display.len().cmp(&vb.display.len()).reverse(),
        other => other,
    }
}

/// Reusable semantic comparison of two parsed `DottedVersion`s.
fn dotted_semantic_core(va: &DottedVersion, vb: &DottedVersion) -> Ordering {
    let max_len = va.segments.len().max(vb.segments.len());
    for i in 0..max_len {
        let sa = va.segments.get(i).copied().unwrap_or(0);
        let sb = vb.segments.get(i).copied().unwrap_or(0);
        match sa.cmp(&sb) {
            Ordering::Equal => continue,
            non_eq => return non_eq,
        }
    }

    // 2. Pre-release — compare by effective rank.
    //    Ranks below 40 are pre-release, above 40 post-release, 40 = none.
    match effective_rank(va.pre_release).cmp(&effective_rank(vb.pre_release)) {
        Ordering::Equal => {
            // Same rank — serial comparison when both have the same pre-release text
            match (va.serial, vb.serial) {
                (Some(sa), Some(sb)) => {
                    let c = sa.cmp(&sb);
                    if c != Ordering::Equal {
                        return c;
                    }
                }
                (Some(_), None) => return Ordering::Greater,
                (None, Some(_)) => return Ordering::Less,
                (None, None) => {}
            }
        }
        non_eq => return non_eq,
    }

    // 3. Metadata: without < with, then text compare
    match (va.metadata, vb.metadata) {
        (None, Some(_)) => return Ordering::Less,
        (Some(_), None) => return Ordering::Greater,
        (Some(ma), Some(mb)) => {
            let c = ma.cmp(mb);
            if c != Ordering::Equal {
                return c;
            }
        }
        (None, None) => {}
    }

    Ordering::Equal
}

/// Map an optional pre-release tag to its numeric rank.
/// `None` (no tag) and "final"/"release" are all rank 40.
fn effective_rank(pr: Option<&str>) -> u32 {
    match pr {
        None => 40,
        Some(s) => pre_release_rank(s).unwrap_or(40),
    }
}

/// Compare two strings as dates (YYYY-MM-DD or YYYY-MM-DD HH:MM:SS).
fn compare_date(a: &str, b: &str) -> Ordering {
    let parse = |s: &str| -> Option<NaiveDateTime> {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
            .ok()
            .or_else(|| {
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .ok()
                    .map(|d| d.and_hms_opt(0, 0, 0).unwrap())
            })
            .or_else(|| {
                chrono::NaiveDate::parse_from_str(s, "%Y.%m.%d")
                    .ok()
                    .map(|d| d.and_hms_opt(0, 0, 0).unwrap())
            })
    };
    match (parse(a), parse(b)) {
        (Some(da), Some(db)) => da.cmp(&db),
        _ => a.cmp(b),
    }
}

/// Validate that a version string is parseable under the given version type.
/// Returns an error if the string cannot be parsed according to the declared type.
pub fn validate_version(version: &str, version_type: &str) -> Result<(), String> {
    match version_type {
        TYPE_DOTTED if DottedVersion::parse(version).is_none() => {
            return Err(format!(
                "cannot parse '{version}' as dotted version (version-type = \"dotted\")"
            ));
        }
        TYPE_DATE | TYPE_DATETIME => {
            let is_date = NaiveDateTime::parse_from_str(version, "%Y-%m-%d %H:%M:%S").is_ok()
                || chrono::NaiveDate::parse_from_str(version, "%Y-%m-%d").is_ok()
                || chrono::NaiveDate::parse_from_str(version, "%Y.%m.%d").is_ok();
            if !is_date {
                return Err(format!(
                    "cannot parse '{version}' as date/datetime (version-type = \"{version_type}\")"
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

// ── Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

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
        // "-rc1" should parse as ("rc", serial=1), not ("rc1", None)
        assert!(is_greater("1.2.3-rc1", "1.2.3-rc", TYPE_DOTTED));
        assert!(!is_greater("1.2.3-rc", "1.2.3-rc2", TYPE_DOTTED));
    }

    #[test]
    fn test_semantic_pre_release_serial() {
        // Trailing-digit serial: "beta2" → ("beta", 2) > ("beta", 1)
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
        // 'abc' is not a known release keyword → metadata
        assert!(is_greater("1.2.3-abc", "1.2.3", TYPE_DOTTED));
    }

    #[test]
    fn test_semantic_pre_release_vs_metadata_ordering() {
        // 1.2.3+git2 (no pre-release, has metadata) > 1.2.3-beta1 (pre-release)
        assert!(is_greater("1.2.3+git2", "1.2.3-beta1", TYPE_DOTTED));
    }

    #[test]
    fn test_semantic_pre_release_dash_vs_underscore() {
        assert!(!is_greater("1.2.3-rc1", "1.2.3", TYPE_DOTTED));
        assert!(!is_greater("1.2.3_rc1", "1.2.3", TYPE_DOTTED));
        // Same release level, different separator → equal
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
        // Both strings don't start with a digit — unparseable as dotted, so equal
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
        // Same rank (20) — text comparison skipped, caller uses last_check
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
        // post(50) > none(40) > rc(30)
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
        // "custom" is not a known keyword → treated as metadata
        assert!(is_greater("1.2.3-custom", "1.2.3", TYPE_DOTTED));
    }

    #[test]
    fn test_semantic_git2_as_metadata() {
        // "git2" is not a recognized release keyword → "-git2" is metadata
        assert!(is_greater("3.1.4-git2", "3.1.4", TYPE_DOTTED));
        assert!(is_greater("3.1.4-git2", "3.1.4-alpha", TYPE_DOTTED));
    }

    // -- Complex formats --------------------------------------------------

    #[test]
    fn test_complex_full() {
        // 0.1.3.4-beta1+git2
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
}
