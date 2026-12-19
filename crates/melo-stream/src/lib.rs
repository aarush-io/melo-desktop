//! A song file that can be played while it is still being downloaded.
//!
//! The downloader writes to a file and reports how far it has got through a [`Growing`]
//! registered under the song's final path. Whoever opens that path while it is registered
//! gets a [`GrowingFile`], which reads what is already on disk and waits for the rest. The
//! song is never held in memory: only the bytes being decoded are.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::Duration;

/// How long a read waits for the download to bring more bytes before giving up.
const STALL_LIMIT: Duration = Duration::from_secs(30);

/// How far a download has got.
#[derive(Debug)]
pub struct Growing {
    /// The file the bytes are being written to (which may be renamed when it's done).
    file: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    written: u64,
    total: Option<u64>,
    done: bool,
    failed: Option<String>,
}

impl Growing {
    /// A download into `file` of `total` bytes, when known.
    pub fn new(file: impl Into<PathBuf>, total: Option<u64>) -> Arc<Self> {
        Arc::new(Self {
            file: file.into(),
            state: Mutex::new(State {
                total,
                ..State::default()
            }),
            changed: Condvar::new(),
        })
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The first `written` bytes are on disk.
    pub fn advance(&self, written: u64) {
        let mut s = self.state();
        s.written = s.written.max(written);
        drop(s);
        self.changed.notify_all();
    }

    /// The whole file is on disk.
    pub fn finish(&self) {
        let mut s = self.state();
        s.done = true;
        s.total = Some(s.written);
        drop(s);
        self.changed.notify_all();
    }

    /// The download stopped; reads past what arrived fail with `reason`.
    pub fn fail(&self, reason: impl Into<String>) {
        let mut s = self.state();
        s.failed = Some(reason.into());
        drop(s);
        self.changed.notify_all();
    }

    pub fn written(&self) -> u64 {
        self.state().written
    }

    pub fn total(&self) -> Option<u64> {
        self.state().total
    }

    /// Waits until byte `pos` is on disk, or the file ends before it. Returns how many bytes
    /// from `pos` can be read now; 0 means the end of the file.
    fn wait_for(&self, pos: u64) -> io::Result<u64> {
        let mut s = self.state();
        loop {
            if s.written > pos {
                return Ok(s.written - pos);
            }
            if s.done || s.total.is_some_and(|t| pos >= t) {
                return Ok(0);
            }
            if let Some(reason) = &s.failed {
                return Err(io::Error::other(reason.clone()));
            }
            let (next, timeout) = self
                .changed
                .wait_timeout(s, STALL_LIMIT)
                .unwrap_or_else(|e| e.into_inner());
            s = next;
            if timeout.timed_out() && s.written <= pos && !s.done && s.failed.is_none() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the download stalled",
                ));
            }
        }
    }
}

static REGISTRY: LazyLock<Mutex<HashMap<PathBuf, Arc<Growing>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn registry() -> std::sync::MutexGuard<'static, HashMap<PathBuf, Arc<Growing>>> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Says that `path` is being downloaded: until [`unregister`], opening it gives a
/// [`GrowingFile`].
pub fn register(path: impl Into<PathBuf>, growing: Arc<Growing>) {
    registry().insert(path.into(), growing);
}

pub fn unregister(path: &Path) {
    registry().remove(path);
}

/// The download under way for `path`, if there is one.
pub fn lookup(path: &Path) -> Option<Arc<Growing>> {
    registry().get(path).cloned()
}

/// Opens `path` for reading: the file still being downloaded if it's registered, or the
/// finished file.
pub fn open(path: &Path) -> io::Result<Source> {
    if let Some(growing) = lookup(path) {
        match GrowingFile::open(growing) {
            Ok(file) => return Ok(Source::Growing(file)),
            // Just finished and renamed to `path`, which is now whole.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(Source::File(File::open(path)?))
}

/// A file to read from: whole, or still arriving.
#[derive(Debug)]
pub enum Source {
    File(File),
    Growing(GrowingFile),
}

impl Source {
    /// The file's full length, when known.
    pub fn len(&self) -> Option<u64> {
        match self {
            Source::File(f) => f.metadata().ok().map(|m| m.len()),
            Source::Growing(g) => g.growing.total(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == Some(0)
    }
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Source::File(f) => f.read(buf),
            Source::Growing(g) => g.read(buf),
        }
    }
}

impl Seek for Source {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            Source::File(f) => f.seek(pos),
            Source::Growing(g) => g.seek(pos),
        }
    }
}

/// Reads a file while it is being written, waiting for bytes that haven't arrived yet.
#[derive(Debug)]
pub struct GrowingFile {
    file: File,
    pos: u64,
    growing: Arc<Growing>,
}

impl GrowingFile {
    pub fn open(growing: Arc<Growing>) -> io::Result<Self> {
        Ok(Self {
            file: File::open(&growing.file)?,
            pos: 0,
            growing,
        })
    }
}

impl Read for GrowingFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let ready = self.growing.wait_for(self.pos)?;
        if ready == 0 {
            return Ok(0);
        }
        let want = buf.len().min(usize::try_from(ready).unwrap_or(usize::MAX));
        self.file.seek(SeekFrom::Start(self.pos))?;
        let n = self.file.read(&mut buf[..want])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for GrowingFile {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let target = match pos {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
            SeekFrom::End(d) => match self.growing.total() {
                Some(total) => total.checked_add_signed(d),
                None => {
                    return Err(io::Error::new(
                        io::ErrorKind::Unsupported,
                        "the file's length isn't known yet",
                    ));
                }
            },
        };
        let target = target
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"))?;
        // Seeking is free: a read past what has arrived waits for it.
        self.pos = target;
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::thread;

    use super::*;

    #[test]
    fn reads_wait_for_the_download_and_end_where_it_ends() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("song.part");
        let song = dir.path().join("song.webm");
        let mut out = File::create(&part).unwrap();
        let growing = Growing::new(&part, Some(6));
        register(&song, growing.clone());

        out.write_all(b"abc").unwrap();
        growing.advance(3);
        let Source::Growing(mut reader) = open(&song).unwrap() else {
            panic!("expected the file being downloaded");
        };
        let writer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            out.write_all(b"def").unwrap();
            out.flush().unwrap();
            growing.advance(6);
            growing.finish();
        });
        let mut all = Vec::new();
        reader.read_to_end(&mut all).unwrap();
        assert_eq!(all, b"abcdef");
        writer.join().unwrap();

        // Seeking from the end works with the length known, and past the end reads nothing.
        assert_eq!(reader.seek(SeekFrom::End(-2)).unwrap(), 4);
        let mut tail = Vec::new();
        reader.read_to_end(&mut tail).unwrap();
        assert_eq!(tail, b"ef");

        unregister(&song);
        assert!(lookup(&song).is_none());
    }

    #[test]
    fn a_failed_download_fails_the_read() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("x.part");
        File::create(&part).unwrap();
        let growing = Growing::new(&part, Some(100));
        let mut reader = GrowingFile::open(growing.clone()).unwrap();
        growing.fail("YouTube stopped sending");
        let err = reader.read(&mut [0; 4]).unwrap_err();
        assert_eq!(err.to_string(), "YouTube stopped sending");
    }
}
