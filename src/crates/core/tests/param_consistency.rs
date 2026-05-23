use instckr_core::{param_hints_for, param_type};

const BUILTIN_KINDS: &[&str] = &[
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

#[test]
fn all_builtin_known_kinds_have_hints() {
    for kind in BUILTIN_KINDS {
        assert!(
            param_hints_for(kind).is_some(),
            "built-in source kind '{kind}' should have ParamHints"
        );
    }
}

#[test]
fn all_param_hints_match_global_param_type() {
    for kind in BUILTIN_KINDS {
        let Some(hints) = param_hints_for(kind) else {
            panic!("missing ParamHints for '{kind}'");
        };
        for hint in hints {
            let actual = param_type(hint.name);
            assert_eq!(
                hint.param_type, actual,
                "kind '{kind}': ParamHint for '{}' says {:?} but param_type() returns {:?}",
                hint.name, hint.param_type, actual
            );
        }
    }
}

#[test]
fn unknown_kind_returns_none() {
    assert!(param_hints_for("nonexistent-source-kind-xyz").is_none());
}

#[test]
fn custom_source_kind_returns_none() {
    // Custom sources are defined in repo.toml, not built-in
    assert!(param_hints_for("my-custom-source").is_none());
}

#[test]
fn required_params_are_subset_of_known() {
    use instckr_core::required_param_names_for;
    for kind in BUILTIN_KINDS {
        let Some(all) = param_hints_for(kind) else {
            panic!("missing ParamHints for '{kind}'");
        };
        let Some(required) = required_param_names_for(kind) else {
            panic!("missing required params for '{kind}'");
        };
        let all_names: Vec<&str> = all.iter().map(|h| h.name).collect();
        for req in &required {
            assert!(
                all_names.contains(req),
                "kind '{kind}': required param '{req}' not found in all param hints"
            );
        }
    }
}

#[test]
fn each_kind_has_at_least_known_params() {
    use instckr_core::known_param_names_for;
    for kind in BUILTIN_KINDS {
        let names = known_param_names_for(kind);
        assert!(
            names.is_some(),
            "known_param_names_for('{kind}') should return Some"
        );
        let names = names.unwrap();
        assert!(
            !names.is_empty(),
            "known_param_names_for('{kind}') should not be empty"
        );
    }
}
