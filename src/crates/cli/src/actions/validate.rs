use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::cli::ValidateFormat;
use anstream::println;
use instckr_core::Runtime;
use instckr_core::RuntimeError;
use instckr_core::validate::ValidationIssue;

/// The `validate` subcommand: validates the correctness of `repo.toml`.
pub struct Validate {
    format: ValidateFormat,
}

impl Validate {
    pub fn new(format: ValidateFormat) -> Self {
        Self { format }
    }

    /// Reconstruct a human-readable location prefix from structured fields.
    fn location(issue: &ValidationIssue) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(ref sw) = issue.software {
            parts.push(format!("software '{}'", sw));
        }
        if let Some(ref ch) = issue.channel {
            parts.push(format!("channel '{}'", ch));
        }
        if let Some(ref src) = issue.source {
            parts.push(format!("source '{}'", src));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!("{}: ", parts.join(", "))
        }
    }

    fn output_text(&self, sw_count: usize, cs_count: usize, issues: &[ValidationIssue]) {
        println!("{}  repo.toml syntax is valid", "OK".green().bold());
        println!(
            "{}  {} software(s), {} custom source(s)",
            "OK".green().bold(),
            sw_count,
            cs_count
        );

        if issues.is_empty() {
            println!("{}  no issues found", "OK".green().bold());
        } else {
            println!("\nissues found:");
            for issue in issues {
                println!("  {}{}", Self::location(issue), issue.description);
            }
        }
    }

    fn output_json(
        &self,
        sw_count: usize,
        cs_count: usize,
        issues: &[ValidationIssue],
    ) -> serde_json::Result<()> {
        let output = serde_json::json!({
            "valid": issues.is_empty(),
            "software_count": sw_count,
            "custom_source_count": cs_count,
            "issues": issues,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
        Ok(())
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
        let cs_count = config.custom_sources.len();

        match self.format {
            ValidateFormat::Text => {
                self.output_text(sw_count, cs_count, &issues);
                if issues.is_empty() {
                    Ok(())
                } else {
                    let s = if issues.len() == 1 { "" } else { "s" };
                    Err(RuntimeError::RepoDirError(format!(
                        "{} issue{} found",
                        issues.len(),
                        s
                    )))
                }
            }
            ValidateFormat::JSON => {
                self.output_json(sw_count, cs_count, &issues)
                    .map_err(|e| RuntimeError::RepoDirError(e.to_string()))?;
                // Always return Ok in JSON mode — the JSON itself contains
                // the validation result, no extra stderr needed.
                Ok(())
            }
        }
    }
}
