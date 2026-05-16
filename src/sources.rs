/// Browser User-Agent used by non-GitHub HTTP sources to avoid server rejection.
pub const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

/// Fallback User-Agent used when no-browser-ua is set.
pub const APP_UA: &str = "instckr/0.0.1";

pub mod external_command;
pub mod fixed_link;
pub mod github;
pub mod json;
pub mod sourceforge;
pub mod web_page;
pub mod winget;

use async_trait::async_trait;

use crate::common::RuntimeError;
use crate::repo::{SourceConfig, SourceKind, TOMLTable};
use crate::runtime::Runtime;

/// A version source that can be checked for the latest available version.
#[async_trait]
pub trait Source: Send + Sync {
    /// Create a new source from a raw configuration table.
    fn new(config: &TOMLTable) -> Result<Self, RuntimeError>
    where
        Self: Sized;
    /// Check the source for the latest version and return it as a string.
    async fn check(&self, runtime: &Runtime) -> Result<String, RuntimeError>;
}

/// Create a `Source` instance from a `SourceKind` and its resolved configuration.
pub fn dispatch_source(
    kind: &SourceKind,
    config: &SourceConfig,
) -> Result<Box<dyn Source>, RuntimeError> {
    let default_params = TOMLTable::new();
    let params = config.get(kind).unwrap_or(&default_params);
    match kind {
        SourceKind::GitHubRelease => Ok(Box::new(github::GitHubRelease::new(params)?)),
        SourceKind::GitHubTag => Ok(Box::new(github::GitHubTag::new(params)?)),
        SourceKind::GitHubRepoArchive => Ok(Box::new(github::GitHubRepoArchive::new(params)?)),
        SourceKind::WebPageTag => Ok(Box::new(web_page::WebPageTag::new(params)?)),
        SourceKind::WebPageText => Ok(Box::new(web_page::WebPageText::new(params)?)),
        SourceKind::FixedLink => Ok(Box::new(fixed_link::FixedLink::new(params)?)),
        SourceKind::ExternalCommand => {
            Ok(Box::new(external_command::ExternalCommand::new(params)?))
        }
        SourceKind::Json => Ok(Box::new(json::Json::new(params)?)),
        SourceKind::WinGet => Ok(Box::new(winget::WinGet::new(params)?)),
        SourceKind::SourceForgeRelease => {
            Ok(Box::new(sourceforge::SourceForgeRelease::new(params)?))
        }
        _ => Err(RuntimeError::SourceError(
            kind.clone(),
            format!("unsupported source type: {kind}"),
        )),
    }
}
