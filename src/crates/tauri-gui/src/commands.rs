pub mod check;
pub mod config;
pub mod fetch;
pub mod list;
pub mod menu;
pub mod refresh;
pub mod repo_edit;
pub mod source_schema;

pub use constants::MISSING_REPO_BRAND;

use serde::Serialize;

/// Codes the frontend must be able to recognise.
pub mod constants {
    /// Prefix on the error string returned when there is no open repository.
    ///
    /// The frontend previously recognised this case by matching OS text
    /// (`"No such file"`, `"os error 2"`, `"NotFound"`), which differs per
    /// platform, locale and Rust version, and which silently swallowed any
    /// unrelated failure containing those words. This token is ours, stable,
    /// and meaningless to the OS. Mirrored by `isMissingRepo` in
    /// `src/tauri-gui-frontend/utils/errors.ts`.
    pub const MISSING_REPO_BRAND: &str = "instckr:missing-repo";
}

/// Structured error for the commands that need the frontend to react
/// differently instead of merely displaying a message.
///
/// `InvokeError` is a `serde_json::Value` (`tauri::ipc`) and any `Serialize`
/// error type reaches JS as an object, so `invoke` rejects with
/// `{ "kind": "validation", "issues": "..." }` and the caller tests a field
/// rather than matching message text.
///
/// Only two commands use it, each for one distinguishable outcome:
/// `validate_config` → [`CommandError::Validation`] and `set_data_dir` →
/// [`CommandError::Locked`]. Every other command still returns a plain `String`
/// error, so the frontend helpers accept strings too.
///
/// The JSON shape is mirrored by `isValidationError` / `isLocked` in
/// `src/tauri-gui-frontend/utils/errors.ts`; keep the two in sync.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CommandError {
    /// `repo.toml` does not exist, or no data directory has been opened yet.
    ///
    /// Kept for completeness: the string-returning commands signal this case
    /// with [`MISSING_REPO_BRAND`] instead, because their signatures stay
    /// `Result<_, String>` and changing ~25 of them bought nothing.
    MissingRepo,
    /// Any other failure, carried verbatim from the lower layers.
    Message { message: String },
    /// The document parses but is semantically wrong. `issues` is already
    /// human-readable and pre-joined, so the caller can display it directly.
    Validation { issues: String },
    /// Another process holds `repo.lock` for this data directory. `message` is
    /// the user-facing explanation (it names the PID and the recovery step).
    Locked { message: String },
}

impl From<String> for CommandError {
    /// Bridge for the `?` sites whose source error is a plain string (I/O
    /// failures, TOML parse errors, messages from the core crate). Only the
    /// "no repository" case needs its own variant; everything else keeps its
    /// message.
    fn from(message: String) -> Self {
        CommandError::Message { message }
    }
}

impl From<&str> for CommandError {
    /// Several commands reject with a `&'static str` literal ("cannot move
    /// further", "index out of bounds"); without this the `.into()` at those
    /// sites does not resolve and the crate fails to compile.
    fn from(message: &str) -> Self {
        CommandError::Message {
            message: message.to_string(),
        }
    }
}

impl From<CommandError> for String {
    /// For the few call sites that still build a plain-string error.
    fn from(e: CommandError) -> Self {
        match e {
            CommandError::MissingRepo => "no repository is open".to_string(),
            CommandError::Message { message } => message,
            CommandError::Validation { issues } => issues,
            CommandError::Locked { message } => message,
        }
    }
}
