//! Guards `doc/config-file.md` against drifting away from the code.
//!
//! The documentation's TOML fences are deliberately *fragments* (for example a
//! bare `[softwares.sources.github-release]`, which only makes sense under an
//! enclosing `[[softwares]]`), so they cannot be fed to `parse_config` as-is.
//! What this test does verify is the part that genuinely can be checked
//! mechanically: every built-in source type the code knows about is documented,
//! and no example invents a source type that does not exist.

const CONFIG_FILE_DOC: &str = include_str!("../../../../doc/config-file.md");

/// Every `### \`kind\`` heading under "Source Types" is a documented type.
fn documented_source_headings() -> Vec<String> {
    CONFIG_FILE_DOC
        .lines()
        .filter_map(|line| line.strip_prefix("### `"))
        .filter_map(|rest| rest.strip_suffix('`'))
        .map(str::to_string)
        .collect()
}

#[test]
fn every_builtin_source_type_is_documented() {
    let documented = documented_source_headings();
    let missing: Vec<&str> = instckr_core::ALL_BUILTIN_KINDS
        .iter()
        .copied()
        .filter(|kind| !documented.iter().any(|d| d == kind))
        .collect();
    assert!(
        missing.is_empty(),
        "these built-in source types have no `### `<kind>`` section in doc/config-file.md: {missing:?}"
    );
}

#[test]
fn documented_source_types_all_exist() {
    let known = instckr_core::ALL_BUILTIN_KINDS;
    // `headers`, `version-type` etc. are Common Parameters sections, not source
    // types; only flag a heading that looks like one but is unknown.
    let bogus: Vec<String> = documented_source_headings()
        .into_iter()
        .filter(|h| {
            h.contains('-')
                && !known.contains(&h.as_str())
                && !matches!(h.as_str(), "source-types" | "id-filter-syntax")
        })
        .collect();
    assert!(
        bogus.is_empty(),
        "doc/config-file.md documents source types that do not exist in ALL_BUILTIN_KINDS: {bogus:?}"
    );
}

/// The `[[softwares]]` example is the canonical starting point users copy.
/// Verify the parser accepts the fragment once its enclosing array-of-tables
/// header is supplied, so a change to the required shape is caught here.
#[test]
fn documented_software_example_shape_is_accepted() {
    let example = r#"
[[softwares]]
id = "7zip.7zip"
name = "7-Zip"
description = "File archiver"

[softwares.sources.github-release]
repo = "ip7z/7zip"

[[softwares.channels]]
name = "stable"
description = "Stable releases"
"#;
    let repo = instckr_core::parse_config(example).expect("documented software example must parse");
    assert_eq!(repo.softwares.len(), 1);
    assert_eq!(repo.softwares[0].id, "7zip.7zip");
    assert_eq!(repo.softwares[0].channels.len(), 1);
    assert_eq!(repo.softwares[0].channels[0].name, "stable");
}

/// The custom-source example, including its conditional parameters, is the
/// most intricate documented shape. Reproduce it verbatim from the docs and
/// require a successful parse with the conditional params recognised.
#[test]
fn documented_custom_source_example_is_accepted() {
    let example = r#"
[[sources]]
name = "my-app-github"
base = "github-release"
description = "My custom GitHub release source"

[[sources.args]]
name = "project"
required = true
description = "Target project name"

[[sources.args]]
name = "token"
required = false
description = "GitHub API token"

[sources.params]
repo = "my-org/{project}"
type = "tag"
version-regex = '(?P<version>.+)'

[[sources.params.if]]
condition = "arg-exists"
arg = "token"

[sources.params.if.params]
api-key = "{token}"

[[softwares]]
id = "x"
name = "X"
[[softwares.channels]]
name = "stable"
[softwares.channels.sources.my-app-github]
project = "p"
token = "t"
"#;
    let repo = instckr_core::parse_config(example).expect("documented custom source must parse");
    assert_eq!(repo.custom_sources.len(), 1);
    let cs = &repo.custom_sources[0];
    assert_eq!(cs.args.len(), 2);
    assert_eq!(
        cs.conditional_params.len(),
        1,
        "the [[sources.params.if]] block must be recognised as one conditional param set"
    );
}
