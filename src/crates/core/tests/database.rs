//! Tests for the SQLite storage layer, in particular the transactional
//! batch write used by check runs.

use instckr_core::database::VersionUpdate;
use instckr_core::{SoftwareInfoDB, SourceKind};

fn temp_db(tag: &str) -> (SoftwareInfoDB, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!(
        "instckr-test-{tag}-{}-{}.db",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_file(&path);
    let db = SoftwareInfoDB::new(path.clone()).expect("open temp db");
    db.create_tables().expect("create tables");
    (db, path)
}

fn update(sw_id: &str, channel: &str, version: &str) -> VersionUpdate {
    VersionUpdate {
        sw_id: sw_id.to_string(),
        sw_name: sw_id.to_string(),
        channel: channel.to_string(),
        source: SourceKind::GitHubRelease,
        version_info: version.to_string(),
        last_check: "2024-06-01 00:00:00".to_string(),
        download_urls: None,
    }
}

#[test]
fn apply_updates_inserts_rows_and_is_queryable() {
    let (mut db, path) = temp_db("batch-insert");

    db.apply_updates(&[
        update("a", "stable", "1.0.0"),
        update("b", "stable", "2.0.0"),
    ])
    .expect("batch insert");

    let sw = instckr_core::Software {
        id: "a".to_string(),
        name: "a".to_string(),
        description: None,
        channels: vec![],
        source_configs: Default::default(),
    };
    let ch = instckr_core::Channel {
        name: "stable".to_string(),
        description: None,
        sources: Default::default(),
    };
    let info = db
        .fetch_info(&sw, &ch, &SourceKind::GitHubRelease)
        .expect("fetch")
        .expect("row present");
    assert_eq!(info.version_info, "1.0.0");
    assert_eq!(info.last_check, "2024-06-01 00:00:00");

    let _ = std::fs::remove_file(path);
}

#[test]
fn apply_updates_upserts_on_conflict() {
    let (mut db, path) = temp_db("batch-upsert");

    db.apply_updates(&[update("a", "stable", "1.0.0")]).unwrap();
    db.apply_updates(&[update("a", "stable", "2.0.0")]).unwrap();

    let sw = instckr_core::Software {
        id: "a".to_string(),
        name: "a".to_string(),
        description: None,
        channels: vec![],
        source_configs: Default::default(),
    };
    let ch = instckr_core::Channel {
        name: "stable".to_string(),
        description: None,
        sources: Default::default(),
    };
    let info = db
        .fetch_info(&sw, &ch, &SourceKind::GitHubRelease)
        .unwrap()
        .unwrap();
    assert_eq!(info.version_info, "2.0.0");

    let _ = std::fs::remove_file(path);
}

#[test]
fn apply_updates_accepts_empty_batch() {
    let (mut db, path) = temp_db("batch-empty");
    db.apply_updates(&[]).expect("empty batch is a no-op");
    let _ = std::fs::remove_file(path);
}

/// The point of the transaction: if any row in the batch fails, none of the
/// batch is visible afterwards. Without it a failed check run left a
/// half-updated `current.db` where some softwares looked freshly checked.
#[test]
fn apply_updates_rolls_back_entire_batch_on_failure() {
    let (mut db, path) = temp_db("batch-rollback");

    // Make the batch fail on its *second* row, i.e. after the first row has
    // already been executed inside the transaction. A trigger is used because
    // SQLite happily stores NUL bytes and other odd values as TEXT, so a
    // simple "bad value" would not reliably abort the statement.
    {
        let setup = rusqlite::Connection::open(&path).expect("open for trigger setup");
        setup
            .execute_batch(
                "CREATE TRIGGER fail_on_bad BEFORE INSERT ON softwares
                 WHEN NEW.id = 'bad'
                 BEGIN SELECT RAISE(ABORT, 'forced failure'); END;",
            )
            .expect("create trigger");
    }

    let good = update("good", "stable", "1.0.0");
    let bad = update("bad", "stable", "1.0.0");

    let err = db.apply_updates(&[good, bad]);
    assert!(err.is_err(), "batch must fail because of the trigger");

    let sw = instckr_core::Software {
        id: "good".to_string(),
        name: "good".to_string(),
        description: None,
        channels: vec![],
        source_configs: Default::default(),
    };
    let ch = instckr_core::Channel {
        name: "stable".to_string(),
        description: None,
        sources: Default::default(),
    };
    let info = db
        .fetch_info(&sw, &ch, &SourceKind::GitHubRelease)
        .expect("fetch after rollback");
    assert!(
        info.is_none(),
        "the earlier row must have been rolled back, but {info:?} was stored"
    );

    let _ = std::fs::remove_file(path);
}

#[test]
fn remove_unused_deletes_rows_absent_from_config() {
    let (mut db, path) = temp_db("remove-unused");
    db.apply_updates(&[
        update("keep", "stable", "1.0.0"),
        update("drop", "stable", "1.0.0"),
    ])
    .unwrap();

    let keep = instckr_core::Software {
        id: "keep".to_string(),
        name: "keep".to_string(),
        description: None,
        channels: vec![std::sync::Arc::new(instckr_core::Channel {
            name: "stable".to_string(),
            description: None,
            sources: [(SourceKind::GitHubRelease, instckr_core::TOMLTable::new())]
                .into_iter()
                .collect(),
        })],
        source_configs: Default::default(),
    };
    db.remove_unused(&[std::sync::Arc::new(keep)])
        .expect("remove_unused");

    let ch = instckr_core::Channel {
        name: "stable".to_string(),
        description: None,
        sources: Default::default(),
    };
    let dropped = instckr_core::Software {
        id: "drop".to_string(),
        name: "drop".to_string(),
        description: None,
        channels: vec![],
        source_configs: Default::default(),
    };
    assert!(
        db.fetch_info(&dropped, &ch, &SourceKind::GitHubRelease)
            .unwrap()
            .is_none(),
        "row for a software no longer in the config must be deleted"
    );

    let _ = std::fs::remove_file(path);
}
