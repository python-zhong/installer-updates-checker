use instckr_core::{RuntimeError, SourceKind};

#[test]
fn retryable_transient_error() {
    let err = RuntimeError::TransientError(SourceKind::GitHubRelease, "timeout".into());
    assert!(err.is_retryable());
}

#[test]
fn non_retryable_io_error() {
    let err = RuntimeError::IO(std::io::Error::new(std::io::ErrorKind::NotFound, "missing"));
    assert!(!err.is_retryable());
}

#[test]
fn non_retryable_source_exists() {
    let err = RuntimeError::SourceExists("dup".into());
    assert!(!err.is_retryable());
}

#[test]
fn non_retryable_invalid_version() {
    let err = RuntimeError::InvalidVersionType("bad".into());
    assert!(!err.is_retryable());
}

#[test]
fn non_retryable_check_failed() {
    let err = RuntimeError::CheckFailed(2);
    assert!(!err.is_retryable());
}
