//! The list of saved songs.

use rusqlite::{OptionalExtension, Row, params};

use melo_models::{Download, DownloadState};

use crate::{Database, Result};

const COLUMNS: &str = "id, video_id, spotify_uri, title, artist, album, duration_ms, art_url, art, \
     path, size_bytes, lyrics, state, error, added_at, gain_db";

fn row(r: &Row<'_>) -> rusqlite::Result<Download> {
    Ok(Download {
        id: r.get(0)?,
        video_id: r.get(1)?,
        spotify_uri: r.get(2)?,
        title: r.get(3)?,
        artist: r.get(4)?,
        album: r.get(5)?,
        duration_ms: r.get::<_, i64>(6)?.max(0) as u64,
        art_url: r.get(7)?,
        art: r.get(8)?,
        path: r.get(9)?,
        size_bytes: r.get::<_, i64>(10)?.max(0) as u64,
        lyrics: r.get(11)?,
        state: DownloadState::parse(&r.get::<_, String>(12)?),
        error: r.get(13)?,
        added_at: r.get(14)?,
        gain_db: r.get::<_, Option<f64>>(15)?.map(|g| g as f32),
    })
}

impl Database {
    /// Adds a song to download, or asks again for one that failed. A song already saved or
    /// waiting is left as it is. Returns whether anything changed.
    pub fn queue_download(&self, d: &Download) -> Result<bool> {
        self.queue_at(d, d.added_at, 0)
    }

    /// Adds songs downloaded together, such as an album, so they list and download in the
    /// order given. Returns how many changed.
    pub fn queue_downloads(&self, songs: &[Download]) -> Result<usize> {
        let Some(first) = songs.first() else {
            return Ok(0);
        };
        let tx = self.conn.unchecked_transaction()?;
        let mut changed = 0;
        for (i, d) in songs.iter().enumerate() {
            if self.queue_at(d, first.added_at, i as i64)? {
                changed += 1;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    fn queue_at(&self, d: &Download, added_at: i64, position: i64) -> Result<bool> {
        let changed = self.conn.execute(
            "INSERT INTO downloads (id, video_id, spotify_uri, title, artist, album, duration_ms,
                 art_url, art, state, added_at, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'queued', ?10, ?11)
             ON CONFLICT (id) DO UPDATE SET state = 'queued', error = NULL
                 WHERE downloads.state = 'failed'",
            params![
                d.id,
                d.video_id,
                d.spotify_uri,
                d.title,
                d.artist,
                d.album,
                d.duration_ms as i64,
                d.art_url,
                d.art,
                added_at,
                position
            ],
        )?;
        Ok(changed > 0)
    }

    /// Every saved or waiting song, newest first.
    pub fn downloads(&self) -> Result<Vec<Download>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM downloads ORDER BY added_at DESC, position, id"
        ))?;
        let rows = stmt.query_map([], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn download(&self, id: &str) -> Result<Option<Download>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM downloads WHERE id = ?1"),
                params![id],
                row,
            )
            .optional()?)
    }

    /// The saved copy of a YouTube video, whichever song it was saved as.
    pub fn download_of_video(&self, video_id: &str) -> Result<Option<Download>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM downloads WHERE video_id = ?1 AND state = 'done' LIMIT 1"
                ),
                params![video_id],
                row,
            )
            .optional()?)
    }

    /// The oldest song still waiting.
    pub fn next_download(&self) -> Result<Option<Download>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM downloads WHERE state = 'queued' ORDER BY added_at, position, id LIMIT 1"
                ),
                [],
                row,
            )
            .optional()?)
    }

    /// Records a finished download.
    pub fn finish_download(&self, d: &Download) -> Result<()> {
        self.conn.execute(
            "UPDATE downloads SET video_id = ?2, art = ?3, path = ?4, size_bytes = ?5, lyrics = ?6,
                 duration_ms = ?7, gain_db = ?8, state = 'done', error = NULL WHERE id = ?1",
            params![
                d.id,
                d.video_id,
                d.art,
                d.path,
                d.size_bytes as i64,
                d.lyrics,
                d.duration_ms as i64,
                d.gain_db.map(f64::from)
            ],
        )?;
        Ok(())
    }

    pub fn fail_download(&self, id: &str, error: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE downloads SET state = 'failed', error = ?2 WHERE id = ?1",
            params![id, error],
        )?;
        Ok(())
    }

    /// Forgets a download and returns it, so the caller can delete its file.
    pub fn remove_download(&self, id: &str) -> Result<Option<Download>> {
        let found = self.download(id)?;
        self.conn
            .execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, at: i64) -> Download {
        Download {
            id: format!("ytm:track:{id}"),
            video_id: Some(id.into()),
            title: format!("Song {id}"),
            artist: "Arijit Singh".into(),
            added_at: at,
            ..Default::default()
        }
    }

    #[test]
    fn an_album_keeps_its_order() {
        let db = Database::open_in_memory().unwrap();
        db.queue_download(&song("old", 1)).unwrap();
        // Track order, which isn't id order; the clock ticks over partway through.
        let album = [song("z", 9), song("a", 9), song("m", 10)];
        assert_eq!(db.queue_downloads(&album).unwrap(), 3);
        let ids: Vec<_> = db.downloads().unwrap().into_iter().map(|d| d.id).collect();
        assert_eq!(
            ids,
            ["ytm:track:z", "ytm:track:a", "ytm:track:m", "ytm:track:old"]
        );
        assert_eq!(db.next_download().unwrap().unwrap().id, "ytm:track:old");
        db.remove_download("ytm:track:old").unwrap();
        assert_eq!(db.next_download().unwrap().unwrap().id, "ytm:track:z");
    }

    #[test]
    fn songs_queue_once_and_finish() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.queue_download(&song("a", 1)).unwrap());
        assert!(!db.queue_download(&song("a", 2)).unwrap());
        db.queue_download(&song("b", 3)).unwrap();
        let next = db.next_download().unwrap().unwrap();
        assert_eq!(next.id, "ytm:track:a");
        db.finish_download(&Download {
            path: Some("/d/a.m4a".into()),
            size_bytes: 1234,
            lyrics: Some("[00:01.00]Hi".into()),
            ..next
        })
        .unwrap();
        let done = db.download("ytm:track:a").unwrap().unwrap();
        assert_eq!(done.state, DownloadState::Done);
        assert_eq!(db.download_of_video("a").unwrap().unwrap().size_bytes, 1234);
        assert_eq!(db.next_download().unwrap().unwrap().id, "ytm:track:b");
        assert_eq!(db.downloads().unwrap()[0].id, "ytm:track:b");
    }

    #[test]
    fn a_failed_song_can_be_asked_for_again() {
        let db = Database::open_in_memory().unwrap();
        db.queue_download(&song("a", 1)).unwrap();
        db.fail_download("ytm:track:a", "refused").unwrap();
        assert!(db.next_download().unwrap().is_none());
        assert!(db.queue_download(&song("a", 5)).unwrap());
        assert_eq!(db.next_download().unwrap().unwrap().error, None);
        let gone = db.remove_download("ytm:track:a").unwrap().unwrap();
        assert_eq!(gone.title, "Song a");
        assert!(db.downloads().unwrap().is_empty());
    }
}
