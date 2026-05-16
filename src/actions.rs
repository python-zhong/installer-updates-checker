pub mod check;
pub mod init;
pub mod list;
pub mod refresh;
pub mod repo;
pub mod show;

use async_trait::async_trait;

use crate::common::RuntimeError;
use crate::runtime::Runtime;

/// A subcommand that can be invoked against the runtime.
#[async_trait]
pub trait Action {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError>;
}
