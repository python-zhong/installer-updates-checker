//! Core library for Installer Updates Checker.
//!
//! This crate owns every piece of behaviour shared by the frontends; the CLI and
//! the Tauri GUI are thin shells that parse arguments, call into this API, and
//! render the results.
//!
//! # Entry points
//!
//! Most users of the crate need only a handful of items:
//!
//! | Task | API |
//! |------|-----|
//! | Locate an instance directory, lock it, open its databases | [`Runtime`], [`RepoLock`] |
//! | Parse and inspect `repo.toml` | [`parse_config`], [`repo::Repository`], [`validate::validate_config`] |
//! | Create a fresh instance | [`init_repo`], [`DEFAULT_REPO_TEMPLATE`] |
//! | Check every source and store the results | [`check::perform_check`] |
//! | Acknowledge checked versions into `local.db` | [`refresh::perform_refresh`] |
//! | List configured software | [`list::collect_list_entries`] |
//! | Show one software in detail | [`show::collect_show_entries`] |
//! | Edit `repo.toml` | [`repo_edit`] |
//!
//! # Design rules
//!
//! * **No terminal output.** Every function returns data or an error; frontends
//!   decide how to present it. The only exception is progress, which
//!   [`check::perform_check`] reports through an optional
//!   [`check::CheckEvent`] channel so a GUI can update live.
//! * **One pipeline per operation.** Duplicated pipelines drift: this crate is
//!   the single implementation for checking, refreshing, listing and editing.
//! * **Errors are values.** [`RuntimeError`] distinguishes retryable network
//!   failures ([`RuntimeError::is_retryable`]) from permanent configuration
//!   problems.
//!
//! # Example
//!
//! ```no_run
//! use instckr_core::{CheckFilters, CheckOptions, Runtime, perform_check, perform_refresh};
//!
//! # async fn run() -> Result<(), instckr_core::RuntimeError> {
//! let runtime = Runtime::new(Some("/path/to/instance".into()));
//! // Held for the whole operation; dropping it releases `repo.lock`.
//! let _lock = runtime.lock_repo()?;
//! let config = runtime.load_config().await?;
//!
//! let summary = perform_check(&runtime, &config, CheckOptions::default()).await?;
//! println!("{} succeeded, {} failed", summary.success, summary.failed);
//!
//! let refreshed = perform_refresh(&runtime, &config, &CheckFilters::default())?;
//! println!("{} entries acknowledged", refreshed.entries.len());
//! # Ok(())
//! # }
//! ```

extern crate self as instckr_core;

pub mod check;
pub mod common;
pub mod config;
pub mod database;
pub mod db_query;
pub mod init;
pub mod list;
pub mod params;
pub mod refresh;
pub mod repo;
pub mod repo_edit;
pub mod runtime;
pub mod show;
pub mod sources;
pub mod validate;
pub mod version;

pub use check::{
    CheckEvent, CheckFilters, CheckItem, CheckItemResult, CheckOptions, CheckSummary,
    FilterTokenIssue, classify_filter_token, perform_check,
};
pub use common::{RuntimeError, Void};
pub use config::parse_config;
pub use database::{LastCheckInfo, SoftwareInfoDB};
pub use db_query::is_update_available;
pub use init::{DEFAULT_REPO_TEMPLATE, init_repo};
pub use list::{ListEntry, ListFilters, collect_list_entries, collect_list_entries_raw};
pub use params::{Param, ParamHint, ParamType};
pub use refresh::{RefreshEntry, RefreshOutcome, RefreshSummary, perform_refresh};
pub use repo::{
    ArgDef, Channel, ConditionalParam, CustomSource, DownloadEntry, DownloadEntryConfig,
    DownloadEntrySource, ParamCondition, Repository, Software, SourceConfig, SourceKind, TOMLTable,
    format_download_urls, resolve_kind, resolve_sources,
};
pub use runtime::{RepoLock, Runtime};
pub use show::{ShowEntry, collect_show_entries, group_by_channel};
pub use sources::{
    ALL_BUILTIN_KINDS, APP_UA, BROWSER_UA, CheckResult, Source, dispatch_source,
    known_param_names_for, param_hints_for, param_type, required_param_names_for,
    source_description_for,
};
pub use validate::{ValidationIssue, validate_config};
pub use version::{
    TYPE_DATE, TYPE_DATETIME, TYPE_DOTTED, TYPE_TEXT, all_same_type, compare_dotted_semantic,
    default_version_type, is_greater, pick_latest, type_label, validate_version,
};
