use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use anstream::println;
use instckr_core::Runtime;
use instckr_core::RuntimeError;

const TEMPLATE: &str = r#"# See doc/config-file.md and doc/commands.md for the full reference.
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

/// The "init" subcommand: initializes the instance directory with a repo.toml template.
pub struct Init;

impl Default for Init {
    fn default() -> Self {
        Self::new()
    }
}

impl Init {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Action for Init {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let config_file = runtime.repo_file_path();
        if config_file.exists() {
            return Err(RuntimeError::RepoDirError(format!(
                "repo.toml already exists at '{}'",
                config_file.display()
            )));
        }
        runtime.create_data_dir()?;
        std::fs::write(&config_file, TEMPLATE)?;
        println!(" {}  '{}'", "Created".green().bold(), config_file.display());
        println!("   Edit it to add your software entries.");
        println!("   See doc/commands.md for the full reference.");
        Ok(())
    }
}
