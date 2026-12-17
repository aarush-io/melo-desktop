//! The local music library: folders, scanning, albums and tracks.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use melo_models::library::normalization_gain_db;
use melo_models::{Album, Folder, ScanProgress, Track};
use rusqlite::{OptionalExtension, Row, params};
use sha2::{Digest, Sha256};
use tracing::{debug, warn};

use crate::tags::{self, FileTags};
use crate::{Database, Error, Result};

/// Files written per transaction during a scan, so other readers are never held up long.
const BATCH: usize = 200;

const TRACK_COLUMNS: &str = "t.id, t.path, t.title, t.artist, a.title, t.album_id, t.album_artist,
    t.track_no, t.disc_no, t.year, t.duration_ms, t.art, t.rg_track_gain, t.loudness_lufs,
    coalesce(t.rg_track_peak, t.peak)";

fn track_from_row(row: &Row<'_>) -> rusqlite::Result<Track> {
    Ok(Track {
        id: row.get(0)?,
        path: row.get(1)?,
        title: row.get(2)?,
        artist: row.get(3)?,
        album: row.get(4)?,
        album_id: row.get(5)?,
        album_artist: row.get(6)?,
        track_no: row.get(7)?,
        disc_no: row.get(8)?,
        year: row.get(9)?,
        duration_ms: row.get::<_, i64>(10)?.max(0) as u64,
        art: row.get(11)?,
        gain_db: normalization_gain_db(row.get(12)?, row.get(13)?, row.get(14)?),
        ..Default::default()
    })
}

impl Database {
    /// Adds a folder to the library, or returns it if it is already there.
    pub fn add_folder(&self, path: &Path) -> Result<Folder> {
        let path = path.to_string_lossy();
        self.conn
            .execute("INSERT OR IGNORE INTO folders (path) VALUES (?1)", [&path])?;
        let id = self
            .conn
            .query_row("SELECT id FROM folders WHERE path = ?1", [&path], |r| {
                r.get(0)
            })?;
        self.folder(id)?.ok_or(Error::NotFound("folder"))
    }

    pub fn folder(&self, id: i64) -> Result<Option<Folder>> {
        Ok(self
            .conn
            .query_row(
                "SELECT f.id, f.path, (SELECT count(*) FROM tracks t WHERE t.folder_id = f.id)
                 FROM folders f WHERE f.id = ?1",
                [id],
                |r| {
                    Ok(Folder {
                        id: r.get(0)?,
                        path: r.get(1)?,
                        track_count: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn folders(&self) -> Result<Vec<Folder>> {
        let mut stmt = self.conn.prepare(
            "SELECT f.id, f.path, (SELECT count(*) FROM tracks t WHERE t.folder_id = f.id)
             FROM folders f ORDER BY f.path",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Folder {
                id: r.get(0)?,
                path: r.get(1)?,
                track_count: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Removes a folder and its tracks from the library. The files themselves stay.
    pub fn remove_folder(&mut self, id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM folders WHERE id = ?1", [id])?;
        remove_empty_albums(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// Brings the library in line with what is on disk in one folder. Unchanged files are
    /// skipped, so a rescan is quick. Covers are saved in `art_dir`.
    pub fn scan_folder(
        &mut self,
        folder_id: i64,
        art_dir: &Path,
        mut progress: impl FnMut(&ScanProgress),
    ) -> Result<ScanProgress> {
        let folder = self.folder(folder_id)?.ok_or(Error::NotFound("folder"))?;
        std::fs::create_dir_all(art_dir)?;
        let mut report = ScanProgress {
            folder: folder.path.clone(),
            ..ScanProgress::default()
        };

        let mut known: HashMap<String, (i64, i64, i64)> = {
            let mut stmt = self
                .conn
                .prepare("SELECT path, id, size, mtime FROM tracks WHERE folder_id = ?1")?;
            let rows = stmt.query_map([folder_id], |r| {
                Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?)))
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };

        let files = walkdir::WalkDir::new(&folder.path)
            .follow_links(true)
            .into_iter()
            .filter_map(|e| match e {
                Ok(e) => Some(e),
                Err(err) => {
                    debug!(error = %err, "skipping an unreadable entry");
                    None
                }
            })
            .filter(|e| e.file_type().is_file() && tags::is_audio_file(e.path()));

        let mut folder_covers: HashMap<PathBuf, Option<String>> = HashMap::new();
        let mut batch: Vec<(PathBuf, i64, i64, Option<i64>)> = Vec::with_capacity(BATCH);
        for entry in files {
            report.seen += 1;
            let path = entry.path().to_path_buf();
            let key = path.to_string_lossy().into_owned();
            let (size, mtime) = file_stamp(&path);
            match known.remove(&key) {
                Some((_, s, m)) if s == size && m == mtime => {}
                Some((id, _, _)) => batch.push((path, size, mtime, Some(id))),
                None => batch.push((path, size, mtime, None)),
            }
            if batch.len() >= BATCH {
                self.write_batch(
                    folder_id,
                    &mut batch,
                    art_dir,
                    &mut folder_covers,
                    &mut report,
                )?;
                progress(&report);
            }
        }
        self.write_batch(
            folder_id,
            &mut batch,
            art_dir,
            &mut folder_covers,
            &mut report,
        )?;

        // Whatever is left in `known` is no longer on disk.
        let tx = self.conn.transaction()?;
        for (_, (id, _, _)) in known {
            tx.execute("DELETE FROM tracks WHERE id = ?1", [id])?;
            report.removed += 1;
        }
        remove_empty_albums(&tx)?;
        tx.commit()?;

        report.done = true;
        progress(&report);
        Ok(report)
    }

    fn write_batch(
        &mut self,
        folder_id: i64,
        batch: &mut Vec<(PathBuf, i64, i64, Option<i64>)>,
        art_dir: &Path,
        folder_covers: &mut HashMap<PathBuf, Option<String>>,
        report: &mut ScanProgress,
    ) -> Result<()> {
        if batch.is_empty() {
            return Ok(());
        }
        // Reading tags is the slow part; do it before taking the write lock.
        let read: Vec<_> = batch
            .drain(..)
            .map(|(path, size, mtime, id)| {
                let tags = tags::read(&path);
                (path, size, mtime, id, tags)
            })
            .collect();
        let tx = self.conn.transaction()?;
        for (path, size, mtime, existing, tags) in read {
            let mut tags = match tags {
                Ok(t) => t,
                Err(e) => {
                    warn!(path = %path.display(), error = %e, "could not read tags");
                    report.failed += 1;
                    continue;
                }
            };
            let art = match tags.picture.take() {
                Some((ref data, ext)) => save_art(art_dir, data, ext),
                None => {
                    let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
                    folder_covers
                        .entry(dir)
                        .or_insert_with_key(|dir| {
                            tags::folder_cover(dir).and_then(|cover| {
                                let data = std::fs::read(&cover).ok()?;
                                let ext = if cover
                                    .extension()
                                    .is_some_and(|e| e.eq_ignore_ascii_case("png"))
                                {
                                    "png"
                                } else {
                                    "jpg"
                                };
                                save_art(art_dir, &data, ext)
                            })
                        })
                        .clone()
                }
            };
            let album_id = upsert_album(&tx, &tags, art.as_deref())?;
            write_track(&tx, folder_id, &path, size, mtime, &tags, album_id, art)?;
            if existing.is_some() {
                report.updated += 1;
            } else {
                report.added += 1;
            }
        }
        remove_empty_albums(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// Every album, sorted by artist then title.
    pub fn albums(&self) -> Result<Vec<Album>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.id, a.title, a.artist, a.year, a.art, count(t.id), coalesce(sum(t.duration_ms), 0)
             FROM albums a JOIN tracks t ON t.album_id = a.id
             GROUP BY a.id
             ORDER BY a.artist COLLATE NOCASE, a.year, a.title COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Album {
                id: r.get(0)?,
                title: r.get(1)?,
                artist: r.get(2)?,
                year: r.get(3)?,
                art: r.get(4)?,
                track_count: r.get(5)?,
                duration_ms: r.get::<_, i64>(6)?.max(0) as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// An album's tracks in disc and track order.
    pub fn album_tracks(&self, album_id: i64) -> Result<Vec<Track>> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE t.album_id = ?1
             ORDER BY coalesce(t.disc_no, 1), coalesce(t.track_no, 9999), t.path"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([album_id], track_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every track, by artist, album and track number.
    pub fn tracks(&self) -> Result<Vec<Track>> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             ORDER BY t.artist COLLATE NOCASE, a.title COLLATE NOCASE,
                      coalesce(t.disc_no, 1), coalesce(t.track_no, 9999), t.title COLLATE NOCASE"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], track_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The tracks with these ids, in the order given. Ids that no longer exist are left out.
    pub fn tracks_by_ids(&self, ids: &[i64]) -> Result<Vec<Track>> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM tracks t LEFT JOIN albums a ON a.id = t.album_id
             WHERE t.id = ?1"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(track) = stmt.query_row([id], track_from_row).optional()? {
                out.push(track);
            }
        }
        Ok(out)
    }

    /// Tracks with neither ReplayGain tags nor a measurement yet.
    pub fn tracks_needing_loudness(&self, limit: usize) -> Result<Vec<(i64, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, path FROM tracks
             WHERE rg_track_gain IS NULL AND loudness_lufs IS NULL
             ORDER BY added_at DESC, id LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Stores a loudness measurement. Pass `None` for a track that could not be measured; it
    /// is marked so it is not tried again on every start, and plays without correction.
    pub fn set_loudness(&self, track_id: i64, lufs: Option<f64>, peak: f64) -> Result<()> {
        // SQLite turns NaN into NULL, so "could not measure" is stored as minus infinity.
        let lufs = lufs.filter(|l| l.is_finite()).unwrap_or(f64::NEG_INFINITY);
        self.conn.execute(
            "UPDATE tracks SET loudness_lufs = ?2, peak = ?3 WHERE id = ?1",
            params![track_id, lufs, peak],
        )?;
        Ok(())
    }
}

fn file_stamp(path: &Path) -> (i64, i64) {
    let Ok(meta) = std::fs::metadata(path) else {
        return (0, 0);
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);
    (meta.len() as i64, mtime)
}

/// Saves a cover once, named by its content, and returns its file name.
pub fn save_art(art_dir: &Path, data: &[u8], ext: &str) -> Option<String> {
    let hash = Sha256::digest(data);
    let hex: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
    let name = format!("{hex}.{ext}");
    let path = art_dir.join(&name);
    if !path.exists()
        && let Err(e) = std::fs::write(&path, data)
    {
        warn!(error = %e, "could not save a cover");
        return None;
    }
    Some(name)
}

fn upsert_album(
    tx: &rusqlite::Transaction<'_>,
    tags: &FileTags,
    art: Option<&str>,
) -> Result<Option<i64>> {
    let Some(title) = &tags.album else {
        return Ok(None);
    };
    let artist = tags.album_artist.as_deref().unwrap_or(&tags.artist);
    tx.execute(
        "INSERT INTO albums (title, artist, year, art) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (title, artist) DO UPDATE SET
            year = coalesce(albums.year, excluded.year),
            art = coalesce(albums.art, excluded.art)",
        params![title, artist, tags.year, art],
    )?;
    Ok(Some(tx.query_row(
        "SELECT id FROM albums WHERE title = ?1 AND artist = ?2",
        params![title, artist],
        |r| r.get(0),
    )?))
}

#[allow(clippy::too_many_arguments)]
fn write_track(
    tx: &rusqlite::Transaction<'_>,
    folder_id: i64,
    path: &Path,
    size: i64,
    mtime: i64,
    tags: &FileTags,
    album_id: Option<i64>,
    art: Option<String>,
) -> Result<()> {
    // A changed file is measured again, since its audio may have changed too.
    tx.execute(
        "INSERT INTO tracks (folder_id, path, size, mtime, title, artist, album_id,
            album_artist, track_no, disc_no, year, duration_ms, art, rg_track_gain,
            rg_track_peak)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT (path) DO UPDATE SET
            folder_id = excluded.folder_id, size = excluded.size, mtime = excluded.mtime,
            title = excluded.title, artist = excluded.artist, album_id = excluded.album_id,
            album_artist = excluded.album_artist, track_no = excluded.track_no,
            disc_no = excluded.disc_no, year = excluded.year,
            duration_ms = excluded.duration_ms, art = excluded.art,
            rg_track_gain = excluded.rg_track_gain, rg_track_peak = excluded.rg_track_peak,
            loudness_lufs = NULL, peak = NULL",
        params![
            folder_id,
            path.to_string_lossy(),
            size,
            mtime,
            tags.title,
            tags.artist,
            album_id,
            tags.album_artist,
            tags.track_no,
            tags.disc_no,
            tags.year,
            tags.duration_ms as i64,
            art,
            tags.rg_track_gain,
            tags.rg_track_peak,
        ],
    )?;
    Ok(())
}

fn remove_empty_albums(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    tx.execute(
        "DELETE FROM albums WHERE NOT EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = albums.id)",
        [],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use lofty::config::WriteOptions;
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::{Accessor, ItemKey, Tag, TagType};

    use super::*;

    /// Writes one second of silence as a 16-bit stereo WAV.
    fn write_wav(path: &Path) {
        let rate: u32 = 8_000;
        let frames = rate;
        let data_len = frames * 4;
        let mut bytes = Vec::with_capacity(44 + data_len as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 4).to_le_bytes());
        bytes.extend_from_slice(&4u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.resize(44 + data_len as usize, 0);
        std::fs::write(path, bytes).unwrap();
    }

    fn tag(path: &Path, title: &str, album: &str, track: u32, gain: Option<&str>) {
        let mut file = lofty::read_from_path(path).unwrap();
        let mut tag = Tag::new(TagType::Id3v2);
        tag.set_title(title.into());
        tag.set_artist("The Testers".into());
        tag.set_album(album.into());
        tag.set_track(track);
        if let Some(gain) = gain {
            tag.insert_text(ItemKey::ReplayGainTrackGain, gain.into());
        }
        file.insert_tag(tag);
        file.save_to_path(path, WriteOptions::default()).unwrap();
    }

    fn song(dir: &Path, name: &str, title: &str, album: &str, track: u32) -> PathBuf {
        let path = dir.join(name);
        write_wav(&path);
        tag(&path, title, album, track, None);
        path
    }

    struct Setup {
        _tmp: tempfile::TempDir,
        music: PathBuf,
        art: PathBuf,
        db: Database,
        folder: i64,
    }

    fn setup() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let music = tmp.path().join("music");
        std::fs::create_dir_all(music.join("Album A")).unwrap();
        let art = tmp.path().join("art");
        let db = Database::open(&tmp.path().join("melo.db")).unwrap();
        let folder = db.add_folder(&music).unwrap().id;
        Setup {
            _tmp: tmp,
            music,
            art,
            db,
            folder,
        }
    }

    #[test]
    fn a_scan_finds_albums_tracks_and_covers() {
        let mut s = setup();
        let dir = s.music.join("Album A");
        song(&dir, "02.wav", "Second", "Album A", 2);
        song(&dir, "01.wav", "First", "Album A", 1);
        std::fs::write(dir.join("cover.jpg"), b"not really a jpeg").unwrap();
        std::fs::write(dir.join("notes.txt"), b"skip me").unwrap();

        let mut updates = 0;
        let report =
            s.db.scan_folder(s.folder, &s.art, |_| updates += 1)
                .unwrap();
        assert_eq!((report.seen, report.added, report.failed), (2, 2, 0));
        assert!(report.done && updates >= 1);

        let albums = s.db.albums().unwrap();
        assert_eq!(albums.len(), 1);
        let album = &albums[0];
        assert_eq!(
            (
                album.title.as_str(),
                album.artist.as_str(),
                album.track_count
            ),
            ("Album A", "The Testers", 2)
        );
        let cover = album.art.as_deref().expect("the folder cover is used");
        assert!(s.art.join(cover).is_file());

        let tracks = s.db.album_tracks(album.id).unwrap();
        let titles: Vec<_> = tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["First", "Second"]);
        assert_eq!(tracks[0].duration_ms, 1_000);
        assert_eq!(tracks[0].album.as_deref(), Some("Album A"));
        assert_eq!(s.db.folders().unwrap()[0].track_count, 2);
    }

    #[test]
    fn a_rescan_only_touches_what_changed() {
        let mut s = setup();
        let dir = s.music.join("Album A");
        let first = song(&dir, "01.wav", "First", "Album A", 1);
        let second = song(&dir, "02.wav", "Second", "Album A", 2);
        s.db.scan_folder(s.folder, &s.art, |_| {}).unwrap();

        let again = s.db.scan_folder(s.folder, &s.art, |_| {}).unwrap();
        assert_eq!((again.added, again.updated, again.removed), (0, 0, 0));

        std::fs::remove_file(&second).unwrap();
        // Retag with a new size so the change is seen even within the same second.
        tag(&first, "First (remastered)", "Album A", 1, Some("-3.0 dB"));
        let changed = s.db.scan_folder(s.folder, &s.art, |_| {}).unwrap();
        assert_eq!((changed.added, changed.updated, changed.removed), (0, 1, 1));

        let tracks = s.db.tracks().unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "First (remastered)");
        // −3 dB against the −18 LUFS reference is +1 dB at Melo's −14 LUFS target.
        assert_eq!(tracks[0].gain_db, Some(1.0));
    }

    #[test]
    fn untagged_files_use_their_name_and_need_measuring() {
        let mut s = setup();
        write_wav(&s.music.join("Loose Song.wav"));
        s.db.scan_folder(s.folder, &s.art, |_| {}).unwrap();

        let tracks = s.db.tracks().unwrap();
        assert_eq!(tracks[0].title, "Loose Song");
        assert_eq!(tracks[0].artist, tags::UNKNOWN_ARTIST);
        assert_eq!(tracks[0].album_id, None);
        assert!(s.db.albums().unwrap().is_empty());

        let todo = s.db.tracks_needing_loudness(10).unwrap();
        assert_eq!(todo.len(), 1);
        s.db.set_loudness(todo[0].0, Some(-20.0), 0.5).unwrap();
        assert!(s.db.tracks_needing_loudness(10).unwrap().is_empty());
        let gain = s.db.tracks_by_ids(&[todo[0].0]).unwrap()[0]
            .gain_db
            .unwrap();
        assert!((gain - 6.0).abs() < 0.01, "{gain}");
    }

    #[test]
    fn unmeasurable_tracks_are_not_retried() {
        let mut s = setup();
        write_wav(&s.music.join("x.wav"));
        s.db.scan_folder(s.folder, &s.art, |_| {}).unwrap();
        let id = s.db.tracks_needing_loudness(1).unwrap()[0].0;
        s.db.set_loudness(id, None, 0.0).unwrap();
        assert!(s.db.tracks_needing_loudness(1).unwrap().is_empty());
        assert_eq!(s.db.tracks_by_ids(&[id]).unwrap()[0].gain_db, None);
    }

    #[test]
    fn removing_a_folder_removes_its_tracks_and_albums() {
        let mut s = setup();
        song(&s.music.join("Album A"), "01.wav", "First", "Album A", 1);
        s.db.scan_folder(s.folder, &s.art, |_| {}).unwrap();
        s.db.remove_folder(s.folder).unwrap();
        assert!(s.db.tracks().unwrap().is_empty());
        assert!(s.db.albums().unwrap().is_empty());
        assert!(s.db.folders().unwrap().is_empty());
    }

    #[test]
    fn adding_a_folder_twice_keeps_one() {
        let s = setup();
        let again = s.db.add_folder(&s.music).unwrap();
        assert_eq!(again.id, s.folder);
        assert_eq!(s.db.folders().unwrap().len(), 1);
    }
}
