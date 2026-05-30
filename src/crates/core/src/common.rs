use crate::repo::SourceKind;
use thiserror::Error;

/// Errors that can occur at runtime across all subsystems.
#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("I/O error: {0}")]
    IO(#[from] std::io::Error),
    #[error("repo directory error: {0}")]
    RepoDirError(String),
    #[error("config parsing error: {0}")]
    TOMLParse(#[from] toml::de::Error),
    #[error("invalid value: {0}")]
    InvalidValue(String),
    #[error("invalid config: {0}")]
    InvalidConfig(String),
    #[error("incorrect config: unknown source: {0}")]
    UnknownSource(String),
    #[error("incorrect config: unknown condition: {0}")]
    UnknownCondition(String),
    #[error("incorrect config: recursive base: {0}")]
    RecursiveBase(String),
    #[error("incorrect config: source already exists: {0}")]
    SourceExists(String),
    #[error("database error: {0}")]
    DatabaseError(#[from] rusqlite::Error),
    #[error("source error ({0}): {1}")]
    SourceError(SourceKind, String),
    #[error("network error ({0}): {1}")]
    TransientError(SourceKind, String),
    #[error("{0} check(s) failed")]
    CheckFailed(u32),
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
