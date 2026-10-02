//! The editing journey the GUI drives, replayed against the core API.
//!
//! The Tauri commands are thin adapters over `instckr_core::repo_edit`, so the
//! risk worth covering is the *composition*: a sequence of edits that each look
//! fine but together leave a configuration that `instckr check` cannot load.
//! This test walks the same steps `ManageRepository` performs and finishes by
//! validating the file.

use instckr_core::repo_edit::{
    self, ArgDefinition, ConditionalParams, CustomSourceDefinition, DownloadEntryOptions,
    MoveDirection,
};
use instckr_core::{ParamCondition, RepoPaths, validate_config};

fn temp_runtime(tag: &str) -> (RepoPaths, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "instckr-gui-flow-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let paths = RepoPaths::new(dir.clone());
    paths.create_data_dir().unwrap();
    std::fs::write(
        paths.repo_file_path(),
        "# Managed by the GUI\n\n[[softwares]]\nid = \"one.app\"\nname = \"One\"\n",
    )
    .unwrap();
    (paths, dir)
}

fn load(paths: &RepoPaths) -> instckr_core::Repository {
    instckr_core::parse_config(&std::fs::read_to_string(paths.repo_file_path()).unwrap())
        .expect("every edit must leave a loadable repo.toml")
}

#[test]
fn a_gui_session_ends_with_a_valid_configuration() {
    let (paths, dir) = temp_runtime("session");

    // "Add software" creates the entry and its first channel.
    repo_edit::add_software(&paths, "two.app", "Two", Some("second")).unwrap();
    repo_edit::add_channel(&paths, "two.app", "stable", None).unwrap();

    // "Add source" submits the parameter form as JSON.
    let json: serde_json::Value = serde_json::json!({
        "repo": "owner/repo",
        "type": "tag",
        "version-regex": "v(?P<version>[0-9.]+)",
        "include-prerelease": "true",
        "timeout": "30",
    });
    let serde_json::Value::Object(params) = json else {
        unreachable!()
    };
    repo_edit::add_source(
        &paths,
        "two.app",
        Some("stable"),
        "github-release",
        repo_edit::params_from_json(&params),
    )
    .unwrap();

    let software = load(&paths)
        .softwares
        .into_iter()
        .find(|sw| sw.id == "two.app")
        .unwrap();
    let source = software.channels[0]
        .sources
        .get(&instckr_core::SourceKind::GitHubRelease)
        .unwrap();
    assert_eq!(
        source.get("timeout").and_then(|value| value.as_integer()),
        Some(30),
        "a declared number parameter must be stored as a number"
    );
    assert_eq!(
        source
            .get("include-prerelease")
            .and_then(|value| value.as_bool()),
        Some(true),
        "a declared boolean parameter must be stored as a boolean"
    );

    // "Edit source" replaces the parameters and keeps the download list.
    repo_edit::set_download_entries(
        &paths,
        "two.app",
        "stable",
        "github-release",
        &[DownloadEntryOptions {
            glob: Some("*.zip".into()),
            description: Some("archive".into()),
            ..DownloadEntryOptions::default()
        }],
    )
    .unwrap();
    let edited: serde_json::Value = serde_json::json!({
        "repo": "other/repo",
        "type": "tag",
        "version-regex": "v(?P<version>[0-9.]+)",
    });
    let serde_json::Value::Object(edited) = edited else {
        unreachable!()
    };
    repo_edit::set_source_params(
        &paths,
        "two.app",
        Some("stable"),
        "github-release",
        repo_edit::params_from_json(&edited),
    )
    .unwrap();
    assert_eq!(
        load(&paths).softwares[1].channels[0].sources[&instckr_core::SourceKind::GitHubRelease]
            .get("repo")
            .and_then(|value| value.as_str()),
        Some("other/repo")
    );
    assert!(
        repo_edit::read_doc(&paths)
            .unwrap()
            .to_string()
            .contains("glob"),
        "download entries must survive a parameter edit"
    );

    // "Add custom source" with an argument and a conditional template.
    let conditional: serde_json::Value = serde_json::json!({
        "repo": "{owner}/{name}",
        "if": [{
            "condition": "arg-exists",
            "arg": "token",
            "params": { "headers": { "Authorization": "Bearer {token}" } },
        }],
    });
    let serde_json::Value::Object(conditional) = conditional else {
        unreachable!()
    };
    repo_edit::add_custom_source(
        &paths,
        "mine",
        CustomSourceDefinition {
            base: Some("github-release".into()),
            description: Some("custom".into()),
            args: Some(vec![ArgDefinition {
                name: "token".into(),
                required: true,
                description: None,
            }]),
            params: Some(repo_edit::custom_params_from_json(&conditional)),
        },
    )
    .unwrap();

    // Use it from the channel, then rename it from the custom source card.
    repo_edit::add_source(
        &paths,
        "two.app",
        Some("stable"),
        "mine",
        repo_edit::params_from_json(&serde_json::Map::new()),
    )
    .unwrap();
    assert_eq!(
        repo_edit::custom_source_used_by(&paths, "mine").unwrap(),
        vec!["Two".to_string()]
    );
    repo_edit::update_custom_source(
        &paths,
        "mine",
        Some("theirs"),
        CustomSourceDefinition {
            base: Some("github-release".into()),
            description: Some("renamed".into()),
            args: Some(vec![ArgDefinition {
                name: "token".into(),
                required: false,
                description: Some("token".into()),
            }]),
            params: None,
        },
    )
    .unwrap();
    let config = load(&paths);
    assert_eq!(config.custom_sources[0].name, "theirs");
    assert!(
        config.softwares[1].channels[0]
            .sources
            .contains_key(&instckr_core::SourceKind::Custom("theirs".into()))
    );

    // Reorder from the card arrows.
    repo_edit::add_channel(&paths, "two.app", "beta", None).unwrap();
    repo_edit::add_custom_source(
        &paths,
        "other",
        CustomSourceDefinition {
            base: Some("webpage-tag".into()),
            ..CustomSourceDefinition::default()
        },
    )
    .unwrap();

    repo_edit::move_software(&paths, "two.app", MoveDirection::Up).unwrap();
    repo_edit::move_channel(&paths, "two.app", "stable", MoveDirection::Down).unwrap();
    repo_edit::move_custom_source(&paths, "theirs", MoveDirection::Down).unwrap();
    let config = load(&paths);
    assert_eq!(config.softwares[0].id, "two.app");
    assert_eq!(config.softwares[0].channels[0].name, "beta");
    assert_eq!(config.custom_sources[0].name, "other");
    assert_eq!(config.custom_sources[1].name, "theirs");

    // Repo-level defaults, then a full semantic validation.
    let defaults: serde_json::Value = serde_json::json!({
        "timeout": "45",
        "repo": "default/repo",
        "type": "tag",
        "version-regex": "v(?P<version>[0-9.]+)",
    });
    let serde_json::Value::Object(defaults) = defaults else {
        unreachable!()
    };
    repo_edit::add_config(&paths, "github-release").unwrap();
    repo_edit::set_config(
        &paths,
        "github-release",
        repo_edit::params_from_json(&defaults),
    )
    .unwrap();

    let config = load(&paths);
    let issues = validate_config(&config);
    assert!(
        issues.is_empty(),
        "the GUI session left an invalid configuration: {issues:?}"
    );

    // The frontend's repository view is rendered from this JSON.
    let json = repo_edit::doc_to_json(&repo_edit::read_doc(&paths).unwrap());
    assert_eq!(json["softwares"][0]["id"], "two.app");
    assert_eq!(json["custom_sources"][1]["name"], "theirs");
    assert_eq!(json["config"]["github-release"]["timeout"], 45);

    let _ = std::fs::remove_dir_all(&dir);
}

/// The custom-source form can submit no parameters at all; the file must still
/// load, which requires the `params` key to exist.
#[test]
fn an_empty_custom_source_form_still_writes_a_loadable_file() {
    let (paths, dir) = temp_runtime("empty-custom");

    repo_edit::add_custom_source(
        &paths,
        "empty",
        CustomSourceDefinition {
            base: Some("github-release".into()),
            description: None,
            args: Some(vec![]),
            params: Some(repo_edit::params_from_json(&serde_json::Map::new())),
        },
    )
    .unwrap();
    assert_eq!(load(&paths).custom_sources.len(), 1);

    // Removing the last argument and condition leaves an empty form again.
    repo_edit::set_custom_condition(
        &paths,
        "empty",
        ConditionalParams {
            arg: "token",
            condition: ParamCondition::Exists,
        },
        &repo_edit::params_from_json(&serde_json::Map::new()),
    )
    .unwrap();
    repo_edit::remove_custom_condition(
        &paths,
        "empty",
        ConditionalParams {
            arg: "token",
            condition: ParamCondition::Exists,
        },
    )
    .unwrap();
    assert!(load(&paths).custom_sources[0].conditional_params.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}
