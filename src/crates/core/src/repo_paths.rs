//! Where an instance's files live, and how to take its lock.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::common::RuntimeError;
use crate::database::SoftwareInfoDB;

/// A held `repo.lock`.
///
/// The file is removed in `Drop` so the lock is released on normal return *and*
/// while unwinding a panic — without this, a crash would leave a stale lock that
/// blocks every later command until the user deletes the file by hand.
#[derive(Debug)]
pub struct RepoLock {
    path: PathBuf,
}

impl Drop for RepoLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// The paths of an instance directory.
///
/// This is the low-level half of an [`crate::instance::Instance`]: it knows where
/// `repo.toml`, `db/`, `data/` and `scripts/` live, and how to create them.
/// Frontends normally go through the instance instead; this type is for code
/// that works on the file layout directly, such as [`crate::repo_edit`].
#[derive(Clone)]
pub struct RepoPaths {
    data_dir: PathBuf,
}

impl RepoPaths {
    /// Paths rooted at `data_dir`.
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    /// The data directory.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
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

    /// Open a database file by name (e.g. `current.db` or `local.db`) from the database directory.
    pub fn load_database(&self, name: &str) -> Result<SoftwareInfoDB, RuntimeError> {
        let db = SoftwareInfoDB::new(self.database_dir().join(name))?;
        db.create_tables()?;
        Ok(db)
    }

    /// Acquire an exclusive lock on this repo directory by writing a `repo.lock` file
    /// containing the current process PID.
    ///
    /// The returned guard releases the lock when dropped.  The file is created with
    /// `create_new` so the existence check and the creation are one atomic step —
    /// `exists()` followed by a write would let two processes both "win" the race.
    pub fn lock_repo(&self) -> Result<RepoLock, RuntimeError> {
        let lock = self.data_dir().join("repo.lock");
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock)
        {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Another process may still be writing its PID, so a missing or
                // empty body is reported instead of failing the read.
                let content = fs::read_to_string(&lock).unwrap_or_default();
                let pid = content.trim();
                let pid = if pid.is_empty() { "unknown" } else { pid };
                return Err(RuntimeError::RepoDirError(format!(
                    "repo.lock found (PID {pid}) — another instance may be using this directory. \
                     If that PID no longer exists, delete repo.lock and try again."
                )));
            }
            Err(e) => return Err(e.into()),
        };

        // Created before the PID write so a failed write cannot leave a lock
        // file with no owner behind.
        let guard = RepoLock { path: lock };
        file.write_all(std::process::id().to_string().as_bytes())?;
        Ok(guard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "instckr-lock-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn repo_lock_is_exclusive_and_released_on_drop() {
        let dir = temp_dir("exclusive");
        fs::create_dir_all(&dir).unwrap();
        let paths = RepoPaths::new(dir.clone());

        let guard = paths.lock_repo().expect("first lock succeeds");

        let err = paths.lock_repo().expect_err("second lock must be rejected");
        let message = err.to_string();
        assert!(
            message.contains(&std::process::id().to_string()),
            "error should name the owning PID, got: {message}"
        );

        drop(guard);
        assert!(!dir.join("repo.lock").exists());
        assert!(paths.lock_repo().is_ok(), "lock is reusable after drop");

        let _ = fs::remove_dir_all(&dir);
    }
}
