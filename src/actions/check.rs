use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use async_trait::async_trait;
use colored::Colorize;
use tokio::sync::Semaphore;

use crate::actions::Action;
use crate::common::RuntimeError;
use crate::repo::{Channel, Software, SourceConfig, SourceKind, TOMLTable, resolve_sources};
use crate::runtime::Runtime;
use crate::sources::{Source, dispatch_source};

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

    /// Check whether a software should be skipped based on include/exclude filters.
    fn is_filtered(&self, sw: &Software) -> bool {
        if let Some(ref exclude) = self.exclude_ids {
            let ids: Vec<String> = exclude
                .split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            if ids.contains(&sw.id.to_lowercase()) {
                return true;
            }
        }
        if let Some(ref include) = self.include_ids {
            let ids: Vec<String> = include
                .split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            if !ids.contains(&sw.id.to_lowercase()) {
                return true;
            }
        }
        false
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
            if self.is_filtered(sw) {
                continue;
            }
            for ch in &sw.channels {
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
            println!("   {} WinGet index ...", "Fetching".green().bold(),);
        }
        for url in winget_urls.keys() {
            crate::sources::winget::refresh_cache(runtime, url).await?;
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
            if self.is_filtered(sw) {
                continue;
            }

            for ch in &sw.channels {
                let resolved = resolve_sources(
                    &ch.sources,
                    &sw.source_configs,
                    &config.costom_sources,
                    &config.default_config,
                )?;

                for sk in resolved.keys() {
                    let label = format!("{} - {} ({})", sw.name.bold(), ch.name.green(), sk);
                    let params = resolved.get(sk).cloned().unwrap_or_default();
                    let source = match dispatch_source(sk, &resolved) {
                        Ok(s) => s,
                        Err(e) => {
                            println!(
                                "     {} {} ... {}",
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
                        sk: sk.clone(),
                        params,
                    });
                }
            }
        }

        // Run all checks concurrently, limited by a semaphore so we don't
        // overwhelm network resources or hit GitHub rate limits.
        let semaphore = Arc::new(Semaphore::new(10));
        let mut join_set = tokio::task::JoinSet::new();
        for item in items {
            let rt = runtime.clone();
            let sem = semaphore.clone();
            join_set.spawn(async move {
                let _permit = sem.acquire().await.expect("semaphore closed");
                let result = item.source.check(&rt).await;
                (result, item)
            });
        }

        while let Some(joined) = join_set.join_next().await {
            let (result, item) = joined.map_err(|e| {
                RuntimeError::IO(std::io::Error::other(format!("check task panicked: {e}")))
            })?;

            match result {
                Ok(version) => {
                    success += 1;
                    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    let sw = Software {
                        id: item.sw_id,
                        name: item.sw_name,
                        channels: vec![],
                        source_configs: Default::default(),
                    };
                    let ch = Channel {
                        name: item.ch_name,
                        sources: Default::default(),
                    };
                    db.update_info(&sw, &ch, &item.sk, &version, &now)?;
                    if !self.quiet {
                        println!(
                            "   {} {} ... {}",
                            "Checking".green().bold(),
                            item.label,
                            version.magenta(),
                        );
                    }
                }
                Err(e) => {
                    if self.retry > 0 && e.is_retryable() {
                        println!(
                            "     {} {} ... {}",
                            "Failed".bold().red(),
                            item.label,
                            format!("{e} (will retry)").yellow(),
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
                            "     {} {} ... {}",
                            "Failed".bold().red(),
                            item.label,
                            format!("{e}").yellow(),
                        );
                        failed += 1;
                    }
                }
            }
        }

        // Process retry queue (FIFO) — sequential, retries are rare.
        while let Some(mut item) = retry_queue.pop_front() {
            let source = {
                let mut cfg = SourceConfig::new();
                cfg.insert(item.sk.clone(), item.params.clone());
                dispatch_source(&item.sk, &cfg)?
            };
            match source.check(runtime).await {
                Ok(version) => {
                    success += 1;
                    let sw = Software {
                        id: item.sw_id,
                        name: item.sw_name,
                        channels: vec![],
                        source_configs: Default::default(),
                    };
                    let ch = Channel {
                        name: item.ch_name,
                        sources: Default::default(),
                    };
                    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    db.update_info(&sw, &ch, &item.sk, &version, &now)?;
                    if !self.quiet {
                        println!(
                            "   {} {} ... {}",
                            "Checking".green().bold(),
                            item.label,
                            version.magenta(),
                        );
                    }
                }
                Err(e) => {
                    let attempt = item.total_retries - item.retries_left + 1;
                    item.retries_left -= 1;

                    if item.retries_left > 0 {
                        println!(
                            "     {} {} ... {e} {}",
                            "Failed".bold().red(),
                            item.label.bold().cyan(),
                            format!("(retry {}/{})", attempt, item.total_retries).bright_black(),
                        );
                        retry_queue.push_back(item);
                    } else {
                        println!(
                            "     {} {} ... {e} {}",
                            "Failed".bold().red(),
                            item.label.bold().cyan(),
                            format!("(all {} retries exhausted)", item.total_retries)
                                .bright_black(),
                        );
                        failed += 1;
                    }
                }
            }
        }

        let mut valid: HashSet<(String, String, String)> = HashSet::new();
        for sw in &config.softwares {
            for ch in &sw.channels {
                let resolved = resolve_sources(
                    &ch.sources,
                    &sw.source_configs,
                    &config.costom_sources,
                    &config.default_config,
                )?;
                for sk in resolved.keys() {
                    valid.insert((sw.id.clone(), ch.name.clone(), sk.to_string()));
                }
            }
        }
        db.remove_unused(&valid)?;

        if !self.quiet {
            let summary = if failed == 0 {
                format!("Finished: {} succeeded", success)
                    .green()
                    .bold()
                    .to_string()
            } else {
                format!("Finished: {} succeeded, {} failed", success, failed)
                    .bold()
                    .to_string()
            };
            println!("    {summary}");
        }

        if failed > 0 {
            Err(RuntimeError::IO(std::io::Error::other(format!(
                "{failed} source(s) failed"
            ))))
        } else {
            Ok(())
        }
    }
}
