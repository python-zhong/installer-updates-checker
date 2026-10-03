//! The error type shared by every subsystem.
//!
//! Frontends decide how to present an error; this module only classifies it.
//! The distinction that matters most is
//! [`RuntimeError::is_retryable`]: a [`RuntimeError::TransientError`] is a
//! network failure worth another attempt, everything else is permanent until the
//! configuration or the environment changes.

use crate::data::SourceKind;
use thiserror::Error;

/// Errors that can occur in any subsystem.
#[derive(Debug, Error)]
pub enum RuntimeError {
    /// Reading or writing a file failed.
    #[error("I/O error: {0}")]
    IO(#[from] std::io::Error),
    /// The instance directory is not usable: `repo.toml` is missing, a path that
    /// should be a directory is a file, the lock is held by another process, or a
    /// lookup by id found nothing.
    #[error("repo directory error: {0}")]
    RepoDirError(String),
    /// `repo.toml` is not valid TOML, or its shape does not match the schema.
    #[error("config parsing error: {0}")]
    TOMLParse(#[from] toml::de::Error),
    /// A value submitted by a user (a parameter, a version type, a filter token)
    /// could not be interpreted.
    #[error("invalid value: {0}")]
    InvalidValue(String),
    /// The configuration is well-formed TOML but does not make sense: a missing
    /// required parameter, a version type a source cannot satisfy, an empty
    /// `[[softwares]]`.
    #[error("invalid config: {0}")]
    InvalidConfig(String),
    /// A source kind referenced by a software or channel is not defined.
    #[error("incorrect config: unknown source: {0}")]
    UnknownSource(String),
    /// A `condition` names a conditional-parameter block that does not exist.
    #[error("incorrect config: unknown condition: {0}")]
    UnknownCondition(String),
    /// A custom source's `base` chain loops back on itself.
    #[error("incorrect config: recursive base: {0}")]
    RecursiveBase(String),
    /// A software, channel or custom source with this name already exists.
    #[error("incorrect config: source already exists: {0}")]
    SourceExists(String),
    /// A database query failed.
    #[error("database error: {0}")]
    DatabaseError(#[from] rusqlite::Error),
    /// A source could not produce a version: the remote answered, but not with
    /// something this source can use (missing release, unreachable page,
    /// version-regex did not match, or the reported version contradicts the
    /// configured `version-type`).
    #[error("source error ({0}): {1}")]
    SourceError(SourceKind, String),
    /// A network or server failure that is worth retrying. Only this variant
    /// makes [`RuntimeError::is_retryable`] return `true`.
    #[error("network error ({0}): {1}")]
    TransientError(SourceKind, String),
    /// A check run finished with failures; the payload is how many items failed.
    /// Frontends print their own summary instead of this message.
    #[error("{0} check(s) failed")]
    CheckFailed(u32),
    /// A spawned check panicked, so its result is missing.
    #[error("check task panicked: {0}")]
    TaskPanicked(String),
}

/// An uninhabitable type, used as the error type for infallible conversions.
#[derive(Debug)]
pub enum Void {}

impl RuntimeError {
    /// Whether the error is a transient network failure worth retrying.
    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::TransientError(..))
    }
}

impl From<Void> for RuntimeError {
    fn from(v: Void) -> Self {
        match v {}
    }
}
