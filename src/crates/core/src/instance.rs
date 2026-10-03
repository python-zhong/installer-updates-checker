//! The open-repository object graph.
//!
//! [`Instance`] owns everything a repository needs while it is open: the data
//! directory, `repo.lock`, the parsed configuration and the two databases. The
//! handles [`Software`], [`Channel`] and [`Source`] are thin, cloneable views
//! onto that data: they hold an `Arc` to the instance and an `Arc` to one
//! element of the parsed configuration, so they never copy the configuration
//! and never carry a lifetime.
//!
//! Two rules make the handles safe to pass around:
//!
//! * **Reads serve the handle's own snapshot.** After a software is removed,
//!   `software.name()` still answers from the snapshot the handle was taken
//!   from — harmless, and memory-safe because the `Arc` keeps that snapshot
//!   alive.
//! * **Writes and database work re-resolve against the current configuration.**
//!   A handle whose target has been deleted therefore fails with an ordinary
//!   "not found" error instead of touching stale data. [`Software::is_stale`]
//!   reports the same condition in advance by comparing revisions.
//!
//! [`Instance::revision`] is process-local: it starts at zero when the instance
//! is opened and is bumped by every successful reload, so a handle can tell
//! whether the configuration moved on without it. It is never persisted — it
//! describes which snapshot *this* process holds, not the file.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use crate::check::{self, CheckFilters, CheckItem, CheckOptions, CheckRunOptions, CheckSummary};
use crate::common::RuntimeError;
use crate::data::{self, Channel as ChannelData, Repository, Software as SoftwareData};
use crate::database::SoftwareInfoDB;
use crate::db_query::{self, SourceInfo};
use crate::list::{self, ListEntry, ListFilters};
use crate::refresh::{self, RefreshEntry, RefreshSummary};
use crate::repo_edit;
use crate::repo_edit::{
    ConditionalParams, CustomSourceDefinition, DownloadEntryOptions, MoveDirection, ValueType,
};
use crate::repo_paths::{RepoLock, RepoPaths};
use crate::show::{self, ShowEntry};
use crate::validate::{self, ValidationIssue};
use toml_edit::Table;

/// The two databases an open instance owns.
///
/// Named fields on purpose: `current.db` and `local.db` have the same type, and
/// a positional pair would let a caller swap them silently.
struct Databases {
    /// What the last check found on the remote side.
    current: SoftwareInfoDB,
    /// What the user has acknowledged as installed locally.
    local: SoftwareInfoDB,
}

/// A repository that is open for work.
pub struct Instance {
    paths: RepoPaths,
    /// Held for the lifetime of the instance; `None` for read-only instances.
    _lock: Option<RepoLock>,
    config: RwLock<Arc<Repository>>,
    /// `None` when the instance was opened read-only: no database is opened, so
    /// a repository directory that only holds `repo.toml` still works.
    databases: Option<Mutex<Databases>>,
    revision: AtomicU64,
}

impl Instance {
    /// Open a repository: verify `repo.toml`, create the data directory layout,
    /// take `repo.lock` and open both databases.
    pub fn open(data_dir: impl Into<PathBuf>) -> Result<Arc<Self>, RuntimeError> {
        let paths = RepoPaths::new(data_dir.into());
        if !paths.repo_file_path().exists() {
            return Err(not_found(&paths));
        }
        paths.create_data_dir()?;
        let lock = paths.lock_repo()?;
        let config = read_config(&paths)?;
        let databases = Databases {
            current: paths.load_database("current.db")?,
            local: paths.load_database("local.db")?,
        };
        Ok(Arc::new(Self {
            paths,
            _lock: Some(lock),
            config: RwLock::new(Arc::new(config)),
            databases: Some(Mutex::new(databases)),
            revision: AtomicU64::new(0),
        }))
    }

    /// Open a repository without locking it or touching the databases.
    ///
    /// For operations that only read `repo.toml` (`validate`), which must keep
    /// working in a directory that has no `db/` yet and must not block a
    /// running check.
    pub fn open_read_only(data_dir: impl Into<PathBuf>) -> Result<Arc<Self>, RuntimeError> {
        let paths = RepoPaths::new(data_dir.into());
        if !paths.repo_file_path().exists() {
            return Err(not_found(&paths));
        }
        let config = read_config(&paths)?;
        Ok(Arc::new(Self {
            paths,
            _lock: None,
            config: RwLock::new(Arc::new(config)),
            databases: None,
            revision: AtomicU64::new(0),
        }))
    }

    /// Create a fresh repository directory with the starting `repo.toml`.
    ///
    /// Returns the path of the file that was written. There is no instance yet,
    /// which is why this is an associated function rather than a method.
    pub fn create(data_dir: impl Into<PathBuf>) -> Result<PathBuf, RuntimeError> {
        crate::init::init_repo(&RepoPaths::new(data_dir.into()))
    }

    /// The paths this instance was opened from.
    ///
    /// Prefer the instance and handle methods. These are for code that works on
    /// the file layout directly, such as [`crate::repo_edit`].
    pub fn paths(&self) -> &RepoPaths {
        &self.paths
    }

    /// The directory this instance was opened from.
    pub fn data_dir(&self) -> &std::path::Path {
        self.paths.data_dir()
    }

    /// The path of the `repo.toml` this instance was opened from.
    pub fn repo_file_path(&self) -> PathBuf {
        self.paths.repo_file_path()
    }

    /// The configuration as of the current revision.
    pub fn config(&self) -> Arc<Repository> {
        self.config
            .read()
            .expect("configuration lock is never poisoned")
            .clone()
    }

    /// The revision of the configuration this instance currently holds.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    /// Re-read `repo.toml`, replacing the held configuration.
    ///
    /// Called after every write, and by frontends that let the file be edited
    /// out of band. Returns the new revision; handles taken before the call are
    /// then [`is_stale`](Software::is_stale).
    pub fn reload(&self) -> Result<u64, RuntimeError> {
        let config = read_config(&self.paths)?;
        *self
            .config
            .write()
            .expect("configuration lock is never poisoned") = Arc::new(config);
        Ok(self.revision.fetch_add(1, Ordering::SeqCst) + 1)
    }

    /// Validate the held configuration.
    pub fn validate(&self) -> Vec<ValidationIssue> {
        validate::validate_config(&self.config())
    }

    /// All configured softwares, in `repo.toml` order.
    pub fn softwares(self: &Arc<Self>) -> Vec<Software> {
        let config = self.config();
        config
            .softwares
            .iter()
            .map(|data| Software::new(self, data.clone()))
            .collect()
    }

    /// One software by id, case-insensitively.
    pub fn software(self: &Arc<Self>, id: &str) -> Option<Software> {
        let config = self.config();
        config
            .softwares
            .iter()
            .find(|software| software.id.eq_ignore_ascii_case(id))
            .map(|data| Software::new(self, data.clone()))
    }

    /// The merged list rows for the whole repository.
    pub fn list(&self, filters: &ListFilters) -> Result<Vec<ListEntry>, RuntimeError> {
        let config = self.config();
        self.with_databases(|databases| {
            list::collect_list_entries(
                &databases.current,
                &databases.local,
                &config.softwares,
                filters,
            )
        })
    }

    /// The same, one row per source instead of one row per (channel, type).
    pub fn list_raw(&self, filters: &ListFilters) -> Result<Vec<ListEntry>, RuntimeError> {
        let config = self.config();
        self.with_databases(|databases| {
            list::collect_list_entries_raw(
                &databases.current,
                &databases.local,
                &config.softwares,
                filters,
            )
        })
    }

    // ── writing ──────────────────────────────────────────────────────────
    //
    // Every write goes through `repo_edit` (read, apply, validate, atomic
    // replace), and then the instance picks the new file up: the revision moves
    // on, so handles taken before the write report `is_stale`, and the methods
    // that create something return a fresh handle.

    /// Run one write, then re-read the configuration.
    fn write<T>(
        &self,
        operation: impl FnOnce(&RepoPaths) -> Result<T, RuntimeError>,
    ) -> Result<T, RuntimeError> {
        let value = operation(&self.paths)?;
        self.reload()?;
        Ok(value)
    }

    /// Add a software entry and return a handle to it.
    pub fn add_software(
        self: &Arc<Self>,
        id: &str,
        name: &str,
        description: Option<&str>,
    ) -> Result<Software, RuntimeError> {
        self.write(|paths| repo_edit::add_software(paths, id, name, description))?;
        self.software(id).ok_or_else(|| vanished("software", id))
    }

    /// Change the id, name and/or description of a software.
    pub fn modify_software(
        &self,
        id: &str,
        new_id: Option<&str>,
        new_name: Option<&str>,
        description: Option<&str>,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::modify_software(paths, id, new_id, new_name, description))
    }

    /// Remove a software and everything under it.
    pub fn remove_software(&self, id: &str) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::remove_software(paths, id))
    }

    /// Move a software one position up or down in `[[softwares]]`.
    pub fn move_software(&self, id: &str, direction: MoveDirection) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::move_software(paths, id, direction))
    }

    /// Add a channel to a software and return a handle to it.
    pub fn add_channel(
        self: &Arc<Self>,
        sw_id: &str,
        channel_name: &str,
        description: Option<&str>,
    ) -> Result<Channel, RuntimeError> {
        self.write(|paths| repo_edit::add_channel(paths, sw_id, channel_name, description))?;
        self.software(sw_id)
            .and_then(|software| software.channel(channel_name))
            .ok_or_else(|| vanished("channel", channel_name))
    }

    /// Change the name and/or description of a channel.
    pub fn modify_channel(
        &self,
        sw_id: &str,
        channel_name: &str,
        new_name: Option<&str>,
        description: Option<&str>,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| {
            repo_edit::modify_channel(paths, sw_id, channel_name, new_name, description)
        })
    }

    /// Remove a channel from a software.
    pub fn remove_channel(&self, sw_id: &str, channel_name: &str) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::remove_channel(paths, sw_id, channel_name))
    }

    /// Move a channel one position up or down within its software.
    pub fn move_channel(
        &self,
        sw_id: &str,
        channel_name: &str,
        direction: MoveDirection,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::move_channel(paths, sw_id, channel_name, direction))
    }

    /// Add a source, at the software level (`channel` is `None`) or on one
    /// channel.
    ///
    /// `kind` accepts a name (`&str`/`String`) or a [`data::SourceKind`]; an
    /// unknown name is a custom source, which is what the configuration allows.
    pub fn add_source(
        &self,
        sw_id: &str,
        channel: Option<&str>,
        kind: impl Into<data::SourceKind>,
        params: Table,
    ) -> Result<(), RuntimeError> {
        let kind = kind.into().to_string();
        self.write(|paths| repo_edit::add_source(paths, sw_id, channel, &kind, params))
    }

    /// Add a source that has no parameters yet.
    ///
    /// What `repo ... source add` does: the definition exists, the user fills
    /// it in afterwards.
    pub fn add_empty_source(
        &self,
        sw_id: &str,
        channel: Option<&str>,
        source_type: &str,
    ) -> Result<(), RuntimeError> {
        self.add_source(sw_id, channel, source_type, Table::new())
    }

    /// Replace every parameter of an existing source.
    pub fn set_source_params(
        &self,
        sw_id: &str,
        channel: Option<&str>,
        kind: impl Into<data::SourceKind>,
        params: Table,
    ) -> Result<(), RuntimeError> {
        let kind = kind.into().to_string();
        self.write(|paths| repo_edit::set_source_params(paths, sw_id, channel, &kind, params))
    }

    /// Set one parameter of a source.
    pub fn set_source_param(
        &self,
        sw_id: &str,
        channel: Option<&str>,
        kind: impl Into<data::SourceKind>,
        kv: &str,
        value_type: ValueType,
    ) -> Result<(), RuntimeError> {
        let kind = kind.into().to_string();
        self.write(|paths| match channel {
            Some(channel) => {
                repo_edit::set_channel_source_param(paths, sw_id, channel, &kind, kv, value_type)
            }
            None => repo_edit::set_software_source_param(paths, sw_id, &kind, kv, value_type),
        })
    }

    /// Remove one parameter from a source.
    pub fn unset_source_param(
        &self,
        sw_id: &str,
        channel: Option<&str>,
        kind: impl Into<data::SourceKind>,
        key: &str,
    ) -> Result<(), RuntimeError> {
        let kind = kind.into().to_string();
        self.write(|paths| match channel {
            Some(channel) => {
                repo_edit::unset_channel_source_param(paths, sw_id, channel, &kind, key)
            }
            None => repo_edit::unset_software_source_param(paths, sw_id, &kind, key),
        })
    }

    /// Remove a source from a software or one of its channels.
    pub fn remove_source(
        &self,
        sw_id: &str,
        channel: Option<&str>,
        kind: impl Into<data::SourceKind>,
    ) -> Result<(), RuntimeError> {
        let kind = kind.into().to_string();
        self.write(|paths| repo_edit::remove_source(paths, sw_id, channel, &kind))
    }

    /// Append a download entry to a channel-level source.
    ///
    /// Returns its 1-based index, which is what the CLI reports.
    pub fn add_download_entry(
        &self,
        sw_id: &str,
        channel_name: &str,
        kind: impl Into<data::SourceKind>,
        options: &DownloadEntryOptions,
    ) -> Result<usize, RuntimeError> {
        let kind = kind.into().to_string();
        self.write(|paths| {
            repo_edit::add_download_entry(paths, sw_id, channel_name, &kind, options)
        })
    }

    /// Replace the target of a download entry (1-based index).
    pub fn modify_download_entry(
        &self,
        sw_id: &str,
        channel_name: &str,
        kind: impl Into<data::SourceKind>,
        index: usize,
        options: &DownloadEntryOptions,
    ) -> Result<(), RuntimeError> {
        let kind = kind.into().to_string();
        self.write(|paths| {
            repo_edit::modify_download_entry(paths, sw_id, channel_name, &kind, index, options)
        })
    }

    /// Remove a download entry (1-based index).
    pub fn remove_download_entry(
        &self,
        sw_id: &str,
        channel_name: &str,
        kind: impl Into<data::SourceKind>,
        index: usize,
    ) -> Result<(), RuntimeError> {
        let kind = kind.into().to_string();
        self.write(|paths| {
            repo_edit::remove_download_entry(paths, sw_id, channel_name, &kind, index)
        })
    }

    /// Replace every download entry of a channel-level source.
    pub fn set_download_entries(
        &self,
        sw_id: &str,
        channel_name: &str,
        kind: impl Into<data::SourceKind>,
        entries: &[DownloadEntryOptions],
    ) -> Result<(), RuntimeError> {
        let kind = kind.into().to_string();
        self.write(|paths| {
            repo_edit::set_download_entries(paths, sw_id, channel_name, &kind, entries)
        })
    }

    /// Add an empty repo-level default config for a source kind.
    pub fn add_config(&self, source_type: &str) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::add_config(paths, source_type))
    }

    /// Remove a repo-level default config.
    pub fn remove_config(&self, source_type: &str) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::remove_config(paths, source_type))
    }

    /// Replace every parameter of a repo-level default config.
    pub fn set_config(&self, source_type: &str, params: Table) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::set_config(paths, source_type, params))
    }

    /// Set one parameter of a repo-level default config.
    pub fn set_config_param(
        &self,
        source_type: &str,
        kv: &str,
        value_type: ValueType,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::set_config_param(paths, source_type, kv, value_type))
    }

    /// Remove one parameter from a repo-level default config.
    pub fn unset_config_param(&self, source_type: &str, key: &str) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::unset_config_param(paths, source_type, key))
    }

    /// Add a custom source definition.
    pub fn add_custom_source(
        &self,
        name: &str,
        definition: CustomSourceDefinition,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::add_custom_source(paths, name, definition))
    }

    /// Change a custom source definition, optionally renaming it.
    pub fn update_custom_source(
        &self,
        name: &str,
        new_name: Option<&str>,
        definition: CustomSourceDefinition,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::update_custom_source(paths, name, new_name, definition))
    }

    /// Remove a custom source definition.
    pub fn remove_custom_source(&self, name: &str) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::remove_custom_source(paths, name))
    }

    /// Move a custom source one position up or down in `[[sources]]`.
    pub fn move_custom_source(
        &self,
        name: &str,
        direction: MoveDirection,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::move_custom_source(paths, name, direction))
    }

    /// Add an argument definition to a custom source.
    pub fn add_custom_arg(
        &self,
        name: &str,
        arg_name: &str,
        required: bool,
        description: Option<&str>,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::add_custom_arg(paths, name, arg_name, required, description))
    }

    /// Change an argument definition of a custom source.
    pub fn modify_custom_arg(
        &self,
        name: &str,
        arg_name: &str,
        required: Option<bool>,
        description: Option<&str>,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| {
            repo_edit::modify_custom_arg(paths, name, arg_name, required, description)
        })
    }

    /// Remove an argument definition from a custom source.
    pub fn remove_custom_arg(&self, name: &str, arg_name: &str) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::remove_custom_arg(paths, name, arg_name))
    }

    /// Set parameter templates on a custom source.
    pub fn set_custom_params(
        &self,
        name: &str,
        kvs: &[String],
        value_type: ValueType,
        condition: Option<ConditionalParams<'_>>,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::set_custom_params(paths, name, kvs, value_type, condition))
    }

    /// Merge parameters into one conditional block of a custom source.
    pub fn set_custom_condition(
        &self,
        name: &str,
        condition: ConditionalParams<'_>,
        params: &Table,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::set_custom_condition(paths, name, condition, params))
    }

    /// Remove one parameter template from a custom source.
    pub fn remove_custom_param(
        &self,
        name: &str,
        key: &str,
        condition: Option<ConditionalParams<'_>>,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::remove_custom_param(paths, name, key, condition))
    }

    /// Remove a whole conditional block from a custom source.
    pub fn remove_custom_condition(
        &self,
        name: &str,
        condition: ConditionalParams<'_>,
    ) -> Result<(), RuntimeError> {
        self.write(|paths| repo_edit::remove_custom_condition(paths, name, condition))
    }

    // ── parameter introspection (no write) ───────────────────────────────

    /// The parameter inventory of a built-in kind or a custom source.
    pub fn source_params_info(
        &self,
        kind: &str,
    ) -> Result<repo_edit::SourceParamsInfo, RuntimeError> {
        repo_edit::source_params_info(&self.paths, kind)
    }

    /// The parameters one configured source instance resolves to.
    pub fn resolved_source_params(
        &self,
        sw_id: &str,
        channel_name: &str,
        kind: &str,
    ) -> Result<repo_edit::ResolvedSourceParams, RuntimeError> {
        repo_edit::resolved_source_params(&self.paths, sw_id, channel_name, kind)
    }

    /// The built-in base type of a custom source, if it is defined.
    pub fn custom_source_base(&self, name: &str) -> Result<Option<data::SourceKind>, RuntimeError> {
        repo_edit::custom_source_base(&self.paths, name)
    }

    /// The software names that reference a custom source.
    pub fn custom_source_used_by(&self, name: &str) -> Result<Vec<String>, RuntimeError> {
        repo_edit::custom_source_used_by(&self.paths, name)
    }

    // ── checking and refreshing ──────────────────────────────────────────

    /// Check every source a filter selects and store the results.
    ///
    /// The run happens outside the database lock (checks are network-bound and
    /// long); only the final flush takes it, so other commands keep working
    /// while a check is in flight.
    pub async fn check(&self, options: CheckOptions) -> Result<CheckSummary, RuntimeError> {
        let (filters, run) = options.into_parts();
        let config = self.config();
        let items = check::collect_items(&config, &filters);
        self.run_check(&items, run).await
    }

    /// Check exactly these items.
    ///
    /// The primitive behind the per-level `check` methods; the item list decides
    /// what runs, so a handle can ask for its own instance only.
    pub async fn check_items(
        &self,
        items: &[CheckItem],
        options: CheckRunOptions,
    ) -> Result<CheckSummary, RuntimeError> {
        self.run_check(items, options).await
    }

    async fn run_check(
        &self,
        items: &[CheckItem],
        options: CheckRunOptions,
    ) -> Result<CheckSummary, RuntimeError> {
        let config = self.config();
        let run = check::perform_check(self.paths(), &config, items, options).await?;
        self.with_databases_mut(|databases| {
            databases.current.apply_updates(&run.updates)?;
            databases.current.remove_unused(&config.softwares)?;
            Ok(())
        })?;
        Ok(run.summary)
    }

    /// Acknowledge every checked version a filter selects into `local.db`.
    pub fn refresh(&self, filters: &CheckFilters) -> Result<RefreshSummary, RuntimeError> {
        let config = self.config();
        self.with_databases(|databases| {
            refresh::prune_stale_rows(&databases.current, &databases.local, &config.softwares)?;
            let mut summary = RefreshSummary::default();
            for software in &config.softwares {
                if check::is_sw_filtered(software, filters) {
                    continue;
                }
                for channel in &software.channels {
                    if check::is_item_filtered(&software.id, &channel.name, filters) {
                        continue;
                    }
                    for kind in source_kinds(software, channel) {
                        let entry = refresh::refresh_entry(
                            &databases.current,
                            &databases.local,
                            software,
                            &channel.name,
                            &kind,
                        )?;
                        summary.entries.extend(entry);
                    }
                }
            }
            Ok(summary)
        })
    }

    /// Borrow the databases for one operation.
    fn with_databases<R>(
        &self,
        operation: impl FnOnce(&Databases) -> Result<R, RuntimeError>,
    ) -> Result<R, RuntimeError> {
        let guard = self.databases_guard()?;
        operation(&guard)
    }

    /// The same, for an operation that writes.
    fn with_databases_mut<R>(
        &self,
        operation: impl FnOnce(&mut Databases) -> Result<R, RuntimeError>,
    ) -> Result<R, RuntimeError> {
        let mut guard = self.databases_guard()?;
        operation(&mut guard)
    }

    fn databases_guard(&self) -> Result<std::sync::MutexGuard<'_, Databases>, RuntimeError> {
        let databases = self.databases.as_ref().ok_or_else(|| {
            RuntimeError::RepoDirError(
                "this instance was opened read-only, so it has no databases".to_string(),
            )
        })?;
        databases
            .lock()
            .map_err(|_| RuntimeError::RepoDirError("database lock is poisoned".to_string()))
    }
}

/// The source kinds of a channel instance: what the channel declares plus the
/// software-level kinds it inherits, deduplicated, in configuration order.
fn source_kinds(software: &SoftwareData, channel: &ChannelData) -> Vec<data::SourceKind> {
    let mut seen = HashSet::new();
    channel
        .sources
        .keys()
        .chain(software.source_configs.keys())
        .filter(|kind| seen.insert((*kind).clone()))
        .cloned()
        .collect()
}

/// A single software, as a cloneable handle onto an [`Instance`].
#[derive(Clone)]
pub struct Software {
    instance: Arc<Instance>,
    data: Arc<SoftwareData>,
    revision: u64,
}

impl Software {
    fn new(instance: &Arc<Instance>, data: Arc<SoftwareData>) -> Self {
        Self {
            instance: instance.clone(),
            data,
            revision: instance.revision(),
        }
    }

    /// The software id, which every other lookup and both databases key on.
    pub fn id(&self) -> &str {
        &self.data.id
    }

    /// The display name.
    pub fn name(&self) -> &str {
        &self.data.name
    }

    /// The software's own `description`, if the entry has one.
    pub fn description(&self) -> Option<&str> {
        self.data.description.as_deref()
    }

    /// The underlying parsed configuration entry.
    ///
    /// A handle is a view, and this is what it is a view of. Rendering code
    /// that works on the parse layer directly — and the tests that build
    /// fixtures for it — can use this instead of threading the configuration
    /// around.
    pub fn data(&self) -> &SoftwareData {
        &self.data
    }

    /// The channels of this software, in `repo.toml` order.
    pub fn channels(&self) -> Vec<Channel> {
        self.data
            .channels
            .iter()
            .map(|data| Channel {
                software: self.clone(),
                data: data.clone(),
            })
            .collect()
    }

    /// One channel by name (the name is a configuration key, so exact).
    pub fn channel(&self, name: &str) -> Option<Channel> {
        self.data
            .channels
            .iter()
            .find(|channel| channel.name == name)
            .map(|data| Channel {
                software: self.clone(),
                data: data.clone(),
            })
    }

    /// The software-level source definitions, keyed by source kind.
    pub fn source_configs(&self) -> &data::SourceConfig {
        &self.data.source_configs
    }

    /// The revision of the configuration this handle was taken from.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether the instance has reloaded since this handle was taken.
    pub fn is_stale(&self) -> bool {
        self.revision != self.instance.revision()
    }

    /// The collected `show` entries of this software.
    pub fn entries(&self) -> Result<Vec<ShowEntry>, RuntimeError> {
        self.instance.with_databases(|databases| {
            show::collect_show_entries(&databases.current, &databases.local, &self.data)
        })
    }

    /// Rename and/or describe this software.
    ///
    /// The write re-resolves the software by id, so a handle to a software that
    /// has since been removed fails with "not found" rather than editing
    /// something else.
    pub fn modify(
        &self,
        new_id: Option<&str>,
        new_name: Option<&str>,
        description: Option<&str>,
    ) -> Result<(), RuntimeError> {
        self.instance
            .modify_software(self.id(), new_id, new_name, description)
    }

    /// Remove this software and everything under it.
    pub fn remove(&self) -> Result<(), RuntimeError> {
        self.instance.remove_software(self.id())
    }

    /// Add a channel and return a handle to it.
    pub fn add_channel(
        &self,
        channel_name: &str,
        description: Option<&str>,
    ) -> Result<Channel, RuntimeError> {
        self.instance
            .add_channel(self.id(), channel_name, description)
    }

    /// Move one of this software's channels.
    pub fn move_channel(
        &self,
        channel_name: &str,
        direction: MoveDirection,
    ) -> Result<(), RuntimeError> {
        self.instance
            .move_channel(self.id(), channel_name, direction)
    }

    /// Add a source at the software level, so every channel inherits it.
    pub fn add_source(&self, kind: &data::SourceKind, params: Table) -> Result<(), RuntimeError> {
        self.instance.add_source(self.id(), None, kind, params)
    }
    /// Check every channel of this software.
    pub async fn check(&self) -> Result<CheckSummary, RuntimeError> {
        self.instance
            .check(CheckOptions {
                filters: CheckFilters::for_software(self.id()),
                ..CheckOptions::default()
            })
            .await
    }

    /// Acknowledge every checked version of this software.
    pub fn refresh(&self) -> Result<RefreshSummary, RuntimeError> {
        self.instance
            .refresh(&CheckFilters::for_software(self.id()))
    }
}

/// A single channel, as a cloneable handle.
#[derive(Clone)]
pub struct Channel {
    software: Software,
    data: Arc<ChannelData>,
}

impl Channel {
    /// The channel name. Configuration keys are exact, so lookups by name are
    /// case-sensitive.
    pub fn name(&self) -> &str {
        &self.data.name
    }

    /// The channel's own `description`, if it has one. Not inherited from the
    /// software.
    pub fn description(&self) -> Option<&str> {
        self.data.description.as_deref()
    }

    /// The software this channel belongs to.
    pub fn software(&self) -> &Software {
        &self.software
    }

    /// The source instances of this channel: the kinds it declares, plus the
    /// software-level kinds it inherits.
    pub fn sources(&self) -> Vec<Source> {
        source_kinds(&self.software.data, &self.data)
            .into_iter()
            .filter_map(|kind| self.source(kind))
            .collect()
    }

    /// One source instance by kind, whether declared here or inherited.
    pub fn source(&self, kind: data::SourceKind) -> Option<Source> {
        let declared_here = self.data.sources.contains_key(&kind);
        if !declared_here && !self.software.data.source_configs.contains_key(&kind) {
            return None;
        }
        Some(Source {
            software: self.software.clone(),
            channel: self.clone(),
            kind,
        })
    }

    /// The revision of the configuration this handle was taken from.
    pub fn revision(&self) -> u64 {
        self.software.revision
    }

    /// Whether the instance has reloaded since this handle was taken.
    pub fn is_stale(&self) -> bool {
        self.software.is_stale()
    }

    /// Rename and/or describe this channel.
    pub fn modify(
        &self,
        new_name: Option<&str>,
        description: Option<&str>,
    ) -> Result<(), RuntimeError> {
        self.instance()
            .modify_channel(self.software.id(), self.name(), new_name, description)
    }

    /// Remove this channel.
    pub fn remove(&self) -> Result<(), RuntimeError> {
        self.instance()
            .remove_channel(self.software.id(), self.name())
    }

    /// Add a channel-level source.
    ///
    /// Overriding an inherited kind this way is how a channel customises a
    /// software-level definition.
    pub fn add_source(&self, kind: &data::SourceKind, params: Table) -> Result<(), RuntimeError> {
        self.instance()
            .add_source(self.software.id(), Some(self.name()), kind, params)
    }

    /// Replace every parameter of a channel-level source.
    pub fn set_source_params(
        &self,
        kind: &data::SourceKind,
        params: Table,
    ) -> Result<(), RuntimeError> {
        self.instance()
            .set_source_params(self.software.id(), Some(self.name()), kind, params)
    }

    /// Remove a source declared on this channel.
    pub fn remove_source(&self, kind: &data::SourceKind) -> Result<(), RuntimeError> {
        self.instance()
            .remove_source(self.software.id(), Some(self.name()), kind)
    }

    /// Replace every download entry of a channel-level source.
    pub fn set_download_entries(
        &self,
        kind: &data::SourceKind,
        entries: &[DownloadEntryOptions],
    ) -> Result<(), RuntimeError> {
        self.instance()
            .set_download_entries(self.software.id(), self.name(), kind, entries)
    }

    /// Check every source of this channel.
    pub async fn check(&self) -> Result<CheckSummary, RuntimeError> {
        self.instance()
            .check(CheckOptions {
                filters: CheckFilters::for_channel(self.software.id(), self.name()),
                ..CheckOptions::default()
            })
            .await
    }

    /// Acknowledge every checked version of this channel.
    pub fn refresh(&self) -> Result<RefreshSummary, RuntimeError> {
        self.instance()
            .refresh(&CheckFilters::for_channel(self.software.id(), self.name()))
    }

    fn instance(&self) -> &Arc<Instance> {
        &self.software.instance
    }
}

/// One source instance: a (channel, source kind) pair.
///
/// A kind the channel does not declare itself is *inherited* from the
/// software-level definition; it is still a distinct instance per channel,
/// which is what the database rows and the `show` output key on.
#[derive(Clone)]
pub struct Source {
    software: Software,
    channel: Channel,
    kind: data::SourceKind,
}

impl Source {
    /// The source kind as written in the configuration: the custom-source name
    /// when the instance comes from a `[[sources]]` definition.
    pub fn kind(&self) -> &data::SourceKind {
        &self.kind
    }

    /// The channel the instance is checked and stored under.
    pub fn channel_name(&self) -> &str {
        &self.channel.data.name
    }

    /// The software this instance belongs to.
    pub fn software(&self) -> &Software {
        &self.software
    }

    /// The channel this instance belongs to.
    pub fn channel(&self) -> &Channel {
        &self.channel
    }

    /// Whether this instance comes from the software-level definition rather
    /// than one written on the channel.
    pub fn is_inherited(&self) -> bool {
        !self.channel.data.sources.contains_key(&self.kind)
    }

    /// The `description` of the definition that provides this instance.
    ///
    /// `description` labels the definition it is written on and is not
    /// inherited across levels, matching `doc/config-file.md`.
    pub fn description(&self) -> Option<&str> {
        let params = if self.is_inherited() {
            self.software.data.source_configs.get(&self.kind)
        } else {
            self.channel.data.sources.get(&self.kind)
        };
        params
            .and_then(|params| params.get("description"))
            .and_then(|value| value.as_str())
            .filter(|description| !description.is_empty())
    }

    /// The parameters this instance resolves to, after merging the repo,
    /// software, channel and custom-source layers.
    pub fn params(&self) -> Result<data::TOMLTable, RuntimeError> {
        let config = self.software.instance.config();
        let empty = data::SourceConfig::new();
        let channel_sources = if self.is_inherited() {
            &empty
        } else {
            &self.channel.data.sources
        };
        let resolved = data::resolve_sources(
            channel_sources,
            &self.software.data.source_configs,
            &config.custom_sources,
            &config.default_config,
        )?;
        let resolved_kind = data::resolve_kind(&self.kind, &config.custom_sources)?;
        Ok(resolved.get(&resolved_kind).cloned().unwrap_or_default())
    }

    /// The stored version information of this instance.
    pub fn info(&self) -> Result<SourceInfo, RuntimeError> {
        self.software.instance.with_databases(|databases| {
            db_query::fetch_source_info(
                &databases.current,
                &databases.local,
                &self.software.data,
                &self.channel.data.name,
                &self.kind,
            )
        })
    }

    /// The revision of the configuration this handle was taken from.
    pub fn revision(&self) -> u64 {
        self.software.revision
    }

    /// Whether the instance has reloaded since this handle was taken.
    pub fn is_stale(&self) -> bool {
        self.software.is_stale()
    }

    /// Replace the parameters of this instance.
    ///
    /// An inherited instance (the channel does not declare the kind) gets a
    /// channel-level definition written, which is what "edit it here" means;
    /// a declared one has its parameters replaced.
    pub fn set_params(&self, params: Table) -> Result<(), RuntimeError> {
        if self.is_inherited() {
            self.instance().add_source(
                self.software.id(),
                Some(self.channel_name()),
                &self.kind,
                params,
            )
        } else {
            self.instance().set_source_params(
                self.software.id(),
                Some(self.channel_name()),
                &self.kind,
                params,
            )
        }
    }

    /// Set one parameter of this instance.
    ///
    /// Fails for an inherited instance: creating a channel-level override is
    /// [`Source::set_params`]'s decision to make, not a side effect of setting
    /// a single key.
    pub fn set_param(&self, kv: &str, value_type: ValueType) -> Result<(), RuntimeError> {
        if self.is_inherited() {
            return Err(self.inherited_error());
        }
        self.instance().set_source_param(
            self.software.id(),
            Some(self.channel_name()),
            &self.kind,
            kv,
            value_type,
        )
    }

    /// Remove one parameter from this instance.
    pub fn unset_param(&self, key: &str) -> Result<(), RuntimeError> {
        if self.is_inherited() {
            return Err(self.inherited_error());
        }
        self.instance().unset_source_param(
            self.software.id(),
            Some(self.channel_name()),
            &self.kind,
            key,
        )
    }

    /// Remove this instance from the channel.
    pub fn remove(&self) -> Result<(), RuntimeError> {
        if self.is_inherited() {
            return Err(self.inherited_error());
        }
        self.instance()
            .remove_source(self.software.id(), Some(self.channel_name()), &self.kind)
    }

    /// Replace every download entry of this instance.
    pub fn set_download_entries(
        &self,
        entries: &[DownloadEntryOptions],
    ) -> Result<(), RuntimeError> {
        self.instance().set_download_entries(
            self.software.id(),
            self.channel_name(),
            &self.kind,
            entries,
        )
    }

    /// The check item this instance names.
    pub fn item(&self) -> CheckItem {
        CheckItem {
            sw_id: self.software.id().to_string(),
            sw_name: self.software.name().to_string(),
            channel_name: self.channel_name().to_string(),
            source_kind: self.kind.clone(),
        }
    }

    /// Check exactly this instance.
    ///
    /// Narrower than [`Channel::check`], which runs every source of the channel:
    /// the item list decides what runs, so no filter syntax is needed for it.
    pub async fn check(&self) -> Result<CheckSummary, RuntimeError> {
        self.instance()
            .check_items(&[self.item()], CheckRunOptions::default())
            .await
    }

    /// Acknowledge this instance's checked version.
    ///
    /// Returns `None` when the instance was never checked: there is no baseline
    /// to acknowledge.
    pub fn refresh(&self) -> Result<Option<RefreshEntry>, RuntimeError> {
        self.instance().with_databases(|databases| {
            refresh::refresh_entry(
                &databases.current,
                &databases.local,
                &self.software.data,
                self.channel_name(),
                &self.kind,
            )
        })
    }

    fn instance(&self) -> &Arc<Instance> {
        &self.software.instance
    }

    fn inherited_error(&self) -> RuntimeError {
        RuntimeError::RepoDirError(format!(
            "source '{}' is inherited from the software level; edit it there, \
             or write a channel-level definition with `set_params`",
            self.kind
        ))
    }
}

// Handles carry an `Arc<Instance>` and shared configuration data, none of which
// is useful in a log line; these print the identity instead.
impl std::fmt::Debug for Instance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Instance")
            .field("data_dir", &self.paths.data_dir())
            .field("revision", &self.revision())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Software {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Software")
            .field("id", &self.data.id)
            .field("name", &self.data.name)
            .field("revision", &self.revision)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Channel")
            .field("software", &self.software.data.id)
            .field("name", &self.data.name)
            .field("revision", &self.revision())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Source")
            .field("software", &self.software.data.id)
            .field("channel", &self.channel.data.name)
            .field("kind", &self.kind)
            .field("inherited", &self.is_inherited())
            .field("revision", &self.revision())
            .finish_non_exhaustive()
    }
}

/// The error for an entry that a write reported as created but that the
/// reloaded configuration does not contain. Reaching this means an edit and its
/// own validation disagree, which is a bug rather than a user error.
fn vanished(kind: &str, name: &str) -> RuntimeError {
    RuntimeError::RepoDirError(format!(
        "internal error: {kind} '{name}' is missing after it was written"
    ))
}

/// The error for a data directory without `repo.toml`.
fn not_found(paths: &RepoPaths) -> RuntimeError {
    RuntimeError::RepoDirError(format!(
        "repo.toml not found in '{}'",
        paths.data_dir().display()
    ))
}

/// Read and parse `repo.toml` from the data directory.
fn read_config(paths: &RepoPaths) -> Result<Repository, RuntimeError> {
    let content = std::fs::read_to_string(paths.repo_file_path())?;
    crate::parse_config(&content)
}
