use crate::repo::SourceKind;
use thiserror::Error;

/// Errors that can occur at runtime across all subsystems.
#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("I/O error: {0}")]
    IO(#[from] std::io::Error),
    #[error("repo directory error: {0}")]
    RepoDirError(String),
    #[error("failed to parse config: {0}")]
    TOMLParse(#[from] toml::de::Error),
    #[error("incorrect config: unknown source: {0}")]
    UnknownSource(String),
    #[error("incorrect config: unknown condition: {0}")]
    UnknownCondition(String),
    #[error("incorrect config: recursive base: {0}")]
    RecursiveBase(String),
    #[error("incorrect config: source already exists: {0}")]
    SourceExists(String),
    #[error("error operating database: {0}")]
    DatabaseError(#[from] rusqlite::Error),
    #[error("error when checking source {0}: {1}")]
    SourceError(SourceKind, String),
}

/// An uninhabitable type, used as the error type for infallible conversions.
#[derive(Debug)]
pub enum Void {}
