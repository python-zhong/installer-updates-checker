pub mod check;
pub mod filters;
pub mod init;
pub mod list;
pub mod refresh;
pub mod repo;
pub mod show;
pub mod validate;

use async_trait::async_trait;

use std::sync::Arc;

use instckr_core::RuntimeError;
use instckr_core::instance::Instance;

/// A subcommand that can be invoked against an open repository.
///
/// The instance is shared by `Arc`: handles borrow it for their whole life, so
/// an action needs a strong reference rather than a plain `&Instance`.
#[async_trait]
pub trait Action {
    async fn invoke(&self, instance: &Arc<Instance>) -> Result<(), RuntimeError>;
}
