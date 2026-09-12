use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anstream::{eprintln, println};
use async_trait::async_trait;
use colored::Colorize;
use tokio::sync::Semaphore;

use crate::actions::Action;
use crate::actions::filters;
use instckr_core::Runtime;
use instckr_core::RuntimeError;
use instckr_core::{
    Software, Source, SourceConfig, SourceKind, TOMLTable, dispatch_source, resolve_sources,
};

/// The "check" subcommand: queries all configured sources and stores results in `current.db`.
///
/// # Why this exists alongside `instckr_core::check::perform_check`
///
/// The CLI keeps its own pipeline because it streams per-item results as they
/// arrive (`Checked …`, `Failed … (retry 1/3)`, download-url warnings), which
/// the core's `ProgressEvent` channel does not carry — the GUI renders what it
/// needs from those events instead. The GUI uses `perform_check`; the CLI uses
/// this.
///
/// That duplication has already caused one real bug: the "a version that
/// contradicts an explicitly configured `version-type` must not be stored" rule
/// was implemented in the core path only, so `instckr check` accepted data that
/// made the next `instckr list` fail on the whole listing.
///
/// Anything you change in one pipeline almost certainly has to change in the
/// other. `instckr_core::check` is the reference; prefer calling into it (as the
/// filters and the version-type gate already do) over re-implementing.
pub struct Check {
    quiet: bool,
    exclude_ids: Option<String>,
    include_ids: Option<String>,
    retry: u32,
    /// Set by the Ctrl-C handler (same handle `perform_check` accepts); `None`
    /// disables cancellation, which is what unit tests want.
    cancel: Option<Arc<AtomicBool>>,
}

/// A queued source check that failed and will be retried.
struct RetryItem {
    label: String,
    sw_name: String,
    sw_id: String,
    ch_name: String,
    sk: SourceKind,
    /// Carried over from `CheckItem` so a retry is validated the same way.
    version_type: String,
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
        cancel: Option<Arc<AtomicBool>>,
    ) -> Self {
        Self {
            quiet,
            exclude_ids,
            include_ids,
            retry,
            cancel,
        }
    }

    /// Whether the user pressed Ctrl-C. Mirrors the check `perform_check` does
    /// with the same flag, so both frontends stop at the same points.
    fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(Ordering::Relaxed))
    }

    /// Software-level filter: only matches plain sw_id tokens (no channel suffix).
    /// Delegates to `instckr_core::check` so every frontend shares one
    /// implementation — this used to be a private copy that drifted.
    fn is_sw_filtered(&self, sw: &Software) -> bool {
        instckr_core::check::is_sw_filtered(sw, &self.filters())
    }

    /// Item-level filter: checks both `sw_id` and `sw_id:channel_name` tokens.
    fn is_item_filtered(&self, sw_id: &str, channel_name: &str) -> bool {
        instckr_core::check::is_item_filtered(sw_id, channel_name, &self.filters())
    }

    fn filters(&self) -> instckr_core::check::CheckFilters {
        instckr_core::check::CheckFilters {
            exclude_ids: self.exclude_ids.clone(),
            include_ids: self.include_ids.clone(),
        }
    }
}

#[async_trait]
impl Action for Check {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let config = runtime.load_config().await?;
        let mut db = runtime.load_database("current.db")?;
        db.create_tables()?;

        // Buffer writes and flush them in one transaction, so an interrupted
        // run cannot leave `current.db` partially updated.
        let mut pending: Vec<instckr_core::database::VersionUpdate> = Vec::new();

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
                    &config.custom_sources,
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
            /// The `version-type` this source *declares*, or the `"auto"`
            /// sentinel when it declares none.
            version_type: String,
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
                    &config.custom_sources,
                    &config.default_config,
                )?;

                let mut seen = HashSet::new();
                for original_sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                    if !seen.insert(original_sk) {
                        continue;
                    }

                    let resolved_sk =
                        instckr_core::resolve_kind(original_sk, &config.custom_sources)?;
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
                        version_type: instckr_core::check::configured_version_type(&params)
                            .to_string(),
                        params,
                    });
                }
            }
        }

        // Warn if any --include-ids / --exclude-ids don't match any software or channel
        if let Some(ref include) = self.include_ids {
            filters::warn_unmatched(include, "include-id", &config.softwares);
        }
        if let Some(ref exclude) = self.exclude_ids {
            filters::warn_unmatched(exclude, "exclude-id", &config.softwares);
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

        loop {
            // Check for Ctrl-C before waiting for the next result, so a cancel
            // that arrived while the previous result was being processed stops
            // the run immediately instead of after one more network round-trip.
            if self.is_cancelled() {
                break;
            }
            // Poll while waiting: a single source can take seconds to answer, and
            // Ctrl-C must not wait for the next result to be noticed.
            let joined = tokio::select! {
                joined = join_set.join_next() => joined,
                () = tokio::time::sleep(std::time::Duration::from_millis(200)) => continue,
            };
            let Some(joined) = joined else {
                break;
            };

            let (result, item) = joined.map_err(|e| RuntimeError::TaskPanicked(e.to_string()))?;

            match result {
                Ok(check_result) => {
                    // Same gate the GUI path applies (core::perform_check): a
                    // version that contradicts an explicit `version-type` must
                    // not reach the database, or the next `list` fails on it.
                    if let Err(e) = instckr_core::check::check_configured_version_type(
                        &item.sw_id,
                        &item.ch_name,
                        &item.sk,
                        &item.version_type,
                        &check_result.version,
                    ) {
                        if !self.quiet {
                            eprintln!(
                                "{} {} ... {}",
                                "Failed".bold().red(),
                                item.label,
                                format!("{e}").bright_black(),
                            );
                        }
                        failed += 1;
                        continue;
                    }
                    let version = check_result.version.clone();
                    let metadata = check_result.metadata;
                    success += 1;
                    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

                    // Resolve download URLs immediately (same context, no spawn).
                    // Failed resolution → warn + skip; does NOT count as failed.
                    let (download_urls, dl_warnings) =
                        instckr_core::format_download_urls(&item.params, &version, &metadata)
                            .unwrap_or((None, Vec::new()));

                    pending.push(instckr_core::database::VersionUpdate {
                        sw_id: item.sw_id.clone(),
                        sw_name: item.sw_name.clone(),
                        channel: item.ch_name.clone(),
                        source: item.sk.clone(),
                        version_info: version.clone(),
                        last_check: now,
                        download_urls,
                    });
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
                            version_type: item.version_type,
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

        // Mirrors `perform_check`: once cancelled, the results still in flight are
        // abandoned and queued retries are dropped rather than started, so Ctrl-C
        // does not kick off new network work.
        if self.is_cancelled() {
            if !self.quiet {
                println!("{}", "Interrupted — saving partial results...".yellow());
            }
            join_set.abort_all();
            retry_queue.clear();
        }

        // Process retry queue (FIFO) — sequential, retries are rare.
        while let Some(mut item) = retry_queue.pop_front() {
            if self.is_cancelled() {
                // Reached only when the cancel arrived during the retries; the
                // queue is already gone if it was cancelled earlier.
                if !self.quiet {
                    println!("{}", "Interrupted — saving partial results...".yellow());
                }
                break;
            }
            let source = {
                let resolved_sk = instckr_core::resolve_kind(&item.sk, &config.custom_sources)?;
                let mut cfg = SourceConfig::new();
                cfg.insert(resolved_sk.clone(), item.params.clone());
                dispatch_source(&resolved_sk, &cfg)?
            };
            match source.check(runtime).await {
                Ok(check_result) => {
                    // Same gate the GUI path applies (core::perform_check): a
                    // version that contradicts an explicit `version-type` must
                    // not reach the database, or the next `list` fails on it.
                    if let Err(e) = instckr_core::check::check_configured_version_type(
                        &item.sw_id,
                        &item.ch_name,
                        &item.sk,
                        &item.version_type,
                        &check_result.version,
                    ) {
                        if !self.quiet {
                            eprintln!(
                                "{} {} ... {}",
                                "Failed".bold().red(),
                                item.label,
                                format!("{e}").bright_black(),
                            );
                        }
                        failed += 1;
                        continue;
                    }
                    let version = check_result.version.clone();
                    let metadata = check_result.metadata;
                    success += 1;
                    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

                    // Resolve download URLs immediately (same context, no spawn).
                    let (download_urls, dl_warnings) =
                        instckr_core::format_download_urls(&item.params, &version, &metadata)
                            .unwrap_or((None, Vec::new()));

                    pending.push(instckr_core::database::VersionUpdate {
                        sw_id: item.sw_id.clone(),
                        sw_name: item.sw_name.clone(),
                        channel: item.ch_name.clone(),
                        source: item.sk.clone(),
                        version_info: version.clone(),
                        last_check: now,
                        download_urls,
                    });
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

        db.apply_updates(&pending)?;
        db.remove_unused(&config.softwares)?;

        if !self.quiet {
            let was_cancelled = self.is_cancelled();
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
    use instckr_core::Channel;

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
        let check = Check::new(false, None, Some("curl.curl:latest/stable".into()), 0, None);

        // is_sw_filtered: has channel suffix → not a plain id → not filtered
        assert!(!check.is_sw_filtered(&sw));

        // is_item_filtered: id + channel both match → not filtered
        assert!(!check.is_item_filtered("curl.curl", "latest/stable"));

        // Simulate what warn_unmatched does
        let (id, ch) = instckr_core::check::parse_filter_token("curl.curl:latest/stable");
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
        let check = Check::new(
            false,
            None,
            Some("a,curl.curl:latest/stable".into()),
            0,
            None,
        );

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

    /// A repo whose single source is a local `echo`, so a check run is fast and
    /// never touches the network.
    fn write_temp_repo(tag: &str) -> (Runtime, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "instckr-check-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let runtime = Runtime::new(Some(dir.clone()));
        runtime.create_data_dir().unwrap();
        std::fs::write(
            runtime.repo_file_path(),
            r#"
[[softwares]]
id = "test.app"
name = "Test App"

[[softwares.channels]]
name = "stable"

[softwares.channels.sources.external-command]
args = ["echo", "v1.2.3"]
version-regex = 'v(?P<version>[0-9.]+)'
"#,
        )
        .unwrap();
        (runtime, dir)
    }

    fn stored_version(runtime: &Runtime) -> Option<String> {
        let db = runtime.load_database("current.db").unwrap();
        let sw = Software {
            id: "test.app".into(),
            name: String::new(),
            description: None,
            channels: vec![],
            source_configs: Default::default(),
        };
        let ch = Channel {
            name: "stable".into(),
            description: None,
            sources: Default::default(),
        };
        db.fetch_info(&sw, &ch, &SourceKind::ExternalCommand)
            .unwrap()
            .map(|info| info.version_info)
    }

    #[tokio::test]
    async fn cancel_flag_stops_collection_instead_of_only_relabelling_summary() {
        // Baseline: an uncancelled run records the version the source reports.
        let (runtime, dir) = write_temp_repo("uncancelled");
        Check::new(true, None, None, 0, None)
            .invoke(&runtime)
            .await
            .expect("uncancelled run succeeds");
        assert_eq!(stored_version(&runtime), Some("1.2.3".to_string()));
        let _ = std::fs::remove_dir_all(&dir);

        // Same run with the flag already set: results must not be collected
        // (so nothing is written) and the run must not report a failure.
        let (runtime, dir) = write_temp_repo("cancelled");
        let cancel = Arc::new(AtomicBool::new(true));
        Check::new(true, None, None, 0, Some(cancel))
            .invoke(&runtime)
            .await
            .expect("cancelled run must not report a failure");
        assert_eq!(stored_version(&runtime), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
