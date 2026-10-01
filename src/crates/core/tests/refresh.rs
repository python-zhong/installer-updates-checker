//! Tests for acknowledging checked versions into `local.db`.
//!
//! No network is involved: a refresh only reads `current.db` and writes
//! `local.db`.

use instckr_core::check::CheckFilters;
use instckr_core::refresh::RefreshOutcome;
use instckr_core::{Runtime, SourceKind, perform_refresh};

const CONFIG: &str = r#"
[[softwares]]
id = "test.app"
name = "Test App"

[[softwares.channels]]
name = "stable"

[softwares.channels.sources.github-release]
repo = "owner/repo"
"#;

fn temp_runtime(tag: &str) -> (Runtime, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "instckr-refresh-test-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let runtime = Runtime::new(Some(dir.clone()));
    runtime.create_data_dir().unwrap();
    std::fs::write(runtime.repo_file_path(), CONFIG).unwrap();
    (runtime, dir)
}

/// Seed `current.db` (and optionally `local.db`) for one entry, run `refresh`
/// and report what `local.db` holds afterwards.
async fn refresh_and_read_local(
    current_version: Option<&str>,
    local_version: Option<&str>,
) -> (Option<String>, Option<String>) {
    let (runtime, dir) = temp_runtime("entry");
    let config = runtime.load_config().await.unwrap();
    let sw = &config.softwares[0];
    let channel = &sw.channels[0];
    let source_kind = SourceKind::GitHubRelease;

    let current_db = runtime.load_database("current.db").unwrap();
    if let Some(version) = current_version {
        current_db
            .update_info(
                sw,
                channel,
                &source_kind,
                version,
                "2024-01-01 00:00:00",
                Some("https://example.com/app.exe"),
            )
            .unwrap();
    }
    let local_db = runtime.load_database("local.db").unwrap();
    if let Some(version) = local_version {
        local_db
            .update_info(
                sw,
                channel,
                &source_kind,
                version,
                "2023-01-01 00:00:00",
                None,
            )
            .unwrap();
    }

    let summary = perform_refresh(&runtime, &config, &CheckFilters::default()).unwrap();
    assert!(!summary.entries.is_empty() || current_version.is_none());

    let info = local_db.fetch_info(sw, channel, &source_kind).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (
        info.as_ref().map(|i| i.version_info.clone()),
        info.and_then(|i| i.download_urls),
    )
}

#[tokio::test]
async fn accepts_downgrade_and_keeps_download_urls() {
    let (version, urls) = refresh_and_read_local(Some("1.0.0"), Some("2.0.0")).await;
    assert_eq!(
        version.as_deref(),
        Some("1.0.0"),
        "a version that moved backwards must still update the baseline"
    );
    assert_eq!(urls.as_deref(), Some("https://example.com/app.exe"));
}

#[tokio::test]
async fn accepts_equal_version() {
    let (version, urls) = refresh_and_read_local(Some("1.0.0"), Some("1.0.0")).await;
    assert_eq!(version.as_deref(), Some("1.0.0"));
    assert_eq!(urls.as_deref(), Some("https://example.com/app.exe"));
}

#[tokio::test]
async fn skips_entries_without_a_current_version() {
    let (version, urls) = refresh_and_read_local(None, Some("1.0.0")).await;
    assert_eq!(
        version.as_deref(),
        Some("1.0.0"),
        "an unchecked entry must not be touched"
    );
    assert_eq!(urls, None);
}

#[tokio::test]
async fn outcomes_classify_each_entry() {
    let (runtime, dir) = temp_runtime("outcomes");
    let config = runtime.load_config().await.unwrap();
    let sw = &config.softwares[0];
    let channel = &sw.channels[0];
    let source_kind = SourceKind::GitHubRelease;

    runtime
        .load_database("current.db")
        .unwrap()
        .update_info(
            sw,
            channel,
            &source_kind,
            "2.0.0",
            "2024-01-01 00:00:00",
            None,
        )
        .unwrap();

    // First acknowledgement: no baseline existed.
    let first = perform_refresh(&runtime, &config, &CheckFilters::default()).unwrap();
    assert_eq!(first.initialized(), 1);
    assert_eq!(first.updated(), 0);
    assert_eq!(first.unchanged(), 0);
    assert_eq!(first.entries[0].outcome, RefreshOutcome::Initialized);

    // Second run: the baseline already equals the checked version.
    let second = perform_refresh(&runtime, &config, &CheckFilters::default()).unwrap();
    assert_eq!(second.updated(), 0);
    assert_eq!(second.initialized(), 0);
    assert_eq!(second.unchanged(), 1);

    let _ = std::fs::remove_dir_all(&dir);
}
