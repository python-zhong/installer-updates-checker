//! Creating a new instance directory.
//!
//! `instckr init` (CLI) and the GUI's "create repo directory" action both need a
//! starting `repo.toml`. Keeping the template here means the "empty" state a
//! user starts from is defined once.

use std::path::PathBuf;

use crate::common::RuntimeError;
use crate::runtime::Runtime;

/// The `repo.toml` written by [`init_repo`].
///
/// Everything is commented out so the file parses to an empty repository: the
/// tool then reports "no software configured" instead of a syntax error while
/// the user fills it in.
pub const DEFAULT_REPO_TEMPLATE: &str = r#"# See doc/config-file.md and doc/commands.md for the full reference.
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

/// Create the data directory and write the template `repo.toml` into it.
///
/// Returns the path of the created file. Fails if the directory already holds a
/// `repo.toml`, so an existing configuration is never overwritten.
pub fn init_repo(runtime: &Runtime) -> Result<PathBuf, RuntimeError> {
    let repo_file = runtime.repo_file_path();
    if repo_file.exists() {
        return Err(RuntimeError::RepoDirError(format!(
            "repo.toml already exists at '{}'",
            repo_file.display()
        )));
    }
    runtime.create_data_dir()?;
    std::fs::write(&repo_file, DEFAULT_REPO_TEMPLATE)?;
    Ok(repo_file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse_config;

    #[test]
    fn template_parses_to_an_empty_repository() {
        let config = parse_config(DEFAULT_REPO_TEMPLATE).expect("template must be valid TOML");
        assert!(config.softwares.is_empty());
        assert!(config.custom_sources.is_empty());
    }

    #[test]
    fn init_refuses_to_overwrite_an_existing_repo() {
        let dir = std::env::temp_dir().join(format!(
            "instckr-init-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let runtime = Runtime::new(Some(dir.clone()));

        let created = init_repo(&runtime).expect("first init succeeds");
        assert!(created.exists());
        assert_eq!(
            std::fs::read_to_string(&created).unwrap(),
            DEFAULT_REPO_TEMPLATE
        );
        assert!(init_repo(&runtime).is_err(), "second init must be refused");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
