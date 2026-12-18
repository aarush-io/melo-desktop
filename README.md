# Melo Desktop

Melo for Windows, macOS and Linux, built on a Rust core with a Tauri shell.

This is the desktop sibling of [Melo for Android](https://github.com/aarush-io/melo). It is early work: the app opens, keeps its settings and themes, and builds for all three systems, but it does not play music yet.

## Layout

```
crates/
  melo-models/    shared types with no platform code (settings today)
  melo-library/   SQLite storage: migrations and settings
app/              Svelte 5 + TypeScript UI, built with Vite
  src/styles/     design tokens (tokens.css) and base styles
  src-tauri/      the Tauri v2 shell: IPC commands, logging, app state
```

All logic lives in the `crates/` workspace, which never imports Tauri. The shell only turns UI calls into core calls and core events into UI updates. More crates (`melo-engine`, `melo-youtube`, `melo-spotify`, `melo-analysis`, `melo-os`, `melo-net`) arrive with the milestones that need them.

## Run in dev mode

Dev mode keeps one Melo window open and updates it as the code changes, so you set things up once and then just edit, save and look.

### One-time setup

1. Install [Rust](https://rustup.rs) (stable, 1.92 or newer) and [Node.js](https://nodejs.org) 22.
2. Install the system libraries Tauri needs. The [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) page has the full list for each system.
   - **Windows:** Microsoft C++ Build Tools with "Desktop development with C++". WebView2 already comes with Windows 10 and 11.
   - **macOS:** the Xcode command line tools, with `xcode-select --install`.
   - **Debian or Ubuntu:**

     ```sh
     sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libasound2-dev build-essential
     ```

   - **Other Linux:** the packages on the Tauri page, plus the ALSA headers for audio (`alsa-lib-devel` on Fedora, `alsa-lib` on Arch).
3. Get the code and install the UI packages:

   ```sh
   git clone https://github.com/aarush-io/melo-desktop.git
   cd melo-desktop/app
   npm ci
   ```

### Start it

From the `app` folder:

```sh
npm run tauri dev
```

This starts the Vite dev server on port 1420, compiles the Rust side and opens the window. The first start compiles every crate and takes a few minutes; later starts only rebuild what changed. Stop it with Ctrl+C in the terminal.

Dev mode uses the same data folders as an installed Melo (see [Where Melo keeps its files](#where-melo-keeps-its-files)), so your settings, library and sign-in carry over.

### What updates by itself

- **UI changes** (`app/src/`): show up in the open window as soon as you save, without a restart.
- **Rust changes** (`app/src-tauri/` or any crate in `crates/`): Tauri rebuilds and restarts the app by itself. Playback stops on the restart; your data stays.
- **New changes from GitHub:** run `git pull` in the `melo-desktop` folder while dev mode is running, and the app picks them up the same way. If the pull changed `app/package.json` or `app/package-lock.json`, stop dev mode, run `npm ci` and start it again.

`npm run dev` alone serves only the UI in a browser, with settings kept in memory, which is handy for styling work.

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
