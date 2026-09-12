extern crate self as instckr_core;

pub mod check;
pub mod common;
pub mod config;
pub mod database;
pub mod db_query;
pub mod list;
pub use db_query::is_update_available;
pub mod params;
pub mod repo;
pub mod runtime;
pub mod show;
pub mod sources;
pub mod validate;
pub mod version;

pub use common::{RuntimeError, Void};
pub use config::parse_config;
pub use database::{LastCheckInfo, SoftwareInfoDB};
pub use params::{Param, ParamHint, ParamType};
pub use repo::{
    ArgDef, Channel, ConditionalParam, CustomSource, DownloadEntry, DownloadEntryConfig,
    DownloadEntrySource, ParamCondition, Repository, Software, SourceConfig, SourceKind, TOMLTable,
    format_download_urls, resolve_kind, resolve_sources,
};
pub use runtime::{RepoLock, Runtime};
pub use sources::{
    ALL_BUILTIN_KINDS, APP_UA, BROWSER_UA, CheckResult, Source, dispatch_source,
    known_param_names_for, param_hints_for, param_type, required_param_names_for,
    source_description_for,
};
pub use version::{
    TYPE_DATE, TYPE_DATETIME, TYPE_DOTTED, TYPE_TEXT, all_same_type, compare_dotted_semantic,
    default_version_type, is_greater, pick_latest, validate_version,
};
