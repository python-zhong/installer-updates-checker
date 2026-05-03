use std::collections::HashSet;

use async_trait::async_trait;

use crate::actions::Action;
use crate::common::RuntimeError;
use crate::runtime::Runtime;

/// The "refresh" subcommand: copies entries from `current.db` into `local.db`.
pub struct Refresh;

impl Default for Refresh {
    fn default() -> Self {
        Self::new()
    }
}

impl Refresh {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Action for Refresh {
    async fn invoke(&self, runtime: &Runtime) -> Result<(), RuntimeError> {
        let config = runtime.load_config().await?;

        let local_db = runtime.load_database("local.db")?;
        local_db.create_tables()?;

        let current_db = runtime.load_database("current.db")?;
        current_db.create_tables()?;

        // Remove entries that no longer exist in config
        local_db.remove_unused(&config.softwares)?;
        current_db.remove_unused(&config.softwares)?;

        // Move entries from current.db to local.db
        for sw in &config.softwares {
            for ch in &sw.channels {
                let mut seen = HashSet::new();
                for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                    if !seen.insert(sk) {
                        continue;
                    }
                    if let Some(info) = current_db.fetch_info(sw, ch, sk)? {
                        local_db.update_info(sw, ch, sk, &info.version_info, &info.last_check)?;
                    }
                }
            }
        }

        Ok(())
    }
}
