use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use anstream::println;
use instckr_core::{Runtime, RuntimeError};

/// The "init" subcommand: initializes the instance directory with a repo.toml template.
///
/// The template itself is `instckr_core::DEFAULT_REPO_TEMPLATE`, so the CLI and
/// the GUI start users from the same empty configuration.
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
        let config_file = instckr_core::init_repo(runtime)?;
        println!(" {}  '{}'", "Created".green().bold(), config_file.display());
        println!("   Edit it to add your software entries.");
        println!("   See doc/commands.md for the full reference.");
        Ok(())
    }
}
