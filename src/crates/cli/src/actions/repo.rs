pub mod channel;
pub mod custom;
pub mod helpers;
pub mod software;
pub mod source;
pub mod source_config;

use anstream::{print, println};
use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::cli::CLAP_STYLING;
use instckr_core::Runtime;
use instckr_core::RuntimeError;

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

#[async_trait]
impl Action for Repo {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        match &self.command {
            RepoCommand::SourceConfig { command } => match command {
                SourceConfigCmd::Add { source_type } => {
                    source_config::add(runtime, source_type)?;
                    println!(
                        "  {} repo-level config for '{source_type}'",
                        "Added".green().bold()
                    );
                }
                SourceConfigCmd::Remove { source_type } => {
                    source_config::remove(runtime, source_type)?;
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
                    source_config::set(runtime, source_type, kv, *value_type)?;
                    println!(
                        "  {} param on repo-level config for '{source_type}'",
                        "Set".green().bold()
                    );
                }
                SourceConfigCmd::Unset { source_type, key } => {
                    source_config::unset(runtime, source_type, key)?;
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
                    software::add(runtime, id, name, description.as_deref())?;
                }
                SoftwareCmd::Modify {
                    id,
                    new_id,
                    new_name,
                    description,
                } => {
                    software::modify(
                        runtime,
                        id,
                        new_id.as_deref(),
                        new_name.as_deref(),
                        description.as_deref(),
                    )?;
                    println!("{} software '{id}'", "Modified".green().bold());
                }
                SoftwareCmd::Remove { id, yes } => {
                    if !yes {
                        print!("Remove software '{id}'? [y/N] ");
                        use std::io::Write;
                        std::io::stdout().flush().ok();
                        let mut input = String::new();
                        std::io::stdin().read_line(&mut input).ok();
                        if !input.trim().eq_ignore_ascii_case("y") {
                            println!("Cancelled.");
                            return Ok(());
                        }
                    }
                    software::remove(runtime, id)?;
                }
                SoftwareCmd::SourceConfig { command } => match command {
                    SoftwareSourceCmd::Add { id, source_type } => {
                        source::software_add(runtime, id, source_type)?;
                        println!(
                            "{} source '{source_type}' to '{id}'",
                            "Added".green().bold()
                        );
                    }
                    SoftwareSourceCmd::Set {
                        id,
                        source_type,
                        kv,
                        value_type,
                    } => {
                        source::software_set(runtime, id, source_type, kv, *value_type)?;
                        println!("Set param on '{source_type}' for '{id}'");
                    }
                    SoftwareSourceCmd::Unset {
                        id,
                        source_type,
                        key,
                    } => {
                        source::software_unset(runtime, id, source_type, key)?;
                        println!("Unset param on '{source_type}' for '{id}'");
                    }
                    SoftwareSourceCmd::Remove { id, source_type } => {
                        source::software_remove(runtime, id, source_type)?;
                        println!("Removed source '{source_type}' from '{id}'");
                    }
                },
                SoftwareCmd::Channel { command } => match command {
                    ChannelCmd::Add {
                        id,
                        channel_name,
                        description,
                    } => {
                        channel::add(runtime, id, channel_name, description.as_deref())?;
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
                        channel::modify(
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
                        if !yes {
                            print!("Remove channel '{channel_name}' from '{id}'? [y/N] ");
                            use std::io::Write;
                            std::io::stdout().flush().ok();
                            let mut input = String::new();
                            std::io::stdin().read_line(&mut input).ok();
                            if !input.trim().eq_ignore_ascii_case("y") {
                                println!("Cancelled.");
                                return Ok(());
                            }
                        }
                        channel::remove(runtime, id, channel_name)?;
                    }
                    ChannelCmd::Source { command } => match command {
                        ChannelSourceCmd::Add {
                            id,
                            channel_name,
                            source_type,
                        } => {
                            source::channel_add(runtime, id, channel_name, source_type)?;
                            println!(
                                "{} source '{source_type}' to '{id}' channel '{channel_name}'",
                                "Added".green().bold()
                            );
                        }
                        ChannelSourceCmd::Set {
                            id,
                            channel_name,
                            source_type,
                            kv,
                            value_type,
                        } => {
                            source::channel_set(
                                runtime,
                                id,
                                channel_name,
                                source_type,
                                kv,
                                *value_type,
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
                            source::channel_unset(runtime, id, channel_name, source_type, key)?;
                            println!(
                                "  Unset param on '{source_type}' for '{id}' channel '{channel_name}'"
                            );
                        }
                        ChannelSourceCmd::Remove {
                            id,
                            channel_name,
                            source_type,
                        } => {
                            source::channel_remove(runtime, id, channel_name, source_type)?;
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
                                source::download_add(
                                    runtime,
                                    id,
                                    channel_name,
                                    source_type,
                                    url.as_deref(),
                                    url_raw.as_deref(),
                                    glob.as_deref(),
                                    prefix_type.as_deref(),
                                    description.as_deref(),
                                )?;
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
                                source::download_modify(
                                    runtime,
                                    id,
                                    channel_name,
                                    source_type,
                                    *index,
                                    url.as_deref(),
                                    url_raw.as_deref(),
                                    glob.as_deref(),
                                    prefix_type.as_deref(),
                                    description.as_deref(),
                                )?;
                            }
                            ChannelSourceDownloadCmd::Remove {
                                id,
                                channel_name,
                                source_type,
                                index,
                            } => {
                                source::download_remove(
                                    runtime,
                                    id,
                                    channel_name,
                                    source_type,
                                    *index,
                                )?;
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
                    custom::add(runtime, name, base, description.as_deref())?;
                }
                CustomCmd::Modify {
                    name,
                    new_name,
                    new_base,
                    description,
                } => {
                    custom::modify(
                        runtime,
                        name,
                        new_name.as_deref(),
                        new_base.as_deref(),
                        description.as_deref(),
                    )?;
                    println!("{} custom source '{name}'", "Modified".green().bold());
                }
                CustomCmd::Remove { name, yes } => {
                    if !yes {
                        print!("Remove custom source '{name}'? [y/N] ");
                        use std::io::Write;
                        std::io::stdout().flush().ok();
                        let mut input = String::new();
                        std::io::stdin().read_line(&mut input).ok();
                        if !input.trim().eq_ignore_ascii_case("y") {
                            println!("Cancelled.");
                            return Ok(());
                        }
                    }
                    custom::remove(runtime, name)?;
                }
                CustomCmd::Args { command } => match command {
                    CustomArgsCmd::Add {
                        name,
                        arg_name,
                        required,
                        description,
                    } => {
                        custom::args_add(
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
                        custom::args_modify(
                            runtime,
                            name,
                            arg_name,
                            *required,
                            description.as_deref(),
                        )?;
                        println!("Modified arg '{arg_name}' in custom source '{name}'");
                    }
                    CustomArgsCmd::Remove { name, arg_name } => {
                        custom::args_remove(runtime, name, arg_name)?;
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
                        let cond = condition.as_ref().map(|v| (v[0].as_str(), v[1].as_str()));
                        if let Some((_, cond_type)) = cond
                            && cond_type != "exists"
                            && cond_type != "not-exist"
                        {
                            return Err(RuntimeError::RepoDirError(
                                "condition type must be 'exists' or 'not-exist'".to_string(),
                            ));
                        }
                        custom::params_set(runtime, name, kvs, *value_type, cond)?;
                        println!("Set params on custom source '{name}'");
                    }
                    CustomParamsCmd::Remove {
                        name,
                        key,
                        condition,
                    } => {
                        let cond = condition.as_ref().map(|v| (v[0].as_str(), v[1].as_str()));
                        if let Some((_, cond_type)) = cond
                            && cond_type != "exists"
                            && cond_type != "not-exist"
                        {
                            return Err(RuntimeError::RepoDirError(
                                "condition type must be 'exists' or 'not-exist'".to_string(),
                            ));
                        }
                        custom::params_remove(runtime, name, key, cond)?;
                        println!("Removed param from custom source '{name}'");
                    }
                },
            },
        }
        Ok(())
    }
}
