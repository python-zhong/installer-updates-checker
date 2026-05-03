use std::collections::HashSet;

use async_trait::async_trait;

use crate::actions::Action;
use crate::common::RuntimeError;
use crate::repo::resolve_sources;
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

        // Build valid (id, channel, source) set from resolved source kinds.
        let mut valid: HashSet<(String, String, String)> = HashSet::new();
        for sw in &config.softwares {
            for ch in &sw.channels {
                let resolved = resolve_sources(
                    &ch.sources,
                    &sw.source_configs,
                    &config.costom_sources,
                    &config.default_config,
                )?;
                for sk in resolved.keys() {
                    valid.insert((sw.id.clone(), ch.name.clone(), sk.to_string()));
                }
            }
        }
        local_db.remove_unused(&valid)?;
        current_db.remove_unused(&valid)?;

        // Move entries from current.db to local.db using resolved source kinds.
        for sw in &config.softwares {
            for ch in &sw.channels {
                let resolved = resolve_sources(
                    &ch.sources,
                    &sw.source_configs,
                    &config.costom_sources,
                    &config.default_config,
                )?;
                for sk in resolved.keys() {
                    if let Some(info) = current_db.fetch_info(sw, ch, sk)? {
                        local_db.update_info(sw, ch, sk, &info.version_info, &info.last_check)?;
                    }
                }
            }
        }

        Ok(())
    }
}
