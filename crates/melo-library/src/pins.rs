//! Pins, kept in the listener's order, and the log of songs played.
//!
//! Both store each item as JSON the UI writes and reads, keyed by a string that names it
//! across sources, so the database needs no new columns when the UI shows more.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;
use serde::Serialize;
use serde_json::Value;

use crate::{Database, Result};

/// How many plays the log keeps; older ones are dropped as new ones come in.
pub const PLAYS_KEPT: i64 = 10_000;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// A pinned item.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pin {
    pub key: String,
    pub item: Value,
}

/// One item from the play log, with when it was last played and how often.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Play {
    pub key: String,
    pub item: Value,
    /// Seconds since 1970, of the latest play.
    pub played_at: i64,
    pub count: i64,
}

impl Database {
    /// The pins, in the listener's order.
    pub fn pins(&self) -> Result<Vec<Pin>> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, item FROM pins ORDER BY position, pinned_at")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (key, item) = row?;
            out.push(Pin {
                key,
                item: serde_json::from_str(&item).unwrap_or(Value::Null),
            });
        }
        Ok(out)
    }

    /// Pins an item at the end, or, if it is pinned already, updates what is shown for it
    /// and leaves it where it is.
    pub fn pin(&self, key: &str, item: &Value) -> Result<()> {
        self.conn.execute(
            "INSERT INTO pins (key, position, item, pinned_at)
             VALUES (?1, (SELECT COALESCE(MAX(position), -1) + 1 FROM pins), ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET item = excluded.item",
            params![key, serde_json::to_string(item)?, now()],
        )?;
        Ok(())
    }

    pub fn unpin(&self, key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM pins WHERE key = ?1", params![key])?;
        self.renumber_pins(None)
    }

    /// Moves a pin to `to` (0 is first; past the end means last).
    pub fn move_pin(&self, key: &str, to: usize) -> Result<()> {
        self.renumber_pins(Some((key, to)))
    }

    /// Writes positions 0, 1, 2… in the current order, with `moving` taken out and put back
    /// at its new place.
    fn renumber_pins(&self, moving: Option<(&str, usize)>) -> Result<()> {
        let mut keys: Vec<String> = self.pins()?.into_iter().map(|p| p.key).collect();
        if let Some((key, to)) = moving {
            let Some(from) = keys.iter().position(|k| k == key) else {
                return Ok(());
            };
            let k = keys.remove(from);
            keys.insert(to.min(keys.len()), k);
        }
        let tx = self.conn.unchecked_transaction()?;
        for (i, key) in keys.iter().enumerate() {
            tx.execute(
                "UPDATE pins SET position = ?1 WHERE key = ?2",
                params![i as i64, key],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Notes that a song started, and drops the oldest plays past [`PLAYS_KEPT`].
    pub fn record_play(&self, key: &str, item: &Value) -> Result<()> {
        self.record_play_at(key, item, now())
    }

    pub(crate) fn record_play_at(&self, key: &str, item: &Value, at: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO plays (key, item, played_at) VALUES (?1, ?2, ?3)",
            params![key, serde_json::to_string(item)?, at],
        )?;
        self.conn.execute(
            "DELETE FROM plays WHERE id <= (SELECT MAX(id) FROM plays) - ?1",
            params![PLAYS_KEPT],
        )?;
        Ok(())
    }

    /// The songs played lately, each once, newest first.
    pub fn recent_plays(&self, limit: usize) -> Result<Vec<Play>> {
        self.plays_query(
            "SELECT p.key, p.item, p.played_at, c.n FROM plays p
             JOIN (SELECT key, MAX(id) AS last, COUNT(*) AS n FROM plays GROUP BY key) c
               ON p.id = c.last
             ORDER BY p.id DESC LIMIT ?1",
            limit,
        )
    }

    /// The songs played most often, most first; ties go to the one played last.
    pub fn most_played(&self, limit: usize) -> Result<Vec<Play>> {
        self.plays_query(
            "SELECT p.key, p.item, p.played_at, c.n FROM plays p
             JOIN (SELECT key, MAX(id) AS last, COUNT(*) AS n FROM plays GROUP BY key) c
               ON p.id = c.last
             ORDER BY c.n DESC, p.id DESC LIMIT ?1",
            limit,
        )
    }

    fn plays_query(&self, sql: &str, limit: usize) -> Result<Vec<Play>> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (key, item, played_at, count) = row?;
            out.push(Play {
                key,
                item: serde_json::from_str(&item).unwrap_or(Value::Null),
                played_at,
                count,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Database;

    fn keys(db: &Database) -> Vec<String> {
        db.pins().unwrap().into_iter().map(|p| p.key).collect()
    }

    #[test]
    fn pins_keep_their_order_and_move() {
        let db = Database::open_in_memory().unwrap();
        for k in ["a", "b", "c", "d"] {
            db.pin(k, &json!({ "title": k })).unwrap();
        }
        assert_eq!(keys(&db), ["a", "b", "c", "d"]);
        db.move_pin("d", 0).unwrap();
        assert_eq!(keys(&db), ["d", "a", "b", "c"]);
        db.move_pin("d", 99).unwrap();
        assert_eq!(keys(&db), ["a", "b", "c", "d"]);
        db.unpin("b").unwrap();
        assert_eq!(keys(&db), ["a", "c", "d"]);
        db.pin("e", &json!({})).unwrap();
        assert_eq!(keys(&db), ["a", "c", "d", "e"]);
        // Moving something that isn't pinned changes nothing.
        db.move_pin("zz", 0).unwrap();
        assert_eq!(keys(&db), ["a", "c", "d", "e"]);
    }

    #[test]
    fn pinning_again_updates_the_item_in_place() {
        let db = Database::open_in_memory().unwrap();
        db.pin("a", &json!({ "title": "Old" })).unwrap();
        db.pin("b", &json!({})).unwrap();
        db.pin("a", &json!({ "title": "New" })).unwrap();
        let pins = db.pins().unwrap();
        assert_eq!(keys(&db), ["a", "b"]);
        assert_eq!(pins[0].item["title"], "New");
    }

    #[test]
    fn recent_plays_list_each_song_once_newest_first() {
        let db = Database::open_in_memory().unwrap();
        db.record_play_at("x", &json!({ "title": "X1" }), 10)
            .unwrap();
        db.record_play_at("y", &json!({ "title": "Y" }), 20)
            .unwrap();
        db.record_play_at("x", &json!({ "title": "X2" }), 30)
            .unwrap();
        let recent = db.recent_plays(10).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].key, "x");
        assert_eq!(recent[0].item["title"], "X2");
        assert_eq!(recent[0].count, 2);
        assert_eq!(recent[0].played_at, 30);
        assert_eq!(recent[1].key, "y");
        assert_eq!(db.recent_plays(1).unwrap().len(), 1);
    }

    #[test]
    fn most_played_counts_plays() {
        let db = Database::open_in_memory().unwrap();
        for (k, at) in [("a", 1), ("b", 2), ("b", 3), ("c", 4), ("a", 5), ("b", 6)] {
            db.record_play_at(k, &json!({}), at).unwrap();
        }
        let most: Vec<_> = db
            .most_played(10)
            .unwrap()
            .into_iter()
            .map(|p| (p.key, p.count))
            .collect();
        assert_eq!(most, [("b".into(), 3), ("a".into(), 2), ("c".into(), 1)]);
    }

    #[test]
    fn the_log_keeps_only_the_newest_plays() {
        let db = Database::open_in_memory().unwrap();
        db.conn
            .execute(
                "INSERT INTO plays (key, item, played_at) VALUES ('old', '{}', 0)",
                [],
            )
            .unwrap();
        db.conn
            .execute(
                "UPDATE sqlite_sequence SET seq = seq + ?1 WHERE name = 'plays'",
                [super::PLAYS_KEPT],
            )
            .unwrap();
        db.record_play("new", &json!({})).unwrap();
        let keys: Vec<_> = db
            .recent_plays(10)
            .unwrap()
            .into_iter()
            .map(|p| p.key)
            .collect();
        assert_eq!(keys, ["new"]);
    }
}
