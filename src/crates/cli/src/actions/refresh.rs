use std::collections::HashSet;

use anstream::println;
use async_trait::async_trait;
use colored::Colorize;

use crate::actions::Action;
use crate::actions::filters;
use instckr_core::Runtime;
use instckr_core::RuntimeError;

/// The "refresh" subcommand: copies entries from `current.db` into `local.db`.
pub struct Refresh {
    quiet: bool,
    exclude_ids: Option<String>,
    include_ids: Option<String>,
}

impl Default for Refresh {
    fn default() -> Self {
        Self::new(false, None, None)
    }
}

impl Refresh {
    pub fn new(quiet: bool, exclude_ids: Option<String>, include_ids: Option<String>) -> Self {
        Self {
            quiet,
            exclude_ids,
            include_ids,
        }
    }

    /// Software-level filter: only matches plain sw_id tokens (no channel suffix).
    /// Delegates to `instckr_core::check` — this used to be a private copy.
    fn is_sw_filtered(&self, sw: &instckr_core::Software) -> bool {
        instckr_core::check::is_sw_filtered(sw, &self.filters())
    }

    /// Item-level filter: checks both `sw_id` and `sw_id:channel_name` tokens.
    fn is_item_filtered(&self, sw_id: &str, channel_name: &str) -> bool {
        instckr_core::check::is_item_filtered(sw_id, channel_name, &self.filters())
    }

    fn filters(&self) -> instckr_core::check::CheckFilters {
        instckr_core::check::CheckFilters {
            exclude_ids: self.exclude_ids.clone(),
            include_ids: self.include_ids.clone(),
        }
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

        // Warn if any --include-ids / --exclude-ids don't match
        if let Some(ref include) = self.include_ids {
            filters::warn_unmatched(include, "include-id", &config.softwares);
        }
        if let Some(ref exclude) = self.exclude_ids {
            filters::warn_unmatched(exclude, "exclude-id", &config.softwares);
        }

        let mut count = 0u32;

        // Acknowledge every checked entry as the new baseline. This is
        // deliberately not gated on `is_update_available`: a version that moved
        // backwards (withdrawn release, wrong channel) must still be able to
        // correct `local.db`, otherwise `list` reports a phantom update forever.
        for sw in &config.softwares {
            if self.is_sw_filtered(sw) {
                continue;
            }

            for ch in &sw.channels {
                if self.is_item_filtered(&sw.id, &ch.name) {
                    continue;
                }

                let mut seen = HashSet::new();
                for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                    if !seen.insert(sk) {
                        continue;
                    }

                    let (current_version, last_check, _, download_urls, _) =
                        instckr_core::db_query::fetch_source_info(
                            &current_db,
                            &local_db,
                            sw,
                            &ch.name,
                            sk,
                        )?;

                    // Nothing was ever checked for this entry, so there is no
                    // baseline to acknowledge.
                    let Some(ref v) = current_version else {
                        continue;
                    };

                    let ch_obj = instckr_core::Channel {
                        name: ch.name.clone(),
                        description: None,
                        sources: Default::default(),
                    };
                    local_db.update_info(
                        sw,
                        &ch_obj,
                        sk,
                        v,
                        last_check.as_deref().unwrap_or(""),
                        download_urls.as_deref(),
                    )?;
                    count += 1;
                    if !self.quiet {
                        println!(
                            "{} {} {} - {}",
                            "Refreshed".green().bold(),
                            sw.name.bold(),
                            format!("({})", ch.name).dimmed(),
                            v.magenta(),
                        );
                    }
                }
            }
        }

        if !self.quiet {
            println!("{} {} entries refreshed", "Done".green().bold(), count);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use instckr_core::SourceKind;

    const CONFIG: &str = r#"
[[softwares]]
id = "test.app"
name = "Test App"

[[softwares.channels]]
name = "stable"

[softwares.channels.sources.github-release]
repo = "owner/repo"
"#;

    /// Seed `current.db` (and optionally `local.db`) for one entry, run `refresh`
    /// and report what `local.db` holds afterwards. No network is involved:
    /// `refresh` only reads the databases.
    async fn refresh_and_read_local(
        current_version: Option<&str>,
        local_version: Option<&str>,
    ) -> (Option<String>, Option<String>) {
        let tag = format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(format!("instckr-refresh-test-{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        let runtime = Runtime::new(Some(dir.clone()));
        runtime.create_data_dir().unwrap();
        std::fs::write(runtime.repo_file_path(), CONFIG).unwrap();

        let config = runtime.load_config().await.unwrap();
        let sw = &config.softwares[0];
        let ch = &sw.channels[0];
        let sk = SourceKind::GitHubRelease;

        let current_db = runtime.load_database("current.db").unwrap();
        if let Some(version) = current_version {
            current_db
                .update_info(
                    sw,
                    ch,
                    &sk,
                    version,
                    "2024-01-01 00:00:00",
                    Some("https://example.com/app.exe"),
                )
                .unwrap();
        }
        let local_db = runtime.load_database("local.db").unwrap();
        if let Some(version) = local_version {
            local_db
                .update_info(sw, ch, &sk, version, "2023-01-01 00:00:00", None)
                .unwrap();
        }

        Refresh::new(true, None, None)
            .invoke(&runtime)
            .await
            .expect("refresh succeeds");

        let info = local_db.fetch_info(sw, ch, &sk).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        (
            info.as_ref().map(|i| i.version_info.clone()),
            info.and_then(|i| i.download_urls),
        )
    }

    #[tokio::test]
    async fn accepts_downgrade_and_keeps_download_urls() {
        let (version, urls) = refresh_and_read_local(Some("1.0.0"), Some("2.0.0")).await;
        assert_eq!(
            version.as_deref(),
            Some("1.0.0"),
            "a version that moved backwards must still update the baseline"
        );
        assert_eq!(urls.as_deref(), Some("https://example.com/app.exe"));
    }

    #[tokio::test]
    async fn accepts_equal_version() {
        let (version, urls) = refresh_and_read_local(Some("1.0.0"), Some("1.0.0")).await;
        assert_eq!(version.as_deref(), Some("1.0.0"));
        assert_eq!(urls.as_deref(), Some("https://example.com/app.exe"));
    }

    #[tokio::test]
    async fn skips_entries_without_a_current_version() {
        let (version, urls) = refresh_and_read_local(None, Some("1.0.0")).await;
        assert_eq!(
            version.as_deref(),
            Some("1.0.0"),
            "an unchecked entry must not be touched"
        );
        assert_eq!(urls, None);
    }
}
