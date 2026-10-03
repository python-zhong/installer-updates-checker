//! End-to-end tests for the check pipeline.
//!
//! Every frontend runs `Instance::check`, so these tests are the behaviour
//! contract for the CLI and the GUI alike. They use a local `echo` command as
//! the source, so no network is involved.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use instckr_core::check::{CheckEvent, CheckFilters, CheckOptions};
use instckr_core::instance::Instance;
use instckr_core::{CheckSummary, SourceKind};
use tokio::sync::mpsc;

/// A source that reports `1.2.3` immediately.
const FAST_REPO: &str = r#"
[[softwares]]
id = "test.app"
name = "Test App"

[[softwares.channels]]
name = "stable"

[softwares.channels.sources.external-command]
args = ["echo", "v1.2.3"]
version-regex = 'v(?P<version>[0-9.]+)'
"#;

/// The same repo, but the source explicitly declares a version type that the
/// reported value contradicts.
const BAD_VERSION_TYPE_REPO: &str = r#"
[[softwares]]
id = "test.app"
name = "Test App"

[[softwares.channels]]
name = "stable"

[softwares.channels.sources.external-command]
args = ["echo", "nightly-2"]
version-regex = '(?P<version>.+)'
version-type = "dotted"
"#;

/// A source that keeps running until the test cancels the run.
#[cfg(unix)]
const SLOW_REPO: &str = r#"
[[softwares]]
id = "test.app"
name = "Test App"

[[softwares.channels]]
name = "stable"

[softwares.channels.sources.external-command]
args = ["sh", "-c", "sleep 30; echo v1.2.3"]
version-regex = 'v(?P<version>[0-9.]+)'
"#;

/// An open repository whose sources are local commands, so a run is fast and
/// never touches the network.
fn temp_repo(tag: &str, config: &str) -> (Arc<Instance>, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "instckr-check-test-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("repo.toml"), config).unwrap();
    let instance = Instance::open(dir.clone()).unwrap();
    (instance, dir)
}

/// The stored version of the fixture's single source instance.
fn stored_version(instance: &Arc<Instance>) -> Option<String> {
    let (version, ..) = instance
        .software("test.app")
        .expect("fixture software")
        .channel("stable")
        .expect("fixture channel")
        .source(SourceKind::ExternalCommand)
        .expect("fixture source")
        .info()
        .unwrap();
    version
}

/// Run a full check the way a frontend does.
async fn run(instance: &Instance, cancel: Option<Arc<AtomicBool>>) -> CheckSummary {
    instance
        .check(CheckOptions {
            retry: 0,
            cancel,
            ..CheckOptions::default()
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn cancel_flag_stops_collection_instead_of_only_relabelling_summary() {
    // Baseline: an uncancelled run records the version the source reports.
    let (instance, dir) = temp_repo("uncancelled", FAST_REPO);
    let summary = run(&instance, None).await;
    assert_eq!(summary.success, 1);
    assert_eq!(summary.cancelled, 0);
    assert_eq!(stored_version(&instance), Some("1.2.3".to_string()));
    let _ = std::fs::remove_dir_all(&dir);

    // Same run with the flag already set: results must not be collected
    // (so nothing is written) and the run must not report a failure.
    let (instance, dir) = temp_repo("cancelled", FAST_REPO);
    let cancel = Arc::new(AtomicBool::new(true));
    let summary = run(&instance, Some(cancel)).await;
    assert_eq!(summary.failed, 0, "cancellation is not a failure");
    assert_eq!(summary.success, 0);
    assert_eq!(summary.cancelled, 1);
    assert_eq!(stored_version(&instance), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_contradicting_version_type_is_rejected_before_it_is_stored() {
    let (instance, dir) = temp_repo("gate", BAD_VERSION_TYPE_REPO);

    let summary = instance.check(CheckOptions::default()).await.unwrap();

    assert_eq!(summary.failed, 1);
    assert_eq!(summary.success, 0);
    assert_eq!(
        stored_version(&instance),
        None,
        "a rejected version must not reach the database, or the next `list` fails on it"
    );
    let error = summary.results[0].error.as_deref().unwrap_or_default();
    assert!(error.contains("nightly-2"), "{error}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn events_describe_the_run_in_order() {
    let (instance, dir) = temp_repo("events", FAST_REPO);

    let (tx, mut rx) = mpsc::unbounded_channel();
    let summary = instance
        .check(CheckOptions {
            events: Some(tx),
            ..CheckOptions::default()
        })
        .await
        .unwrap();
    assert_eq!(summary.success, 1);

    let mut statuses = Vec::new();
    let mut succeeded_versions = Vec::new();
    while let Ok(event) = rx.try_recv() {
        match event {
            CheckEvent::Begin { total } => {
                assert_eq!(total, 1);
                statuses.push("begin".to_string());
            }
            CheckEvent::Started { attempt, .. } => {
                assert_eq!(attempt, 0);
                statuses.push("started".to_string());
            }
            CheckEvent::Succeeded { version, .. } => {
                succeeded_versions.push(version);
                statuses.push("succeeded".to_string());
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
    assert_eq!(statuses, vec!["begin", "started", "succeeded"]);
    assert_eq!(succeeded_versions, vec!["1.2.3".to_string()]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn filters_select_and_skip_configured_items() {
    let (instance, dir) = temp_repo("filters", FAST_REPO);

    let excluded = instance
        .check(CheckOptions {
            filters: CheckFilters {
                exclude_ids: Some("test.app".into()),
                include_ids: None,
            },
            ..CheckOptions::default()
        })
        .await
        .unwrap();
    assert_eq!(excluded.total, 0);
    assert_eq!(excluded.success, 0);

    let included = instance
        .check(CheckOptions {
            filters: CheckFilters {
                exclude_ids: None,
                include_ids: Some("test.app:stable".into()),
            },
            ..CheckOptions::default()
        })
        .await
        .unwrap();
    assert_eq!(included.success, 1);

    let _ = std::fs::remove_dir_all(&dir);
}

/// Cancellation must also be noticed while the run is waiting for a slow source.
#[cfg(unix)]
#[tokio::test]
async fn cancellation_interrupts_a_running_check() {
    // Imported here rather than at the top of the file: this test only exists on
    // unix, so a file-level `Ordering` import is unused — and therefore an error
    // under CI's `-D warnings` — when the test target is built on Windows.
    use std::sync::atomic::Ordering;

    let (instance, dir) = temp_repo("interrupt", FAST_REPO);
    std::fs::write(instance.repo_file_path(), SLOW_REPO).unwrap();
    instance.reload().unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        flag.store(true, Ordering::SeqCst);
    });

    let started = std::time::Instant::now();
    let summary = run(&instance, Some(cancel)).await;
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "the run must stop soon after the cancel flag is set"
    );
    assert_eq!(summary.success, 0);
    assert_eq!(summary.cancelled, 1);
    let _ = std::fs::remove_dir_all(&dir);
}
