//! Undoing the scrambling on stream addresses from YouTube's TV and web players.
//!
//! Some songs only come through the clients that run YouTube's own player script, such as
//! age-restricted songs for a signed-in account. Their stream addresses are scrambled in two
//! ways: a signature `s` that has to be turned into the real one, and an `n` number that
//! YouTube slows to a crawl unless it is transformed first. The steps to undo both are inside
//! the player script, which YouTube changes every few weeks.
//!
//! Melo downloads the player script from YouTube and works the steps out itself, with
//! yt-dlp's solver (in `js/`) running in an embedded QuickJS engine. No list of steps is
//! fetched from anyone else. Reading a new player script takes a few seconds, so what the
//! solver needs from it is kept on disk until YouTube ships the next one.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rquickjs::{CatchResultExt, Context, Runtime};
use serde_json::{Value, json};
use tracing::{debug, info, warn};

use crate::http::Http;
use crate::{Error, Result};

const SOLVER_LIB: &str = include_str!("../js/solver.lib.min.js");
const SOLVER_CORE: &str = include_str!("../js/solver.core.min.js");

/// The player variant whose signature timestamp ends in `001`, which the TV client asks for.
const PLAYER_PATH: &str = "player_ias_tcl.vflset/en_US/base.js";
/// Player scripts are about 3 MB; anything far larger is not one.
const MAX_PLAYER_BYTES: usize = 8 * 1024 * 1024;

/// How long the solver may take to read a whole new player script, and to answer from one it
/// has already read.
const READ_TIME: Duration = Duration::from_secs(90);
const SOLVE_TIME: Duration = Duration::from_secs(20);
/// QuickJS memory and stack limits, and the stack of the thread it runs on. The solver
/// parses the whole player script recursively, so it needs a deep stack.
const JS_MEMORY: usize = 1536 * 1024 * 1024;
const JS_STACK: usize = 48 * 1024 * 1024;
const THREAD_STACK: usize = 64 * 1024 * 1024;

/// What Melo keeps from one version of YouTube's player script.
#[derive(Debug)]
pub(crate) struct Player {
    pub id: String,
    /// The signature timestamp, which the player request has to name so the scrambling
    /// matches this script.
    pub sts: u32,
    /// The player script with everything the solver doesn't need taken out.
    prepared: String,
}

/// Reads player scripts and solves challenges, keeping the current player in memory and on
/// disk.
pub(crate) struct Cipher {
    dir: PathBuf,
    current: Mutex<Option<Arc<Player>>>,
}

impl Cipher {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            current: Mutex::new(None),
        }
    }

    /// The player with this id, read once and then kept.
    pub fn player(&self, http: &Http, id: &str) -> Result<Arc<Player>> {
        if !is_player_id(id) {
            return Err(Error::Parse(format!("{id:?} is not a player id")));
        }
        let mut current = self.current.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(player) = current.as_ref().filter(|p| p.id == id) {
            return Ok(player.clone());
        }
        let player = Arc::new(match self.load(id) {
            Some(player) => player,
            None => self.read(http, id)?,
        });
        *current = Some(player.clone());
        Ok(player)
    }

    fn files(&self, id: &str) -> (PathBuf, PathBuf) {
        (
            self.dir.join(format!("{id}-tcl.js")),
            self.dir.join(format!("{id}-tcl.sts")),
        )
    }

    fn load(&self, id: &str) -> Option<Player> {
        let (js, sts) = self.files(id);
        let prepared = fs::read_to_string(js).ok()?;
        let sts = fs::read_to_string(sts).ok()?.trim().parse().ok()?;
        debug!(player = id, "player script read from disk");
        Some(Player {
            id: id.to_string(),
            sts,
            prepared,
        })
    }

    /// Downloads a player script and has the solver prepare it.
    fn read(&self, http: &Http, id: &str) -> Result<Player> {
        let url = format!("https://www.youtube.com/s/player/{id}/{PLAYER_PATH}");
        let script = http.get_text(&url, &[])?;
        if script.len() > MAX_PLAYER_BYTES {
            return Err(Error::Parse("the player script is too large".into()));
        }
        let sts = signature_timestamp(&script)
            .ok_or_else(|| Error::Parse("no signature timestamp in the player script".into()))?;
        let started = Instant::now();
        let output = run(
            json!({
                "type": "player",
                "player": script,
                "output_preprocessed": true,
                "requests": [],
            }),
            READ_TIME,
        )?;
        let prepared = output["preprocessed_player"]
            .as_str()
            .ok_or_else(|| Error::Parse("the solver could not read the player script".into()))?
            .to_string();
        info!(
            player = id,
            sts,
            seconds = started.elapsed().as_secs_f32(),
            "player script read"
        );
        if let Err(e) = self.save(id, sts, &prepared) {
            warn!(error = %e, "could not keep the player script on disk");
        }
        Ok(Player {
            id: id.to_string(),
            sts,
            prepared,
        })
    }

    /// Writes the prepared player and deletes older ones.
    fn save(&self, id: &str, sts: u32, prepared: &str) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let (js, sts_path) = self.files(id);
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path != js && path != sts_path {
                    let _ = fs::remove_file(path);
                }
            }
        }
        write_whole(&js, prepared.as_bytes())?;
        write_whole(&sts_path, sts.to_string().as_bytes())
    }
}

impl Player {
    /// Solves the stream's challenges: `n` and, for scrambled addresses, the signature.
    pub fn solve(&self, n: &[&str], sig: &[&str]) -> Result<Solved> {
        let mut requests = Vec::new();
        if !n.is_empty() {
            requests.push(json!({ "type": "n", "challenges": n }));
        }
        if !sig.is_empty() {
            requests.push(json!({ "type": "sig", "challenges": sig }));
        }
        if requests.is_empty() {
            return Ok(Solved::default());
        }
        let output = run(
            json!({
                "type": "preprocessed",
                "preprocessed_player": self.prepared,
                "requests": requests,
            }),
            SOLVE_TIME,
        )?;
        Solved::from_output(&output, !n.is_empty(), !sig.is_empty())
    }

    #[cfg(test)]
    pub(crate) fn for_tests(prepared: &str) -> Self {
        Self {
            id: "00000000".into(),
            sts: 20000001,
            prepared: prepared.into(),
        }
    }
}

/// The solver's answers, keyed by challenge.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Solved {
    pub n: Vec<(String, String)>,
    pub sig: Vec<(String, String)>,
}

impl Solved {
    fn from_output(output: &Value, n: bool, sig: bool) -> Result<Self> {
        let mut responses = output["responses"].as_array().into_iter().flatten();
        let mut take = |kind: &str| -> Result<Vec<(String, String)>> {
            let r = responses
                .next()
                .ok_or_else(|| Error::Parse(format!("the solver gave no {kind} answer")))?;
            if r["type"] != "result" {
                let error = r["error"].as_str().unwrap_or("unknown error");
                return Err(Error::Parse(format!(
                    "the solver could not undo the {kind} scrambling: {}",
                    first_line(error)
                )));
            }
            Ok(r["data"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                .collect())
        };
        Ok(Self {
            n: if n { take("n")? } else { Vec::new() },
            sig: if sig { take("signature")? } else { Vec::new() },
        })
    }

    pub fn n(&self, challenge: &str) -> Option<&str> {
        find(&self.n, challenge)
    }

    pub fn sig(&self, challenge: &str) -> Option<&str> {
        find(&self.sig, challenge)
    }
}

fn find<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// Runs the solver on `input` in a fresh QuickJS engine, on a thread with a deep stack.
fn run(input: Value, time: Duration) -> Result<Value> {
    let input = input.to_string();
    let worker = std::thread::Builder::new()
        .name("melo-solver".into())
        .stack_size(THREAD_STACK)
        .spawn(move || run_here(&input, time))
        .map_err(Error::Io)?;
    let text = worker
        .join()
        .map_err(|_| Error::Parse("the solver stopped unexpectedly".into()))??;
    let output: Value = serde_json::from_str(&text).map_err(|e| Error::Parse(e.to_string()))?;
    if output["type"] == "error" {
        let error = output["error"].as_str().unwrap_or("unknown error");
        return Err(Error::Parse(format!(
            "the solver could not read the player script: {}",
            first_line(error)
        )));
    }
    Ok(output)
}

fn run_here(input: &str, time: Duration) -> Result<String> {
    let fail = |e: rquickjs::Error| Error::Parse(format!("the solver failed to start: {e}"));
    let runtime = Runtime::new().map_err(fail)?;
    runtime.set_memory_limit(JS_MEMORY);
    runtime.set_max_stack_size(JS_STACK);
    let deadline = Instant::now() + time;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() > deadline)));
    let context = Context::full(&runtime).map_err(fail)?;
    context.with(|ctx| {
        let result: std::result::Result<String, String> = (|| {
            ctx.eval::<(), _>(SOLVER_LIB)
                .catch(&ctx)
                .map_err(|e| e.to_string())?;
            ctx.eval::<(), _>(PRELUDE)
                .catch(&ctx)
                .map_err(|e| e.to_string())?;
            ctx.eval::<(), _>(SOLVER_CORE)
                .catch(&ctx)
                .map_err(|e| e.to_string())?;
            ctx.globals()
                .set("__meloInput", input)
                .map_err(|e| e.to_string())?;
            ctx.eval::<String, _>("JSON.stringify(jsc.default(JSON.parse(__meloInput)))")
                .catch(&ctx)
                .map_err(|e| e.to_string())
        })();
        result.map_err(|e| {
            if Instant::now() > deadline {
                Error::Parse("the solver took too long".into())
            } else {
                Error::Parse(format!("the solver failed: {}", first_line(&e)))
            }
        })
    })
}

/// What the solver expects from its surroundings, as yt-dlp sets it up for QuickJS.
const PRELUDE: &str = r#"
function require(name) {
  const found = (lib?.lib ?? lib)[name];
  if (!found) throw `Missing library: ${name}`;
  return found;
}
if (typeof structuredClone !== "function") {
  globalThis.structuredClone = (x) => JSON.parse(JSON.stringify(x));
}
"#;

fn first_line(text: &str) -> &str {
    let line = text.lines().next().unwrap_or(text);
    let mut end = line.len().min(300);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    &line[..end]
}

/// The player id in a player script's address, such as `/s/player/1a2b3c4d/...`.
pub(crate) fn player_id_in(text: &str) -> Option<String> {
    let start = text.find("/s/player/")? + "/s/player/".len();
    let id: String = text[start..]
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    is_player_id(&id).then_some(id)
}

fn is_player_id(id: &str) -> bool {
    (8..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Finds `signatureTimestamp:12345` (or `sts:`) in a player script.
pub(crate) fn signature_timestamp(script: &str) -> Option<u32> {
    for key in ["signatureTimestamp", "sts"] {
        let mut rest = script;
        while let Some(at) = rest.find(key) {
            let after = rest[at + key.len()..].trim_start();
            if let Some(after) = after.strip_prefix(':') {
                let digits: String = after
                    .trim_start()
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if (5..=8).contains(&digits.len())
                    && let Ok(sts) = digits.parse()
                {
                    return Some(sts);
                }
            }
            rest = &rest[at + key.len()..];
        }
    }
    None
}

fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, bytes)?;
    fs::rename(part, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for a prepared player: the solver only needs `_result.n` and `_result.sig`.
    const FAKE: &str = r#"
        _result.n = (n) => n.split("").reverse().join("");
        _result.sig = (s) => s.slice(2) + s.slice(0, 2);
    "#;

    #[test]
    fn the_solver_runs_in_quickjs() {
        let player = Player::for_tests(FAKE);
        let solved = player.solve(&["abcdef", "xyz"], &["0123456789"]).unwrap();
        assert_eq!(solved.n("abcdef"), Some("fedcba"));
        assert_eq!(solved.n("xyz"), Some("zyx"));
        assert_eq!(solved.sig("0123456789"), Some("2345678901"));
    }

    #[test]
    fn a_missing_function_is_reported() {
        let player = Player::for_tests("_result.n = (n) => n;");
        let error = player.solve(&[], &["abc"]).unwrap_err().to_string();
        assert!(error.contains("signature"), "{error}");
    }

    #[test]
    fn a_solver_that_never_ends_is_stopped() {
        let player = Player::for_tests("_result.n = (n) => { for (;;) {} };");
        let started = Instant::now();
        let output = run(
            json!({
                "type": "preprocessed",
                "preprocessed_player": player.prepared,
                "requests": [{ "type": "n", "challenges": ["a"] }],
            }),
            Duration::from_millis(500),
        );
        assert!(output.is_err());
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn player_ids_and_timestamps() {
        assert_eq!(
            player_id_in(r#""PLAYER_JS_URL":"/s/player/6742b2b9/player_ias.vflset/en_US/base.js""#),
            Some("6742b2b9".into())
        );
        assert_eq!(player_id_in("/s/player/zz/base.js"), None);
        assert_eq!(
            signature_timestamp("var a={x:1,signatureTimestamp:20441001,y:2}"),
            Some(20441001)
        );
        assert_eq!(signature_timestamp("c.sts : 20441,"), Some(20441));
        assert_eq!(signature_timestamp("sts:12"), None);
    }

    #[test]
    fn players_are_kept_on_disk_and_old_ones_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let cipher = Cipher::new(dir.path().to_path_buf());
        cipher.save("aaaaaaaa", 20000001, FAKE).unwrap();
        cipher.save("bbbbbbbb", 20000002, FAKE).unwrap();
        assert!(cipher.load("aaaaaaaa").is_none());
        let player = cipher.load("bbbbbbbb").unwrap();
        assert_eq!(player.sts, 20000002);
        assert_eq!(player.prepared, FAKE);
    }
}
