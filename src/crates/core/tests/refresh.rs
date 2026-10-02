//! Tests for acknowledging checked versions into `local.db`.
//!
//! No network is involved: a refresh only reads `current.db` and writes
//! `local.db`. The databases are seeded (and read back) through a plain
//! `RepoPaths`, which is how a test gets at rows without running a check; the
//! operation under test is `Instance::refresh`, the path both frontends use.

use std::path::PathBuf;
use std::sync::Arc;

use instckr_core::check::CheckFilters;
use instckr_core::instance::Instance;
use instckr_core::refresh::RefreshOutcome;
use instckr_core::{Channel, RepoPaths, Software, SourceKind};

const CONFIG: &str = r#"
[[softwares]]
id = "test.app"
name = "Test App"

[[softwares.channels]]
name = "stable"

[softwares.channels.sources.github-release]
repo = "owner/repo"
"#;

/// A repository directory with `repo.toml`, plus the paths for seeding and
/// reading the databases directly.
fn fixture(tag: &str) -> (PathBuf, RepoPaths) {
    let dir = std::env::temp_dir().join(format!(
        "instckr-refresh-test-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let paths = RepoPaths::new(dir.clone());
    paths.create_data_dir().unwrap();
    std::fs::write(paths.repo_file_path(), CONFIG).unwrap();
    (dir, paths)
}

/// The fixture's configured software and channel, as plain configuration data.
fn fixture_parts() -> (Software, Channel, SourceKind) {
    let config = instckr_core::parse_config(CONFIG).unwrap();
    let software = (*config.softwares[0]).clone();
    let channel = (*software.channels[0]).clone();
    (software, channel, SourceKind::GitHubRelease)
}

/// Seed `current.db` (and optionally `local.db`) for one entry, run `refresh`
/// through the instance, and report what `local.db` holds afterwards.
fn refresh_and_read_local(
    current_version: Option<&str>,
    local_version: Option<&str>,
) -> (Option<String>, Option<String>) {
    let (dir, paths) = fixture("entry");
    let (software, channel, source_kind) = fixture_parts();

    let current_db = paths.load_database("current.db").unwrap();
    if let Some(version) = current_version {
        current_db
            .update_info(
                &software,
                &channel,
                &source_kind,
                version,
                "2024-01-01 00:00:00",
                Some("https://example.com/app.exe"),
            )
            .unwrap();
    }
    let local_db = paths.load_database("local.db").unwrap();
    if let Some(version) = local_version {
        local_db
            .update_info(
                &software,
                &channel,
                &source_kind,
                version,
                "2023-01-01 00:00:00",
                None,
            )
            .unwrap();
    }

    let instance = Instance::open(dir.clone()).unwrap();
    let summary = instance.refresh(&CheckFilters::default()).unwrap();
    assert!(!summary.entries.is_empty() || current_version.is_none());

    let info = local_db
        .fetch_info(&software, &channel, &source_kind)
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (
        info.as_ref().map(|i| i.version_info.clone()),
        info.and_then(|i| i.download_urls),
    )
}

#[test]
fn accepts_downgrade_and_keeps_download_urls() {
    let (version, urls) = refresh_and_read_local(Some("1.0.0"), Some("2.0.0"));
    assert_eq!(
        version.as_deref(),
        Some("1.0.0"),
        "a version that moved backwards must still update the baseline"
    );
    assert_eq!(urls.as_deref(), Some("https://example.com/app.exe"));
}

#[test]
fn accepts_equal_version() {
    let (version, urls) = refresh_and_read_local(Some("1.0.0"), Some("1.0.0"));
    assert_eq!(version.as_deref(), Some("1.0.0"));
    assert_eq!(urls.as_deref(), Some("https://example.com/app.exe"));
}

#[test]
fn skips_entries_without_a_current_version() {
    let (version, urls) = refresh_and_read_local(None, Some("1.0.0"));
    assert_eq!(
        version.as_deref(),
        Some("1.0.0"),
        "an unchecked entry must not be touched"
    );
    assert_eq!(urls, None);
}

#[test]
fn outcomes_classify_each_entry() {
    let (dir, paths) = fixture("outcomes");
    let (software, channel, source_kind) = fixture_parts();

    paths
        .load_database("current.db")
        .unwrap()
        .update_info(
            &software,
            &channel,
            &source_kind,
            "2.0.0",
            "2024-01-01 00:00:00",
            None,
        )
        .unwrap();

    let instance = Instance::open(dir.clone()).unwrap();

    // First acknowledgement: no baseline existed.
    let first = instance.refresh(&CheckFilters::default()).unwrap();
    assert_eq!(first.initialized(), 1);
    assert_eq!(first.updated(), 0);
    assert_eq!(first.unchanged(), 0);
    assert_eq!(first.entries[0].outcome, RefreshOutcome::Initialized);

    // Second run: the baseline already equals the checked version.
    let second = instance.refresh(&CheckFilters::default()).unwrap();
    assert_eq!(second.updated(), 0);
    assert_eq!(second.initialized(), 0);
    assert_eq!(second.unchanged(), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

/// A refresh drops rows for software that is no longer configured, so a removed
/// software cannot keep a phantom baseline alive.
#[test]
fn prunes_rows_of_removed_software() {
    let (dir, paths) = fixture("prune");
    let (_, channel, source_kind) = fixture_parts();

    let ghost = Software {
        id: "ghost.app".into(),
        name: "Ghost".into(),
        description: None,
        channels: vec![],
        source_configs: Default::default(),
    };
    let local_db = paths.load_database("local.db").unwrap();
    local_db
        .update_info(
            &ghost,
            &channel,
            &source_kind,
            "9.9.9",
            "2020-01-01 00:00:00",
            None,
        )
        .unwrap();
    assert!(
        local_db
            .fetch_info(&ghost, &channel, &source_kind)
            .unwrap()
            .is_some()
    );

    let instance = Instance::open(dir.clone()).unwrap();
    instance.refresh(&CheckFilters::default()).unwrap();

    assert!(
        local_db
            .fetch_info(&ghost, &channel, &source_kind)
            .unwrap()
            .is_none(),
        "the phantom baseline must be pruned"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The per-instance entry point acknowledges exactly one source.
#[test]
fn a_source_handle_refreshes_only_itself() {
    let (dir, paths) = fixture("source-handle");
    let (software, channel, source_kind) = fixture_parts();

    paths
        .load_database("current.db")
        .unwrap()
        .update_info(
            &software,
            &channel,
            &source_kind,
            "3.1.4",
            "2024-05-06 07:08:09",
            Some("https://example.com/app.exe"),
        )
        .unwrap();

    let instance: Arc<Instance> = Instance::open(dir.clone()).unwrap();
    let source = instance
        .software("test.app")
        .expect("fixture software")
        .channel("stable")
        .expect("fixture channel")
        .source(source_kind)
        .expect("fixture source");

    let entry = source.refresh().unwrap().expect("an acknowledgement");
    assert_eq!(entry.version, "3.1.4");
    assert_eq!(entry.previous_version, None);
    assert_eq!(entry.outcome, RefreshOutcome::Initialized);

    // A second acknowledgement is still reported, as "unchanged": the write is
    // unconditional, the classification is what carries the meaning.
    let again = source.refresh().unwrap().expect("an acknowledgement");
    assert_eq!(again.outcome, RefreshOutcome::Unchanged);
    assert_eq!(again.previous_version.as_deref(), Some("3.1.4"));

    let _ = std::fs::remove_dir_all(&dir);
}
