# ADR-0008: The desktop app is a thin Tauri 2 shell around the same page; signed updates from GitHub Releases

- **Status:** accepted
- **Date:** 2026-12-10
- **Deciders:** ARCH, UX
- **Related:** BLUEPRINT D4, §1.2, §3 (stack); ADR-0001 (licenses); TODO stage 37

## Context

BLUEPRINT D4 chose Tauri 2 on WebView2 for the Windows app, with native services planned behind it: file I/O, the symbolic sidecar, handwriting recognition, the named pipe for `lemma mcp --attach`. Until now the only way to use the app was the single-file playground, opened from `file://` in a browser.

By stage 37 the page already does what a desktop app needs for documents. It opens and saves `.lemma` files with the File System Access API, keeps its history and settings in the browser's storage, and prints. WebView2 is Chromium, so all of that works in it unchanged. What people still lack is the app itself: an installer, a Start-menu entry, a window of its own, and updates.

Two constraints:

- **FOSS only** (ADR-0001 and the project's rules). No paid update service, no proprietary installer SDK, no code-signing service the project would have to pay for.
- **The main CI stays fast and cross-platform.** The Tauri crates bring WebView2/WRY, Windows bindings and roughly 400 dependencies. Clippy and `cargo test --workspace` on every push should not compile them.

## Decision

- **A thin shell.** `shell/tauri` is a Tauri 2 app whose window loads the built page (`app/dist`). It adds no commands, and the page's capability grants no permissions: the page uses web APIs only, exactly as in the browser. HTML5 drag and drop goes to the page (`dragDropEnabled: false`).
- **Its own Cargo workspace.** `shell/tauri/Cargo.toml` declares `[workspace]`, and the root workspace excludes it. A separate workflow (`desktop.yml`) lints and tests it on Windows when it changes, and builds the installers when a `v*` tag is pushed.
- **Installers:**
  - an NSIS setup, installed per user so no administrator rights are needed;
  - an MSI, for managed installs.
  
  Both install the WebView2 runtime with Microsoft's bootstrapper if it is missing. The release is a draft until a maintainer publishes it.
- **Updates.** The update check uses `tauri-plugin-updater` (MIT/Apache-2.0):
  - Each release carries a `latest.json` and the installers' signatures (minisign).
  - At start the app reads `latest.json` from the latest GitHub release. If a newer version is there, the app shows a dialog. It downloads nothing unless the user chooses **Install**, and it checks the download's signature against the public key built into the app before running it.
  - A failed check is silent.
  - `MATHFORGE_NO_UPDATE=1` turns the check off entirely: no request is made.
  - The private key lives outside the repository: on the maintainer's machine and in the `TAURI_SIGNING_PRIVATE_KEY` secret.
- **A strict CSP.** The page may load only its own scripts and the engine's wasm (`'wasm-unsafe-eval'`), images and fonts from itself or `data:`/`blob:`, and WebSockets to `127.0.0.1` (the AI link). Nothing else is reachable from the page.

## Consequences

- The desktop app and the playground run the same page and the same engine, so a file computes the same everywhere (P4). A fix to the page reaches both.
- Updates are free to host: GitHub Releases serves them.
- The update check is the app's only network request, and it is disclosed in the README together with the way to turn it off.
- Updates are authenticated by the minisign key, not by Authenticode. The installers are **not code-signed**, so Windows SmartScreen warns on first install until the project has a free signing route (for example SignPath's program for open-source projects). The warning appears on downloads only, not on updates the app installs itself.
- The shell does not yet provide the planned native services:
  - **Symbolic answers:** the bundled Python sidecar. `->` lines still need the CLI.
  - **Handwriting recognition.**
  - **The named pipe** for `lemma mcp --attach`. The AI link still uses the WebSocket, which the CSP allows.
  - **File associations:** opening a `.lemma` file from Explorer. A path given by the OS can't become a File System Access handle, so the page could not save back to it; this needs a small file API in the shell.
  
  Each is an addition to the shell, not a change to this decision.
- **macOS and Linux:** the shell builds there with the same configuration, but releases are Windows-only for now (macOS is first in BLUEPRINT §3's post-1.0 sequence).
