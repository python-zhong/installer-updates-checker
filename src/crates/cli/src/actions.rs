pub mod check;
pub mod filters;
pub mod init;
pub mod list;
pub mod refresh;
pub mod repo;
pub mod show;
pub mod validate;

use async_trait::async_trait;

use instckr_core::Runtime;
use instckr_core::RuntimeError;

/// A subcommand that can be invoked against the runtime.
#[async_trait]
pub trait Action {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError>;
}
