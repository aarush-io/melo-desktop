//! A small store for things fetched from the web, such as lyrics, kept by kind and key.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Database, Result};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Database {
    /// A stored value no older than `max_age_secs`. A value that no longer reads as `T`,
    /// because a newer or older build wrote it, counts as missing.
    pub fn cached<T: DeserializeOwned>(
        &self,
        kind: &str,
        key: &str,
        max_age_secs: i64,
    ) -> Result<Option<T>> {
        let row: Option<(String, i64)> = self
            .conn
            .query_row(
                "SELECT value, stored_at FROM cache WHERE kind = ?1 AND key = ?2",
                params![kind, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row
            .filter(|(_, at)| now() - at <= max_age_secs)
            .and_then(|(v, _)| serde_json::from_str(&v).ok()))
    }

    pub fn put_cached<T: Serialize>(&self, kind: &str, key: &str, value: &T) -> Result<()> {
        self.conn.execute(
            "INSERT INTO cache (kind, key, value, stored_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (kind, key) DO UPDATE SET value = excluded.value, stored_at = excluded.stored_at",
            params![kind, key, serde_json::to_string(value)?, now()],
        )?;
        Ok(())
    }

    pub fn remove_cached(&self, kind: &str, key: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM cache WHERE kind = ?1 AND key = ?2",
            params![kind, key],
        )?;
        Ok(())
    }

    /// Every stored value of one kind, newest first.
    pub fn cached_all<T: DeserializeOwned>(&self, kind: &str) -> Result<Vec<(String, T)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, value FROM cache WHERE kind = ?1 ORDER BY stored_at DESC")?;
        let rows = stmt.query_map(params![kind], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (k, v) = row?;
            if let Ok(value) = serde_json::from_str(&v) {
                out.push((k, value));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use crate::Database;

    #[test]
    fn stores_and_replaces_values() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.cached::<String>("lyrics", "a", 60).unwrap(), None);
        db.put_cached("lyrics", "a", &"one".to_string()).unwrap();
        db.put_cached("lyrics", "a", &"two".to_string()).unwrap();
        assert_eq!(
            db.cached::<String>("lyrics", "a", 60).unwrap().as_deref(),
            Some("two")
        );
        assert_eq!(db.cached::<String>("other", "a", 60).unwrap(), None);
        db.remove_cached("lyrics", "a").unwrap();
        assert_eq!(db.cached::<String>("lyrics", "a", 60).unwrap(), None);
    }

    #[test]
    fn old_values_count_as_missing() {
        let db = Database::open_in_memory().unwrap();
        db.put_cached("k", "a", &1).unwrap();
        db.conn
            .execute("UPDATE cache SET stored_at = stored_at - 100", [])
            .unwrap();
        assert_eq!(db.cached::<i32>("k", "a", 50).unwrap(), None);
        assert_eq!(db.cached::<i32>("k", "a", 500).unwrap(), Some(1));
    }
}
