//! Executable record of the "new repo" template bug.
//!
//! The GUI's `create_repo_dir` used to write an empty `[softwares]` *table*.
//! `softwares` is a TOML array of tables (`[[softwares]]`), so that file
//! deserialized as a map and failed to load — the GUI created a repository that
//! the very next command refused to read.

/// Mirrors the template the GUI writes today. Kept in sync by hand because the
/// GUI crate cannot be compiled in this environment (missing WebKitGTK); this
/// test is the thing that actually parses it.
#[test]
fn gui_new_repo_template_parses() {
    let template = r#"# Installer Updates Checker — repo.toml
#
# See doc/config-file.md for the full reference.
#
# [[softwares]]
# id = "example.app"
# name = "Example App"
#
# [softwares.sources.github-release]
# repo = "owner/repo"
# type = "tag"
# version-regex = 'v(?P<version>[0-9.]+)'
#
# [[softwares.channels]]
# name = "stable"
"#;
    let repo = instckr_core::parse_config(template).expect("new-repo template must parse");
    assert!(
        repo.softwares.is_empty(),
        "a fresh template must describe an empty repository"
    );
}

/// The old, broken shape: `[softwares]` is a table, not an array of tables.
#[test]
fn empty_softwares_table_is_rejected() {
    assert!(
        instckr_core::parse_config("[softwares]\n").is_err(),
        "an empty [softwares] table must not silently parse"
    );
}

/// The CLI's `init` template is the other file a user is handed on a fresh
/// start, so it gets the same treatment.
#[test]
fn cli_init_template_parses() {
    let template = r#"
# See doc/config-file.md and doc/commands.md for the full reference.
#
# [[softwares]]
# id = "example.app"
# name = "Example App"
#
# [softwares.sources.github-release]
# repo = "owner/repo"
# type = "tag"
# version-regex = 'v(?P<version>[0-9.]+)'
#
# [[softwares.channels]]
# name = "stable"
"#;
    let repo = instckr_core::parse_config(template).expect("init template must parse");
    assert!(repo.softwares.is_empty());
}
