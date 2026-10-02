//! Which `description` a `show` entry reports.
//!
//! `description` labels the source definition it is written on, so it is not
//! inherited across levels the way real configuration parameters are. A
//! channel-level source that omits it reports no description even when the
//! software-level source of the same type has one — the same thing the GUI shows
//! and what doc/config-file.md documents.

use instckr_core::{RepoPaths, Software, collect_show_entries};

const CONFIG: &str = r#"
[[softwares]]
id = "app.app"
name = "App"

[softwares.sources.github-release]
repo = "owner/repo"
type = "tag"
version-regex = 'v(?P<version>[0-9.]+)'
description = "from software"

[[softwares.channels]]
name = "inherits"

[[softwares.channels]]
name = "own"

[softwares.channels.sources.github-release]
type = "title"
description = "from channel"

[[softwares.channels]]
name = "silent"

[softwares.channels.sources.github-release]
type = "title"
"#;

fn temp_runtime(tag: &str) -> (RepoPaths, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "instckr-show-test-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let paths = RepoPaths::new(dir.clone());
    paths.create_data_dir().unwrap();
    std::fs::write(paths.repo_file_path(), CONFIG).unwrap();
    (paths, dir)
}

#[test]
fn a_source_reports_the_description_of_its_own_definition() {
    let (paths, dir) = temp_runtime("description");
    let config =
        instckr_core::parse_config(&std::fs::read_to_string(paths.repo_file_path()).unwrap())
            .unwrap();
    let software: &Software = &config.softwares[0];

    let current = paths.load_database("current.db").unwrap();
    let local = paths.load_database("local.db").unwrap();
    let entries = collect_show_entries(&current, &local, software).unwrap();

    let description = |channel: &str| {
        entries
            .iter()
            .find(|entry| entry.channel_name == channel)
            .unwrap_or_else(|| panic!("no entry for channel '{channel}'"))
            .instance_description
            .clone()
    };

    // The channel does not define the source, so the software-level definition
    // provides the entry, description included.
    assert_eq!(description("inherits").as_deref(), Some("from software"));
    // The channel defines its own source: its description is the one shown.
    assert_eq!(description("own").as_deref(), Some("from channel"));
    // The channel defines its own source without a description. The
    // software-level description is *not* inherited.
    assert_eq!(description("silent"), None);
    // One entry per (channel, source kind): the software-level definition does
    // not add a second entry to a channel that already declares that kind.
    assert_eq!(entries.len(), 3);

    let _ = std::fs::remove_dir_all(&dir);
}
