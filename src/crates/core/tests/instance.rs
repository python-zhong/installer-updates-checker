//! The open-repository object graph: `Instance` and its handles.

use std::path::PathBuf;
use std::sync::Arc;

use instckr_core::instance::{Instance, Software};
use instckr_core::repo_edit::{self, ValueType};
use instckr_core::{ListFilters, SourceKind};

const CONFIG: &str = r#"
[[softwares]]
id = "app.app"
name = "App"
description = "the app"

[config.external-command]
timeout = 10
args = ["echo", "v9.9.9"]
version-regex = 'v(?P<version>[0-9.]+)'

[softwares.sources.external-command]
args = ["echo", "v1.0.0"]
version-regex = 'v(?P<version>[0-9.]+)'
description = "from software"

[[softwares.channels]]
name = "stable"
description = "stable channel"

[softwares.channels.sources.external-command]
timeout = 20

[[softwares.channels]]
name = "beta"
"#;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "instckr-instance-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn repo_dir(tag: &str) -> PathBuf {
    let dir = temp_dir(tag);
    std::fs::write(dir.join("repo.toml"), CONFIG).unwrap();
    dir
}

fn software(instance: &Arc<Instance>, id: &str) -> Software {
    instance
        .software(id)
        .unwrap_or_else(|| panic!("software '{id}' should exist"))
}

#[test]
fn handles_expose_the_configuration() {
    let dir = repo_dir("handles");
    let instance = Instance::open(dir.clone()).unwrap();

    assert_eq!(instance.softwares().len(), 1);
    // The id lookup is case-insensitive.
    let sw = software(&instance, "APP.APP");
    assert_eq!(sw.name(), "App");
    assert_eq!(sw.description(), Some("the app"));

    let channels = sw.channels();
    let names: Vec<&str> = channels.iter().map(|ch| ch.name()).collect();
    assert_eq!(names, vec!["stable", "beta"]);

    let stable = sw.channel("stable").unwrap();
    assert_eq!(stable.description(), Some("stable channel"));
    let beta = sw.channel("beta").unwrap();
    assert!(sw.channel("nightly").is_none());

    // `stable` declares the source itself; `beta` inherits the software-level one.
    let stable_source = stable.source(SourceKind::ExternalCommand).unwrap();
    assert!(!stable_source.is_inherited());
    let beta_source = beta.source(SourceKind::ExternalCommand).unwrap();
    assert!(beta_source.is_inherited());
    assert_eq!(
        beta.sources().len(),
        1,
        "a channel without its own sources still sees the inherited one"
    );

    // `description` is not inherited: the channel that declares the source owns
    // its description.
    assert_eq!(stable_source.description(), None);
    assert_eq!(beta_source.description(), Some("from software"));

    // Parameters merge repo-level < software-level < channel-level.
    let stable_params = stable_source.params().unwrap();
    assert_eq!(
        stable_params
            .get("timeout")
            .and_then(|value| value.as_integer()),
        Some(20),
        "the channel overrides the repo-level default"
    );
    assert_eq!(
        stable_params
            .get("args")
            .and_then(|value| value.as_array())
            .map(|args| args.len()),
        Some(2),
        "parameters the channel does not set come from the software level"
    );
    let beta_params = beta_source.params().unwrap();
    assert_eq!(
        beta_params
            .get("timeout")
            .and_then(|value| value.as_integer()),
        Some(10),
        "an inherited source falls back to the repo-level default"
    );

    // Unchecked entries report no stored information.
    let (version, last_check, local, urls, version_type) = beta_source.info().unwrap();
    assert!(version.is_none() && last_check.is_none() && local.is_none() && urls.is_none());
    assert_eq!(version_type, "dotted");

    // The list pipeline and validation run through the instance.
    let entries = instance.list(&ListFilters::default()).unwrap();
    // One row per (channel, version type): `stable` and `beta` each carry the
    // external-command source.
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].sw_id, "app.app");
    let channels: Vec<&str> = entries.iter().map(|e| e.channel_name.as_str()).collect();
    assert_eq!(channels, vec!["stable", "beta"]);
    assert!(instance.validate().is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_read_only_instance_has_no_databases() {
    let dir = repo_dir("read-only");
    let instance = Instance::open_read_only(dir.clone()).unwrap();

    // No `db/` directory was created by opening.
    assert!(
        !dir.join("db").exists(),
        "read-only open must not create db/"
    );
    assert!(instance.validate().is_empty());

    let error = instance.list(&ListFilters::default()).unwrap_err();
    assert!(error.to_string().contains("read-only"), "{error}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn opening_requires_a_repository_file() {
    let dir = temp_dir("missing");
    let error =
        Instance::open(dir.clone()).expect_err("opening a directory without repo.toml must fail");
    assert!(error.to_string().contains("repo.toml not found"), "{error}");

    let error = Instance::open_read_only(dir.clone())
        .expect_err("read-only open must fail without repo.toml");
    assert!(error.to_string().contains("repo.toml not found"), "{error}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reload_bumps_the_revision_and_stales_existing_handles() {
    let dir = repo_dir("revision");
    let instance = Instance::open(dir.clone()).unwrap();

    let before = software(&instance, "app.app");
    assert_eq!(instance.revision(), 0);
    assert_eq!(before.revision(), 0);
    assert!(!before.is_stale());

    // Rewrite the file, then let the instance pick it up.
    std::fs::write(
        dir.join("repo.toml"),
        CONFIG.replace("name = \"App\"", "name = \"Renamed\""),
    )
    .unwrap();
    assert_eq!(instance.reload().unwrap(), 1);

    assert!(before.is_stale(), "a handle must notice the reload");
    let after = software(&instance, "app.app");
    assert_eq!(after.name(), "Renamed");
    assert_eq!(after.revision(), 1);
    assert!(!after.is_stale());

    // The stale handle still answers from its own snapshot, without dangling.
    assert_eq!(before.name(), "App");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn create_writes_a_loadable_template() {
    let dir = temp_dir("create");
    let path = Instance::create(dir.clone()).unwrap();
    assert_eq!(path, dir.join("repo.toml"));

    let instance = Instance::open_read_only(dir.clone()).unwrap();
    assert!(instance.softwares().is_empty());
    // The template is all comments, so the only thing validation can report is
    // that nothing has been configured yet.
    let issues = instance.validate();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(
        issues[0].description.contains("no [[softwares]]"),
        "{issues:?}"
    );

    // Creating twice is refused rather than overwriting.
    assert!(Instance::create(dir.clone()).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

/// Writes bump the revision, so handles taken before them report stale and the
/// caller must use the handle the write returned.
#[test]
fn writes_return_fresh_handles_and_stale_the_old_ones() {
    let dir = repo_dir("writes");
    let instance = Instance::open(dir.clone()).unwrap();
    let before = software(&instance, "app.app");

    let channel = before
        .add_channel("nightly", Some("nightly channel"))
        .unwrap();
    assert_eq!(instance.revision(), 1);
    assert!(before.is_stale(), "the old handle must report stale");
    assert!(!channel.is_stale(), "the returned handle is current");
    assert_eq!(channel.name(), "nightly");
    assert_eq!(channel.description(), Some("nightly channel"));

    // The old handle reads its own snapshot: it cannot see the new channel.
    assert!(before.channel("nightly").is_none());
    // Re-fetching gives the current view.
    let after = software(&instance, "app.app");
    assert!(after.channel("nightly").is_some());
    assert!(!after.is_stale());

    let _ = std::fs::remove_dir_all(&dir);
}

/// Deleting a software keeps its handles memory-safe but blocks their writes.
#[test]
fn removing_a_software_stales_its_handles_without_dangling() {
    let dir = repo_dir("remove");
    let instance = Instance::open(dir.clone()).unwrap();
    let sw = software(&instance, "app.app");

    sw.remove().unwrap();
    assert!(instance.software("app.app").is_none());
    assert!(sw.is_stale());

    // Reads still answer from the snapshot.
    assert_eq!(sw.name(), "App");

    // Writes re-resolve against the current configuration and fail cleanly.
    let error = sw.add_channel("gamma", None).unwrap_err();
    assert!(error.to_string().contains("not found"), "{error}");
    let error = sw.remove().unwrap_err();
    assert!(error.to_string().contains("not found"), "{error}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Editing an inherited source is explicit: a single key is refused, while
/// `set_params` writes a channel-level override.
#[test]
fn editing_an_inherited_source_creates_a_channel_override() {
    let dir = repo_dir("override");
    let instance = Instance::open(dir.clone()).unwrap();
    let beta = software(&instance, "app.app")
        .channel("beta")
        .expect("beta channel");
    let inherited = beta
        .source(SourceKind::ExternalCommand)
        .expect("inherited source");
    assert!(inherited.is_inherited());

    let error = inherited
        .set_param("timeout=5", ValueType::Number)
        .unwrap_err();
    assert!(error.to_string().contains("inherited"), "{error}");

    let json = serde_json::json!({ "timeout": 5 });
    let serde_json::Value::Object(map) = json else {
        unreachable!()
    };
    inherited
        .set_params(repo_edit::params_from_json(&map))
        .unwrap();

    let fresh = software(&instance, "app.app")
        .channel("beta")
        .expect("beta channel")
        .source(SourceKind::ExternalCommand)
        .expect("source");
    assert!(!fresh.is_inherited(), "the override is channel-level now");
    assert_eq!(
        fresh
            .params()
            .unwrap()
            .get("timeout")
            .and_then(|value| value.as_integer()),
        Some(5)
    );

    // And removing it goes back to the inherited definition.
    fresh.remove().unwrap();
    let inherited_again = software(&instance, "app.app")
        .channel("beta")
        .expect("beta channel")
        .source(SourceKind::ExternalCommand)
        .expect("source");
    assert!(inherited_again.is_inherited());

    let _ = std::fs::remove_dir_all(&dir);
}

/// Per-level checks narrow the one pipeline instead of adding a second one: the
/// item list decides what runs.
#[tokio::test]
async fn handles_check_exactly_their_own_scope() {
    let dir = repo_dir("check-scope");
    let instance = Instance::open(dir.clone()).unwrap();
    let software = software(&instance, "app.app");
    let stable = software.channel("stable").expect("stable channel");

    // One source instance: the fixture's `echo` reports v1.0.0.
    let source = stable
        .source(SourceKind::ExternalCommand)
        .expect("external-command source");
    let summary = source.check().await.unwrap();
    assert_eq!((summary.total, summary.success), (1, 1));
    let (version, ..) = source.info().unwrap();
    assert_eq!(version.as_deref(), Some("1.0.0"));

    // One channel: `stable` declares the source, `beta` inherits it.
    let summary = stable.check().await.unwrap();
    assert_eq!((summary.total, summary.success), (1, 1));

    // The whole software: both channels carry the source.
    let summary = software.check().await.unwrap();
    assert_eq!((summary.total, summary.success), (2, 2));

    // And the version a check stored can be acknowledged per instance.
    let entry = source.refresh().unwrap().expect("an acknowledgement");
    assert_eq!(entry.version, "1.0.0");

    let _ = std::fs::remove_dir_all(&dir);
}
