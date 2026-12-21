<div align="center">

# Melo for Desktop

**Your music, YouTube Music and Spotify in one fast, quiet player.**
Windows · macOS · Linux

[![CI](https://github.com/aarush-io/melo-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/aarush-io/melo-desktop/actions/workflows/ci.yml)
![Version](https://img.shields.io/badge/version-1.0.0-3ddc97)
![Licence](https://img.shields.io/badge/licence-GPL--3.0-blue)
![Rust](https://img.shields.io/badge/core-Rust-orange)
![Tauri](https://img.shields.io/badge/shell-Tauri%20v2-24c8db)

</div>

Melo is the desktop sibling of [Melo for Android](https://github.com/aarush-io/melo). A Rust core does the playing and a Svelte UI sits on top, so it starts quickly and stays light. Backups move to and from the Android app, and both apps share the same Melo Together rooms.

## Features

| | |
|---|---|
| **Play anything** | Files on your computer, YouTube Music, and your Spotify library and Liked Songs (matched to YouTube Music). Songs start while they are still downloading. |
| **Sounds right** | Gapless playback, crossfade, a graphic equalizer with presets, and bit-perfect output. |
| **Lyrics** | Synced lyrics from LRCLIB. The line being sung is brightest, with a full-screen mode. |
| **Home that knows you** | Pins in the sidebar, Speed Dial, Jump back in, Quick picks, and right-click menus on every song, album, artist and playlist. |
| **Offline** | Downloads with tags and lyrics, and an offline mode. |
| **Together** | Listen in sync with friends in Melo Together rooms, shared with Melo for Android. |
| **Scrobbling** | Last.fm, Libre.fm and ListenBrainz. |
| **Make it yours** | Light, Dark and Black themes, colour from the cover, a mini-player, global hotkeys, a command palette (Ctrl+K) and add-ons. |
| **Your language** | English, German, Spanish, French, Italian and Brazilian Portuguese. |

## Install

Packages for Windows, macOS and Linux are built by CI on every change to `main`. They are kept as workflow artifacts for 14 days and are not signed yet. A Flatpak and a winget manifest live in [`packaging/`](packaging/).

## Build from source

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

`npm run dev` alone serves the UI in a browser with settings kept in memory, which is handy for styling work.

To build packages:

```sh
npx tauri build                                        # packages for this system
npx tauri build --target universal-apple-darwin        # macOS, Intel and Apple silicon
```

Output lands in `target/release/bundle/`.

## How it is put together

All logic lives in the `crates/` workspace, which never imports Tauri. The shell only turns UI calls into core calls and core events into UI updates.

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
  src-tauri/      the Tauri v2 shell: IPC commands, logging, app state
packaging/        Flatpak and winget manifests
services/
  update-service/ the Cloudflare Worker that hands private betas to testers, and its admin command
```

## Contributing

Run the same checks CI does before you push:

```sh
cd app && npm run check && npm run build && cd ..
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs them on Windows, macOS and Linux and checks every crate's licence with `cargo-deny`.

### Looking at the UI

`npm run dev` in `app/` serves the UI in a browser. Add `?demo` to the address
(`http://localhost:1420/?demo&theme=dark&surface=glass&view=now`) for a made-up library, a song
playing, a queue and lyrics, so every screen has something to show. `http://localhost:1420/gallery.html`
shows every style, mode and screen side by side. `npm run check` also fails when a component
writes a colour, corner, shadow or outline straight into its CSS instead of using a token from
`app/src/styles/tokens.css`, and when a theme's text colours fall under the contrast limits.


Schema changes are SQL files in `crates/melo-library/migrations/`, named `V<number>__<name>.sql`, run in order at startup. Never edit a migration that has shipped; add a new one.

## Releases and the private beta

A version tag builds signed packages in GitHub Actions (`.github/workflows/release.yml`). `v1.2.3` makes a draft release on this repository's Releases page, which stable copies of Melo update from once it is published. `v1.2.3-beta.1` goes, after approval, to a private builds repository, and testers who joined with a code get it through the update service. How it fits together, how to set it up and how to make codes: [services/update-service/README.md](services/update-service/README.md).

<details>
<summary><b>Where Melo keeps its files</b></summary>

| | Windows | macOS | Linux |
|---|---|---|---|
| Database (`melo.db`) | `%APPDATA%\in.melo` | `~/Library/Application Support/in.melo` | `~/.local/share/in.melo` |
| Logs (`melo.*.log`, 7 days) | `%LOCALAPPDATA%\in.melo\logs` | `~/Library/Logs/in.melo` | `~/.local/share/in.melo/logs` |

Set `MELO_LOG` (same syntax as `RUST_LOG`, for example `MELO_LOG=debug`) for more detail.

</details>

<details>
<summary><b>Working with Melo for Android</b></summary>

- **Spotify protocol notes** live in the Android repo's [`protocol/`](https://github.com/aarush-io/melo/tree/main/protocol) folder, the single reference.
- **The AutoMix analyzer** and shared JSON test fixtures will come in as a git submodule pinned to a Melo release.
- **Backends** (Melo Together and the stats API) are shared as they are; the desktop app reports itself as platform `pc`.

</details>

See the [changelog](CHANGELOG.md) for what is new.

## Licence

GPL-3.0, the same as Melo for Android. See [LICENSE](LICENSE).
