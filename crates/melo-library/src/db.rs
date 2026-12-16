use std::path::Path;

use rusqlite::Connection;
use tracing::info;

use crate::Result;

mod embedded {
    refinery::embed_migrations!("migrations");
}

/// An open Melo database with all migrations applied.
pub struct Database {
    pub(crate) conn: Connection,
}

impl Database {
    /// Opens (or creates) the database at `path` and brings its schema up to date.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::prepare(conn)
    }

    /// Opens a private in-memory database, for tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let report = embedded::migrations::runner().run(&mut conn)?;
        for migration in report.applied_migrations() {
            info!(
                version = migration.version(),
                name = migration.name(),
                "applied migration"
            );
        }
        Ok(Self { conn })
    }

    /// The version of the newest migration applied, or 0 for an empty schema.
    pub fn schema_version(&mut self) -> Result<i64> {
        let last = embedded::migrations::runner().get_last_applied_migration(&mut self.conn)?;
        Ok(last.map_or(0, |m| i64::from(m.version())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_to_a_new_database() {
        let mut db = Database::open_in_memory().unwrap();
        assert!(db.schema_version().unwrap() >= 1);
    }

    #[test]
    fn reopening_a_file_keeps_its_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("melo.db");
        let first = Database::open(&path).unwrap().schema_version().unwrap();
        let second = Database::open(&path).unwrap().schema_version().unwrap();
        assert_eq!(first, second);
    }
}
