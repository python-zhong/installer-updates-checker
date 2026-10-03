//! The check pipeline: query every configured source and store the results.
//!
//! [`perform_check`] is the single implementation used by every frontend. It is
//! pure logic: it never writes to the terminal. Frontends either subscribe to
//! [`CheckEvent`]s for live progress or just inspect the returned
//! [`CheckSummary`].
//!
//! All frontends sharing this one pipeline matters: duplicated pipelines have
//! already drifted once, and the version-type gate below was missing from one of
//! them, so a check accepted data that made the next `list` fail.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::{Semaphore, mpsc};

use crate::common::RuntimeError;
use crate::data::{
    Repository, Software, SourceConfig, SourceKind, TOMLTable, resolve_kind, resolve_sources,
};
use crate::repo_paths::RepoPaths;
use crate::sources::{Source, dispatch_source};

/// Filter criteria for a check run.
#[derive(Debug, Default, Clone)]
pub struct CheckFilters {
    /// Comma-separated tokens; only the listed items are checked.
    pub exclude_ids: Option<String>,
    /// Comma-separated tokens; everything except the listed items is checked.
    pub include_ids: Option<String>,
}

impl CheckFilters {
    /// A filter that selects exactly one software, all of its channels.
    pub fn for_software(id: &str) -> Self {
        Self {
            include_ids: Some(id.to_string()),
            exclude_ids: None,
        }
    }

    /// A filter that selects exactly one channel of one software.
    pub fn for_channel(id: &str, channel: &str) -> Self {
        Self {
            include_ids: Some(format!("{id}:{channel}")),
            exclude_ids: None,
        }
    }

    /// Whether any filtering is requested at all.
    pub fn is_unfiltered(&self) -> bool {
        self.include_ids.is_none() && self.exclude_ids.is_none()
    }
}

/// Identifies one source instance: a software, one of its channels, and one
/// source kind configured on that channel (or on the software itself).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CheckItem {
    /// The id of the software this instance belongs to.
    pub sw_id: String,
    /// The software's display name at the time the item was collected, so events
    /// and results can be rendered without looking the software up again.
    pub sw_name: String,
    /// The channel the instance is checked under. A software-level source appears
    /// once per channel, because the stored result is per channel.
    pub channel_name: String,
    /// The kind as written in the configuration, which is the custom-source name
    /// when the instance comes from a `[[sources]]` definition.
    pub source_kind: SourceKind,
}

/// The final outcome of checking one source instance.
#[derive(Debug, Clone)]
pub struct CheckItemResult {
    /// The instance this result is about.
    pub item: CheckItem,
    /// The version the source reported, when the check succeeded.
    pub version: Option<String>,
    /// Why the check failed, when it did.
    pub error: Option<String>,
}

/// Summary of a complete check run.
#[derive(Debug, Clone, Default)]
pub struct CheckSummary {
    /// Every item the run attempted, including ones abandoned by cancellation
    /// and ones whose source could not even be constructed.
    pub total: u32,
    /// Items that produced a version.
    pub success: u32,
    /// Items that failed for good, including retries that were exhausted.
    pub failed: u32,
    /// Items that were never completed because the run was cancelled.
    pub cancelled: u32,
    /// How many retry attempts were performed.
    pub total_retries: u32,
    /// One entry per item that reached a terminal state, in completion order.
    pub results: Vec<CheckItemResult>,
}

/// A live progress event emitted by [`perform_check`].
///
/// Every variant is optional to consume: a frontend that only needs the final
/// result can pass no channel and read [`CheckSummary`] instead.
#[derive(Debug, Clone)]
pub enum CheckEvent {
    /// WinGet package indexes are being refreshed before checks start.
    WingetFetching {
        /// How many distinct WinGet source URLs are being refreshed.
        count: u32,
    },
    /// Source resolution finished; `total` checks will run.
    Begin {
        /// How many checks will run, including ones whose source could not be
        /// constructed.
        total: u32,
    },
    /// A check started. `attempt` is `0` for the first pass and `1..` for a
    /// retry.
    Started {
        /// The instance that started.
        item: CheckItem,
        /// `0` for the first pass, `1..` for a retry.
        attempt: u32,
    },
    /// A check succeeded. `warnings` carries download-URL resolution problems.
    Succeeded {
        /// The instance that succeeded.
        item: CheckItem,
        /// The version the source reported.
        version: String,
        /// Non-fatal problems, such as a download URL whose template still had
        /// unresolved placeholders.
        warnings: Vec<String>,
    },
    /// A check succeeded but reported a version that contradicts the source's
    /// explicitly configured `version-type`. The value is rejected and not
    /// stored; the source configuration needs fixing.
    VersionRejected {
        /// The instance whose version was rejected.
        item: CheckItem,
        /// Why the value contradicts the configured `version-type`.
        error: String,
    },
    /// A check failed. `retries_left > 0` means it will be retried;
    /// `attempt` is `0` for the first pass and `1..` for a retry.
    Failed {
        /// The instance that failed.
        item: CheckItem,
        /// The failure, already formatted for display.
        error: String,
        /// `0` for the first pass, `1..` for a retry.
        attempt: u32,
        /// How many attempts are still queued. `0` means this is final.
        retries_left: u32,
        /// Retries performed for this instance so far.
        total_retries: u32,
    },
    /// The run was cancelled: in-flight checks are abandoned and the results
    /// collected so far are saved.
    Cancelled,
}

/// What a frontend asks for: which items to check, and how to run them.
#[derive(Debug, Default)]
pub struct CheckOptions {
    /// Which instances to visit. Use [`CheckFilters::for_software`] or
    /// [`CheckFilters::for_channel`] to scope a run to one part of the
    /// configuration.
    pub filters: CheckFilters,
    /// How many times a retryable failure is retried. `0` disables retries.
    pub retry: u32,
    /// Set by the frontend to request cancellation; checked between results and
    /// while waiting for the next one, so a cancel is noticed promptly.
    pub cancel: Option<Arc<AtomicBool>>,
    /// Where to send live progress. `None` disables progress reporting.
    pub events: Option<mpsc::UnboundedSender<CheckEvent>>,
}

impl CheckOptions {
    /// Split a request into the item filter and the engine options.
    pub fn into_parts(self) -> (CheckFilters, CheckRunOptions) {
        let Self {
            filters,
            retry,
            cancel,
            events,
        } = self;
        (
            filters,
            CheckRunOptions {
                retry,
                cancel,
                events,
            },
        )
    }
}

/// Options for a run over an explicit item list.
///
/// The engine takes the items already resolved, so a caller can narrow a run to
/// a single instance without inventing a filter syntax for it.
#[derive(Debug, Default)]
pub struct CheckRunOptions {
    /// How many times a retryable failure is retried. `0` disables retries.
    pub retry: u32,
    /// Set by the frontend to request cancellation; checked between results and
    /// while waiting for the next one, so a cancel is noticed promptly.
    pub cancel: Option<Arc<AtomicBool>>,
    /// Where to send live progress. `None` disables progress reporting.
    pub events: Option<mpsc::UnboundedSender<CheckEvent>>,
}

/// The outcome of a check run: the summary plus the version rows to write.
///
/// The engine does not touch a database. The caller applies
/// [`CheckRun::updates`] to the checked-state database, which lets an
/// [`crate::instance::Instance`] write through the single connection it owns —
/// and lets a caller that only wants the versions skip the write entirely.
#[derive(Debug, Clone, Default)]
pub struct CheckRun {
    /// What happened, including items abandoned by cancellation.
    pub summary: CheckSummary,
    /// Rows for the checked-state database, one per successful check.
    pub updates: Vec<crate::database::VersionUpdate>,
}

/// Internal: a source instance queued (or waiting to be retried).
struct PendingCheck {
    item: CheckItem,
    source: Box<dyn Source>,
    /// The `version-type` this source *declares*, or the `"auto"` sentinel when
    /// it declares none.
    version_type: String,
    params: TOMLTable,
}

/// Internal: a queued source check that failed and will be retried.
struct RetryItem {
    item: CheckItem,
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

/// Why a `--include-ids` / `--exclude-ids` token selects nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterTokenIssue {
    /// A bare `:` — no id and no channel.
    NoIdOrChannel,
    /// `:stable` — a channel without the id it belongs to.
    NoId,
    /// `vim.vim:` or `vim.vim:stable:beta:` — an empty trailing channel.
    TrailingColon,
    /// `vim.vim::stable` — an empty channel between two separators.
    EmptyChannel,
    /// Well-formed, but no configured software or channel matches it.
    NotFound,
}

/// Classify one raw filter token, or `None` when it is usable.
///
/// Empty entries from consecutive commas (e.g. `vim.vim,,other`) are not typos
/// and are documented as silently ignored, so they classify as usable.
pub fn classify_filter_token(token: &str, softwares: &[Arc<Software>]) -> Option<FilterTokenIssue> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    if token == ":" {
        return Some(FilterTokenIssue::NoIdOrChannel);
    }
    if token.starts_with(':') {
        return Some(FilterTokenIssue::NoId);
    }
    if token.ends_with(':') {
        return Some(FilterTokenIssue::TrailingColon);
    }
    if token.split(':').skip(1).any(|part| part.trim().is_empty()) {
        return Some(FilterTokenIssue::EmptyChannel);
    }

    // Matching mirrors the real filter semantics above: case-insensitive,
    // exact id, `:`-separated channel list.
    let (id, channels) = parse_filter_token(token);
    let matched = softwares.iter().any(|sw| {
        sw.id.eq_ignore_ascii_case(id)
            && channels.is_none_or(|list| {
                sw.channels
                    .iter()
                    .any(|ch| channel_list_matches(Some(list), &ch.name))
            })
    });
    (!matched).then_some(FilterTokenIssue::NotFound)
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

/// Every source instance a run with these filters visits, in `repo.toml` order.
///
/// This is the item list [`perform_check`] runs. Passing a narrowed list (for
/// example the single item behind a `Source` handle) checks exactly that, which
/// is how per-instance checks stay on the one pipeline.
pub fn collect_items(config: &Repository, filters: &CheckFilters) -> Vec<CheckItem> {
    let mut items = Vec::new();
    for sw in &config.softwares {
        if is_sw_filtered(sw, filters) {
            continue;
        }
        for ch in &sw.channels {
            if is_item_filtered(&sw.id, &ch.name, filters) {
                continue;
            }
            let mut seen = HashSet::new();
            for kind in ch.sources.keys().chain(sw.source_configs.keys()) {
                if !seen.insert(kind) {
                    continue;
                }
                items.push(CheckItem {
                    sw_id: sw.id.clone(),
                    sw_name: sw.name.clone(),
                    channel_name: ch.name.clone(),
                    source_kind: kind.clone(),
                });
            }
        }
    }
    items
}

/// The merged configuration an item names: the concrete kind it dispatches to
/// and every resolved parameter of the channel instance.
fn resolve_item(
    config: &Repository,
    item: &CheckItem,
) -> Result<(SourceKind, SourceConfig), RuntimeError> {
    let software = config
        .softwares
        .iter()
        .find(|software| software.id == item.sw_id)
        .ok_or_else(|| missing("software", &item.sw_id))?;
    let channel = software
        .channels
        .iter()
        .find(|channel| channel.name == item.channel_name)
        .ok_or_else(|| missing("channel", &item.channel_name))?;
    let resolved = resolve_sources(
        &channel.sources,
        &software.source_configs,
        &config.custom_sources,
        &config.default_config,
    )?;
    let resolved_kind = resolve_kind(&item.source_kind, &config.custom_sources)?;
    Ok((resolved_kind, resolved))
}

/// The error for an item that names something the configuration does not have.
fn missing(kind: &str, name: &str) -> RuntimeError {
    RuntimeError::RepoDirError(format!("{kind} '{name}' not found"))
}

/// Perform a full check run and write the results to `current.db`.
///
/// The run pre-scans WinGet caches, resolves every configured source, checks
/// them concurrently (at most [`MAX_CONCURRENT_CHECKS`] at a time), retries
/// transient failures, and flushes the collected versions in one transaction so
/// an aborted run cannot leave the database partially updated.
///
/// Progress is reported through [`CheckOptions::events`]; cancellation through
/// [`CheckOptions::cancel`], which is honoured between results and while waiting
/// for the next one.
/// Perform a check run over `items` and return the versions to store.
///
/// This is the pipeline every frontend goes through; `items` comes from
/// [`collect_items`] or is narrowed by hand, and the returned [`CheckRun`] has to
/// be written by the caller. The run pre-scans WinGet caches, resolves every
/// configured source, checks them concurrently (at most
/// [`MAX_CONCURRENT_CHECKS`] at a time), retries transient failures, and buffers
/// the versions so a partial run cannot half-update a database.
pub async fn perform_check(
    paths: &RepoPaths,
    config: &Repository,
    items: &[CheckItem],
    options: CheckRunOptions,
) -> Result<CheckRun, RuntimeError> {
    let CheckRunOptions {
        retry,
        cancel,
        events,
    } = options;

    let emit = |event: CheckEvent| {
        if let Some(tx) = &events {
            let _ = tx.send(event);
        }
    };
    let is_cancelled = || {
        cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    };

    // Version results are buffered and returned, so the caller can flush them in
    // one transaction and an aborted run cannot leave a partially updated
    // database.
    let mut updates: Vec<crate::database::VersionUpdate> = Vec::new();

    let mut success = 0u32;
    let mut failed = 0u32;
    let mut dispatch_failures = 0u32;
    let mut completed = 0u32;
    let mut total_retries = 0u32;
    let mut retry_queue: VecDeque<RetryItem> = VecDeque::new();
    let mut results: Vec<CheckItemResult> = Vec::new();

    // Pre-scan: collect unique WinGet source URLs and refresh their caches.
    let winget_urls = collect_winget_urls(config, items)?;
    if !winget_urls.is_empty() {
        emit(CheckEvent::WingetFetching {
            count: winget_urls.len() as u32,
        });
    }
    for url in &winget_urls {
        crate::sources::winget::refresh_cache(paths, url).await?;
    }

    // Resolve every queued item into a runnable check.
    let mut pending: Vec<PendingCheck> = Vec::new();
    for item in items {
        let (resolved_kind, resolved) = resolve_item(config, item)?;
        let params = resolved.get(&resolved_kind).cloned().unwrap_or_default();
        let source = match dispatch_source(&resolved_kind, &resolved) {
            Ok(source) => source,
            Err(e) => {
                // No `Started` for this one: the check never began. It still
                // counts as failed and appears in the summary.
                failed += 1;
                dispatch_failures += 1;
                emit(CheckEvent::Failed {
                    item: item.clone(),
                    error: e.to_string(),
                    attempt: 0,
                    retries_left: 0,
                    total_retries: 0,
                });
                results.push(CheckItemResult {
                    item: item.clone(),
                    version: None,
                    error: Some(e.to_string()),
                });
                continue;
            }
        };
        pending.push(PendingCheck {
            version_type: configured_version_type(&params).to_string(),
            item: item.clone(),
            source,
            params,
        });
    }

    let resolved_total = pending.len() as u32;
    emit(CheckEvent::Begin {
        total: resolved_total,
    });

    // Run all checks concurrently, limited by a semaphore so a large config does
    // not open hundreds of connections at once.
    let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_CHECKS));
    let mut join_set = tokio::task::JoinSet::new();
    for check in pending {
        emit(CheckEvent::Started {
            item: check.item.clone(),
            attempt: 0,
        });
        let paths = paths.clone();
        let semaphore = semaphore.clone();
        join_set.spawn(async move {
            let _permit = semaphore.acquire().await.ok();
            let result = check.source.check(&paths).await;
            (result, check)
        });
    }

    loop {
        // Check for cancellation before waiting for the next result, so a cancel
        // that arrived while the previous result was processed stops the run
        // immediately instead of after one more network round-trip.
        if is_cancelled() {
            break;
        }
        // Poll while waiting: a single source can take seconds to answer, and a
        // cancel must not wait for the next result to be noticed.
        let joined = tokio::select! {
            joined = join_set.join_next() => joined,
            () = tokio::time::sleep(CANCEL_POLL_INTERVAL) => continue,
        };
        let Some(joined) = joined else {
            break;
        };

        let (result, check) = joined.map_err(|e| RuntimeError::TaskPanicked(e.to_string()))?;
        let item = check.item;

        match result {
            Ok(check_result) => {
                // A version that contradicts an explicit `version-type` must not
                // reach the database: reporting it here names the culprit
                // instead of letting the next `list` fail on stored garbage.
                if let Err(e) = check_configured_version_type(
                    &item.sw_id,
                    &item.channel_name,
                    &item.source_kind,
                    &check.version_type,
                    &check_result.version,
                ) {
                    failed += 1;
                    completed += 1;
                    emit(CheckEvent::VersionRejected {
                        item: item.clone(),
                        error: e.to_string(),
                    });
                    results.push(CheckItemResult {
                        item,
                        version: None,
                        error: Some(e.to_string()),
                    });
                    continue;
                }

                let (version, update, warnings) = accept_result(&item, check.params, check_result)?;
                success += 1;
                completed += 1;
                updates.push(update);
                emit(CheckEvent::Succeeded {
                    item: item.clone(),
                    version: version.clone(),
                    warnings,
                });
                results.push(CheckItemResult {
                    item,
                    version: Some(version),
                    error: None,
                });
            }
            Err(e) => {
                if retry > 0 && e.is_retryable() {
                    emit(CheckEvent::Failed {
                        item: item.clone(),
                        error: e.to_string(),
                        attempt: 0,
                        retries_left: retry,
                        total_retries: retry,
                    });
                    retry_queue.push_back(RetryItem {
                        item,
                        version_type: check.version_type,
                        params: check.params,
                        retries_left: retry,
                        total_retries: retry,
                    });
                } else {
                    failed += 1;
                    completed += 1;
                    emit(CheckEvent::Failed {
                        item: item.clone(),
                        error: e.to_string(),
                        attempt: 0,
                        retries_left: 0,
                        total_retries: 0,
                    });
                    results.push(CheckItemResult {
                        item,
                        version: None,
                        error: Some(e.to_string()),
                    });
                }
            }
        }
    }

    // Once cancelled, the results still in flight are abandoned and queued
    // retries are dropped rather than started, so a cancel does not kick off new
    // network work.
    if is_cancelled() {
        join_set.abort_all();
        retry_queue.clear();
        emit(CheckEvent::Cancelled);
    }

    // Process the retry queue (FIFO) — sequential, retries are rare.
    while let Some(mut retry_item) = retry_queue.pop_front() {
        if is_cancelled() {
            emit(CheckEvent::Cancelled);
            break;
        }

        // 1-based number of this retry attempt for this item.
        let attempt = retry_item.total_retries - retry_item.retries_left + 1;
        total_retries += 1;
        emit(CheckEvent::Started {
            item: retry_item.item.clone(),
            attempt,
        });

        let source = {
            let resolved_sk = resolve_kind(&retry_item.item.source_kind, &config.custom_sources)?;
            let mut cfg = SourceConfig::new();
            cfg.insert(resolved_sk.clone(), retry_item.params.clone());
            dispatch_source(&resolved_sk, &cfg)?
        };

        match source.check(paths).await {
            Ok(check_result) => {
                if let Err(e) = check_configured_version_type(
                    &retry_item.item.sw_id,
                    &retry_item.item.channel_name,
                    &retry_item.item.source_kind,
                    &retry_item.version_type,
                    &check_result.version,
                ) {
                    failed += 1;
                    completed += 1;
                    emit(CheckEvent::VersionRejected {
                        item: retry_item.item.clone(),
                        error: e.to_string(),
                    });
                    results.push(CheckItemResult {
                        item: retry_item.item,
                        version: None,
                        error: Some(e.to_string()),
                    });
                    continue;
                }

                let (version, update, warnings) =
                    accept_result(&retry_item.item, retry_item.params, check_result)?;
                success += 1;
                completed += 1;
                updates.push(update);
                emit(CheckEvent::Succeeded {
                    item: retry_item.item.clone(),
                    version: version.clone(),
                    warnings,
                });
                results.push(CheckItemResult {
                    item: retry_item.item,
                    version: Some(version),
                    error: None,
                });
            }
            Err(e) => {
                retry_item.retries_left -= 1;
                if retry_item.retries_left > 0 {
                    emit(CheckEvent::Failed {
                        item: retry_item.item.clone(),
                        error: e.to_string(),
                        attempt,
                        retries_left: retry_item.retries_left,
                        total_retries: retry_item.total_retries,
                    });
                    retry_queue.push_back(retry_item);
                } else {
                    failed += 1;
                    completed += 1;
                    emit(CheckEvent::Failed {
                        item: retry_item.item.clone(),
                        error: e.to_string(),
                        attempt,
                        retries_left: 0,
                        total_retries: retry_item.total_retries,
                    });
                    results.push(CheckItemResult {
                        item: retry_item.item,
                        version: None,
                        error: Some(format!(
                            "{e} (all {} retries exhausted)",
                            retry_item.total_retries
                        )),
                    });
                }
            }
        }
    }

    let cancelled = resolved_total.saturating_sub(completed);
    Ok(CheckRun {
        summary: CheckSummary {
            total: resolved_total + dispatch_failures,
            success,
            failed,
            cancelled,
            total_retries,
            results,
        },
        updates,
    })
}

/// How many source checks may run at the same time.
pub const MAX_CONCURRENT_CHECKS: usize = 10;

/// How often cancellation is polled while waiting for the next check result.
const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(200);

/// Timestamp format shared by every database write.
fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Turn a successful source answer into a database update plus its warnings.
///
/// Download-URL resolution failures are warnings, not failures: the version is
/// still usable, only the download link is missing.
fn accept_result(
    item: &CheckItem,
    params: TOMLTable,
    check_result: crate::sources::CheckResult,
) -> Result<(String, crate::database::VersionUpdate, Vec<String>), RuntimeError> {
    let version = check_result.version;
    let (download_urls, warnings) =
        crate::data::format_download_urls(&params, &version, &check_result.metadata)
            .unwrap_or((None, Vec::new()));
    let update = crate::database::VersionUpdate {
        sw_id: item.sw_id.clone(),
        sw_name: item.sw_name.clone(),
        channel: item.channel_name.clone(),
        source: item.source_kind.clone(),
        version_info: version.clone(),
        last_check: now(),
        download_urls,
    };
    Ok((version, update, warnings))
}

/// Collect the distinct WinGet index URLs a run needs.
fn collect_winget_urls(
    config: &Repository,
    items: &[CheckItem],
) -> Result<HashSet<String>, RuntimeError> {
    let mut urls = HashSet::new();
    for item in items {
        let (resolved_kind, resolved) = resolve_item(config, item)?;
        if let SourceKind::WinGet = resolved_kind {
            let params = resolved.get(&resolved_kind).cloned().unwrap_or_default();
            urls.insert(
                params
                    .get("source-url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("https://cdn.winget.microsoft.com/cache")
                    .to_string(),
            );
        }
    }
    Ok(urls)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Software;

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

    // ── filter token classification ─────────────────────────────────────

    fn configured_softwares() -> Vec<Arc<Software>> {
        vec![Arc::new(Software {
            id: "vim.vim".into(),
            name: "Vim".into(),
            description: None,
            channels: vec![
                Arc::new(crate::data::Channel {
                    name: "stable".into(),
                    description: None,
                    sources: Default::default(),
                }),
                Arc::new(crate::data::Channel {
                    name: "beta".into(),
                    description: None,
                    sources: Default::default(),
                }),
            ],
            source_configs: Default::default(),
        })]
    }

    #[test]
    fn malformed_filter_tokens_are_classified() {
        let softwares = configured_softwares();
        assert_eq!(
            classify_filter_token(":", &softwares),
            Some(FilterTokenIssue::NoIdOrChannel)
        );
        assert_eq!(
            classify_filter_token(":stable", &softwares),
            Some(FilterTokenIssue::NoId)
        );
        assert_eq!(
            classify_filter_token("vim.vim:", &softwares),
            Some(FilterTokenIssue::TrailingColon)
        );
        assert_eq!(
            classify_filter_token("vim.vim::stable", &softwares),
            Some(FilterTokenIssue::EmptyChannel)
        );
        assert_eq!(
            classify_filter_token("vim.vim:stable:beta:", &softwares),
            Some(FilterTokenIssue::TrailingColon)
        );
    }

    #[test]
    fn filter_token_matching_is_case_insensitive_and_exact() {
        let softwares = configured_softwares();
        assert_eq!(classify_filter_token("vim.vim", &softwares), None);
        assert_eq!(classify_filter_token("VIM.VIM:Stable", &softwares), None);
        assert_eq!(
            classify_filter_token("vim.vim:stable:beta", &softwares),
            None
        );
        // Exact match only — no substring and no wildcard.
        assert_eq!(
            classify_filter_token("vim", &softwares),
            Some(FilterTokenIssue::NotFound)
        );
        assert_eq!(
            classify_filter_token("vim.vim:nightly", &softwares),
            Some(FilterTokenIssue::NotFound)
        );
    }

    #[test]
    fn empty_filter_tokens_are_ignored() {
        let softwares = configured_softwares();
        assert_eq!(classify_filter_token("", &softwares), None);
        assert_eq!(classify_filter_token("   ", &softwares), None);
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
