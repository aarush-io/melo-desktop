//! Schema migrations.
//!
//! Each migration is a SQL file in `migrations/`, named `V<n>__<name>.sql` and
//! listed in [`MIGRATIONS`] in order. The applied version is kept in SQLite's
//! `user_version`, and each migration runs in its own transaction together
//! with the version bump, so a failed one leaves the database as it was.

use rusqlite::{Connection, TransactionBehavior};
use tracing::{info, warn};

use crate::{Error, Result};

pub(crate) struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

macro_rules! migration {
    ($version:literal, $name:literal) => {
        Migration {
            version: $version,
            name: $name,
            sql: include_str!(concat!("../migrations/V", $version, "__", $name, ".sql")),
        }
    };
}

/// Every migration, oldest first. Never edit one that has shipped; add a new one.
pub(crate) const MIGRATIONS: &[Migration] = &[
    migration!(1, "settings"),
    migration!(2, "library"),
    migration!(3, "cache"),
    migration!(4, "downloads"),
    migration!(5, "download_order"),
    migration!(6, "pins_and_plays"),
    migration!(7, "queue_state"),
];

/// The version a fully migrated database has.
pub(crate) fn latest() -> i64 {
    MIGRATIONS.last().map_or(0, |m| m.version)
}

pub(crate) fn current(conn: &Connection) -> Result<i64> {
    Ok(conn.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

/// Applies every migration newer than the database's version.
pub(crate) fn run(conn: &mut Connection) -> Result<()> {
    let version = current(conn)?;
    if version > latest() {
        warn!(
            database = version,
            supported = latest(),
            "database was written by a newer Melo; opening it anyway"
        );
        return Ok(());
    }
    for migration in MIGRATIONS.iter().filter(|m| m.version > version) {
        let fail = |source| Error::Migration {
            version: migration.version,
            name: migration.name,
            source,
        };
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(fail)?;
        tx.execute_batch(migration.sql).map_err(fail)?;
        tx.pragma_update(None, "user_version", migration.version)
            .map_err(fail)?;
        tx.commit().map_err(fail)?;
        info!(
            version = migration.version,
            name = migration.name,
            "applied migration"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_start_at_one_and_have_no_gaps() {
        for (i, m) in MIGRATIONS.iter().enumerate() {
            assert_eq!(m.version, i as i64 + 1, "{} is out of order", m.name);
        }
    }

    #[test]
    fn every_sql_file_is_listed() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
        let mut files: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".sql"))
            .collect();
        files.sort();
        let mut listed: Vec<String> = MIGRATIONS
            .iter()
            .map(|m| format!("V{}__{}.sql", m.version, m.name))
            .collect();
        listed.sort();
        assert_eq!(files, listed);
    }

    #[test]
    fn a_failed_migration_leaves_the_version_alone() {
        let mut conn = Connection::open_in_memory().unwrap();
        // Make V1 fail by creating its table first.
        conn.execute_batch("CREATE TABLE settings (x)").unwrap();
        assert!(matches!(
            run(&mut conn),
            Err(Error::Migration { version: 1, .. })
        ));
        assert_eq!(current(&conn).unwrap(), 0);
    }

    #[test]
    fn a_newer_database_still_opens() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", latest() + 5)
            .unwrap();
        run(&mut conn).unwrap();
        assert_eq!(current(&conn).unwrap(), latest() + 5);
    }
}
