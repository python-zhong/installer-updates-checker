use std::collections::HashMap;

use instckr_core::{CostomSource, ParamCondition, RuntimeError, SourceKind, resolve_kind};

// ── SourceKind parsing ──

#[test]
fn source_kind_parse_github_release() {
    assert_eq!(
        "github-release".parse::<SourceKind>().unwrap(),
        SourceKind::GitHubRelease
    );
}

#[test]
fn source_kind_parse_github_tag() {
    assert_eq!(
        "github-tag".parse::<SourceKind>().unwrap(),
        SourceKind::GitHubTag
    );
}

#[test]
fn source_kind_parse_github_repo() {
    assert_eq!(
        "github-repo".parse::<SourceKind>().unwrap(),
        SourceKind::GitHubRepoArchive
    );
}

#[test]
fn source_kind_parse_winget() {
    assert_eq!("winget".parse::<SourceKind>().unwrap(), SourceKind::WinGet);
}

#[test]
fn source_kind_parse_webpage_tag() {
    assert_eq!(
        "webpage-tag".parse::<SourceKind>().unwrap(),
        SourceKind::WebPageTag
    );
}

#[test]
fn source_kind_parse_webpage_text() {
    assert_eq!(
        "webpage-text".parse::<SourceKind>().unwrap(),
        SourceKind::WebPageText
    );
}

#[test]
fn source_kind_parse_fixed_link() {
    assert_eq!(
        "fixed-link".parse::<SourceKind>().unwrap(),
        SourceKind::FixedLink
    );
}

#[test]
fn source_kind_parse_external_command() {
    assert_eq!(
        "external-command".parse::<SourceKind>().unwrap(),
        SourceKind::ExternalCommand
    );
}

#[test]
fn source_kind_parse_json() {
    assert_eq!("json".parse::<SourceKind>().unwrap(), SourceKind::Json);
}

#[test]
fn source_kind_parse_sourceforge() {
    assert_eq!(
        "sourceforge-release".parse::<SourceKind>().unwrap(),
        SourceKind::SourceForgeRelease
    );
}

#[test]
fn source_kind_parse_unknown_becomes_costom() {
    let kind: SourceKind = "my-custom-thing".parse().unwrap();
    assert_eq!(kind, SourceKind::Costom("my-custom-thing".into()));
}

#[test]
fn source_kind_display_round_trip() {
    let kinds = [
        "github-release",
        "github-tag",
        "github-repo",
        "winget",
        "webpage-tag",
        "webpage-text",
        "fixed-link",
        "external-command",
        "json",
        "sourceforge-release",
    ];
    for s in kinds {
        let kind: SourceKind = s.parse().unwrap();
        assert_eq!(kind.to_string(), *s);
    }
}

#[test]
fn source_kind_costom_display_round_trip() {
    let kind: SourceKind = "my-source".parse().unwrap();
    assert_eq!(kind.to_string(), "my-source");
}

// ── ParamCondition parsing ──

#[test]
fn param_condition_parse_exists() {
    assert_eq!(
        "arg-exists".parse::<ParamCondition>().unwrap(),
        ParamCondition::Exists
    );
}

#[test]
fn param_condition_parse_not_exist() {
    assert_eq!(
        "arg-not-exist".parse::<ParamCondition>().unwrap(),
        ParamCondition::NotExist
    );
}

#[test]
fn param_condition_parse_unknown_error() {
    let err = "bogus".parse::<ParamCondition>().unwrap_err();
    assert!(matches!(err, RuntimeError::UnknownCondition(_)));
}

// ── resolve_kind ──

#[test]
fn resolve_kind_builtin_returns_self() {
    let empty = vec![];
    assert_eq!(
        resolve_kind(&SourceKind::GitHubRelease, &empty).unwrap(),
        SourceKind::GitHubRelease
    );
    assert_eq!(
        resolve_kind(&SourceKind::WinGet, &empty).unwrap(),
        SourceKind::WinGet
    );
    assert_eq!(
        resolve_kind(&SourceKind::FixedLink, &empty).unwrap(),
        SourceKind::FixedLink
    );
}

#[test]
fn resolve_kind_unknown_costom_returns_error() {
    let empty = vec![];
    let err = resolve_kind(&SourceKind::Costom("nope".into()), &empty).unwrap_err();
    assert!(matches!(err, RuntimeError::UnknownSource(_)));
}

#[test]
fn resolve_kind_costom_with_base() {
    let sources = vec![CostomSource {
        name: "my-gh".into(),
        base: SourceKind::GitHubRelease,
        args: HashMap::new(),
        params: HashMap::new(),
        conditional_params: HashMap::new(),
    }];
    let kind = resolve_kind(&SourceKind::Costom("my-gh".into()), &sources).unwrap();
    assert_eq!(kind, SourceKind::GitHubRelease);
}

#[test]
fn resolve_kind_recursive_base_detected() {
    let sources = vec![
        CostomSource {
            name: "a".into(),
            base: SourceKind::Costom("b".into()),
            args: HashMap::new(),
            params: HashMap::new(),
            conditional_params: HashMap::new(),
        },
        CostomSource {
            name: "b".into(),
            base: SourceKind::Costom("a".into()),
            args: HashMap::new(),
            params: HashMap::new(),
            conditional_params: HashMap::new(),
        },
    ];
    let err = resolve_kind(&SourceKind::Costom("a".into()), &sources).unwrap_err();
    assert!(matches!(err, RuntimeError::RecursiveBase(_)));
}
