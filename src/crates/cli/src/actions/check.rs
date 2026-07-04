use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use anstream::{eprintln, println};
use async_trait::async_trait;
use colored::Colorize;
use tokio::sync::Semaphore;

use crate::CANCELLED;
use crate::actions::Action;
use instckr_core::Runtime;
use instckr_core::RuntimeError;
use instckr_core::{
    Channel, Software, Source, SourceConfig, SourceKind, TOMLTable, dispatch_source,
    resolve_sources,
};

/// The "check" subcommand: queries all configured sources and stores results in `current.db`.
pub struct Check {
    quiet: bool,
    exclude_ids: Option<String>,
    include_ids: Option<String>,
    retry: u32,
}

/// A queued source check that failed and will be retried.
struct RetryItem {
    label: String,
    sw_name: String,
    sw_id: String,
    ch_name: String,
    sk: SourceKind,
    params: TOMLTable,
    retries_left: u32,
    total_retries: u32,
}

impl Check {
    pub fn new(
        quiet: bool,
        exclude_ids: Option<String>,
        include_ids: Option<String>,
        retry: u32,
    ) -> Self {
        Self {
            quiet,
            exclude_ids,
            include_ids,
            retry,
        }
    }

    /// Software-level filter: only matches plain sw_id tokens (no channel suffix).
    fn is_sw_filtered(&self, sw: &Software) -> bool {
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
    /// Channel can specify multiple values separated by `:` (e.g. `curl:stable:beta`).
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
impl Action for Check {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let config = runtime.load_config().await?;
        let db = runtime.load_database("current.db")?;
        db.create_tables()?;

        let mut success = 0u32;
        let mut failed = 0u32;
        let mut retry_queue: VecDeque<RetryItem> = VecDeque::new();

        // Pre-scan: collect unique WinGet source URLs and refresh caches
        let mut winget_urls: HashMap<String, bool> = HashMap::new();
        for sw in &config.softwares {
            if self.is_sw_filtered(sw) {
                continue;
            }
            for ch in &sw.channels {
                if self.is_item_filtered(&sw.id, &ch.name) {
                    continue;
                }
                let resolved = resolve_sources(
                    &ch.sources,
                    &sw.source_configs,
                    &config.costom_sources,
                    &config.default_config,
                )?;
                for (sk, params) in &resolved {
                    if let SourceKind::WinGet = sk {
                        let url = params
                            .get("source-url")
                            .and_then(|v| v.as_str())
                            .unwrap_or("https://cdn.winget.microsoft.com/cache")
                            .to_string();
                        winget_urls.insert(url, true);
                    }
                }
            }
        }
        if !winget_urls.is_empty() && !self.quiet {
            println!("{} WinGet index ...", "Fetching".green().bold(),);
        }
        for url in winget_urls.keys() {
            instckr_core::sources::winget::refresh_cache(runtime, url).await?;
        }

        // Collect all check items with their metadata and resolved params.
        struct CheckItem {
            source: Box<dyn Source>,
            label: String,
            sw_name: String,
            sw_id: String,
            ch_name: String,
            sk: SourceKind,
            params: TOMLTable,
        }

        let mut items = Vec::new();
        for sw in &config.softwares {
            if self.is_sw_filtered(sw) {
                continue;
            }

            for ch in &sw.channels {
                if self.is_item_filtered(&sw.id, &ch.name) {
                    continue;
                }
                let resolved = resolve_sources(
                    &ch.sources,
                    &sw.source_configs,
                    &config.costom_sources,
                    &config.default_config,
                )?;

                let mut seen = HashSet::new();
                for original_sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                    if !seen.insert(original_sk) {
                        continue;
                    }

                    let resolved_sk =
                        instckr_core::resolve_kind(original_sk, &config.costom_sources)?;
                    let params = resolved.get(&resolved_sk).cloned().unwrap_or_default();
                    let label =
                        format!("{} - {} ({})", sw.name.bold(), ch.name.green(), original_sk);
                    let source = match dispatch_source(&resolved_sk, &resolved) {
                        Ok(s) => s,
                        Err(e) => {
                            println!(
                                "{} {} ... {}",
                                "Failed".bold().red(),
                                label,
                                format!("{e}").yellow(),
                            );
                            failed += 1;
                            continue;
                        }
                    };
                    items.push(CheckItem {
                        source,
                        label,
                        sw_name: sw.name.clone(),
                        sw_id: sw.id.clone(),
                        ch_name: ch.name.clone(),
                        sk: original_sk.clone(),
                        params,
                    });
                }
            }
        }

        // Warn if any --include-ids / --exclude-ids don't match any software or channel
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

        // Run all checks concurrently, limited by a semaphore so we don't
        // overwhelm network resources or hit GitHub rate limits.
        let semaphore = Arc::new(Semaphore::new(10));
        let total_items = items.len();
        let mut join_set = tokio::task::JoinSet::new();
        for item in items {
            let rt = runtime.clone();
            let sem = semaphore.clone();
            join_set.spawn(async move {
                let _permit = sem.acquire().await.ok();
                let result = item.source.check(&rt).await;
                (result, item)
            });
        }

        while let Some(joined) = join_set.join_next().await {
            // Check for Ctrl-C
            if CANCELLED.load(std::sync::atomic::Ordering::Relaxed) {
                if !self.quiet {
                    println!("{}", "Interrupted — saving partial results...".yellow());
                }
                break;
            }

            let (result, item) = joined.map_err(|e| RuntimeError::TaskPanicked(e.to_string()))?;

            match result {
                Ok(check_result) => {
                    let version = check_result.version.clone();
                    let metadata = check_result.metadata;
                    success += 1;
                    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

                    // Resolve download URLs immediately (same context, no spawn).
                    // Failed resolution → warn + skip; does NOT count as failed.
                    let (download_urls, dl_warnings) =
                        instckr_core::format_download_urls(&item.params, &version, &metadata)
                            .unwrap_or((None, Vec::new()));

                    let sw = Software {
                        id: item.sw_id,
                        name: item.sw_name,
                        description: None,
                        channels: vec![],
                        source_configs: Default::default(),
                    };
                    let ch = Channel {
                        name: item.ch_name,
                        description: None,
                        sources: Default::default(),
                    };
                    db.update_info(&sw, &ch, &item.sk, &version, &now, download_urls.as_deref())?;
                    if !self.quiet {
                        println!(
                            "{} {} ... {}",
                            "Checked".green().bold(),
                            item.label,
                            version.magenta(),
                        );
                        for w in &dl_warnings {
                            eprintln!("{} {}: {}", "warning:".yellow().bold(), item.label, w,);
                        }
                    }
                }
                Err(e) => {
                    if self.retry > 0 && e.is_retryable() {
                        println!(
                            "{} {} ... {}",
                            "Failed".bold().red(),
                            item.label,
                            format!("{e} (will retry)").bright_black(),
                        );
                        retry_queue.push_back(RetryItem {
                            label: item.label,
                            sw_name: item.sw_name,
                            sw_id: item.sw_id,
                            ch_name: item.ch_name,
                            sk: item.sk,
                            params: item.params,
                            retries_left: self.retry,
                            total_retries: self.retry,
                        });
                    } else {
                        println!(
                            "{} {} ... {}",
                            "Failed".bold().red(),
                            item.label,
                            format!("{e}").bright_black(),
                        );
                        failed += 1;
                    }
                }
            }
        }

        // Process retry queue (FIFO) — sequential, retries are rare.
        while let Some(mut item) = retry_queue.pop_front() {
            if CANCELLED.load(std::sync::atomic::Ordering::Relaxed) {
                if !self.quiet {
                    println!("{}", "Interrupted — saving partial results...".yellow());
                }
                break;
            }
            let source = {
                let resolved_sk = instckr_core::resolve_kind(&item.sk, &config.costom_sources)?;
                let mut cfg = SourceConfig::new();
                cfg.insert(resolved_sk.clone(), item.params.clone());
                dispatch_source(&resolved_sk, &cfg)?
            };
            match source.check(runtime).await {
                Ok(check_result) => {
                    let version = check_result.version.clone();
                    let metadata = check_result.metadata;
                    success += 1;
                    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

                    // Resolve download URLs immediately (same context, no spawn).
                    let (download_urls, dl_warnings) =
                        instckr_core::format_download_urls(&item.params, &version, &metadata)
                            .unwrap_or((None, Vec::new()));

                    let sw = Software {
                        id: item.sw_id,
                        name: item.sw_name,
                        description: None,
                        channels: vec![],
                        source_configs: Default::default(),
                    };
                    let ch = Channel {
                        name: item.ch_name,
                        description: None,
                        sources: Default::default(),
                    };
                    db.update_info(&sw, &ch, &item.sk, &version, &now, download_urls.as_deref())?;
                    if !self.quiet {
                        println!(
                            "{} {} ... {}",
                            "Checked".green().bold(),
                            item.label,
                            version.magenta(),
                        );
                        for w in &dl_warnings {
                            eprintln!("{} {}: {}", "warning:".yellow().bold(), item.label, w,);
                        }
                    }
                }
                Err(e) => {
                    let attempt = item.total_retries - item.retries_left + 1;
                    item.retries_left -= 1;

                    if item.retries_left > 0 {
                        println!(
                            "{} {} ... {} {}",
                            "Failed".bold().red(),
                            item.label,
                            format!("{e}").bright_black(),
                            format!("(retry {}/{})", attempt, item.total_retries).bright_black(),
                        );
                        retry_queue.push_back(item);
                    } else {
                        println!(
                            "{} {} ... {} {}",
                            "Failed".bold().red(),
                            item.label,
                            format!("{e}").bright_black(),
                            format!("(all {} retries exhausted)", item.total_retries)
                                .bright_black(),
                        );
                        failed += 1;
                    }
                }
            }
        }

        db.remove_unused(&config.softwares)?;

        if !self.quiet {
            let was_cancelled = CANCELLED.load(std::sync::atomic::Ordering::Relaxed);
            let completed = success + failed;
            let cancelled = total_items.saturating_sub(completed as usize);
            let title = if was_cancelled {
                "Cancelled"
            } else {
                "Completed"
            };
            let summary = if was_cancelled {
                format!(
                    "{}: {} succeeded, {} failed, {} cancelled",
                    title, success, failed, cancelled
                )
            } else if failed == 0 {
                format!("{}: {} succeeded", title, success)
            } else {
                format!("{}: {} succeeded, {} failed", title, success, failed)
            };
            let colored = if was_cancelled {
                summary.yellow().bold()
            } else if failed == 0 {
                summary.green().bold()
            } else {
                summary.bold()
            };
            println!("{colored}");
        }

        if failed > 0 {
            Err(RuntimeError::CheckFailed(failed))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_warn_unmatched_curl() {
        let sw = Software {
            id: "curl.curl".into(),
            name: "curl".into(),
            description: None,
            channels: vec![Channel {
                name: "latest/stable".into(),
                description: None,
                sources: Default::default(),
            }],
            source_configs: Default::default(),
        };
        let check = Check::new(false, None, Some("curl.curl:latest/stable".into()), 0);

        // is_sw_filtered: has channel suffix → not a plain id → not filtered
        assert!(!check.is_sw_filtered(&sw));

        // is_item_filtered: id + channel both match → not filtered
        assert!(!check.is_item_filtered("curl.curl", "latest/stable"));

        // Simulate what warn_unmatched does
        let (id, ch) = Check::parse_token("curl.curl:latest/stable");
        assert_eq!(id, "curl.curl");
        assert_eq!(ch, Some("latest/stable"));

        let matched = sw.id.eq_ignore_ascii_case(id)
            && ch.is_none_or(|c| sw.channels.iter().any(|ch| ch.name.eq_ignore_ascii_case(c)));
        assert!(
            matched,
            "curl.curl:latest/stable should match the software channel"
        );
    }

    #[test]
    fn test_mixed_include_ids_skips_nonexistent_only() {
        let sw = Software {
            id: "curl.curl".into(),
            name: "curl".into(),
            description: None,
            channels: vec![Channel {
                name: "latest/stable".into(),
                description: None,
                sources: Default::default(),
            }],
            source_configs: Default::default(),
        };
        // "a" doesn't exist, but curl.curl:latest/stable does
        let check = Check::new(false, None, Some("a,curl.curl:latest/stable".into()), 0);

        // is_sw_filtered: should NOT filter curl.curl because its id appears in include_ids
        assert!(
            !check.is_sw_filtered(&sw),
            "curl.curl should not be filtered at software level even though 'a' doesn't exist"
        );

        // is_item_filtered: curl.curl's latest/stable channel should match
        assert!(
            !check.is_item_filtered("curl.curl", "latest/stable"),
            "curl.curl:latest/stable should match the channel token"
        );

        // A non-existent software should be filtered at SW level
        let other_sw = Software {
            id: "other.app".into(),
            name: "Other".into(),
            description: None,
            channels: vec![],
            source_configs: Default::default(),
        };
        assert!(
            check.is_sw_filtered(&other_sw),
            "other.app should be filtered since it's not in include_ids"
        );
    }
}
