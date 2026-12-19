# Melo Desktop

Melo for Windows, macOS and Linux, built on a Rust core with a Tauri shell.

This is the desktop sibling of [Melo for Android](https://github.com/aarush-io/melo). It plays your own music, YouTube Music and Spotify, with synced lyrics, an equalizer, downloads for offline listening, Melo Together rooms, scrobbling, add-ons and backups that move to and from the Android app. The UI is in English, German, Spanish, French, Italian and Brazilian Portuguese.

## Layout

```
crates/
  melo-models/    shared types with no platform code
  melo-library/   SQLite storage: migrations, settings and the music library
  melo-engine/    decoding, gapless playback, crossfade, the equalizer and output
  melo-stream/    reading a song file while it is still downloading
  melo-player/    the queue, shuffle and repeat
  melo-youtube/   YouTube Music search, pages and audio
  melo-spotify/   Spotify sign-in, library and matching songs to YouTube Music
  melo-lyrics/    synced lyrics from LRCLIB
  melo-net/       Melo's own web services and the shared HTTP client
  melo-together/  Melo Together rooms
  melo-scrobble/  Last.fm, Libre.fm and ListenBrainz
  melo-addons/    add-on search and Direct Source Stream
  melo-backup/    backups in the Android app's format
app/              Svelte 5 + TypeScript UI, built with Vite
  src/styles/     design tokens (tokens.css) and base styles
  src/locales/    translations, keyed by the English text
  src-tauri/      the Tauri v2 shell: IPC commands, logging, app state
packaging/        Flatpak and winget manifests
```

All logic lives in the `crates/` workspace, which never imports Tauri. The shell only turns UI calls into core calls and core events into UI updates.

## Getting started

You need Rust (stable, 1.92 or newer), Node.js 22 and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system. On Debian or Ubuntu:

```sh
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev build-essential
```

Then:

```sh
cd app
npm ci
npm run tauri dev      # run the app with live reload
```

`npm run dev` alone serves the UI in a browser, with settings kept in memory, which is handy for styling work.

## Checks

```sh
cd app && npm run check && npm run build && cd ..
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the same checks on Windows, macOS and Linux, checks every crate's licence with `cargo-deny`, and builds installable packages for each system. Packages are kept as workflow artifacts for 14 days. They are not signed yet.

## Building packages

```sh
cd app
npx tauri build                                        # packages for this system
npx tauri build --target universal-apple-darwin        # macOS, Intel and Apple silicon
```

Output lands in `target/release/bundle/` (or `target/<target>/release/bundle/`).

## Where Melo keeps its files

| | Windows | macOS | Linux |
|---|---|---|---|
| Database (`melo.db`) | `%APPDATA%\in.melo` | `~/Library/Application Support/in.melo` | `~/.local/share/in.melo` |
| Logs (`melo.*.log`, 7 days) | `%LOCALAPPDATA%\in.melo\logs` | `~/Library/Logs/in.melo` | `~/.local/share/in.melo/logs` |

Set `MELO_LOG` (same syntax as `RUST_LOG`, for example `MELO_LOG=debug`) for more detail.

## Database changes

Schema changes are SQL files in `crates/melo-library/migrations/`, named `V<number>__<name>.sql`. They run in order when the app starts. Never edit a migration that has shipped; add a new one.

## Working with Melo for Android

- **Spotify protocol notes** live in the Android repo's [`protocol/`](https://github.com/aarush-io/melo/tree/main/protocol) folder. That is the single reference; this repo links to it rather than copying it.
- **The AutoMix analyzer** (`native/` in the Android repo) and shared JSON test fixtures will be pulled in as a git submodule pinned to a Melo release, when the milestones that use them start.
- **Backends** (Melo Together and the stats API) are shared as they are; the desktop app reports itself as platform `pc`.

## Licence

GPL-3.0, the same as Melo for Android. See [LICENSE](LICENSE).
