use std::fs;
use std::path::{Path, PathBuf};

use crate::common::RuntimeError;
use crate::config::parse_config;
use crate::database::SoftwareInfoDB;
use crate::repo::Repository;

/// Provides access to runtime paths, config loading, and database access.
#[derive(Clone)]
pub struct Runtime {
    data_dir: Option<PathBuf>,
    configured: bool,
}

impl Runtime {
    pub fn new(data_dir: Option<PathBuf>) -> Self {
        Self {
            configured: data_dir.is_some(), // CLI passes Some(.) → configured; GUI starts unconfigured
            data_dir,
        }
    }

    /// Get the data directory path (from CLI `--data-dir`, or defaults to current directory).
    pub fn data_dir(&self) -> &Path {
        self.data_dir.as_deref().unwrap_or(Path::new("."))
    }

    /// Get the raw optional data directory path.
    pub fn get_data_dir(&self) -> Option<&Path> {
        self.data_dir.as_deref()
    }

    /// Set the data directory path at runtime (used by GUI).
    pub fn set_data_dir(&mut self, path: PathBuf) {
        self.data_dir = Some(path);
        self.configured = true;
    }

    /// Whether a data directory has been explicitly set (GUI guard).
    pub fn is_configured(&self) -> bool {
        self.configured
    }

    /// Mark as configured (used after creating repo dir).
    pub fn set_configured(&mut self) {
        self.configured = true;
    }

    /// Clear the data directory (set to unconfigured).
    pub fn clear_data_dir(&mut self) {
        self.data_dir = None;
        self.configured = false;
    }

    /// Get the path to the config file (`repo.toml` inside the data directory).
    pub fn repo_file_path(&self) -> PathBuf {
        self.data_dir().join("repo.toml")
    }

    /// Get the path to the database directory (`db/` inside the data directory).
    pub fn database_dir(&self) -> PathBuf {
        self.data_dir().join("db")
    }

    /// Get the path to the source data cache directory (`data/` inside the data directory).
    pub fn source_data_dir(&self) -> PathBuf {
        self.data_dir().join("data")
    }

    /// Get the path to the scripts directory (`scripts/` inside the data directory).
    pub fn script_dir(&self) -> PathBuf {
        self.data_dir().join("scripts")
    }

    /// Create the data directory and all subdirectories (db, data, scripts) if they don't exist.
    pub fn create_data_dir(&self) -> Result<(), RuntimeError> {
        let data_dir = self.data_dir();

        // Validate and create data directory
        if data_dir.is_file() {
            return Err(RuntimeError::RepoDirError(format!(
                "data directory is a file: {}",
                data_dir.display()
            )));
        }
        if !data_dir.exists() {
            fs::create_dir_all(data_dir)?;
        }

        // Config file
        let config_file = self.repo_file_path();
        if config_file.is_dir() {
            return Err(RuntimeError::RepoDirError(format!(
                "config file is a directory: {}",
                config_file.display()
            )));
        }

        // Database directory
        let db_dir = self.database_dir();
        if db_dir.is_file() {
            return Err(RuntimeError::RepoDirError(format!(
                "database directory is a file: {}",
                db_dir.display()
            )));
        }
        if !db_dir.exists() {
            fs::create_dir_all(&db_dir)?;
        }

        // Source data directory
        let src_dir = self.source_data_dir();
        if src_dir.is_file() {
            return Err(RuntimeError::RepoDirError(format!(
                "source data directory is a file: {}",
                src_dir.display()
            )));
        }
        if !src_dir.exists() {
            fs::create_dir_all(&src_dir)?;
        }

        // Scripts directory
        let scripts_dir = self.script_dir();
        if scripts_dir.is_file() {
            return Err(RuntimeError::RepoDirError(format!(
                "scripts directory is a file: {}",
                scripts_dir.display()
            )));
        }
        if !scripts_dir.exists() {
            fs::create_dir_all(&scripts_dir)?;
        }

        Ok(())
    }

    /// Load and parse the config file (`repo.toml`).
    pub async fn load_config(&self) -> Result<Repository, RuntimeError> {
        let config_path = self.repo_file_path();
        let content = tokio::fs::read_to_string(&config_path).await?;
        parse_config(&content)
    }

    /// Open a database file by name (e.g. `current.db` or `local.db`) from the database directory.
    pub fn load_database(&self, name: &str) -> Result<SoftwareInfoDB, RuntimeError> {
        let db = SoftwareInfoDB::new(self.database_dir().join(name))?;
        db.create_tables()?;
        Ok(db)
    }

    /// Acquire an exclusive lock on this repo directory by writing a `repo.lock` file
    /// containing the current process PID.  Returns an error if a lock already exists.
    pub fn lock_repo(&self) -> Result<(), RuntimeError> {
        let lock = self.data_dir().join("repo.lock");
        if lock.exists() {
            let content = std::fs::read_to_string(&lock)?;
            let pid = content.trim().to_string();
            return Err(RuntimeError::RepoDirError(format!(
                "repo.lock found (PID {pid}) — another instance may be using this directory. \
                 If that PID no longer exists, delete repo.lock and try again."
            )));
        }
        std::fs::write(&lock, std::process::id().to_string())?;
        Ok(())
    }

    /// Release the lock on this repo directory by deleting `repo.lock`.
    pub fn unlock_repo(&self) {
        let lock = self.data_dir().join("repo.lock");
        let _ = std::fs::remove_file(lock);
    }
}
