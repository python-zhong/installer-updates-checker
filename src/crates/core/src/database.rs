//! The two SQLite databases: `current.db` (what a check found) and `local.db`
//! (what the user has acknowledged).
//!
//! Both are the same schema and the same code. Writes go through
//! [`SoftwareInfoDB::update_info`] for a single row or
//! [`SoftwareInfoDB::apply_updates`] for a whole run, the latter inside one
//! transaction. The database file is created on first use, so a frontend can open
//! a fresh instance directory without preparing anything.

use std::path::PathBuf;
use std::sync::Arc;

use rusqlite::Connection;

use crate::common::RuntimeError;
use crate::data::{Channel, Software, SourceKind};

/// A stored version check result retrieved from the database.
#[derive(Debug, Clone)]
pub struct LastCheckInfo {
    /// The version the source reported.
    pub version_info: String,
    /// When the check ran, as a local timestamp string.
    pub last_check: String,
    /// The download URLs resolved for that version, as JSON, when the source
    /// provides any.
    pub download_urls: Option<String>,
}

/// A pending write for one (software, channel, source) row.
///
/// Produced while a check runs and applied in one transaction by
/// [`SoftwareInfoDB::apply_updates`], so an interrupted run cannot leave
/// `current.db` holding only part of the results.
#[derive(Debug, Clone)]
pub struct VersionUpdate {
    /// The software id this row belongs to.
    pub sw_id: String,
    /// The software's display name at the time of the check. The row is keyed by
    /// id, so this is informational; it is written with the row and not read back
    /// by [`SoftwareInfoDB::fetch_info`].
    pub sw_name: String,
    /// The channel the instance was checked under.
    pub channel: String,
    /// The configured source kind (the custom-source name, when applicable).
    pub source: SourceKind,
    /// The version to store.
    pub version_info: String,
    /// When the check ran, as a local timestamp string.
    pub last_check: String,
    /// The download URLs to store, as JSON.
    pub download_urls: Option<String>,
}

/// A SQLite-backed database for persisting version check results.
pub struct SoftwareInfoDB {
    conn: Connection,
}

impl SoftwareInfoDB {
    /// Open or create a database at the given path.
    pub fn new(path: PathBuf) -> Result<Self, RuntimeError> {
        Ok(Self {
            conn: Connection::open(path)?,
        })
    }

    /// Create the softwares table if it does not already exist.
    pub fn create_tables(&self) -> Result<(), RuntimeError> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS softwares (
                name TEXT,
                id TEXT,
                channel TEXT,
                source TEXT,
                version_info TEXT,
                last_check TEXT,
                download_urls TEXT,
                UNIQUE(id, channel, source)
            );",
        )?;
        Ok(())
    }

    /// Remove database rows for software/channel/source combinations that no
    /// longer exist in config.
    ///
    /// Takes the parsed configuration in the shape `Repository` holds it
    /// (`Vec<Arc<Software>>`), so callers can pass it straight through.
    pub fn remove_unused(&self, softwares: &[Arc<Software>]) -> Result<(), RuntimeError> {
        use std::collections::HashSet;

        let mut valid: HashSet<(String, String, String)> = HashSet::new();
        for sw in softwares {
            for ch in &sw.channels {
                for sk in ch.sources.keys().chain(sw.source_configs.keys()) {
                    valid.insert((sw.id.clone(), ch.name.clone(), sk.to_string()));
                }
            }
        }

        let existing: Vec<(String, String, String)> = {
            let mut stmt = self
                .conn
                .prepare("SELECT id, channel, source FROM softwares")?;
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<Result<Vec<_>, _>>()?
        };

        for (id, channel, source) in existing {
            let key = (id, channel, source);
            if !valid.contains(&key) {
                self.conn.execute(
                    "DELETE FROM softwares WHERE id = ?1 AND channel = ?2 AND source = ?3",
                    rusqlite::params![key.0, key.1, key.2],
                )?;
            }
        }

        Ok(())
    }

    /// Apply a batch of version updates inside a single transaction.
    ///
    /// Either every row lands or none does, so a failure part-way through a
    /// check run can no longer leave `current.db` half-updated (which used to
    /// make some softwares look checked and others not).
    pub fn apply_updates(&mut self, updates: &[VersionUpdate]) -> Result<(), RuntimeError> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO softwares (name, id, channel, source, version_info, last_check, download_urls)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id, channel, source) DO UPDATE SET
                    name = excluded.name,
                    version_info = excluded.version_info,
                    last_check = excluded.last_check,
                    download_urls = excluded.download_urls",
            )?;
            for u in updates {
                stmt.execute(rusqlite::params![
                    u.sw_name,
                    u.sw_id,
                    u.channel,
                    u.source.to_string(),
                    u.version_info,
                    u.last_check,
                    u.download_urls,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Fetch stored check info for a specific software/channel/source combination.
    pub fn fetch_info(
        &self,
        software: &Software,
        channel: &Channel,
        source: &SourceKind,
    ) -> Result<Option<LastCheckInfo>, RuntimeError> {
        let mut stmt = self.conn.prepare(
            "SELECT version_info, last_check, download_urls FROM softwares WHERE id = ?1 AND channel = ?2 AND source = ?3",
        )?;
        let mut rows = stmt.query(rusqlite::params![
            software.id,
            channel.name,
            source.to_string()
        ])?;
        match rows.next()? {
            Some(row) => {
                let version_info: String = row.get(0)?;
                let last_check: String = row.get(1)?;
                let download_urls: Option<String> = row.get(2)?;
                Ok(Some(LastCheckInfo {
                    version_info,
                    last_check,
                    download_urls,
                }))
            }
            None => Ok(None),
        }
    }

    /// Insert or update a version check result for a specific software/channel/source.
    pub fn update_info(
        &self,
        software: &Software,
        channel: &Channel,
        source: &SourceKind,
        version_info: &str,
        last_check: &str,
        download_urls: Option<&str>,
    ) -> Result<(), RuntimeError> {
        self.conn.execute(
            "INSERT INTO softwares (name, id, channel, source, version_info, last_check, download_urls)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id, channel, source) DO UPDATE SET
                name = excluded.name,
                version_info = excluded.version_info,
                last_check = excluded.last_check,
                download_urls = excluded.download_urls",
            rusqlite::params![
                software.name,
                software.id,
                channel.name,
                source.to_string(),
                version_info,
                last_check,
                download_urls,
            ],
        )?;
        Ok(())
    }
}
