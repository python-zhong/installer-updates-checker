//! End-to-end tests for the check pipeline.
//!
//! Every frontend runs `instckr_core::perform_check`, so these tests are the
//! behaviour contract for the CLI and the GUI alike. They use a local `echo`
//! command as the source, so no network is involved.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use instckr_core::check::{CheckEvent, CheckFilters, CheckOptions};
use instckr_core::{Runtime, Software, perform_check};
use tokio::sync::mpsc;

/// A runtime whose only source is a local `echo`, so a check run is fast and
/// never touches the network.
fn temp_repo(tag: &str) -> (Runtime, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "instckr-check-test-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let runtime = Runtime::new(Some(dir.clone()));
    runtime.create_data_dir().unwrap();
    std::fs::write(
        runtime.repo_file_path(),
        r#"
[[softwares]]
id = "test.app"
name = "Test App"

[[softwares.channels]]
name = "stable"

[softwares.channels.sources.external-command]
args = ["echo", "v1.2.3"]
version-regex = 'v(?P<version>[0-9.]+)'
"#,
    )
    .unwrap();
    (runtime, dir)
}

/// The same repo, but the source explicitly declares a version type that the
/// reported value contradicts.
fn temp_repo_with_bad_version_type(tag: &str) -> (Runtime, std::path::PathBuf) {
    let (runtime, dir) = temp_repo(tag);
    std::fs::write(
        runtime.repo_file_path(),
        r#"
[[softwares]]
id = "test.app"
name = "Test App"

[[softwares.channels]]
name = "stable"

[softwares.channels.sources.external-command]
args = ["echo", "nightly-2"]
version-regex = '(?P<version>.+)'
version-type = "dotted"
"#,
    )
    .unwrap();
    (runtime, dir)
}

fn test_software() -> Software {
    Software {
        id: "test.app".into(),
        name: String::new(),
        description: None,
        channels: vec![],
        source_configs: Default::default(),
    }
}

fn stored_version(runtime: &Runtime) -> Option<String> {
    let db = runtime.load_database("current.db").unwrap();
    let channel = instckr_core::Channel {
        name: "stable".into(),
        description: None,
        sources: Default::default(),
    };
    db.fetch_info(
        &test_software(),
        &channel,
        &instckr_core::SourceKind::ExternalCommand,
    )
    .unwrap()
    .map(|info| info.version_info)
}

async fn run(runtime: &Runtime, cancel: Option<Arc<AtomicBool>>) -> instckr_core::CheckSummary {
    let config = runtime.load_config().await.unwrap();
    perform_check(
        runtime,
        &config,
        CheckOptions {
            retry: 0,
            cancel,
            ..CheckOptions::default()
        },
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn cancel_flag_stops_collection_instead_of_only_relabelling_summary() {
    // Baseline: an uncancelled run records the version the source reports.
    let (runtime, dir) = temp_repo("uncancelled");
    let summary = run(&runtime, None).await;
    assert_eq!(summary.success, 1);
    assert_eq!(summary.cancelled, 0);
    assert_eq!(stored_version(&runtime), Some("1.2.3".to_string()));
    let _ = std::fs::remove_dir_all(&dir);

    // Same run with the flag already set: results must not be collected
    // (so nothing is written) and the run must not report a failure.
    let (runtime, dir) = temp_repo("cancelled");
    let cancel = Arc::new(AtomicBool::new(true));
    let summary = run(&runtime, Some(cancel)).await;
    assert_eq!(summary.failed, 0, "cancellation is not a failure");
    assert_eq!(summary.success, 0);
    assert_eq!(summary.cancelled, 1);
    assert_eq!(stored_version(&runtime), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_contradicting_version_type_is_rejected_before_it_is_stored() {
    let (runtime, dir) = temp_repo_with_bad_version_type("gate");
    let config = runtime.load_config().await.unwrap();

    let summary = perform_check(&runtime, &config, CheckOptions::default())
        .await
        .unwrap();

    assert_eq!(summary.failed, 1);
    assert_eq!(summary.success, 0);
    assert_eq!(
        stored_version(&runtime),
        None,
        "a rejected version must not reach the database, or the next `list` fails on it"
    );
    let error = summary.results[0].error.as_deref().unwrap_or_default();
    assert!(error.contains("nightly-2"), "{error}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn events_describe_the_run_in_order() {
    let (runtime, dir) = temp_repo("events");
    let config = runtime.load_config().await.unwrap();

    let (tx, mut rx) = mpsc::unbounded_channel();
    let summary = perform_check(
        &runtime,
        &config,
        CheckOptions {
            events: Some(tx),
            ..CheckOptions::default()
        },
    )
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
    let (runtime, dir) = temp_repo("filters");
    let config = runtime.load_config().await.unwrap();

    let excluded = perform_check(
        &runtime,
        &config,
        CheckOptions {
            filters: CheckFilters {
                exclude_ids: Some("test.app".into()),
                include_ids: None,
            },
            ..CheckOptions::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(excluded.total, 0);
    assert_eq!(excluded.success, 0);

    let included = perform_check(
        &runtime,
        &config,
        CheckOptions {
            filters: CheckFilters {
                exclude_ids: None,
                include_ids: Some("test.app:stable".into()),
            },
            ..CheckOptions::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(included.success, 1);

    let _ = std::fs::remove_dir_all(&dir);
}

/// Cancellation must also be noticed while the run is waiting for a slow source.
#[cfg(unix)]
#[tokio::test]
async fn cancellation_interrupts_a_running_check() {
    let (runtime, dir) = temp_repo("interrupt");
    std::fs::write(
        runtime.repo_file_path(),
        r#"
[[softwares]]
id = "test.app"
name = "Test App"

[[softwares.channels]]
name = "stable"

[softwares.channels.sources.external-command]
args = ["sh", "-c", "sleep 30; echo v1.2.3"]
version-regex = 'v(?P<version>[0-9.]+)'
"#,
    )
    .unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        flag.store(true, Ordering::SeqCst);
    });

    let started = std::time::Instant::now();
    let summary = run(&runtime, Some(cancel)).await;
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "the run must stop soon after the cancel flag is set"
    );
    assert_eq!(summary.success, 0);
    assert_eq!(summary.cancelled, 1);
    let _ = std::fs::remove_dir_all(&dir);
}
