//! Core library for Installer Updates Checker.
//!
//! This crate owns every piece of behaviour shared by the frontends; the CLI and
//! the Tauri GUI are thin shells that open an [`instance::Instance`], call its
//! methods, and render the results.
//!
//! # Opening a repository
//!
//! Everything starts with [`instance::Instance::open`], which verifies
//! `repo.toml`, creates the data directory layout, takes `repo.lock` and opens
//! both databases. The methods that return handles take `&Arc<Instance>`, so the
//! instance is normally held in an [`std::sync::Arc`]:
//!
//! ```no_run
//! use instckr_core::check::CheckOptions;
//! use instckr_core::instance::Instance;
//!
//! # fn main() -> Result<(), instckr_core::RuntimeError> {
//! let instance = Instance::open("/path/to/instance")?;
//!
//! for software in instance.softwares() {
//!     println!("{} [{}]", software.name(), software.id());
//!     for channel in software.channels() {
//!         for source in channel.sources() {
//!             println!("  {} / {}", channel.name(), source.kind());
//!         }
//!     }
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Working with handles
//!
//! [`instance::Software`], [`instance::Channel`] and [`instance::Source`] are
//! thin, cloneable views onto the instance's configuration. Reads answer from
//! the snapshot the handle was taken from; writes and database work re-resolve
//! the target by id, so a handle whose software was removed fails with an
//! ordinary "not found" error instead of touching stale data (and
//! [`instance::Software::is_stale`] reports it in advance).
//!
//! ```no_run
//! use instckr_core::check::CheckOptions;
//! use instckr_core::instance::Instance;
//!
//! # async fn run() -> Result<(), instckr_core::RuntimeError> {
//! let instance = Instance::open("/path/to/instance")?;
//!
//! // Read: list rows, one software in detail, one source's stored version.
//! let rows = instance.list(&Default::default())?;
//! let software = instance.software("vim.vim").expect("configured");
//! let entries = software.entries()?;
//! let source = software
//!     .channel("stable")
//!     .and_then(|channel| channel.source(instckr_core::SourceKind::GitHubRelease));
//! if let Some(source) = source {
//!     let (version, ..) = source.info()?;
//!     println!("{}: {:?}", software.name(), version);
//! }
//!
//! // Check and acknowledge. The run happens outside the database lock; only
//! // the final flush takes it.
//! let summary = instance.check(CheckOptions::default()).await?;
//! println!("{} succeeded, {} failed", summary.success, summary.failed);
//! let refreshed = instance.refresh(&Default::default())?;
//! println!("{} entries acknowledged", refreshed.entries.len());
//! # Ok(())
//! # }
//! ```
//!
//! # Writing
//!
//! Every edit re-reads `repo.toml`, applies the change, validates the result and
//! replaces the file atomically; the instance then reloads, so the revision
//! moves on and the method returns a fresh handle where one makes sense:
//!
//! ```no_run
//! # fn main() -> Result<(), instckr_core::RuntimeError> {
//! use instckr_core::instance::Instance;
//! use instckr_core::repo_edit::params_from_json;
//!
//! let instance = Instance::open("/path/to/instance")?;
//! let software = instance.add_software("my.app", "My App", None)?;
//! let channel = software.add_channel("stable", None)?;
//!
//! let mut params = serde_json::Map::new();
//! params.insert("repo".into(), serde_json::Value::String("owner/repo".into()));
//! channel.add_source(
//!     &instckr_core::SourceKind::GitHubRelease,
//!     params_from_json(&params),
//! )?;
//! # Ok(())
//! # }
//! ```
//!
//! # Entry points
//!
//! | Task | API |
//! |------|-----|
//! | Open a repository | [`instance::Instance::open`], [`instance::Instance::open_read_only`] |
//! | Create a fresh one | [`instance::Instance::create`] |
//! | Walk the configuration | [`instance::Instance::softwares`], the handle methods |
//! | Read rows / details / validation | [`instance::Instance::list`], [`instance::Software::entries`], [`instance::Instance::validate`] |
//! | Check sources | [`instance::Instance::check`], [`instance::Source::check`], [`check::perform_check`] |
//! | Acknowledge versions | [`instance::Instance::refresh`], [`instance::Source::refresh`], [`refresh::refresh_entry`] |
//! | Edit `repo.toml` | the `add_*` / `set_*` / `remove_*` / `move_*` methods |
//! | Parse without an instance | [`parse_config`], [`data::Repository`], [`validate::validate_config`] |
//! | Work on paths directly | [`RepoPaths`], [`repo_edit`] |
//!
//! # Design rules
//!
//! * **No terminal output.** Every function returns data or an error; frontends
//!   decide how to present it. The only exception is progress, which
//!   [`check::perform_check`] reports through an optional
//!   [`check::CheckEvent`] channel so a GUI can update live.
//! * **One pipeline per operation.** Duplicated pipelines drift: this crate is
//!   the single implementation for checking, refreshing, listing and editing.
//!   Per-level methods narrow that pipeline's input; they never add a second one.
//! * **Errors are values.** [`RuntimeError`] distinguishes retryable network
//!   failures ([`RuntimeError::is_retryable`]) from permanent configuration
//!   problems.

// Every public item carries a doc comment. CI denies warnings (its clippy step
// passes `-D warnings`), so an undocumented addition fails the build instead of
// quietly shrinking the API reference.
#![warn(missing_docs)]

extern crate self as instckr_core;

pub mod check;
pub mod common;
pub mod config;
pub mod data;
pub mod database;
pub mod db_query;
pub mod init;
pub mod instance;
pub mod list;
pub mod params;
pub mod refresh;
pub mod repo_edit;
pub mod repo_paths;
pub mod show;
pub mod sources;
pub mod validate;
pub mod version;

pub use check::{
    CheckEvent, CheckFilters, CheckItem, CheckItemResult, CheckOptions, CheckRun, CheckRunOptions,
    CheckSummary, FilterTokenIssue, classify_filter_token, collect_items, perform_check,
};
pub use common::{RuntimeError, Void};
pub use config::parse_config;
pub use data::{
    ArgDef, Channel, ConditionalParam, CustomSource, DownloadEntry, DownloadEntryConfig,
    DownloadEntrySource, ParamCondition, Repository, Software, SourceConfig, SourceKind, TOMLTable,
    format_download_urls, resolve_kind, resolve_sources,
};
pub use database::{LastCheckInfo, SoftwareInfoDB};
pub use db_query::is_update_available;
pub use init::{DEFAULT_REPO_TEMPLATE, init_repo};
pub use list::{ListEntry, ListFilters, collect_list_entries, collect_list_entries_raw};
pub use params::{Param, ParamHint, ParamType};
pub use refresh::{RefreshEntry, RefreshOutcome, RefreshSummary, prune_stale_rows, refresh_entry};
pub use repo_paths::{RepoLock, RepoPaths};
pub use show::{ShowEntry, collect_show_entries};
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
