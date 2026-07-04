use std::collections::HashSet;

use anstream::{eprintln, println};
use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use instckr_core::Runtime;
use instckr_core::RuntimeError;

/// The "refresh" subcommand: copies entries from `current.db` into `local.db`.
pub struct Refresh {
    quiet: bool,
    exclude_ids: Option<String>,
    include_ids: Option<String>,
}

impl Default for Refresh {
    fn default() -> Self {
        Self::new(false, None, None)
    }
}

impl Refresh {
    pub fn new(quiet: bool, exclude_ids: Option<String>, include_ids: Option<String>) -> Self {
        Self {
            quiet,
            exclude_ids,
            include_ids,
        }
    }

    /// Software-level filter: only matches plain sw_id tokens (no channel suffix).
    fn is_sw_filtered(&self, sw: &instckr_core::Software) -> bool {
        if let Some(ref exclude) = self.exclude_ids
            && exclude
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .any(|t| {
                    Self::parse_token(t).1.is_none()
                        && Self::parse_token(t).0.eq_ignore_ascii_case(&sw.id)
                })
        {
            return true;
        }
        if let Some(ref include) = self.include_ids {
            let all_ids: Vec<&str> = include
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|t| {
                    let (id, _) = Self::parse_token(t);
                    id
                })
                .collect();
            if !all_ids.is_empty() && !all_ids.iter().any(|id| id.eq_ignore_ascii_case(&sw.id)) {
                return true;
            }
        }
        false
    }

    /// Item-level filter: checks both `sw_id` and `sw_id:channel_name` tokens.
    fn is_item_filtered(&self, sw_id: &str, channel_name: &str) -> bool {
        let ch_match = |ch: &str| {
            ch.split(':')
                .any(|part| part.eq_ignore_ascii_case(channel_name))
        };
        if let Some(ref exclude) = self.exclude_ids
            && exclude
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .any(|t| {
                    let (id, ch) = Self::parse_token(t);
                    id.eq_ignore_ascii_case(sw_id) && ch.is_none_or(&ch_match)
                })
        {
            return true;
        }
        if let Some(ref include) = self.include_ids {
            let matched = include
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .any(|t| {
                    let (id, ch) = Self::parse_token(t);
                    id.eq_ignore_ascii_case(sw_id) && ch.is_none_or(&ch_match)
                });
            if !matched {
                return true;
            }
        }
        false
    }

    fn parse_token(token: &str) -> (&str, Option<&str>) {
        match token.split_once(':') {
            Some((id, ch)) if !ch.trim().is_empty() => (id.trim(), Some(ch.trim())),
            Some((id, _)) => (id.trim(), None),
            _ => (token.trim(), None),
        }
    }
}

#[async_trait]
impl Action for Refresh {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let config = runtime.load_config().await?;

        let local_db = runtime.load_database("local.db")?;
        local_db.create_tables()?;

        let current_db = runtime.load_database("current.db")?;
        current_db.create_tables()?;

        // Remove entries that no longer exist in config
        local_db.remove_unused(&config.softwares)?;
        current_db.remove_unused(&config.softwares)?;

        // Warn if any --include-ids / --exclude-ids don't match
        let warn_unmatched = |list: &str, label: &str| {
            for raw in list.split(',') {
                let token = raw.trim();
                if token.is_empty() {
                    continue;
                }
                if token == ":" {
                    eprintln!(
                        "  {}: ':' has no id or channel, skipped",
                        "Warning".yellow().bold()
                    );
                    continue;
                }
                if token.starts_with(':') {
                    eprintln!(
                        "  {}: \"{}\" has no id before ':', skipped",
                        "Warning".yellow().bold(),
                        token
                    );
                    continue;
                }
                if token.ends_with(':') && token.len() > 1 {
                    eprintln!(
                        "  {}: \"{}\" has trailing ':', skipped",
                        "Warning".yellow().bold(),
                        token
                    );
                    continue;
                }
                let (id, ch) = Self::parse_token(token);
                let matched = config.softwares.iter().any(|sw| {
                    sw.id.eq_ignore_ascii_case(id)
                        && ch.is_none_or(|c| {
                            c.split(':').any(|part| {
                                sw.channels
                                    .iter()
                                    .any(|ch| ch.name.eq_ignore_ascii_case(part))
                            })
                        })
                });
                if !matched {
                    eprintln!(
                        "{}: {} \"{}\" not found",
                        "Warning".yellow().bold(),
                        label,
                        token.bold()
                    );
                }
            }
        };
        if let Some(ref include) = self.include_ids {
            warn_unmatched(include, "include-id");
        }
        if let Some(ref exclude) = self.exclude_ids {
            warn_unmatched(exclude, "exclude-id");
        }

        let mut count = 0u32;

        // Move entries from current.db to local.db — only if an update is available.
        for sw in &config.softwares {
            if self.is_sw_filtered(sw) {
                continue;
            }

            for ch in &sw.channels {
                if self.is_item_filtered(&sw.id, &ch.name) {
                    continue;
                }

                let mut seen = HashSet::new();
                for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                    if !seen.insert(sk) {
                        continue;
                    }

                    let (current_version, last_check, local_version, _download_urls, version_type) =
                        instckr_core::db_query::fetch_source_info(
                            &current_db,
                            &local_db,
                            sw,
                            &ch.name,
                            sk,
                        )?;

                    if let Some(ref v) = current_version
                        && instckr_core::is_update_available(
                            Some(v.as_str()),
                            local_version.as_deref(),
                            &version_type,
                        )
                    {
                        let ch_obj = instckr_core::Channel {
                            name: ch.name.clone(),
                            description: None,
                            sources: Default::default(),
                        };
                        local_db.update_info(
                            sw,
                            &ch_obj,
                            sk,
                            v,
                            last_check.as_deref().unwrap_or(""),
                            None,
                        )?;
                        count += 1;
                        if !self.quiet {
                            println!(
                                "{} {} {} - {}",
                                "Refreshed".green().bold(),
                                sw.name.bold(),
                                format!("({})", ch.name).dimmed(),
                                v.magenta(),
                            );
                        }
                    }
                }
            }
        }

        if !self.quiet {
            println!("{} {} entries refreshed", "Done".green().bold(), count);
        }

        Ok(())
    }
}
