use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::{Semaphore, mpsc};

use crate::common::RuntimeError;
use crate::repo::{
    Channel, Software, SourceConfig, SourceKind, TOMLTable, resolve_kind, resolve_sources,
};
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
    params: TOMLTable,
    retries_left: u32,
    total_retries: u32,
}

/// Parse a filter token into (sw_id, optional_channel_name).
fn parse_filter_token(token: &str) -> (&str, Option<&str>) {
    match token.split_once(':') {
        Some((id, ch)) if !ch.is_empty() => (id.trim(), Some(ch.trim())),
        _ => (token.trim(), None),
    }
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
pub fn is_item_filtered(sw_id: &str, channel_name: &str, filters: &CheckFilters) -> bool {
    if let Some(ref exclude) = filters.exclude_ids
        && exclude
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .any(|t| {
                let (id, ch) = parse_filter_token(t);
                id.eq_ignore_ascii_case(sw_id)
                    && ch.is_none_or(|c| c.eq_ignore_ascii_case(channel_name))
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
                id.eq_ignore_ascii_case(sw_id)
                    && ch.is_none_or(|c| c.eq_ignore_ascii_case(channel_name))
            });
        if !matched {
            return true;
        }
    }
    false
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
    let db = runtime.load_database("current.db")?;
    db.create_tables()?;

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
                    sk: original_sk.clone(),
                    params,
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
                db.update_info(
                    &sw,
                    &ch,
                    &item.sk,
                    &version,
                    &now(),
                    download_urls.as_deref(),
                )?;
                results.push(SingleCheckResult {
                    sw_id: sw.id,
                    sw_name: sw.name,
                    channel_name: ch.name,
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
                db.update_info(
                    &sw,
                    &ch,
                    &item.sk,
                    &version,
                    &now(),
                    download_urls.as_deref(),
                )?;
                results.push(SingleCheckResult {
                    sw_id: sw.id,
                    sw_name: sw.name,
                    channel_name: ch.name,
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

    db.remove_unused(&config.softwares)?;

    Ok(CheckSummary {
        success,
        failed,
        total_retries,
        results,
    })
}
