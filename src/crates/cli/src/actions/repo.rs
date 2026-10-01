use anstream::{print, println};
use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::cli::CLAP_STYLING;
use instckr_core::repo_edit::{
    self, ConditionalParams, CustomSourceDefinition, DownloadEntryOptions,
    ValueType as CoreValueType,
};
use instckr_core::{
    ParamCondition, Runtime, RuntimeError, known_param_names_for, param_hints_for,
    required_param_names_for,
};

/// Value interpretation mode for `set` commands.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum ValueType {
    /// Auto-detect (bool → int → float → string)
    Auto,
    /// Force string
    String,
    /// Force boolean
    Bool,
    /// Parse as JSON
    Json,
    /// Force number (int or float)
    Number,
}

impl From<ValueType> for CoreValueType {
    fn from(value_type: ValueType) -> Self {
        match value_type {
            ValueType::Auto => Self::Auto,
            ValueType::String => Self::String,
            ValueType::Bool => Self::Bool,
            ValueType::Json => Self::Json,
            ValueType::Number => Self::Number,
        }
    }
}

// -- Top-level subcommand ----------------------------------------------------

#[derive(Debug, clap::Subcommand)]
pub enum RepoCommand {
    /// Manage repo-level [config] defaults
    #[command(styles = CLAP_STYLING)]
    SourceConfig {
        #[command(subcommand)]
        command: SourceConfigCmd,
    },
    /// Manage [[softwares]] entries
    #[command(styles = CLAP_STYLING)]
    Software {
        #[command(subcommand)]
        command: SoftwareCmd,
    },
    /// Manage [[sources]] custom source definitions
    #[command(styles = CLAP_STYLING)]
    CustomSource {
        #[command(subcommand)]
        command: CustomCmd,
    },
}

// -- [config] subcommands --------------------------------------------------

#[derive(Debug, clap::Subcommand)]
pub enum SourceConfigCmd {
    /// Add a repo-level default config for a source type
    Add { source_type: String },
    /// Remove a repo-level default config
    Remove { source_type: String },
    /// Set a param on a repo-level config entry
    Set {
        source_type: String,
        kv: String,
        /// Value interpretation mode
        #[arg(long, value_enum, default_value_t = ValueType::Auto)]
        value_type: ValueType,
    },
    /// Unset a param on a repo-level config entry
    Unset { source_type: String, key: String },
}

// -- [[softwares]] subcommands -----------------------------------------------

#[derive(Debug, clap::Subcommand)]
pub enum SoftwareCmd {
    /// Add a new software entry
    Add {
        id: String,
        name: String,
        #[arg(long)]
        description: Option<String>,
    },
    /// Modify an existing software entry
    Modify {
        id: String,
        #[arg(long)]
        new_id: Option<String>,
        #[arg(long)]
        new_name: Option<String>,
        #[arg(long)]
        description: Option<String>,
    },
    /// Remove a software entry
    Remove {
        id: String,
        #[arg(short, long)]
        yes: bool,
    },
    /// Manage source configs for a software
    #[command(styles = CLAP_STYLING)]
    SourceConfig {
        #[command(subcommand)]
        command: SoftwareSourceCmd,
    },
    /// Manage channels of a software
    #[command(styles = CLAP_STYLING)]
    Channel {
        #[command(subcommand)]
        command: ChannelCmd,
    },
}

// -- software source-config subcommands --------------------------------------

#[derive(Debug, clap::Subcommand)]
pub enum SoftwareSourceCmd {
    /// Add a source to a software
    Add { id: String, source_type: String },
    /// Set a parameter on a software source
    Set {
        id: String,
        source_type: String,
        kv: String,
        /// Value interpretation mode
        #[arg(long, value_enum, default_value_t = ValueType::Auto)]
        value_type: ValueType,
    },
    /// Unset a parameter on a software source
    Unset {
        id: String,
        source_type: String,
        key: String,
    },
    /// Remove a source from a software
    Remove { id: String, source_type: String },
}

// -- software channel subcommands --------------------------------------------

#[derive(Debug, clap::Subcommand)]
pub enum ChannelCmd {
    /// Add a channel to a software
    Add {
        id: String,
        channel_name: String,
        #[arg(long)]
        description: Option<String>,
    },
    /// Modify a channel
    Modify {
        id: String,
        channel_name: String,
        #[arg(long)]
        new_name: Option<String>,
        #[arg(long)]
        description: Option<String>,
    },
    /// Remove a channel from a software
    Remove {
        id: String,
        channel_name: String,
        #[arg(short, long)]
        yes: bool,
    },
    /// Manage sources for a channel
    #[command(styles = CLAP_STYLING)]
    Source {
        #[command(subcommand)]
        command: ChannelSourceCmd,
    },
}

// -- channel source subcommands ----------------------------------------------

#[derive(Debug, clap::Subcommand)]
pub enum ChannelSourceCmd {
    /// Add a source to a channel
    Add {
        id: String,
        channel_name: String,
        source_type: String,
    },
    /// Set a parameter on a channel source
    Set {
        id: String,
        channel_name: String,
        source_type: String,
        kv: String,
        /// Value interpretation mode
        #[arg(long, value_enum, default_value_t = ValueType::Auto)]
        value_type: ValueType,
    },
    /// Unset a parameter on a channel source
    Unset {
        id: String,
        channel_name: String,
        source_type: String,
        key: String,
    },
    /// Remove a source from a channel
    Remove {
        id: String,
        channel_name: String,
        source_type: String,
    },
    /// Manage download URLs for a channel source
    #[command(name = "download-url", styles = CLAP_STYLING)]
    DlUrl {
        #[command(subcommand)]
        command: ChannelSourceDownloadCmd,
    },
}

// -- channel source download subcommands --------------------------------------

#[derive(Debug, clap::Subcommand)]
pub enum ChannelSourceDownloadCmd {
    /// Add a download URL entry to a channel source
    Add {
        id: String,
        channel_name: String,
        source_type: String,
        /// Template URL with {key} placeholders
        #[arg(long)]
        url: Option<String>,
        /// Literal URL, no expansion
        #[arg(long)]
        url_raw: Option<String>,
        /// Glob pattern matching github-release assets
        #[arg(long)]
        glob: Option<String>,
        /// Pre-computed URL prefix shortcut
        #[arg(long)]
        prefix_type: Option<String>,
        /// Human-readable description of this download
        #[arg(long)]
        description: Option<String>,
    },
    /// Modify a download URL entry
    Modify {
        id: String,
        channel_name: String,
        source_type: String,
        /// 1-based index of the download entry to modify
        index: usize,
        /// New template URL
        #[arg(long)]
        url: Option<String>,
        /// New literal URL
        #[arg(long)]
        url_raw: Option<String>,
        /// New glob pattern
        #[arg(long)]
        glob: Option<String>,
        /// New prefix-type
        #[arg(long)]
        prefix_type: Option<String>,
        /// New description
        #[arg(long)]
        description: Option<String>,
    },
    /// Remove a download URL entry from a channel source
    Remove {
        id: String,
        channel_name: String,
        source_type: String,
        /// 1-based index of the download entry to remove
        index: usize,
    },
}

// -- [[sources]] custom source subcommands -----------------------------------

#[derive(Debug, clap::Subcommand)]
pub enum CustomCmd {
    /// Add a new custom source definition
    Add {
        name: String,
        #[arg(long)]
        base: String,
        #[arg(long)]
        description: Option<String>,
    },
    /// Modify a custom source definition
    Modify {
        name: String,
        #[arg(long)]
        new_name: Option<String>,
        #[arg(long)]
        new_base: Option<String>,
        #[arg(long)]
        description: Option<String>,
    },
    /// Remove a custom source definition
    Remove {
        name: String,
        #[arg(short, long)]
        yes: bool,
    },
    /// Manage argument definitions for a custom source
    #[command(styles = CLAP_STYLING)]
    Args {
        #[command(subcommand)]
        command: CustomArgsCmd,
    },
    /// Manage parameter templates for a custom source
    #[command(styles = CLAP_STYLING)]
    Params {
        #[command(subcommand)]
        command: CustomParamsCmd,
    },
}

#[derive(Debug, clap::Subcommand)]
pub enum CustomArgsCmd {
    /// Add an argument definition
    Add {
        name: String,
        arg_name: String,
        #[arg(long)]
        required: bool,
        #[arg(long)]
        description: Option<String>,
    },
    /// Modify an argument definition
    Modify {
        name: String,
        arg_name: String,
        #[arg(long)]
        required: Option<bool>,
        #[arg(long)]
        description: Option<String>,
    },
    /// Remove an argument definition
    Remove { name: String, arg_name: String },
}

#[derive(Debug, clap::Subcommand)]
pub enum CustomParamsCmd {
    /// Set parameter template values
    Set {
        name: String,
        kvs: Vec<String>,
        /// Value interpretation mode
        #[arg(long, value_enum, default_value_t = ValueType::Auto)]
        value_type: ValueType,
        /// Conditional: <arg> <exists|not-exist>
        #[arg(long, num_args = 2, value_names = &["arg", "type"])]
        condition: Option<Vec<String>>,
    },
    /// Remove a parameter template value
    Remove {
        name: String,
        key: String,
        /// Conditional: <arg> <exists|not-exist>
        #[arg(long, num_args = 2, value_names = &["arg", "type"])]
        condition: Option<Vec<String>>,
    },
}

// -- Action impl -------------------------------------------------------------

pub struct Repo {
    command: RepoCommand,
}

impl Repo {
    pub fn new(command: RepoCommand) -> Self {
        Self { command }
    }
}

/// Translate the `--condition <arg> <exists|not-exist>` flag into the config
/// vocabulary.
///
/// The stored spelling is `arg-exists` / `arg-not-exist`; writing the short flag
/// name would produce a file the parser rejects.
fn parse_condition<'a>(
    condition: &'a Option<Vec<String>>,
) -> Result<Option<ConditionalParams<'a>>, RuntimeError> {
    let Some(pair) = condition else {
        return Ok(None);
    };
    let kind = match pair[1].as_str() {
        "exists" => ParamCondition::Exists,
        "not-exist" => ParamCondition::NotExist,
        other => {
            return Err(RuntimeError::RepoDirError(format!(
                "condition type must be 'exists' or 'not-exist', got '{other}'"
            )));
        }
    };
    Ok(Some(ConditionalParams {
        arg: &pair[0],
        condition: kind,
    }))
}

/// Format a param name with its choices annotation, e.g. `type [tag|title]`.
fn fmt_param(name: &str, hints: &[instckr_core::ParamHint]) -> String {
    if let Some(hint) = hints.iter().find(|hint| hint.name == name)
        && !hint.choices.is_empty()
    {
        format!("{} [{}]", name, hint.choices.join("|"))
    } else {
        name.to_string()
    }
}

/// Print warnings/hints about unfilled required and available optional params.
fn warn_after_add(runtime: &Runtime, source_type: &str) {
    let hints = param_hints_for(source_type);

    let Some(required) = required_param_names_for(source_type) else {
        // Custom source: fall back to showing all known params of its base.
        let Ok(Some(base)) = repo_edit::custom_source_base(runtime, source_type) else {
            return;
        };
        let Some(params) = known_param_names_for(&base.to_string()) else {
            return;
        };
        if !params.is_empty() {
            println!(
                "{} known params for '{source_type}': {}",
                "hint:".yellow(),
                params.join(", ")
            );
        }
        return;
    };
    if !required.is_empty() {
        let formatted: Vec<_> = required
            .iter()
            .map(|name| {
                if let Some(hints) = hints {
                    fmt_param(name, hints)
                } else {
                    name.to_string()
                }
            })
            .collect();
        println!(
            "{} required params for '{source_type}': {}",
            "warning:".yellow().bold(),
            formatted.join(", ")
        );
    }
    // Show optional params as hint (all known minus required).
    if let Some(all) = known_param_names_for(source_type) {
        let optional: Vec<_> = all
            .iter()
            .filter(|param| !required.contains(param))
            .copied()
            .collect();
        if !optional.is_empty() {
            let formatted: Vec<_> = optional
                .iter()
                .map(|name| {
                    if let Some(hints) = hints {
                        fmt_param(name, hints)
                    } else {
                        name.to_string()
                    }
                })
                .collect();
            println!(
                "{} optional params for '{source_type}': {}",
                "hint:".cyan(),
                formatted.join(", ")
            );
        }
    }

    // Special hint for external-command: args/arg<n> mutual exclusivity
    if source_type == "external-command" {
        println!(
            "{} use `args = [\"cmd\", \"arg1\", ...]` (recommended) or `arg0`/`arg1`/... numbered keys (for custom source conditional params)",
            "hint:".cyan(),
        );
        println!(
            "{} they are mutually exclusive — use one or the other, not both",
            "hint:".cyan(),
        );
    }
}

/// Ask for confirmation on the terminal, unless `yes` was passed.
fn confirm(question: &str, yes: bool) -> bool {
    if yes {
        return true;
    }
    print!("{question} [y/N] ");
    use std::io::Write;
    std::io::stdout().flush().ok();
    let mut input = String::new();
    std::io::stdin().read_line(&mut input).ok();
    input.trim().eq_ignore_ascii_case("y")
}

fn download_options(
    url: &Option<String>,
    url_raw: &Option<String>,
    glob: &Option<String>,
    prefix_type: &Option<String>,
    description: &Option<String>,
) -> DownloadEntryOptions {
    DownloadEntryOptions {
        url: url.clone(),
        url_raw: url_raw.clone(),
        glob: glob.clone(),
        prefix_type: prefix_type.clone(),
        description: description.clone(),
    }
}

#[async_trait]
impl Action for Repo {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        match &self.command {
            RepoCommand::SourceConfig { command } => match command {
                SourceConfigCmd::Add { source_type } => {
                    repo_edit::add_config(runtime, source_type)?;
                    println!(
                        "  {} repo-level config for '{source_type}'",
                        "Added".green().bold()
                    );
                }
                SourceConfigCmd::Remove { source_type } => {
                    repo_edit::remove_config(runtime, source_type)?;
                    println!(
                        "  {} repo-level config for '{source_type}'",
                        "Removed".green().bold()
                    );
                }
                SourceConfigCmd::Set {
                    source_type,
                    kv,
                    value_type,
                } => {
                    repo_edit::set_config_param(runtime, source_type, kv, (*value_type).into())?;
                    println!(
                        "  {} param on repo-level config for '{source_type}'",
                        "Set".green().bold()
                    );
                }
                SourceConfigCmd::Unset { source_type, key } => {
                    repo_edit::unset_config_param(runtime, source_type, key)?;
                    println!(
                        "  {} param on repo-level config for '{source_type}'",
                        "Unset".green().bold()
                    );
                }
            },

            RepoCommand::Software { command } => match command {
                SoftwareCmd::Add {
                    id,
                    name,
                    description,
                } => {
                    repo_edit::add_software(runtime, id, name, description.as_deref())?;
                    println!("{} software '{id}' ('{name}')", "Added".green().bold());
                    println!(
                        "{} use 'repo software channel add' to add a channel",
                        "hint:".bold().cyan()
                    );
                }
                SoftwareCmd::Modify {
                    id,
                    new_id,
                    new_name,
                    description,
                } => {
                    repo_edit::modify_software(
                        runtime,
                        id,
                        new_id.as_deref(),
                        new_name.as_deref(),
                        description.as_deref(),
                    )?;
                    println!("{} software '{id}'", "Modified".green().bold());
                }
                SoftwareCmd::Remove { id, yes } => {
                    if !confirm(&format!("Remove software '{id}'?"), *yes) {
                        println!("Cancelled.");
                        return Ok(());
                    }
                    repo_edit::remove_software(runtime, id)?;
                    println!("{} software '{id}'", "Removed".green().bold());
                }
                SoftwareCmd::SourceConfig { command } => match command {
                    SoftwareSourceCmd::Add { id, source_type } => {
                        repo_edit::add_software_source(runtime, id, source_type)?;
                        println!(
                            "{} source '{source_type}' to '{id}'",
                            "Added".green().bold()
                        );
                        warn_after_add(runtime, source_type);
                    }
                    SoftwareSourceCmd::Set {
                        id,
                        source_type,
                        kv,
                        value_type,
                    } => {
                        repo_edit::set_software_source_param(
                            runtime,
                            id,
                            source_type,
                            kv,
                            (*value_type).into(),
                        )?;
                        println!("Set param on '{source_type}' for '{id}'");
                    }
                    SoftwareSourceCmd::Unset {
                        id,
                        source_type,
                        key,
                    } => {
                        repo_edit::unset_software_source_param(runtime, id, source_type, key)?;
                        println!("Unset param on '{source_type}' for '{id}'");
                    }
                    SoftwareSourceCmd::Remove { id, source_type } => {
                        repo_edit::remove_software_source(runtime, id, source_type)?;
                        println!("Removed source '{source_type}' from '{id}'");
                    }
                },
                SoftwareCmd::Channel { command } => match command {
                    ChannelCmd::Add {
                        id,
                        channel_name,
                        description,
                    } => {
                        repo_edit::add_channel(runtime, id, channel_name, description.as_deref())?;
                        println!(
                            "{} channel '{channel_name}' to '{id}'",
                            "Added".green().bold()
                        );
                    }
                    ChannelCmd::Modify {
                        id,
                        channel_name,
                        new_name,
                        description,
                    } => {
                        repo_edit::modify_channel(
                            runtime,
                            id,
                            channel_name,
                            new_name.as_deref(),
                            description.as_deref(),
                        )?;
                        println!("Modified channel '{channel_name}' for '{id}'");
                    }
                    ChannelCmd::Remove {
                        id,
                        channel_name,
                        yes,
                    } => {
                        if !confirm(
                            &format!("Remove channel '{channel_name}' from '{id}'?"),
                            *yes,
                        ) {
                            println!("Cancelled.");
                            return Ok(());
                        }
                        repo_edit::remove_channel(runtime, id, channel_name)?;
                    }
                    ChannelCmd::Source { command } => match command {
                        ChannelSourceCmd::Add {
                            id,
                            channel_name,
                            source_type,
                        } => {
                            repo_edit::add_channel_source(runtime, id, channel_name, source_type)?;
                            println!(
                                "{} source '{source_type}' to '{id}' channel '{channel_name}'",
                                "Added".green().bold()
                            );
                            warn_after_add(runtime, source_type);
                        }
                        ChannelSourceCmd::Set {
                            id,
                            channel_name,
                            source_type,
                            kv,
                            value_type,
                        } => {
                            repo_edit::set_channel_source_param(
                                runtime,
                                id,
                                channel_name,
                                source_type,
                                kv,
                                (*value_type).into(),
                            )?;
                            println!(
                                "  Set param on '{source_type}' for '{id}' channel '{channel_name}'"
                            );
                        }
                        ChannelSourceCmd::Unset {
                            id,
                            channel_name,
                            source_type,
                            key,
                        } => {
                            repo_edit::unset_channel_source_param(
                                runtime,
                                id,
                                channel_name,
                                source_type,
                                key,
                            )?;
                            println!(
                                "  Unset param on '{source_type}' for '{id}' channel '{channel_name}'"
                            );
                        }
                        ChannelSourceCmd::Remove {
                            id,
                            channel_name,
                            source_type,
                        } => {
                            repo_edit::remove_channel_source(
                                runtime,
                                id,
                                channel_name,
                                source_type,
                            )?;
                            println!(
                                "  Removed source '{source_type}' from '{id}' channel '{channel_name}'"
                            );
                        }
                        ChannelSourceCmd::DlUrl { command } => match command {
                            ChannelSourceDownloadCmd::Add {
                                id,
                                channel_name,
                                source_type,
                                url,
                                url_raw,
                                glob,
                                prefix_type,
                                description,
                            } => {
                                let options =
                                    download_options(url, url_raw, glob, prefix_type, description);
                                let index = repo_edit::add_download_entry(
                                    runtime,
                                    id,
                                    channel_name,
                                    source_type,
                                    &options,
                                )?;
                                println!(
                                    "{} download url #{} for {} - {} ({})",
                                    "Added".green().bold(),
                                    index,
                                    id.bold(),
                                    channel_name.green(),
                                    source_type,
                                );
                            }
                            ChannelSourceDownloadCmd::Modify {
                                id,
                                channel_name,
                                source_type,
                                index,
                                url,
                                url_raw,
                                glob,
                                prefix_type,
                                description,
                            } => {
                                let options =
                                    download_options(url, url_raw, glob, prefix_type, description);
                                repo_edit::modify_download_entry(
                                    runtime,
                                    id,
                                    channel_name,
                                    source_type,
                                    *index,
                                    &options,
                                )?;
                                println!(
                                    "{} download url #{} for {} - {} ({})",
                                    "Modified".yellow().bold(),
                                    index,
                                    id.bold(),
                                    channel_name.green(),
                                    source_type,
                                );
                            }
                            ChannelSourceDownloadCmd::Remove {
                                id,
                                channel_name,
                                source_type,
                                index,
                            } => {
                                repo_edit::remove_download_entry(
                                    runtime,
                                    id,
                                    channel_name,
                                    source_type,
                                    *index,
                                )?;
                                println!(
                                    "{} download url #{} from {} - {} ({})",
                                    "Removed".red().bold(),
                                    index,
                                    id.bold(),
                                    channel_name.green(),
                                    source_type,
                                );
                            }
                        },
                    },
                },
            },

            RepoCommand::CustomSource { command } => match command {
                CustomCmd::Add {
                    name,
                    base,
                    description,
                } => {
                    repo_edit::add_custom_source(
                        runtime,
                        name,
                        CustomSourceDefinition {
                            base: Some(base.clone()),
                            description: description.clone(),
                            ..CustomSourceDefinition::default()
                        },
                    )?;
                    println!(
                        "{} custom source '{name}' (base: {base})",
                        "Added".green().bold()
                    );
                }
                CustomCmd::Modify {
                    name,
                    new_name,
                    new_base,
                    description,
                } => {
                    repo_edit::update_custom_source(
                        runtime,
                        name,
                        new_name.as_deref(),
                        CustomSourceDefinition {
                            base: new_base.clone(),
                            description: description.clone(),
                            ..CustomSourceDefinition::default()
                        },
                    )?;
                    println!("{} custom source '{name}'", "Modified".green().bold());
                }
                CustomCmd::Remove { name, yes } => {
                    if !confirm(&format!("Remove custom source '{name}'?"), *yes) {
                        println!("Cancelled.");
                        return Ok(());
                    }
                    repo_edit::remove_custom_source(runtime, name)?;
                    println!("{} custom source '{name}'", "Removed".green().bold());
                }
                CustomCmd::Args { command } => match command {
                    CustomArgsCmd::Add {
                        name,
                        arg_name,
                        required,
                        description,
                    } => {
                        repo_edit::add_custom_arg(
                            runtime,
                            name,
                            arg_name,
                            *required,
                            description.as_deref(),
                        )?;
                        println!(
                            "{} arg '{arg_name}' to custom source '{name}'",
                            "Added".green().bold()
                        );
                    }
                    CustomArgsCmd::Modify {
                        name,
                        arg_name,
                        required,
                        description,
                    } => {
                        repo_edit::modify_custom_arg(
                            runtime,
                            name,
                            arg_name,
                            *required,
                            description.as_deref(),
                        )?;
                        println!("Modified arg '{arg_name}' in custom source '{name}'");
                    }
                    CustomArgsCmd::Remove { name, arg_name } => {
                        repo_edit::remove_custom_arg(runtime, name, arg_name)?;
                        println!("Removed arg '{arg_name}' from custom source '{name}'");
                    }
                },
                CustomCmd::Params { command } => match command {
                    CustomParamsCmd::Set {
                        name,
                        kvs,
                        value_type,
                        condition,
                    } => {
                        let condition = parse_condition(condition)?;
                        repo_edit::set_custom_params(
                            runtime,
                            name,
                            kvs,
                            (*value_type).into(),
                            condition,
                        )?;
                        println!("Set params on custom source '{name}'");
                    }
                    CustomParamsCmd::Remove {
                        name,
                        key,
                        condition,
                    } => {
                        let condition = parse_condition(condition)?;
                        repo_edit::remove_custom_param(runtime, name, key, condition)?;
                        println!("Removed param from custom source '{name}'");
                    }
                },
            },
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flag vocabulary (`exists` / `not-exist`) differs from the config
    /// vocabulary (`arg-exists` / `arg-not-exist`); a mismatch writes a file the
    /// parser rejects.
    #[test]
    fn condition_flag_maps_to_the_config_spelling() {
        let condition = Some(vec!["token".to_string(), "exists".to_string()]);
        let parsed = parse_condition(&condition).unwrap().unwrap();
        assert_eq!(parsed.arg, "token");
        assert_eq!(parsed.condition, ParamCondition::Exists);
        assert_eq!(parsed.condition.as_str(), "arg-exists");

        let condition = Some(vec!["token".to_string(), "not-exist".to_string()]);
        let parsed = parse_condition(&condition).unwrap().unwrap();
        assert_eq!(parsed.condition, ParamCondition::NotExist);
        assert_eq!(parsed.condition.as_str(), "arg-not-exist");

        let none: Option<Vec<String>> = None;
        assert!(parse_condition(&none).unwrap().is_none());
    }

    #[test]
    fn unknown_condition_is_rejected() {
        let condition = Some(vec!["token".to_string(), "sometimes".to_string()]);
        let err = parse_condition(&condition).unwrap_err();
        assert!(err.to_string().contains("exists"), "{err}");
    }
}
