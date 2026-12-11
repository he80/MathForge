# MathForge desktop app (Tauri 2)

The Windows app: the `app/` page in a window of its own (WebView2), with an installer and updates. The page is the same one the playground ships, so files open, save and compute exactly as they do there. See [ADR-0008](../../docs/adr/0008-desktop-shell-tauri-updater.md) for the design.

This folder is its own Cargo workspace: `cargo` commands at the repository root never build it.

## Build

You need:

- Rust;
- Node.js;
- `wasm-bindgen` (see `app/scripts/build-engine.mjs`);
- on Windows, the WebView2 runtime, which Windows 11 includes.

```sh
cd app && npm ci                 # the page's dependencies
cd ../shell/tauri && npm ci      # the Tauri CLI, locally
npm run dev                      # the app, with the page from Vite's dev server
npm run build                    # target/release/MathForge.exe and the installers
npm run smoke                    # starts the built app: page, engine, CSP, Save/Open
```

`npm run build` builds the page first (`app/`: `npm run build`). It then writes these files under `target/release/bundle/`:

- `nsis/MathForge_<version>_x64-setup.exe`, a per-user install with no administrator rights;
- `msi/MathForge_<version>_x64_en-US.msi`.

**The updater key.** Building the updater files needs the private key that matches the `pubkey` in `tauri.conf.json`:

```sh
TAURI_SIGNING_PRIVATE_KEY=<path or contents> TAURI_SIGNING_PRIVATE_KEY_PASSWORD= npm run build
```

Without the key, build with `npm run tauri build -- --config '{"bundle":{"createUpdaterArtifacts":false}}'`.

## Releases and updates

`.github/workflows/desktop.yml` builds the installers when a tag `v<version>` is pushed and makes a **draft** release with them, their signatures and `latest.json`. Before tagging, set the version in `tauri.conf.json`, `Cargo.toml` and `package.json`. Once a maintainer publishes the draft, installed apps offer the update on their next start.

How the update check behaves:

- The app asks `https://github.com/he80/MathForge/releases/latest/download/latest.json` for the newest version. This is its only network request.
- If a newer version is there, a dialog offers it. Nothing is downloaded unless the user chooses **Install**.
- The download is checked against the public key in `tauri.conf.json` before it runs.
- The app closes, the installer runs without questions (`passive`), and the new version opens.
- A failed check is silent.
- **`MATHFORGE_NO_UPDATE=1`** turns the check off entirely.

**Signing keys.** If the key is lost, make a new pair with `npm run tauri signer generate -- -w <path>`. Then:

1. Put the new public key in `tauri.conf.json`.
2. Set the `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` repository secrets.
3. Tell users of older versions to install the next release by hand: their apps won't accept updates signed with the new key.

## Not yet

- **Code signing.** The installers aren't Authenticode-signed, so SmartScreen warns on first install.
- **File associations:** double-clicking a `.lemma` file.
- **The planned native services:**
  - symbolic answers through a bundled Python;
  - handwriting recognition;
  - the named pipe for `lemma mcp --attach`.
- **macOS and Linux releases.** The shell builds there, but there are no releases yet.
