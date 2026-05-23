use instckr_core::{ParamCondition, RuntimeError, SourceKind, parse_config};

// ── parse_config ──

#[test]
fn parse_minimal_config() {
    let toml = r#"
[[softwares]]
id = "test.app"
name = "Test App"
[[softwares.channels]]
name = "stable"
[softwares.channels.sources.github-release]
repo = "user/repo"
"#;
    let repo = parse_config(toml).unwrap();
    assert_eq!(repo.softwares.len(), 1);
    assert_eq!(repo.softwares[0].id, "test.app");
    assert_eq!(repo.softwares[0].name, "Test App");
    assert_eq!(repo.softwares[0].channels.len(), 1);
    assert_eq!(repo.softwares[0].channels[0].name, "stable");
}

#[test]
fn parse_multiple_softwares() {
    let toml = r#"
[[softwares]]
id = "app.one"
name = "One"
[[softwares.channels]]
name = "stable"
[softwares.channels.sources.github-release]
repo = "user/one"

[[softwares]]
id = "app.two"
name = "Two"
[[softwares.channels]]
name = "beta"
[softwares.channels.sources.winget]
winget-id = "some.package"
"#;
    let repo = parse_config(toml).unwrap();
    assert_eq!(repo.softwares.len(), 2);
    assert_eq!(repo.softwares[0].id, "app.one");
    assert_eq!(repo.softwares[1].id, "app.two");
}

#[test]
fn parse_config_with_defaults() {
    let toml = r#"
[config.github-release]
include-prerelease = true

[[softwares]]
id = "test.app"
name = "Test"
[[softwares.channels]]
name = "main"
[softwares.channels.sources.github-release]
repo = "user/repo"
"#;
    let repo = parse_config(toml).unwrap();
    assert_eq!(
        repo.default_config
            .get(&SourceKind::GitHubRelease)
            .and_then(|m| m.get("include-prerelease"))
            .and_then(|v| v.as_bool()),
        Some(true),
    );
}

#[test]
fn parse_duplicate_channel_error() {
    let toml = r#"
[[softwares]]
id = "dup.app"
name = "Dup"
[[softwares.channels]]
name = "stable"
[softwares.channels.sources.github-release]
repo = "user/repo"
[[softwares.channels]]
name = "stable"
[softwares.channels.sources.github-release]
repo = "user/repo2"
"#;
    let err = parse_config(toml).unwrap_err();
    assert!(matches!(err, RuntimeError::RepoDirError(_)));
    assert!(err.to_string().contains("duplicate channel"));
}

#[test]
fn parse_duplicate_custom_source_name_error() {
    let toml = r#"
[[sources]]
name = "dup-source"
base = "github-release"
params.repo = "user/a"

[[sources]]
name = "dup-source"
base = "github-release"
params.repo = "user/b"

[[softwares]]
id = "test.app"
name = "Test"
[[softwares.channels]]
name = "stable"
[softwares.channels.sources.dup-source]
"#;
    let err = parse_config(toml).unwrap_err();
    assert!(matches!(err, RuntimeError::SourceExists(_)));
}

#[test]
fn parse_custom_source_in_config_error() {
    let toml = r#"
[config."my-custom"]
foo = "bar"

[[softwares]]
id = "test.app"
name = "Test"
[[softwares.channels]]
name = "stable"
[softwares.channels.sources.github-release]
repo = "user/repo"
"#;
    let err = parse_config(toml).unwrap_err();
    assert!(matches!(
        err,
        RuntimeError::SourceError(SourceKind::Costom(_), _)
    ));
}

#[test]
fn parse_fixed_link_version_type_without_extractor_error() {
    let toml = r#"
[[softwares]]
id = "fl.test"
name = "FixedLink Test"
[softwares.sources.fixed-link]
url = "https://example.com/file.zip"
version-type = "dotted"
[[softwares.channels]]
name = "stable"
"#;
    let err = parse_config(toml).unwrap_err();
    assert!(matches!(err, RuntimeError::InvalidVersionType(_)));
}

#[test]
fn parse_fixed_link_version_type_with_version_in_url_ok() {
    let toml = r#"
[[softwares]]
id = "fl.test"
name = "FixedLink Test"
[softwares.sources.fixed-link]
url = "https://example.com/v{version}/file.zip"
version-type = "dotted"
version-in-url = true
[[softwares.channels]]
name = "stable"
"#;
    let repo = parse_config(toml).unwrap();
    assert_eq!(repo.softwares.len(), 1);
}

#[test]
fn parse_custom_source_with_conditional_params() {
    let toml = r#"
[[sources]]
name = "gh-with-key"
base = "github-release"
args = [{ name = "token", required = true }]
params = { repo = "user/repo", if = [{ condition = "arg-exists", arg = "token", params = { "api-key" = "{token}" } }] }

[[softwares]]
id = "test.app"
name = "Test"
[[softwares.channels]]
name = "stable"
[softwares.channels.sources.gh-with-key]
token = "ghp_abc123"
"#;
    let repo = parse_config(toml).unwrap();
    assert_eq!(repo.costom_sources.len(), 1);
    let cs = &repo.costom_sources[0];
    assert_eq!(cs.name, "gh-with-key");
    assert_eq!(cs.base, SourceKind::GitHubRelease);
    assert_eq!(cs.args.len(), 1);
    assert_eq!(cs.conditional_params.len(), 1);
    let cond = cs.conditional_params.keys().next().unwrap();
    assert_eq!(cond.arg, "token");
    assert_eq!(cond.condition, ParamCondition::Exists);
}

#[test]
fn parse_invalid_toml_error() {
    let err = parse_config("not valid toml {{{").unwrap_err();
    assert!(matches!(err, RuntimeError::TOMLParse(_)));
}

#[test]
fn parse_empty_softwares_error() {
    let toml = r#"
[[softwares]]
id = ""
name = ""
[[softwares.channels]]
name = "stable"
"#;
    let repo = parse_config(toml).unwrap();
    assert_eq!(repo.softwares.len(), 1);
}

#[test]
fn parse_software_level_source_and_channel_override() {
    let toml = r#"
[[softwares]]
id = "multi.source"
name = "Multi Source"
[softwares.sources.github-release]
repo = "org/main"
include-prerelease = false
[[softwares.channels]]
name = "stable"
[softwares.channels.sources.github-release]
include-prerelease = true
"#;
    let repo = parse_config(toml).unwrap();
    let sw = &repo.softwares[0];
    assert_eq!(sw.source_configs.len(), 1);
    assert_eq!(sw.channels.len(), 1);
    let ch_params = &sw.channels[0].sources;
    assert!(ch_params.contains_key(&SourceKind::GitHubRelease));
}
