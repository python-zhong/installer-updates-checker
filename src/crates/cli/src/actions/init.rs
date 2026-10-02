use std::path::PathBuf;

use anstream::println;
use colored::Colorize;

use instckr_core::RuntimeError;
use instckr_core::instance::Instance;

/// The "init" subcommand: initializes the instance directory with a repo.toml template.
///
/// The template itself is `instckr_core::DEFAULT_REPO_TEMPLATE`, so the CLI and
/// the GUI start users from the same empty configuration.
///
/// This runs *before* a repository exists, which is why it is a plain function
/// rather than an [`crate::actions::Action`]: there is no instance to invoke it
/// against.
pub fn create(data_dir: PathBuf) -> Result<(), RuntimeError> {
    let config_file = Instance::create(data_dir)?;
    println!(" {}  '{}'", "Created".green().bold(), config_file.display());
    println!("   Edit it to add your software entries.");
    println!("   See doc/commands.md for the full reference.");
    Ok(())
}
