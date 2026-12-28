//! The queue kept between runs.

use melo_models::SavedQueue;
use rusqlite::{OptionalExtension, params};

use crate::{Database, Result};

impl Database {
    /// Replaces the saved queue. An empty one leaves nothing saved.
    pub fn save_queue(&self, queue: &SavedQueue) -> Result<()> {
        if queue.tracks.is_empty() {
            return self.clear_saved_queue();
        }
        self.conn.execute(
            "INSERT OR REPLACE INTO queue_state (id, tracks, original, shuffle, place, position_ms)
             VALUES (1, ?1, ?2, ?3, ?4, ?5)",
            params![
                serde_json::to_string(&queue.tracks)?,
                serde_json::to_string(&queue.original)?,
                queue.shuffle,
                queue.index.map(|i| i as i64),
                queue.position_ms as i64,
            ],
        )?;
        Ok(())
    }

    /// Changes only the place in the saved queue, if there is one.
    pub fn save_queue_place(&self, index: Option<usize>, position_ms: u64) -> Result<()> {
        self.conn.execute(
            "UPDATE queue_state SET place = ?1, position_ms = ?2 WHERE id = 1",
            params![index.map(|i| i as i64), position_ms as i64],
        )?;
        Ok(())
    }

    /// The saved queue. One that no longer reads, because another build wrote it, counts as
    /// none.
    pub fn saved_queue(&self) -> Result<Option<SavedQueue>> {
        let row = self
            .conn
            .query_row(
                "SELECT tracks, original, shuffle, place, position_ms FROM queue_state",
                [],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, bool>(2)?,
                        r.get::<_, Option<i64>>(3)?,
                        r.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()?;
        Ok(
            row.and_then(|(tracks, original, shuffle, place, position)| {
                Some(SavedQueue {
                    tracks: serde_json::from_str(&tracks).ok()?,
                    original: serde_json::from_str(&original).ok()?,
                    shuffle,
                    index: place.and_then(|p| usize::try_from(p).ok()),
                    position_ms: u64::try_from(position).unwrap_or(0),
                })
            }),
        )
    }

    pub fn clear_saved_queue(&self) -> Result<()> {
        self.conn.execute("DELETE FROM queue_state", [])?;
        Ok(())
    }

    /// Adds to how long the newest play of `key` was heard.
    pub fn add_heard(&self, key: &str, ms: u64) -> Result<()> {
        self.conn.execute(
            "UPDATE plays SET heard_ms = COALESCE(heard_ms, 0) + ?2
             WHERE id = (SELECT MAX(id) FROM plays WHERE key = ?1)",
            params![key, ms as i64],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use melo_models::Track;
    use serde_json::json;

    use super::*;

    fn queue() -> SavedQueue {
        let track = |id: i64| Track {
            id,
            title: format!("Track {id}"),
            video_id: Some(format!("v{id}")),
            ..Default::default()
        };
        SavedQueue {
            tracks: vec![track(3), track(1), track(2)],
            original: vec![1, 2, 0],
            shuffle: true,
            index: Some(1),
            position_ms: 72_000,
        }
    }

    #[test]
    fn a_queue_is_read_back_as_it_was_saved() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.saved_queue().unwrap(), None);
        db.save_queue(&queue()).unwrap();
        assert_eq!(db.saved_queue().unwrap(), Some(queue()));
        db.save_queue_place(Some(2), 5).unwrap();
        let moved = SavedQueue {
            index: Some(2),
            position_ms: 5,
            ..queue()
        };
        assert_eq!(db.saved_queue().unwrap(), Some(moved));
    }

    #[test]
    fn an_empty_or_cleared_queue_leaves_nothing() {
        let db = Database::open_in_memory().unwrap();
        db.save_queue(&queue()).unwrap();
        db.save_queue(&SavedQueue::default()).unwrap();
        assert_eq!(db.saved_queue().unwrap(), None);
        db.save_queue_place(Some(1), 5).unwrap();
        assert_eq!(db.saved_queue().unwrap(), None, "a place alone is nothing");
    }

    #[test]
    fn time_heard_adds_up_on_the_newest_play() {
        let db = Database::open_in_memory().unwrap();
        db.record_play("x", &json!({})).unwrap();
        db.record_play("x", &json!({})).unwrap();
        db.add_heard("x", 1_000).unwrap();
        db.add_heard("x", 500).unwrap();
        let heard: Vec<Option<i64>> = db
            .conn
            .prepare("SELECT heard_ms FROM plays ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(heard, [None, Some(1_500)]);
    }
}
