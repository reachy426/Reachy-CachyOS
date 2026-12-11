//! Explicit SQLite writer. Import never reads any paths besides the user-selected source.
mod import;
pub use import::{ImportKind, ImportReport};

use crate::{
    routing::Route,
    session::{Outcome, Remembered},
};
use rusqlite::{Connection, TransactionBehavior, params};
use std::{
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    time::Duration,
};

const SCHEMA: &str = include_str!("../../../assets/v1/sqlite.sql");

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("cannot read/write a regular private file or directory")]
    Io(#[from] std::io::Error),
    #[error("SQLite operation failed")]
    Sql(#[from] rusqlite::Error),
    #[error("SQLite schema version is unsupported")]
    Version,
    #[error("invalid, non-private or oversized import/backup path or input")]
    Invalid,
}

pub struct Store {
    db: Connection,
}
impl Store {
    pub fn open(dir: &Path) -> Result<Self, StoreError> {
        private_dir(dir)?;
        let path = dir.join("reachy.sqlite3");
        match private_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => check_private(&path, false)?,
            Err(e) => return Err(e.into()),
        }
        Self::configured(Connection::open(path)?)
    }
    pub fn memory() -> Result<Self, StoreError> {
        Self::configured(Connection::open_in_memory()?)
    }
    fn configured(mut db: Connection) -> Result<Self, StoreError> {
        db.busy_timeout(Duration::from_secs(3))?;
        db.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;",
        )?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let application_id: u32 = tx.pragma_query_value(None, "application_id", |r| r.get(0))?;
        match (version, application_id) {
            (0, 0) => {
                let entries: u32 = tx.query_row(
                    "SELECT count(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'",
                    [],
                    |r| r.get(0),
                )?;
                if entries != 0 {
                    return Err(StoreError::Version);
                }
                tx.execute_batch(SCHEMA)?;
            }
            (1, 0x5243_4859) => {}
            _ => return Err(StoreError::Version),
        }
        tx.commit()?;
        Ok(Self { db })
    }
    pub fn remember(&mut self, row: &Remembered, at_ms: u64) -> Result<bool, StoreError> {
        let outcome = match row.outcome {
            Outcome::Complete => "complete",
            Outcome::Partial => "partial",
        };
        let route = match row.route {
            Route::Lan => "mock-lan",
            Route::Cloud => "mock-cloud",
            Route::Local => "mock-local",
        };
        let added = self.db.execute(
            "INSERT INTO turns(id, timestamp, user_raw, user_fix, heard_reply, outcome, route)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT(id) DO NOTHING",
            params![
                row.turn.to_string(),
                format!("mock+{at_ms}ms"),
                row.user,
                row.user_fix,
                row.heard,
                outcome,
                route
            ],
        )?;
        Ok(added == 1)
    }
    pub fn undo(&mut self) -> Result<bool, StoreError> {
        Ok(self.db.execute(
            "DELETE FROM turns WHERE rowid=(SELECT max(rowid) FROM turns WHERE batch IS NULL)",
            [],
        )? == 1)
    }
    pub fn turn_count(&self) -> Result<usize, StoreError> {
        let count: i64 = self
            .db
            .query_row("SELECT count(*) FROM turns", [], |r| r.get(0))?;
        usize::try_from(count).map_err(|_| StoreError::Invalid)
    }
    pub fn rollback(&mut self, batch: &str) -> Result<bool, StoreError> {
        Ok(self
            .db
            .execute("DELETE FROM imports WHERE id=?1", [batch])?
            == 1)
    }
    /// SQLite snapshot; never copy a live DB or overwrite an existing backup.
    pub fn backup(&self, target: &Path) -> Result<(), StoreError> {
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        check_private(parent, true)?;
        private_file(target)?;
        let saved = self.db.backup(rusqlite::MAIN_DB, target, None);
        if saved.is_err() {
            let _ = fs::remove_file(target);
        }
        Ok(saved?)
    }
    pub fn profile(&self) -> Result<Option<String>, StoreError> {
        self.memory_value("profile")
    }
    pub fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        self.memory_value(&format!("env:{key}"))
    }
    fn memory_value(&self, key: &str) -> Result<Option<String>, StoreError> {
        use rusqlite::OptionalExtension;
        Ok(self
            .db
            .query_row(
                "SELECT value FROM memory WHERE key=?1 ORDER BY revision DESC LIMIT 1",
                [key],
                |r| r.get(0),
            )
            .optional()?)
    }
}

fn private_dir(dir: &Path) -> Result<(), StoreError> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    check_private(dir, true)
}
fn check_private(path: &Path, directory: bool) -> Result<(), StoreError> {
    let info = path.symlink_metadata()?;
    if if directory {
        !info.is_dir()
    } else {
        !info.is_file()
    } {
        return Err(StoreError::Invalid);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if info.permissions().mode() & 0o077 != 0 || (!directory && info.nlink() != 1) {
            return Err(StoreError::Invalid);
        }
    }
    Ok(())
}
fn private_file(path: &Path) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?;
    Ok(())
}

pub fn store_path(dir: &Path) -> PathBuf {
    dir.join("reachy.sqlite3")
}
