use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use anstream::println;
use instckr_core::{Runtime, RuntimeError};

/// The `validate` subcommand: validates the correctness of `repo.toml`.
pub struct Validate;

impl Validate {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Action for Validate {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let config_path = runtime.repo_file_path();
        let content = std::fs::read_to_string(&config_path)?;
        let config = instckr_core::parse_config(&content)?;
        let issues = instckr_core::validate::validate_config(&config);

        let sw_count = config.softwares.len();
        let cs_count = config.costom_sources.len();
        println!("{}  repo.toml syntax is valid", "OK".green().bold());
        println!(
            "{}  {} software(s), {} custom source(s)",
            "OK".green().bold(),
            sw_count,
            cs_count
        );

        if issues.is_empty() {
            println!("{}  no issues found", "OK".green().bold());
            Ok(())
        } else {
            println!("\nissues found:");
            for issue in &issues {
                println!("  {}", issue);
            }
            let s = if issues.len() == 1 { "" } else { "s" };
            Err(RuntimeError::RepoDirError(format!(
                "{} issue{} found",
                issues.len(),
                s
            )))
        }
    }
}
