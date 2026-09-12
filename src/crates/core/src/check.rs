use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::{Semaphore, mpsc};

use crate::common::RuntimeError;
use crate::repo::{Software, SourceConfig, SourceKind, TOMLTable, resolve_kind, resolve_sources};
use crate::runtime::Runtime;
use crate::sources::{Source, dispatch_source};

/// Filter criteria for a check run.
#[derive(Debug, Default, Clone)]
pub struct CheckFilters {
    pub exclude_ids: Option<String>,
    pub include_ids: Option<String>,
}

/// The result of checking a single source.
#[derive(Debug, Clone)]
pub struct SingleCheckResult {
    pub sw_id: String,
    pub sw_name: String,
    pub channel_name: String,
    pub source_kind: SourceKind,
    pub version: Option<String>,
    pub error: Option<String>,
    pub retryable: bool,
}

/// Summary of a complete check run.
#[derive(Debug, Clone)]
pub struct CheckSummary {
    pub success: u32,
    pub failed: u32,
    pub total_retries: u32,
    pub results: Vec<SingleCheckResult>,
}

/// Progress event emitted during a check run for live UI updates.
#[derive(Debug, Clone)]
pub struct ProgressEvent {
    pub total: u32,
    pub sw_id: String,
    pub sw_name: String,
    pub channel_name: String,
    pub source_kind: String,
    /// "begin" | "checking" | "success" | "failed" | "retrying"
    pub status: String,
    pub version: Option<String>,
    pub error: Option<String>,
}

/// Internal: a queued source check that failed and will be retried.
struct RetryItem {
    sw_name: String,
    sw_id: String,
    ch_name: String,
    sk: SourceKind,
    version_type: String,
    params: TOMLTable,
    retries_left: u32,
    total_retries: u32,
}

/// Parse a filter token into `(sw_id, optional_colon_separated_channel_list)`.
///
/// Only the *first* `:` separates the id from the channel list, so
/// `"vim.vim:stable:beta"` yields `("vim.vim", Some("stable:beta"))` and the
/// caller is expected to split the channel part further. This is what the CLI
/// documents as the `id:ch1:ch2` syntax.
pub fn parse_filter_token(token: &str) -> (&str, Option<&str>) {
    match token.split_once(':') {
        Some((id, ch)) if !ch.trim().is_empty() => (id.trim(), Some(ch.trim())),
        Some((id, _)) => (id.trim(), None),
        None => (token.trim(), None),
    }
}

/// Does a filter token's channel list select `channel_name`?
///
/// `token_channels` is the raw (possibly `:`-separated) channel part returned by
/// [`parse_filter_token`]. `None` means "all channels of the software".
/// The channel list is matched segment-wise and case-insensitively.
pub fn channel_list_matches(token_channels: Option<&str>, channel_name: &str) -> bool {
    let Some(list) = token_channels else {
        return true;
    };
    list.split(':')
        .any(|part| part.trim().eq_ignore_ascii_case(channel_name))
}

/// Software-level filter: only matches plain sw_id tokens (no channel suffix).
/// Used to skip entire softwares early (e.g. in WinGet pre-scan).
pub fn is_sw_filtered(sw: &Software, filters: &CheckFilters) -> bool {
    if let Some(ref exclude) = filters.exclude_ids
        && exclude
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .any(|t| {
                let (id, ch) = parse_filter_token(t);
                ch.is_none() && id.eq_ignore_ascii_case(&sw.id)
            })
    {
        return true;
    }
    if let Some(ref include) = filters.include_ids {
        let all_ids: Vec<&str> = include
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|t| {
                let (id, _) = parse_filter_token(t);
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
/// The channel part may list several channels separated by `:`.
pub fn is_item_filtered(sw_id: &str, channel_name: &str, filters: &CheckFilters) -> bool {
    if let Some(ref exclude) = filters.exclude_ids
        && exclude
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .any(|t| {
                let (id, ch) = parse_filter_token(t);
                id.eq_ignore_ascii_case(sw_id) && channel_list_matches(ch, channel_name)
            })
    {
        return true;
    }
    if let Some(ref include) = filters.include_ids {
        let matched = include
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .any(|t| {
                let (id, ch) = parse_filter_token(t);
                id.eq_ignore_ascii_case(sw_id) && channel_list_matches(ch, channel_name)
            });
        if !matched {
            return true;
        }
    }
    false
}

/// Sentinel for "no explicit `version-type` in this source's configuration".
pub const VERSION_TYPE_AUTO: &str = "auto";

/// The `version-type` a resolved source instance actually declares, or
/// [`VERSION_TYPE_AUTO`] when it declares none.
///
/// This must be read from the resolved params rather than derived from
/// `default_version_type()`: an explicit `version-type` equal to the heuristic
/// default is indistinguishable from "unset" in the latter approach, which
/// would silently disable validation for the common case.
pub fn configured_version_type(resolved_params: &TOMLTable) -> &str {
    resolved_params
        .get("version-type")
        .and_then(|v| v.as_str())
        .unwrap_or(VERSION_TYPE_AUTO)
}

/// Reject a version string that contradicts an *explicitly configured*
/// `version-type` before it reaches the database.
///
/// Without this gate `check` reports success and only the next `list`/`show`
/// fails (see `db_query::fetch_source_info`), leaving the user with an
/// unusable listing and no pointer to the offending entry.
///
/// Only explicit configuration is enforced: when `version-type` is absent the
/// type is a heuristic default, and rejecting a string against a guess would
/// turn previously working configs into hard failures.
/// The configured value is carried as a `&str`: `"auto"` (the sentinel for
/// "not configured") never rejects anything, any other value is enforced.
pub fn check_configured_version_type(
    sw_id: &str,
    ch_name: &str,
    sk: &SourceKind,
    configured_version_type: &str,
    version: &str,
) -> Result<(), RuntimeError> {
    if configured_version_type == VERSION_TYPE_AUTO {
        return Ok(());
    }
    crate::version::validate_version(version, configured_version_type).map_err(|e| {
        RuntimeError::SourceError(
            sk.clone(),
            format!("software '{sw_id}', channel '{ch_name}': {e}"),
        )
    })
}

/// Perform a full check run: pre-scan winget caches, resolve sources, run concurrent checks,
/// write results to DB, process retries, and return a summary.
///
/// This function is pure logic with no terminal output. Callers (CLI, Tauri) are responsible
/// for displaying progress or results.
pub async fn perform_check(
    runtime: &Runtime,
    config: &crate::repo::Repository,
    filters: CheckFilters,
    retry: u32,
    progress_tx: Option<mpsc::UnboundedSender<ProgressEvent>>,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<CheckSummary, RuntimeError> {
    let mut db = runtime.load_database("current.db")?;
    db.create_tables()?;

    // Version results are buffered and flushed in one transaction at the end,
    // so an aborted run cannot leave a partially updated database.
    let mut pending: Vec<crate::database::VersionUpdate> = Vec::new();

    let mut success = 0u32;
    let mut failed = 0u32;
    let mut retry_queue: VecDeque<RetryItem> = VecDeque::new();
    let mut results: Vec<SingleCheckResult> = Vec::new();

    // Pre-scan: collect unique WinGet source URLs and refresh caches
    let mut winget_urls: HashMap<String, bool> = HashMap::new();
    for sw in &config.softwares {
        if is_sw_filtered(sw, &filters) {
            continue;
        }
        for ch in &sw.channels {
            if is_item_filtered(&sw.id, &ch.name, &filters) {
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
    if !winget_urls.is_empty()
        && let Some(ref tx) = progress_tx
    {
        let _ = tx.send(ProgressEvent {
            total: 0,
            sw_id: String::new(),
            sw_name: String::new(),
            channel_name: String::new(),
            source_kind: String::new(),
            status: "winget".to_string(),
            version: None,
            error: None,
        });
    }
    for url in winget_urls.keys() {
        crate::sources::winget::refresh_cache(runtime, url).await?;
    }

    // Collect all check items with their metadata and resolved params.
    struct CheckItem {
        source: Box<dyn Source>,
        sw_name: String,
        sw_id: String,
        ch_name: String,
        sk: SourceKind,
        version_type: String,
        params: TOMLTable,
    }

    let mut items = Vec::new();
    for sw in &config.softwares {
        if is_sw_filtered(sw, &filters) {
            continue;
        }

        for ch in &sw.channels {
            if is_item_filtered(&sw.id, &ch.name, &filters) {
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

                let resolved_sk = resolve_kind(original_sk, &config.custom_sources)?;
                let params = resolved.get(&resolved_sk).cloned().unwrap_or_default();
                let source = match dispatch_source(&resolved_sk, &resolved) {
                    Ok(s) => s,
                    Err(e) => {
                        failed += 1;
                        results.push(SingleCheckResult {
                            sw_id: sw.id.clone(),
                            sw_name: sw.name.clone(),
                            channel_name: ch.name.clone(),
                            source_kind: original_sk.clone(),
                            version: None,
                            error: Some(e.to_string()),
                            retryable: false,
                        });
                        continue;
                    }
                };
                items.push(CheckItem {
                    source,
                    sw_name: sw.name.clone(),
                    sw_id: sw.id.clone(),
                    ch_name: ch.name.clone(),
                    version_type: configured_version_type(&params).to_string(),
                    params,
                    sk: original_sk.clone(),
                });
            }
        }
    }

    // Emit initial progress event with total count
    let total = items.len() as u32;
    if let Some(ref tx) = progress_tx {
        let _ = tx.send(ProgressEvent {
            total,
            sw_id: String::new(),
            sw_name: String::new(),
            channel_name: String::new(),
            source_kind: String::new(),
            status: "begin".to_string(),
            version: None,
            error: None,
        });
    }

    // Run all checks concurrently, limited by a semaphore.
    let semaphore = Arc::new(Semaphore::new(10));
    let mut join_set = tokio::task::JoinSet::new();
    for item in items {
        // Emit "checking" before spawning
        if let Some(ref tx) = progress_tx {
            let _ = tx.send(ProgressEvent {
                total,
                sw_id: item.sw_id.clone(),
                sw_name: item.sw_name.clone(),
                channel_name: item.ch_name.clone(),
                source_kind: item.sk.to_string(),
                status: "checking".to_string(),
                version: None,
                error: None,
            });
        }

        let rt = runtime.clone();
        let sem = semaphore.clone();
        join_set.spawn(async move {
            let _permit = sem.acquire().await.ok();
            let result = item.source.check(&rt).await;
            (result, item)
        });
    }

    let now = || chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    while let Some(joined) = join_set.join_next().await {
        let (result, item) = joined.map_err(|e| RuntimeError::TaskPanicked(e.to_string()))?;

        match result {
            Ok(check_result) => {
                if let Err(e) = check_configured_version_type(
                    &item.sw_id,
                    &item.ch_name,
                    &item.sk,
                    &item.version_type,
                    &check_result.version,
                ) {
                    // Keep the bad value out of the database: reporting it here names the
                    // culprit instead of letting the next `list` fail on stored garbage.
                    failed += 1;
                    results.push(SingleCheckResult {
                        sw_id: item.sw_id.clone(),
                        sw_name: item.sw_name.clone(),
                        channel_name: item.ch_name.clone(),
                        source_kind: item.sk.clone(),
                        version: None,
                        error: Some(e.to_string()),
                        retryable: false,
                    });
                    if let Some(ref tx) = progress_tx {
                        let _ = tx.send(ProgressEvent {
                            total,
                            sw_id: item.sw_id.clone(),
                            sw_name: item.sw_name.clone(),
                            channel_name: item.ch_name.clone(),
                            source_kind: item.sk.to_string(),
                            status: "failed".to_string(),
                            version: None,
                            error: Some(e.to_string()),
                        });
                    }
                    continue;
                }
                success += 1;
                let version = check_result.version.clone();
                let metadata = check_result.metadata;
                let (download_urls, dl_warnings) =
                    crate::repo::format_download_urls(&item.params, &version, &metadata)
                        .unwrap_or((None, Vec::new()));
                for w in &dl_warnings {
                    if let Some(ref tx) = progress_tx {
                        let _ = tx.send(ProgressEvent {
                            total,
                            sw_id: item.sw_id.clone(),
                            sw_name: item.sw_name.clone(),
                            channel_name: item.ch_name.clone(),
                            source_kind: item.sk.to_string(),
                            status: "warning".to_string(),
                            version: None,
                            error: Some(w.clone()),
                        });
                    }
                }

                // Clone for progress event before moving
                let p_sw_id = item.sw_id.clone();
                let p_sw_name = item.sw_name.clone();
                let p_ch_name = item.ch_name.clone();
                let p_sk = item.sk.to_string();
                let p_version = version.clone();

                pending.push(crate::database::VersionUpdate {
                    sw_id: item.sw_id.clone(),
                    sw_name: item.sw_name.clone(),
                    channel: item.ch_name.clone(),
                    source: item.sk.clone(),
                    version_info: version.clone(),
                    last_check: now(),
                    download_urls,
                });
                results.push(SingleCheckResult {
                    sw_id: item.sw_id,
                    sw_name: item.sw_name,
                    channel_name: item.ch_name,
                    source_kind: item.sk,
                    version: Some(version),
                    error: None,
                    retryable: false,
                });

                if let Some(ref tx) = progress_tx {
                    let _ = tx.send(ProgressEvent {
                        total,
                        sw_id: p_sw_id,
                        sw_name: p_sw_name,
                        channel_name: p_ch_name,
                        source_kind: p_sk,
                        status: "success".to_string(),
                        version: Some(p_version),
                        error: None,
                    });
                }
            }
            Err(e) => {
                let is_retryable = retry > 0 && e.is_retryable();

                // Clone for progress event before item fields are moved
                let p_sw_id = item.sw_id.clone();
                let p_sw_name = item.sw_name.clone();
                let p_ch_name = item.ch_name.clone();
                let p_sk = item.sk.to_string();
                let p_err = e.to_string();

                if is_retryable {
                    retry_queue.push_back(RetryItem {
                        sw_name: item.sw_name,
                        sw_id: item.sw_id,
                        ch_name: item.ch_name,
                        sk: item.sk,
                        version_type: item.version_type,
                        params: item.params,
                        retries_left: retry,
                        total_retries: retry,
                    });
                } else {
                    failed += 1;
                    results.push(SingleCheckResult {
                        sw_id: item.sw_id,
                        sw_name: item.sw_name,
                        channel_name: item.ch_name,
                        source_kind: item.sk,
                        version: None,
                        error: Some(p_err.clone()),
                        retryable: false,
                    });
                }

                if let Some(ref tx) = progress_tx {
                    let _ = tx.send(ProgressEvent {
                        total,
                        sw_id: p_sw_id,
                        sw_name: p_sw_name,
                        channel_name: p_ch_name,
                        source_kind: p_sk,
                        status: if is_retryable {
                            "retrying".to_string()
                        } else {
                            "failed".to_string()
                        },
                        version: None,
                        error: Some(p_err),
                    });
                }
            }
        }

        // Check cancellation
        if let Some(ref cancel) = cancel
            && cancel.load(Ordering::Relaxed)
        {
            break;
        }
    }

    // Discard retry queue if cancelled
    if let Some(ref cancel) = cancel
        && cancel.load(Ordering::Relaxed)
    {
        let _ = retry_queue.drain(..);
    }

    // Process retry queue (FIFO)
    let mut total_retries = 0u32;
    while let Some(mut item) = retry_queue.pop_front() {
        let source = {
            let resolved_sk = resolve_kind(&item.sk, &config.custom_sources)?;
            let mut cfg = SourceConfig::new();
            cfg.insert(resolved_sk.clone(), item.params.clone());
            dispatch_source(&resolved_sk, &cfg)?
        };
        // Emit "retrying" before retry attempt
        if let Some(ref tx) = progress_tx {
            let _ = tx.send(ProgressEvent {
                total,
                sw_id: item.sw_id.clone(),
                sw_name: item.sw_name.clone(),
                channel_name: item.ch_name.clone(),
                source_kind: item.sk.to_string(),
                status: "checking".to_string(),
                version: None,
                error: None,
            });
        }

        match source.check(runtime).await {
            Ok(check_result) => {
                if let Err(e) = check_configured_version_type(
                    &item.sw_id,
                    &item.ch_name,
                    &item.sk,
                    &item.version_type,
                    &check_result.version,
                ) {
                    // Keep the bad value out of the database: reporting it here names the
                    // culprit instead of letting the next `list` fail on stored garbage.
                    failed += 1;
                    results.push(SingleCheckResult {
                        sw_id: item.sw_id.clone(),
                        sw_name: item.sw_name.clone(),
                        channel_name: item.ch_name.clone(),
                        source_kind: item.sk.clone(),
                        version: None,
                        error: Some(e.to_string()),
                        retryable: false,
                    });
                    if let Some(ref tx) = progress_tx {
                        let _ = tx.send(ProgressEvent {
                            total,
                            sw_id: item.sw_id.clone(),
                            sw_name: item.sw_name.clone(),
                            channel_name: item.ch_name.clone(),
                            source_kind: item.sk.to_string(),
                            status: "failed".to_string(),
                            version: None,
                            error: Some(e.to_string()),
                        });
                    }
                    continue;
                }
                success += 1;
                let version = check_result.version.clone();
                let metadata = check_result.metadata;
                let (download_urls, dl_warnings) =
                    crate::repo::format_download_urls(&item.params, &version, &metadata)
                        .unwrap_or((None, Vec::new()));
                for w in &dl_warnings {
                    if let Some(ref tx) = progress_tx {
                        let _ = tx.send(ProgressEvent {
                            total,
                            sw_id: item.sw_id.clone(),
                            sw_name: item.sw_name.clone(),
                            channel_name: item.ch_name.clone(),
                            source_kind: item.sk.to_string(),
                            status: "warning".to_string(),
                            version: None,
                            error: Some(w.clone()),
                        });
                    }
                }

                let p_sw_id = item.sw_id.clone();
                let p_sw_name = item.sw_name.clone();
                let p_ch_name = item.ch_name.clone();
                let p_sk = item.sk.to_string();
                let p_version = version.clone();

                pending.push(crate::database::VersionUpdate {
                    sw_id: item.sw_id.clone(),
                    sw_name: item.sw_name.clone(),
                    channel: item.ch_name.clone(),
                    source: item.sk.clone(),
                    version_info: version.clone(),
                    last_check: now(),
                    download_urls,
                });
                results.push(SingleCheckResult {
                    sw_id: item.sw_id,
                    sw_name: item.sw_name,
                    channel_name: item.ch_name,
                    source_kind: item.sk,
                    version: Some(version),
                    error: None,
                    retryable: false,
                });

                if let Some(ref tx) = progress_tx {
                    let _ = tx.send(ProgressEvent {
                        total,
                        sw_id: p_sw_id,
                        sw_name: p_sw_name,
                        channel_name: p_ch_name,
                        source_kind: p_sk,
                        status: "success".to_string(),
                        version: Some(p_version),
                        error: None,
                    });
                }
            }
            Err(e) => {
                total_retries += 1;
                item.retries_left -= 1;

                let p_sw_id = item.sw_id.clone();
                let p_sw_name = item.sw_name.clone();
                let p_ch_name = item.ch_name.clone();
                let p_sk = item.sk.to_string();
                let p_err = e.to_string();
                let has_more_retries = item.retries_left > 0;

                if has_more_retries {
                    retry_queue.push_back(item);
                } else {
                    failed += 1;
                    results.push(SingleCheckResult {
                        sw_id: item.sw_id,
                        sw_name: item.sw_name,
                        channel_name: item.ch_name,
                        source_kind: item.sk,
                        version: None,
                        error: Some(format!(
                            "{e} (all {} retries exhausted)",
                            item.total_retries
                        )),
                        retryable: false,
                    });
                }

                if let Some(ref tx) = progress_tx {
                    let _ = tx.send(ProgressEvent {
                        total,
                        sw_id: p_sw_id,
                        sw_name: p_sw_name,
                        channel_name: p_ch_name,
                        source_kind: p_sk,
                        status: if has_more_retries {
                            "retrying".to_string()
                        } else {
                            "failed".to_string()
                        },
                        version: None,
                        error: Some(p_err),
                    });
                }
            }
        }
    }

    db.apply_updates(&pending)?;
    db.remove_unused(&config.softwares)?;

    Ok(CheckSummary {
        success,
        failed,
        total_retries,
        results,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::Software;

    fn sw(id: &str) -> Software {
        Software {
            id: id.to_string(),
            name: id.to_string(),
            description: None,
            channels: vec![],
            source_configs: Default::default(),
        }
    }

    fn filters(include: Option<&str>, exclude: Option<&str>) -> CheckFilters {
        CheckFilters {
            include_ids: include.map(str::to_string),
            exclude_ids: exclude.map(str::to_string),
        }
    }

    #[test]
    fn parse_token_splits_only_on_first_colon() {
        assert_eq!(parse_filter_token("vim.vim"), ("vim.vim", None));
        assert_eq!(
            parse_filter_token("vim.vim:stable"),
            ("vim.vim", Some("stable"))
        );
        // The channel list stays intact for the caller to split further.
        assert_eq!(
            parse_filter_token("vim.vim:stable:beta"),
            ("vim.vim", Some("stable:beta"))
        );
        // Trailing colon carries no channel information.
        assert_eq!(parse_filter_token("vim.vim:"), ("vim.vim", None));
    }

    #[test]
    fn channel_list_matches_all_channels_when_absent() {
        assert!(channel_list_matches(None, "stable"));
        assert!(channel_list_matches(None, "beta"));
    }

    #[test]
    fn channel_list_matches_segment_wise_case_insensitively() {
        assert!(channel_list_matches(Some("stable:beta"), "stable"));
        assert!(channel_list_matches(Some("stable:beta"), "beta"));
        assert!(channel_list_matches(Some("stable:beta"), "BETA"));
        assert!(!channel_list_matches(Some("stable:beta"), "nightly"));
        // A partial segment must not match.
        assert!(!channel_list_matches(Some("stable:beta"), "stab"));
    }

    /// Regression: `id:ch1:ch2` (documented in doc/commands.md) must select the
    /// listed channels. This used to compare the whole `"ch1:ch2"` string
    /// against a single channel name, so the GUI silently checked nothing.
    #[test]
    fn multi_channel_include_selects_both_channels() {
        let f = filters(Some("firefox:stable:beta"), None);
        assert!(!is_item_filtered("firefox", "stable", &f));
        assert!(!is_item_filtered("firefox", "beta", &f));
        assert!(is_item_filtered("firefox", "nightly", &f));
        assert!(is_item_filtered("chrome", "stable", &f));
    }

    #[test]
    fn multi_channel_exclude_skips_both_channels() {
        let f = filters(None, Some("firefox:stable:beta"));
        assert!(is_item_filtered("firefox", "stable", &f));
        assert!(is_item_filtered("firefox", "beta", &f));
        assert!(!is_item_filtered("firefox", "nightly", &f));
    }

    #[test]
    fn plain_id_selects_every_channel() {
        let f = filters(Some("firefox"), None);
        assert!(!is_item_filtered("firefox", "stable", &f));
        assert!(!is_item_filtered("firefox", "beta", &f));
    }

    #[test]
    fn item_filter_is_case_insensitive() {
        let f = filters(Some("FireFox:Stable"), None);
        assert!(!is_item_filtered("firefox", "stable", &f));
    }

    /// A channel-qualified token must not cause the whole software to be
    /// skipped during the early software-level pre-scan.
    #[test]
    fn sw_filter_ignores_channel_qualified_include() {
        let f = filters(Some("firefox:stable"), None);
        assert!(!is_sw_filtered(&sw("firefox"), &f));
        assert!(is_sw_filtered(&sw("chrome"), &f));
    }

    #[test]
    fn sw_filter_excludes_only_plain_ids() {
        let f = filters(None, Some("firefox"));
        assert!(is_sw_filtered(&sw("firefox"), &f));
        assert!(!is_sw_filtered(&sw("chrome"), &f));

        // Channel-qualified excludes are item-level, not software-level.
        let f2 = filters(None, Some("firefox:beta"));
        assert!(!is_sw_filtered(&sw("firefox"), &f2));
        assert!(is_item_filtered("firefox", "beta", &f2));
        assert!(!is_item_filtered("firefox", "stable", &f2));
    }

    #[test]
    fn empty_tokens_are_ignored() {
        let f = filters(Some("firefox,,chrome"), None);
        assert!(!is_item_filtered("firefox", "stable", &f));
        assert!(!is_item_filtered("chrome", "stable", &f));
        assert!(is_item_filtered("edge", "stable", &f));
    }

    // ── version-type gate ───────────────────────────────────────────────

    /// An explicit `version-type` must be enforced even when it happens to
    /// equal the heuristic default — that was the hole in the first attempt.
    #[test]
    fn gate_rejects_value_contradicting_explicit_type() {
        let err = check_configured_version_type(
            "a",
            "stable",
            &SourceKind::GitHubRelease,
            "dotted",
            "nightly-2",
        )
        .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("nightly-2"), "{msg}");
        assert!(msg.contains('a'), "{msg}");
        assert!(msg.contains("stable"), "{msg}");
    }

    fn params(pairs: &[(&str, &str)]) -> TOMLTable {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), toml::Value::String(v.to_string())))
            .collect()
    }

    #[test]
    fn gate_allows_value_matching_explicit_type() {
        assert!(
            check_configured_version_type(
                "a",
                "stable",
                &SourceKind::GitHubRelease,
                "date",
                "2024-06-01"
            )
            .is_ok()
        );
    }

    /// With no `version-type` configured the gate must never reject anything,
    /// so configs written before this check existed keep working.
    #[test]
    fn gate_never_rejects_when_type_is_unset() {
        assert!(
            check_configured_version_type(
                "a",
                "stable",
                &SourceKind::GitHubRelease,
                VERSION_TYPE_AUTO,
                "not-a-version",
            )
            .is_ok()
        );
    }

    #[test]
    fn configured_version_type_reads_param_or_falls_back_to_auto() {
        let none = TOMLTable::new();
        assert_eq!(configured_version_type(&none), VERSION_TYPE_AUTO);

        let explicit = params(&[("version-type", "date")]);
        assert_eq!(configured_version_type(&explicit), "date");

        // A non-string value is treated as "not configured" rather than
        // panicking here; `validate` already reports the type mismatch.
        let wrong_type = [("version-type".to_string(), toml::Value::Integer(3))]
            .into_iter()
            .collect::<TOMLTable>();
        assert_eq!(configured_version_type(&wrong_type), VERSION_TYPE_AUTO);
    }

    /// `fixed-link` without an extractor reports header timestamps; annotating
    /// that shape as `datetime` must be allowed.
    #[test]
    fn gate_honours_fixed_link_datetime() {
        assert!(
            check_configured_version_type(
                "a",
                "stable",
                &SourceKind::FixedLink,
                "datetime",
                "2024-06-01 12:00:00",
            )
            .is_ok()
        );
        assert!(
            check_configured_version_type(
                "a",
                "stable",
                &SourceKind::FixedLink,
                "datetime",
                "nope"
            )
            .is_err()
        );
    }
}
