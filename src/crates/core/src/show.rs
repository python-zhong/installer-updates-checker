use std::collections::HashSet;

use crate::common::RuntimeError;
use crate::database::SoftwareInfoDB;
use crate::db_query::fetch_source_info;
use crate::repo::Software;

/// A single source entry in the show output.
#[derive(Debug, Clone)]
pub struct ShowEntry {
    pub channel_name: String,
    pub source_name: String,
    pub version_info: Option<String>,
    pub last_check: Option<String>,
    pub local_version: Option<String>,
    pub download_urls: Option<String>,
    pub version_type: String,
}

/// Collect all source entries for a given software.
pub fn collect_show_entries(
    current_db: &SoftwareInfoDB,
    local_db: &SoftwareInfoDB,
    sw: &Software,
) -> Result<Vec<ShowEntry>, RuntimeError> {
    let mut entries = Vec::new();
    for ch in &sw.channels {
        let mut seen = HashSet::new();
        for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
            if !seen.insert(sk) {
                continue;
            }
            let (version_info, last_check, local_version, download_urls, version_type) =
                fetch_source_info(current_db, local_db, sw, &ch.name, sk)?;
            entries.push(ShowEntry {
                channel_name: ch.name.clone(),
                source_name: sk.to_string(),
                version_info,
                last_check,
                local_version,
                download_urls,
                version_type,
            });
        }
    }
    Ok(entries)
}
