# Math Notebook & Engineering Solver Suite — Kickoff Blueprint

> Product name **MathForge** (repository [he80/MathForge](https://github.com/he80/MathForge)). The engine keeps the codename **Lemma**: the `lemma` command, the `lemma-*` crates, the `.lemma` file extension and the MCP server name.
> Status: Draft v0.3 — scope update: live dependencies, dual solver modes, inline plotting, offline publication exports, handwrite-to-solve, AI integration (CLI + MCP). See §0.1. Date: 2026-11-27.
> **Licensing: free and open source.** Code is `MIT OR Apache-2.0`; docs and unit data are CC BY 4.0; handwriting model weights are released openly. No paid tiers.
> Detailed specs: [SPEC-001 Math Document Model](specs/SPEC-001-math-document-model.md), [SPEC-011 Geometry Diagrams & Proofs](specs/SPEC-011-geometry-and-proofs.md).
> v0.4 (2026-11-28): adds the Interactive Geometry Sketch & Proof module (§0.2, §2.6).
> Owners are tagged per section: **[CPO]** Product · **[ARCH]** Systems Architect · **[MATH]** CAS/Units Lead · **[ML]** Handwriting Lead · **[UX]** Design Lead · **[QA]** QA & Domain Specialist.

---

## 0. Decisions at a Glance

| # | Decision | Choice | Owner |
|---|----------|--------|-------|
| D1 | 3 apps vs 1 platform | **One modular app.** All modules (Ink, Math Entry, Calc, Symbolic) are included and free. Modules organize the code; they don't gate features | CPO |
| D2 | Core language | **Rust** core, compiled to **WASM** and run inside the UI process on every platform | ARCH |
| D3 | UI | **TypeScript** UI (React for app chrome; custom renderers for pages, ink and plots). Math *layout* is computed in the Rust core (D14) and drawn by the UI | ARCH/UX |
| D4 | Windows shell | **Tauri 2 on WebView2** (Chromium), with native Rust services for file I/O, HWR and symbolic math | ARCH |
| D5 | Ink latency | Chromium **Delegated Ink Trails** + `getPredictedEvents()` + desynchronized canvas; native overlay is the fallback if the M0 latency gate fails | ARCH/UX |
| D6 | Math editor | **Build our own** structured (tree) editor. MathLive is only a reference and spike | UX/ARCH |
| D7 | Units & numeric engine | **Build our own** in Rust: dimension type checker, exact-rational conversion factors, reactive dependency graph | MATH |
| D8 | Symbolic CAS | Pluggable `SymbolicBackend`. **SymPy sidecar** for v1 (BSD, broad coverage). **Giac** (GPL-3) is an optional plugin, distributed separately. Symbolica is excluded (not open source) | MATH |
| D9 | Handwriting math | `InkRecognizer` interface. v1 engine is **our own open model (ONNX) with published weights**. Commercial engines (MyScript, Mathpix) can't be bundled; at most they're optional bring-your-own-key plugins | ML |
| D10 | File format | **Single-file ZIP container** with JSON documents, binary stroke streams, semantic math AST and cached render/results. Fully documented and versioned | ARCH |
| D11 | Sync | Offline-first. Stable IDs and an op-log from day 1; **CRDT (Loro / Yrs / Automerge) chosen at the sync milestone**, not in the MVP critical path | ARCH |
| D12 | MVP build order | Notebook + raw ink → **keyboard math → live units/solver → HWR conversion**. HWR needs the semantic math model as its target, so it lands after it; ML work starts in M0 | CPO |
| D13 | License (**confirmed**) | First-party code `MIT OR Apache-2.0`. Everything free. No telemetry by default. GPL components only as optional, separately distributed plugins | CPO/ARCH |
| D14 | Math layout location | **Rust core** (`lemma-layout`: OpenType `MATH` table + rustybuzz shaping). The UI draws positioned glyphs. Screen, PDF, DOCX fallbacks, CLI and MCP previews are identical | ARCH |
| D15 | Export pipeline | One **Export IR** in core. Writers: **PDF** (own writer on the Export IR, STIX Two fonts; Typst was the plan, see ADR-0003), **DOCX** with native **OMML** equations, **LaTeX** with `siunitx`, plus Markdown/HTML. All headless and offline | ARCH |
| D16 | Solver modes | `student` / `engineer` notebook setting. Modes change **presentation and diagnostic strictness only — never values** | MATH/UX |
| D17 | Step-by-step engine | Own rule-based `lemma-steps` (Rust) with **verification of every step**; SymPy `integral_steps` for integrals. Unverified steps are never shown | MATH |
| D18 | Plotting | Own sampler + scene builder in core (adaptive, discontinuity-aware, unit-aware axes). UI renders the scene with Canvas2D for interaction; exporters render the same scene as SVG/PDF | MATH/UX |
| D19 | AI integration | **`lemma` CLI + MCP server** (`lemma mcp`) on the headless core. AI drafts, the engine computes. AI edits are reviewable, undoable transactions. No bundled model, no cloud call | ARCH/CPO |
| D20 | Geometry engine | Own `lemma-geometry` in the Rust core: construction DAG, robust predicates, same scene renderer as plots | MATH |
| D21 | Diagram ↔ math link | `geo` reference atoms that point to diagram objects by **ID** (labels render live), never by label text | ARCH |
| D22 | Proofs | Structured `proof` region (Given / Prove / steps / reasons / premises). The theorem library is data (`theorems.toml`, CC BY) with curriculum profiles | MATH/QA |
| D23 | Proof validation | Five levels (form, premises, configuration, truth in figure, generic truth); **never a false ✗**; V1–V4 in 1.0 (V4 on constrained figures) | MATH |
| D24 | Constraint solver | CAD-style constraints and dimensions **in 1.0**, with our own Levenberg–Marquardt solver plus degrees-of-freedom analysis in `lemma-geometry`. GPL/LGPL CAD solvers are excluded by the license policy | MATH |
| D25 | Worksheet protection | Password → Argon2id → XChaCha20-Poly1305 for answer keys and guided answers; salted slow-hash **commitments** for offline auto-check; Ed25519 signatures for tamper *evidence*. Limits are stated in the UI | ARCH |

### 0.1 Scope update v0.3 — what changed and the new trade-offs

| # | New requirement | Designed in | Main trade-off or risk it introduces |
|---|-----------------|-------------|--------------------------------------|
| R1 | Live variable dependencies (spreadsheet-like recalc in a readable document) | §2.3 *Live dependency UX* | The reactive DAG was already planned. New: per-keystroke recalc, change highlighting, an inputs panel, value scrubbing. **Trade-off:** instant feedback vs heavy work (solves, plots, symbolic) → those go async, show "stale" briefly, and are debounced |
| R2 | Dual solver modes (Student steps / Engineer results) | §2.4 | The **step engine is a new, large component**, and a wrong step does more harm than no step. Mitigation: every step is verified, coverage is deliberately limited, and anything uncovered falls back to "steps not available". Rule: **modes never change values** |
| R3 | Inline interactive 2D plotting | §2.5 | Building our own sampler/renderer (units, identical exports, headless CLI) is more work than a charting library. Sampling must handle asymptotes, gaps and aliasing correctly |
| R4 | 100% offline + PDF/LaTeX/DOCX exports | §1.4, §1.5 | **Architectural change:** math layout moves from TS into the Rust core (D14) so screen and every export look identical and the CLI can render headlessly. Adds a large dependency (Typst, 0.x API → pinned and wrapped). DOCX/OMML can't express everything → per-construct image fallback |
| R5 | Handwrite-to-solve bridge | §2.1 *Handwrite-to-solve* | Mostly UX on top of SPEC-001 (keep-ink regions are already ordinary math regions). **Risk:** a misrecognized symbol produces a confident wrong answer → confidence gating and an always-visible "interpreted as" line |
| R6 | AI integration: CLI + MCP | §1.6 | Forces a clean headless core (a benefit). **New risks:** prompt injection through shared notebooks, and plausible-but-wrong AI-authored equations → review queue, "AI-drafted" badges, scoped access. Stays optional, so the offline promise holds |
| — | Schedule | §3 | +4 weeks to 1.0 (≈ week 42) at the same team size, with explicit cut lines if late. M0 gains spikes S7 (export + layout) and S8 (CLI + MCP) |

### 0.2 Scope update v0.4 — Interactive Geometry Sketch & Proof module

| # | New requirement | Designed in | Main trade-off or risk it introduces |
|---|-----------------|-------------|--------------------------------------|
| G1 | Easy geometry sketch tool with auto-labels; teachers embed diagrams in worksheets | §2.6, SPEC-011 §2, §8 | **Own construction engine** instead of embedding an existing dynamic-geometry library. More work, but stable IDs, headless export and license compatibility require it |
| G2 | Given-data markup (ticks, arcs, right-angle squares, parallel arrows, highlights) | SPEC-011 §3 | Markup is stored as **facts**, so it syncs with the proof's Given list. In 1.0 facts are *asserted*, not enforced on the figure (constraint solver in v1.x), which limits how strongly a figure can be checked |
| G3 | Click-to-insert references (tap `AB`, type `=`, tap `CD`) | SPEC-011 §4 | **New `geo` atom in the math tree (SPEC-001 change).** The insertion context decides between segment form and length form; ambiguity is handled by cycling and a chooser, never by guessing silently |
| G4 | Given/Prove proof blocks, two-column default, paragraph option | SPEC-011 §5 | Two-column proofs are structured and checkable. **Free-form paragraph proofs are not validated.** Switching back from free prose loses one side, and the UI asks |
| G5 | Smart reason/theorem dropdown + validation | SPEC-011 §6–7 | The theorem library has to cope with curriculum variation (names, postulate vs theorem). Validation must never give a false ✗, so hand-drawn figures often get **?** instead of a verdict |
| — | Schedule | §3 | A parallel geometry track. It needs **+1 engineer** to keep 1.0 at about week 42; otherwise geometry ships in 1.1 (≈ +10 weeks) |

### 0.3 Scope update v0.5 — CAD constraints, auto-check, guided answers, protection

| # | New requirement | Designed in | Main trade-off or risk it introduces |
|---|-----------------|-------------|--------------------------------------|
| G6 | Shape builder with **CAD-style constraints** | §2.6, SPEC-011 §2.4 | The constraint solver moves from v1.x into 1.0 (≈ +4 weeks on the geometry track). CAD concepts can overwhelm students, so **Free mode stays the student default** and Constrained mode is the teacher default |
| G7 | **Dimension tool** with real scale and **hideable dimensions** | SPEC-011 §2.4 | Dimensions can be notebook variables (`L`), which links the figure into the dependency graph. Hidden dimensions still constrain, so the UI must show that something is constraining |
| G8 | **Auto-check** of student answers | SPEC-011 §8.2, §8.4 | Offline checking without storing the answer needs hashed commitments. **Small answer spaces can be guessed by trying values**, and the UI says so |
| G9 | **Guided answers** written by the teacher | SPEC-011 §8.3 | Released one step at a time by attempts or by a teacher-issued code. Date-based release isn't possible offline |
| G10 | **Password-locked** answers and locked content | SPEC-011 §8.4 | In an open format and an open-source app, a password can only *encrypt* (keys, guides) and *sign* (locks); it cannot prevent editing. Edits are **detected, not prevented** |

---

## 1. Product Strategy & Architecture

### 1.1 One platform, not three apps **[CPO]**

The three products in the brief are not a linear ladder:

- **P1 (Handwriting)** and **P2 (Keyboard)** are *two input methods* for the same document.
- **P3 (Solver)** is a *capability layered on the math model* that both inputs produce.
- Recognized handwriting is only useful if it lands in the same semantic math model that P2 edits and P3 computes.

Three separate apps would mean three document models, three file formats and constant conversion between them. Users would also hit a wall when a student who handwrites wants to compute something.

**Recommendation:** one codebase and one file format, split into feature **modules**:

| Module | Contents | Brief mapping |
|--------|----------|---------------|
| `core` | Notebooks, pages, templates, text, raw ink capture, PDF export | Shared |
| `ink-recognition` | Math and text HWR, ink→math conversion, ink search | P1 |
| `math-entry` | Structured math editor, palettes, slash commands, LaTeX in/out | P2 |
| `calc` | Live evaluation, units, dimension checking, numeric solve, plots | P3 |
| `symbolic` | Symbolic simplify, solve, diff and integrate via the CAS backend | P3+ |

**Everything is free.** Modules are a code-organization boundary, not a paywall. Each one registers its commands, panels and region types through a module registry. Modules are still useful:

- An admin policy or **exam mode** can turn modules off (e.g., solver off during a test; see §4).
- Contributors can work on one module without touching the others.
- Builds can leave out heavy parts (e.g., a "lite" web build without the symbolic engine).
- Cached results and typeset math are stored in the file, so any viewer, even one without the engine (a web preview, an exporter), can show a worksheet.

#### Open-source model

| Topic | Decision |
|-------|----------|
| Code license | `MIT OR Apache-2.0` (the Rust norm) for all first-party code. Permissive, so schools, universities and companies can deploy it freely and embed parts (e.g., the units engine) elsewhere. Apache-2.0 adds a patent grant |
| Alternative considered | GPL-3.0 keeps forks open and allows linking Giac directly, but discourages embedding and institutional reuse. Revisit only if proprietary forks become a real problem |
| Docs, unit database, examples | CC BY 4.0 |
| HWR model weights | Open license (Apache-2.0 or CC BY). Training data must therefore allow redistributing the weights (§2.1) |
| Telemetry | None by default. Opt-in crash reports only |
| Governance | Public repo from M1. RFC process for format and spec changes (`docs/specs/`). CONTRIBUTING, Code of Conduct, DCO sign-off, REUSE/SPDX headers |
| Trademark | Register the project name and publish a trademark policy, so forks can't pass themselves off as the official app |
| Funding (no paid features) | Open-source and education grants (e.g., NLnet), GitHub Sponsors or Open Collective, university and industry sponsorship |
| Code signing | A free open-source signing program (e.g., SignPath Foundation) for Windows binaries |

### 1.2 Cross-platform tech stack **[ARCH]**

#### Options considered

| Option | Ink latency (Win) | Code reuse → Mac / Web / Android | Math editor effort | CAS / numerics fit | Verdict |
|--------|-------------------|----------------------------------|--------------------|--------------------|---------|
| **A. Rust core (WASM) + TS UI in Tauri/WebView2** | Good: Delegated Ink Trails, prediction, desync canvas. Must be proven in M0 | **Highest**: the web UI *is* the web product; core runs identically everywhere | Medium (DOM/Canvas layout) | Rust numerics are excellent; symbolic via sidecar | **Chosen** |
| B. C++ core + Qt 6 (QML) | Very good (native tablet events) | Good for desktop and Android; Qt for WASM is heavy and immature for a product web app | High (custom QML math layout) | C++ CAS options (SymEngine, Giac) | Strong runner-up. LGPL obligations or a costly commercial license |
| C. Rust core + native UI per OS (WinUI 3 / SwiftUI / Compose / Web) | Best (DirectInk) | **Lowest**: four UIs, four math editors | 4× | Good | Too expensive for a startup |
| D. Flutter + Rust core (FFI) | Good | Good, but the web build is weak for text and editing | High (no mature math editing) | Good | Text and IME editing in Flutter is a known pain point |
| E. Electron + Rust (napi) | Same as A | Same as A, with identical Chromium on macOS | Same as A | Same as A | **Fallback shell for macOS** if WebKit causes trouble |
| F. .NET / Avalonia | Good on Windows | Avalonia WASM is limited; Android OK | High | Weak .NET CAS ecosystem | No |

#### Why A

1. **Determinism across platforms.** The Rust core is compiled to WASM and runs inside the WebView on desktop, web and Android. The same file computes bit-identical results everywhere. This is a selling point for engineers. To get it, use a pure-Rust `libm`, not the platform math library.
2. **The web product comes almost free**: same UI and core, with a different host.
3. **The native layer stays thin.** It only does what WASM cannot: file system, GPU ML inference, the symbolic sidecar, OS integration (pen buttons, file associations, licensing).
4. **Escape hatches.** If WebView ink latency fails the M0 gate, a native ink surface (DirectComposition + `Windows.UI.Input.Inking` / Win2D) is composited over the WebView. Only the ink layer is native.

#### Architecture layers

```
┌───────────────────────── UI (TypeScript) ─────────────────────────┐
│ App chrome (React) │ Page renderer │ Math editor │ Ink renderer   │
│ Command palette    │ Plots         │ Palettes    │ Gesture engine │
└───────────────▲───────────────────────────────────────────────────┘
                │  typed bindings (wasm-bindgen, generated TS types)
┌───────────────┴─────────── lemma-core (Rust → WASM, in a Worker) ─┐
│ doc model + op log + undo │ math tree + parsers (linear, LaTeX)   │
│ units/dimension checker   │ evaluator + reactive dependency DAG   │
│ numeric solvers           │ steps engine (Student mode)           │
│ math layout (OpenType)    │ plot sampler + scene builder          │
│ file + text formats       │ export IR → PDF / DOCX / LaTeX        │
│ module registry           │ AI provenance + review queue          │
│ geometry engine + proofs  │ theorem library + proof checker       │
└───────────────▲───────────────────────────────────────────────────┘
                │  host service interface (async, message-based)
┌───────────────┴──────────────── Host services (per platform) ─────┐
│ Windows/macOS: Tauri (Rust) │ Web: browser APIs + cloud │ Android  │
│  • filesystem, autosave, file assoc.  • HWR (ONNX Runtime: DirectML│
│  • symbolic sidecar (SymPy)            / CoreML / NNAPI / WebGPU)  │
│  • low-latency ink (optional)          • updates, opt-in crash rep.│
│  • export (Typst PDF, DOCX, LaTeX)     • named-pipe IPC (CLI / MCP)│
└───────────────────────────────────────────────────────────────────┘
```

**Headless core (new in v0.3).** The same Rust crates also build **natively**, with no UI, into the `lemma` CLI. The CLI evaluates, checks, exports and serves MCP. The desktop app and the CLI share one engine, so a result computed by an AI client or in CI is bit-identical to what the user sees (SPEC-001 property P4).

```
 AI clients (Claude Desktop / Claude Code / IDEs / local-LLM apps)
          │ MCP (stdio, or 127.0.0.1 + token)
          ▼
 ┌──────── lemma CLI (native, headless) ───────┐  attach   ┌──── Desktop app ────┐
 │ lemma check | eval | set | sweep | export    │◄─────────►│ named pipe endpoint │
 │ lemma mcp   (MCP server)                     │  live     │ review queue (UI)   │
 │ core crates: tree, units, eval, layout,      │  edits    └─────────────────────┘
 │ plot, steps, export, format                  │
 └──────────────────────────────────────────────┘
          │ headless mode: reads/writes .lemma files directly (atomic save)
```

**Threading.** Core runs in a Web Worker so long computations never block typing or ink. The UI holds a read-only projection of document state and sends ops. The worker can cancel computations.

**Windows specifics.**
- x64 **and ARM64** builds from day 1. Snapdragon X and Surface Pro 11 pen devices are a key student segment.
- MSIX + Store distribution, winget, and a signed EXE/MSI for schools and enterprise.
- Code signing through a free open-source signing program (also limits antivirus false positives on the sidecar).
- WebView2 Evergreen runtime (preinstalled on Windows 11), with a bootstrapper for Windows 10.

#### Recommended stack

| Concern | Choice | License |
|---------|--------|---------|
| Core language | Rust (stable), `wasm32-unknown-unknown` + native | — |
| Bindings | `wasm-bindgen`, `tsify` (TS types from Rust); `uniffi` for any future native Android/Swift needs | MIT/Apache |
| Shell | Tauri 2 | MIT/Apache |
| UI | TypeScript, React (chrome), custom DOM + Canvas2D/WebGPU renderers | MIT |
| Math fonts | STIX Two Math (OFL), Latin Modern Math (GUST) — both have an OpenType `MATH` table | Free |
| Linear algebra | `faer` | MIT |
| Bignum / rationals | `dashu` or `num-rational` (avoid GPL/LGPL GMP in WASM) | MIT/Apache |
| ODE (v1.x) | Own RK45 / BDF in Rust, or SUNDIALS natively | BSD-3 |
| Symbolic | SymPy in a bundled CPython sidecar (desktop); Pyodide in a Worker (web) | BSD-3 / MPL-2 |
| ML inference | ONNX Runtime | MIT |
| Math accessibility | MathCAT (math → speech/braille, Rust) | MIT |
| Stroke outlines | perfect-freehand algorithm (port to TS or Rust) | MIT |
| CRDT (later) | Loro / Yrs / Automerge — decided at the sync milestone | MIT |
| Math layout & shaping | Own `lemma-layout` on a shaper (`rustybuzz` or `harfrust`) + `skrifa` for fonts (OpenType `MATH`); `ttf-parser` is unmaintained since 2026 | MIT/Apache |
| PDF | `typst` compiler embedded as a library (+ `svg2pdf` for plot/ink scenes) | Apache-2.0 / MIT-Apache |
| DOCX | Own OOXML writer (WordprocessingML + OMML), zip via `zip` crate | MIT |
| Export validation (CI) | `tectonic` (compiles exported LaTeX), Open XML SDK validator (DOCX), LibreOffice headless (render check), veraPDF (PDF/A) | MIT / MIT / MPL / GPL (CI only, not shipped) |
| CLI | `clap` | MIT/Apache |
| MCP server | Official MCP Rust SDK (`rmcp`), stdio + local streamable HTTP | MIT/Apache (verify at pin time) |
| Geometry engine | Own `lemma-geometry` (construction DAG); robust orientation predicates (`robust` crate) | MIT/Apache |

**Status (2026-12-10): the desktop shell (stage 37).** `shell/tauri` is a Tauri 2 app, in its own Cargo workspace so the main CI never builds the WebView stack. Its window loads the built page, and the page opens and saves files with the File System Access API as in the browser. The shell adds no commands, and the page's capability grants no permissions. Releases are a per-user NSIS installer and an MSI, built by `desktop.yml` on a `v*` tag into a draft GitHub release. Updates come through `tauri-plugin-updater`: the app reads `latest.json` from the latest release, asks the user, and checks the minisign signature before installing. `MATHFORGE_NO_UPDATE=1` turns the check off (ADR-0008). **Not yet:** the native services above (bundled Python for symbolic answers, HWR, the named pipe), file associations, Authenticode signing, and macOS/Linux releases.

### 1.3 File format: `.lemma` **[ARCH]**

Requirements: open and documented, single file (so OneDrive, Dropbox and email work), offline-first, diff-friendly internals, readable without our engine, forward-compatible.

**Container:** ZIP (like OOXML or EPUB). Text parts are stored deflated and binary stroke streams are stored as-is.

```
notebook.lemma
├── mimetype                      "application/vnd.lemma+zip" (first, uncompressed)
├── manifest.json                 format version, app version, page order, module requirements
├── pages/
│   ├── 01J9…Z.json               page: template, size, regions (flow + absolute), ink refs
│   └── …
├── ink/
│   └── 01J9…Z.strokes            binary stroke stream per page (see below)
├── math/
│   └── defs.json                 optional shared definitions / imported modules
├── cache/                        safe to delete; rebuilt on open
│   ├── results.json              last computed values + engine version + input hashes
│   ├── render/…svg               typeset snapshots for viewers without the engine
│   └── hwr.json                  recognition candidates (n-best) per ink group
├── assets/                       images, imported PDFs, attachments (content-addressed by SHA-256)
├── thumbnails/
└── oplog/                        (optional, later) op log for sync/merge
```

**Region JSON** (a math region has a semantic AST plus presentation hints):

```json
{
  "id": "01J9R5…",
  "kind": "math",
  "anchor": { "type": "flow", "after": "01J9R4…" },
  "tree": ["F", {"k": "sub", "lit": true, "s": ["net"]}, "≔m·a"],
  "cache": { "ast": ["Define", "F_net", ["Multiply", "m", "a"]], "latex": "F_{\\mathrm{net}} \\coloneqq m \\cdot a" },
  "display": { "resultUnit": "kN", "format": { "notation": "engineering", "sigFigs": 4 } },
  "origin": { "type": "ink", "strokeGroup": "01J9R2…", "confidence": 0.94 }
}
```

- **Source of truth is the editor tree** (`tree`): the structure the user typed or wrote, which can include incomplete input. Recognized ink, typed math and pasted LaTeX all produce this tree. The semantic AST (MathJSON-style, extended with `Quantity`, `Unit`, `Define`, `Evaluate`, `SolveBlock`, …) is derived from the tree by a versioned, deterministic parser and cached. See [SPEC-001 §4](specs/SPEC-001-math-document-model.md) for why.
- **Units:** stored as canonical unit expressions (`["Divide","m",["Power","s",2]]`), never as pre-converted numbers. The file records what the user wrote.
- **Stroke stream (binary):** header (version, units = 1/100 mm, tool table). Each stroke: ULID, tool/brush index, color, base width, flags (highlighter, eraser), then points as **delta-encoded zig-zag varints**: `dx, dy, pressure(u12), tiltX(i8), tiltY(i8), dt(ms)`. About 5–8 bytes per point, so a dense page of 20k points is roughly 150 KB. Raw points are kept; smoothing happens at render time, so recognition and future renderers get the original signal. Export to **InkML** for interoperability.
- **Versioning:** `formatVersion` follows semver. Unknown fields and parts must be preserved on save (round-trip safety). Migrations are pure Rust functions with tests. A JSON Schema is published in the repo.
- **Safety:** atomic save (write temp → fsync → rename), plus a rolling autosave journal and crash recovery. ZIP writes are capped and verified on re-open in debug builds.

**Interop.**
- **Export:** see §1.4.
- **Text form:** `.lemma.md` (§1.6) for git diffs and AI clients.
- **Import:** PDF (for annotation), images, LaTeX paste, MathML, Word equations, `.lemma.md`. Later: Mathcad Prime `.mcdx` (zipped XML) and SMath `.sm` (XML), best effort.
- **New region kind:** `plot` (§2.5). New settings: `mode`, `secondaryUnitSystem` (§2.4). New provenance: `origin.type: "ai"` (§1.6). Details in SPEC-001 Draft 0.3.

### 1.4 Export pipeline (PDF, LaTeX, DOCX) **[ARCH]**

All exports are produced by the **core**, not the UI. That makes them headless (CLI, MCP, CI), offline and deterministic.

```
notebook ─► Export IR (core)                          ┌─► PDF     (Typst, embedded; PDF/A-2b option)
            blocks: heading · text · math · result ·  ├─► DOCX    (WordprocessingML + native OMML equations)
            steps · plot · table · ink · image ·      ├─► LaTeX   (.tex + figures/, amsmath + siunitx)
            page-break; each math block carries its   └─► MD / HTML / SVG / PNG
            tree, laid-out glyph runs and value+unit
```

| Element | PDF | DOCX | LaTeX |
|---------|-----|------|-------|
| Typed math | Our layout as vector glyphs (identical to screen) | **Native OMML**, editable in Word | `amsmath` source from the tree |
| Quantities & units | As on screen | OMML with upright unit runs | `\qty{12.5}{\kilo\newton}` (`siunitx`) |
| Results (`=` value, `≈`) | As on screen | OMML | `\qty{…}{…}`, `\approx` |
| Student steps / calc-report substitution lines | Derivation block | OMML equation array | `align*` |
| Plots | Vector (scene → SVG → PDF) | SVG + PNG fallback | Vector PDF figure + `\includegraphics` |
| Ink | Vector paths | SVG + PNG fallback | Vector PDF figure |
| Flow pages | Paginated by Typst (headers, footers, page numbers, TOC) | Native paragraphs and styles | `\section` / paragraphs |
| Canvas pages | **Page-faithful** absolute placement | Regions in reading order + ink as figures (Word absolute positioning is too fragile) | Same as DOCX |
| Geometry diagrams + markup | Vector (same scene as screen) | SVG + PNG fallback | **TikZ** (editable) or vector PDF figure |
| Two-column proofs | Table | Word table, statements as OMML | `tabular` |
| Anything a format can't express | — | Image with LaTeX alt text, logged in an export report | Image fallback, logged |

**Export profiles:**
- **As shown**: what's on screen.
- **Calc report**: inputs table first, substitution lines on, diagnostics appendix, "checked by" block.
- **Student**: steps expanded.
- **Clean**: results only.

Every profile can include or exclude ink, disabled regions and AI-drafted regions that haven't been accepted.

**Status (2026-11-29).** `lemma-export` builds the Export IR from a `.lemma` file (pages → rows of regions in reading order → Markdown text or calculation lines with display trees and results) and writes **LaTeX** (`amsmath`; Greek and symbols mapped to macros so pdflatex works; side-by-side regions as minipages), **Markdown** (`$$\begin{aligned}…$$`) and **HTML** (self-contained, MathML, print-ready). Profile: as shown. The playground prints the same document view through the browser (*Print / Save as PDF*); DOCX follows on the same IR.

**Status (2026-12-05): PDF from the command line** ([ADR-0003](adr/0003-pdf-writer.md)).
- `lemma export page.lemma --to pdf` (and the MCP `export` tool with `format: "pdf"`) writes A4 pages with no browser, TeX or Word:
  - the title and settings line;
  - Markdown text (headings, bold, italic, lists, quotes);
  - calculation lines laid out as math (fractions, powers, subscripts, roots, brackets that grow, ∫ and Σ), with results, working, ✓ / ✗ checks and error messages;
  - plots as vector drawings, from the same shapes as the HTML export's SVG;
  - a footer with page numbers.
- Boxes that sat side by side stay side by side when the row fits on a page. A box longer than a page flows on, one line at a time.
- Fonts are STIX Two (OFL-1.1), embedded as subsets: a typical report is 30–60 KB, and its text can be selected and copied. The same notebook gives the same bytes.
- **Not yet:** PDF/A, links, a table of contents. Limits of ∫ and Σ sit at the side.

**Status (2026-12-03): DOCX.** `lemma export --to docx` (and the MCP `export` tool) writes Word documents from the same IR (`lemma-export/src/docx.rs`, no new dependencies).
- **Calculations** are editable Word equations (OMML) built from the display trees: fractions, powers, roots, parentheses, subscripted names, `∫`/`Σ` as n-ary operators with limits, units and results upright.
- **Plots** are native Word charts (DrawingML scatter charts with cached values), not pictures. They keep axis titles with units, log axes, the right axis, limit lines and markers as series, and gaps at jumps.
- **Text and layout:** Markdown text becomes styled paragraphs (headings, lists, quotes, links). Regions side by side become a borderless table, pages are separated by page breaks, and the paper is A4 or Letter by unit system.
- **Validation:** `tools/docx-validate` (Open XML SDK, MIT) checks files against the Office 2019 schemas. A test notebook with every feature passes with 0 errors.
- **Not checked yet:** how it looks in Word and LibreOffice (neither is installed on the development machine), and opening the charts' data in Excel (the charts have no embedded workbook).

**Quality gates (CI):**
- Golden-file tests. Output is byte-deterministic, with timestamps fixed from the notebook's revision.
- Every exported `.tex` must compile with `tectonic`, with no edits.
- Every `.docx` must pass the Open XML SDK validator and render in LibreOffice headless; the render is compared against PDF output for missing elements.
- PDF/A output is checked with veraPDF.

**Trade-offs:**

| Choice | Why | Cost |
|--------|-----|------|
| Typst embedded for PDF | Headless, offline, excellent pagination/typography, Rust-native, Apache-2.0 | Large dependency, 0.x API churn → pinned, behind a `PdfBackend` trait |
| *Rejected:* WebView2 `PrintToPdf` | WYSIWYG and cheap | Not headless (breaks CLI/MCP/CI), platform-specific |
| Native OMML in DOCX | Users can edit equations in Word, which is what reviewers and teachers expect | Lossy for some constructs → logged image fallback |
| Math layout in Rust (D14) | One layout for screen, export and AI previews | Re-scopes S2; adds ~0.5–1 MB WASM for shaping (fonts were shipped anyway) |

### 1.5 Offline guarantee **[ARCH] [QA]**

- **No feature needs a network.** Everything ships locally: core, SymPy sidecar, HWR model, fonts, unit DB, templates, help docs, exporters.
- **The only network paths are:**
  - update check (asked once at first run, default off for school/admin installs);
  - opt-in crash reports;
  - optional plugins (cloud HWR). AI clients are separate programs that connect to us locally.
- **An "Offline mode" switch** hard-disables all of the above. Admin policy can lock it on.
- **CI air-gap job:** the full test suite and the export corpus run on a VM with outbound traffic blocked and logged. **Any outbound connection attempt fails the build.**
- **Portable:**
  - `.lemma` is one self-contained file (assets embedded).
  - Exports embed their fonts.
  - A **portable app mode** (`portable.flag` next to the exe) keeps settings beside the app, so it can run from a USB stick in exam halls and labs.

### 1.6 AI integration: CLI & MCP **[ARCH] [CPO]**

**Principle: AI drafts, the engine computes.**
- Every number shown to the user, or returned to an AI, comes from the engine.
- AI-authored content is marked until a human accepts it.
- AI is **optional and external**. We ship no model and make no cloud calls, so the offline promise holds.

#### `lemma` CLI (native, headless; same crates as the app)

| Command | Purpose |
|---------|---------|
| `lemma check sheet.lemma` | Parse + dimension-check + evaluate. Non-zero exit on errors → **CI for calc packages** |
| `lemma eval sheet.lemma [--json]` | Print every result (value, unit, diagnostics) |
| `lemma set sheet.lemma L="3.0 m" [--eval] [-o out.lemma]` | What-if: override inputs without opening the app |
| `lemma sweep sheet.lemma --param L=2m..4m:0.5m --out δ_max --csv` | Parameter studies |
| `lemma export sheet.lemma --to pdf\|docx\|tex\|md\|html [--profile calc-report]` | Headless export (§1.4) |
| `lemma calc "12 psi to kPa"` / `lemma repl` | Quick unit-aware calculator |
| `lemma convert notes.lemma.md -o notes.lemma` (and back) | Text form ↔ notebook |
| `lemma diff a.lemma b.lemma` | **Semantic diff**: changed definitions, changed results |
| `lemma mcp [--read-only] [--root <dir>…] [--attach [--port <n>]]` | Start the MCP server (attached: on the page open in the app) |

**Status (2026-12-04).**
- **Working:** `check`, `eval`, `set`, `sweep`, `export` (docx/tex/md/html), `calc`, `convert`, `diff` and `mcp`. Every command that reads a notebook also accepts the `.lemma.md` text form.
- **`set`** changes the first definition of each `NAME=VALUE`, saves (to `-o` or in place), and lists every result that changed. `--eval` also prints the whole report. The MCP `set_variable` tool uses the same code (`lemma_export::inputs`).
- **`sweep --param L=2m..4m:0.5m --out δ [--out M] [--csv]`** prints a table, or CSV with the unit in each header when all rows share it.
- **`diff a b`** lists changed, added and removed definitions and changed results, and exits with 1 when they differ.
- **Not yet:** `repl`, `export pdf`, and export profiles.

#### MCP server (`lemma mcp`)

Transport is stdio by default. Optionally it serves local streamable HTTP on `127.0.0.1` with a random token. There are two modes:
- **Headless:** works on files under the allowed roots, with atomic saves.
- **Attached:** if the desktop app is running, connects through a per-user named pipe. Edits appear live in the open document, and the user watches them happen.

| Tool | Does | Writes? |
|------|------|---------|
| `notebook_list` / `notebook_read` | List notebooks; read one as `.lemma.md` text **plus** structured results and diagnostics | No |
| `evaluate` | Evaluate an expression **in the scope of a position** in a notebook, or standalone. Returns value, unit, exactness, diagnostics | No |
| `check_units` / `convert_units` | Dimension-check an expression; convert a quantity | No |
| `solve` | Solve equations with units (same engine as solve blocks) | No |
| `symbolic` | Simplify, expand, factor, diff, integrate or solve a formula with the symbolic backend; every result checked numerically | No |
| `explain_steps` | Student-mode steps for a region or expression (verified steps only) | No |
| `render` | PNG/SVG of a region, plot or page (for vision-capable clients) | No |
| `region_insert` / `region_update` / `region_delete` | Edit math/text in linear syntax | **Yes** |
| `set_variable` | Change an input; returns every dependent result that changed | **Yes** |
| `plot_create` | Add a plot of given functions/ranges | **Yes** |
| `recognize_ink` | Run HWR on a stroke group; returns candidates | No |
| `export` | Export to PDF/DOCX/LaTeX into an allowed folder | **Yes** (file) |
| `geometry_read` / `proof_check` | A diagram as constructions + facts + text description; run proof validation (§2.6) | No |

- **Resources:** `lemma://notebook/{id}`, `…/page/{n}`, `lemma://units` (unit DB), `lemma://functions` (built-ins).

**Status (2026-12-03).** `lemma mcp [--read-only] [--root DIR]…` serves MCP (protocol 2025-06-18, also 2025-03-26 and 2024-11-05) over stdio. It is written as newline-delimited JSON-RPC directly on `serde_json` (crate `lemma-mcp`), synchronous, with no SDK or async runtime.
- **Read tools:** `notebook_list`, `notebook_read`, `evaluate` (standalone, or in a notebook's scope up to `after_region`), `check_units`, `convert_units`, `solve`, `symbolic` (needs Python with SymPy).
- **Write tools:** `notebook_create`, `region_insert` (below a region, or at the end of a page; what is below moves down), `region_update`, `region_delete` (needs `confirm: true`), `set_variable` (returns every changed result), `export` (tex/md/html; overwriting needs `confirm: true`).
- **Results:** both `structuredContent` and the same JSON as text. Resources: `lemma://guide` (the calculation syntax, for the model), `lemma://functions`, `lemma://units`.
- **Safety:** only `.lemma` files under the roots (canonicalized; the working directory by default), `--read-only` hides the write tools, and saves are atomic (temporary file, then rename). AI writes carry `origin: {type: "ai", client, accepted: false}`. The playground keeps that mark, shows such boxes as **AI draft** with an *Accept* button, and saves the acceptance.
- **Tests:** a child-process client reads a notebook saved by the browser and evaluates with units (the M0 check). The smoke test has an MCP client edit a saved page, then reviews the draft in the browser.
- **Attached mode (stage 32, 2026-12-10):** `lemma mcp --attach [--port N]` serves the client on stdio as before and listens on `127.0.0.1` (any free port by default) for the app. It prints an address with a random 80-bit token (`ws://127.0.0.1:PORT/?token=…`); in the app, *File ▾ Connect AI client…* takes it. The link is a WebSocket written out in `lemma-mcp` (handshake with its own SHA-1 and base64, text frames; no new dependencies), and the playground's content-security policy allows only loopback for it. The open page is the notebook `live.lemma` (the server's instructions say so): for each call that names it, the server asks the app for the page (`get`: the `.lemma` file, base64), copies it into a private temporary folder and runs the same file tools there; when a write tool changed it, it sends the file back (`set`). The app applies **the difference between the page the client read and the page it sent** to the page as it is now, so typing done in between is kept, as **one undo step** labelled *AI edit* (actor `ai`). Without `--root`, the live page is the only notebook the client sees. If the app is not connected, a call on `live.lemma` says how to connect; a call the app does not answer within 10 s drops the link.
- **Review queue:** a *Review (n)* button appears when the page holds AI drafts or a client is connected (a green dot), and opens a panel listing the drafts in reading order: added or changed, by which client, the line before (struck through) and after. *Accept* keeps a draft and marks it reviewed; *Reject* removes a box the client added, or puts back the text it replaced (`region_update` stores it as `origin.previous`, the text before the first unreviewed AI edit), and both are buttons on the box too. *Accept all* for the rest. Each is an ordinary, undoable change. Tests: a fake app in Rust (masked and fragmented frames) behind the real server; `app/scripts/aiLink.test.mjs` (the merge, accept, reject, the undo step); the smoke test runs `lemma mcp --attach`, connects the page and has a client insert and edit, then rejects and accepts in the panel and reads the result back over MCP.
- **Not yet:** a named pipe for the desktop app (the playground uses the WebSocket), HTTP transport, `explain_steps`, `render`, `plot_create`, `recognize_ink`, `geometry_read` / `proof_check`, prompts, a word-level diff in the review queue, an in-app confirmation for destructive tools when attached, and leaving unaccepted regions out of a calc-report export.
- **Prompts:** "Check this calc package", "Convert handwritten page to a calc sheet", "Build a parameter study".

#### Text form `.lemma.md` (LLM-friendly, git-friendly)

Flow pages round-trip losslessly. Canvas pages carry positions as attributes; ink is referenced, not inlined. The linear syntax becomes SPEC-008.

````markdown
---
lemma: 0.3
units: SI-mm
mode: engineer
---
# Cantilever, end load

L := 2.5 m
P := 10 kN
E := 200 GPa
I := 8.33e6 mm^4

w(x) := P*x^2*(3*L - x)/(6*E*I)
δ_max := w(L) = ? mm

```plot
y: w(x) [mm]
x: 0 .. L [m]
```
````

**Status (2026-12-04).** `lemma-text` reads and writes the text form; `lemma convert` and the MCP `notebook_read` (field `text`) use it.
- **Format:** front matter (`title`, `units`, `mode`, other settings as JSON), `<!-- page {…} -->` markers, calculations as fenced `calc` blocks, text regions as plain Markdown after `<!-- text {…} -->` (or a fenced `markdown` block when the text could be mistaken for a marker), plots as fenced `plot` blocks with their settings as JSON, and any other region as a fenced `lemma` block with its JSON. Attributes `{#id x=… y=… z=… w=…}` keep canvas positions; other fields go in single-quoted JSON (`data='…'`).
- **Round trip:** lossless for pages and regions; binary parts (assets, caches) are left out, with a note.
- **Hand-written files:** prose without markers becomes text regions, and missing ids and positions are filled in (stacked down the page), so people and AI clients can write the form directly.
- **Differences from the sketch above:** fenced calculation blocks instead of bare lines (calculations must not be confused with prose), and plots as JSON (lossless) rather than a mini-language.

#### Safety

- **Every AI write is a transaction** with actor `ai:<client>`. Affected regions get `origin: {type: "ai", accepted: false}` and an **"AI-drafted" badge**.
- **Review queue** in the app: accept or reject per change, with a diff. Unaccepted regions are excluded from the "Calc report" export by default.
- **Scoped access:** only the allowed roots or the open documents. There is a `--read-only` mode. No shell, network or arbitrary-file tools.
- **Prompt injection:** notebook text is returned in clearly delimited data fields, never as instructions. Destructive tools (delete page, overwrite an export) require `confirm: true` and, when attached, an in-app prompt. Shared or downloaded notebooks open MCP access **read-only** until the user trusts them.
- The model never needs to do arithmetic: `evaluate` and `set_variable` return structured, unit-carrying results.

**Not in MVP:** an in-app chat panel. Post-1.0 it can use a bring-your-own endpoint (a local OpenAI-compatible server such as Ollama, or an API key), off by default.

---

## 2. Technical Deep-Dives

### 2.1 Handwriting & Math OCR (P1) **[ML] [UX]**

#### Page model

- Templates are **procedural, not images**: `{type: grid, spacing: 5mm, color, majorEvery: 5}`, lined (college / wide / engineering pad with a 5×5 back grid), dot, blank, isometric, Cornell. Custom PDF or image backgrounds are allowed.
- Page sizes: A4, Letter, engineering pad, or **infinite canvas** mode.
- Ink sits on a page-coordinate layer. Typed regions on ink pages use absolute anchors. Flow pages, for keyboard work, can carry ink anchored to blocks.

#### Ink capture pipeline (Windows, WebView2)

1. **Input:** Pointer Events with `pointerType === "pen"`. Use `getCoalescedEvents()` for full digitizer rate (often 133–240 Hz) and read `pressure`, `tiltX/Y`, `twist`, and button and eraser state.
2. **Low latency:**
   - `navigator.ink.requestPresenter()` (Delegated Ink Trails, Chromium/Windows): the OS compositor draws the newest segment ahead of our frame.
   - `getPredictedEvents()` for 1-frame prediction; predicted points are drawn and then replaced.
   - Canvas `{desynchronized: true}` for the live stroke layer, and an OffscreenCanvas worker for committed strokes.
3. **Latency budget:** app-attributable latency ≤ 1 frame (16.7 ms at 60 Hz). Measured end-to-end with a 240 fps camera harness on the reference devices (Surface Pro, Wacom One, a Snapdragon X tablet).
4. **Palm rejection:** while a pen is in range or hovering, touch is ignored on the canvas. Optional "pen-only drawing" mode, where touch only pans and zooms.
5. **Smoothing (render only):**
   - One-Euro filter for jitter at low speed.
   - Centripetal Catmull-Rom interpolation.
   - Pressure → width with a per-pen calibration curve.
   - Outline polygon generated perfect-freehand style, with tapered ends.
6. **Tools:** pen, highlighter, stroke eraser, pixel eraser (splits strokes), lasso (move, scale, recolor, convert), shape assist (hold at the end of a stroke → snap to line, arrow, circle or rectangle; essential for free-body diagrams and axes), ruler, and a pen barrel button mapped to the eraser.

#### Recognition architecture

```
strokes ─► stroke grouping (spatial-temporal clustering into lines/zones)
        ─► zone classifier: text | math | drawing        (small CNN/Transformer)
        ─► recognizer:  text → OS engine or ours;  math → math HWR
        ─► n-best structured output + stroke↔symbol alignment
        ─► semantic parse → AST candidates
        ─► context rescoring (document variables, units, previous lines)
        ─► UI: ghost preview → accept / correct
```

**Math HWR options:**

| Option | Offline | Math quality | Platforms | Cost / licensing | Role |
|--------|---------|--------------|-----------|------------------|------|
| MyScript iink SDK | Yes | Excellent, mature | Win, Mac, Android, iOS (web is cloud) | Commercial, proprietary | **Not bundled** (can't be redistributed in an open-source app). Used only as a quality benchmark |
| Mathpix API (strokes) | No | Excellent | Any (HTTP) | Paid per request | Optional plugin, off by default; users bring their own API key |
| Windows Math Input Control (legacy) | Yes | Fair | Windows only | Free | Not a foundation (legacy, not portable) |
| OS text recognizers (Windows `InkRecognizer`, Android ML Kit Digital Ink) | Yes | Text only | Per OS | Free | **Use for handwritten prose** where available |
| **In-house open model (ONNX)** | Yes | Target: competitive on our domain | Everywhere ONNX Runtime runs, including WebGPU/WASM | Training compute + openly licensed data | **The v1 engine.** Weights published openly |

**In-house model plan:**

- **Architecture:** online HMER. A Transformer encoder over resampled point features (`x, y, Δx, Δy, pen-up, time`) feeds an autoregressive decoder that emits a **structure-aware token sequence** (LaTeX subset → AST). Add an auxiliary **alignment head** that maps output symbols to stroke indices; the per-symbol correction UI needs this. Baseline alternative: rasterize the strokes and use an offline image encoder (CoMER/BTTR family), then ensemble.
- **Data:** CROHME, Google MathWriting, plus synthetic data (LaTeX corpora of engineering formulas rendered by stitching per-symbol strokes from donor writers, with augmentation).
  - **Licensing gate:** the weights will be published, so every training dataset's license must allow that. Several academic HME datasets are research-only or non-commercial; check each one, CROHME and MathWriting included. Restricted datasets may be used for **benchmarking only**.
  - **Community data drive:** an in-app, opt-in "donate your handwriting" flow (CC0 or CC BY) and a contributor writing app. Openly licensed donor strokes also feed the synthetic generator.
- **Domain vocabulary:** engineering units (kN, MPa, °C, Ω, μ), subscripted names (`F_net`, `σ_y`), Greek, vectors, matrices, integrals and derivatives.
- **Deployment:** int8-quantized, ≤ 30 MB, p95 ≤ 150 ms per expression on a mid-range laptop CPU. ONNX Runtime with DirectML on Windows, CoreML on Mac, NNAPI on Android, WebGPU or WASM-SIMD on web.
- **Metrics:** expression recognition rate (ExpRate), ExpRate with ≤ 1 error, symbol error rate, and *time-to-correct* (a UX metric — what users actually feel).

**Context-aware rescoring (our differentiator).** The recognizer's n-best list is rescored against the document's scope:

- if `σ_y` is defined above, prefer `σ_y` over `o_y`;
- after a number, prefer unit tokens (`5 m`, not `5m` as an identifier);
- prefer dimensionally consistent readings.

This fixes the classic confusions: `x/×`, `1/l/|`, `0/O`, `5/S`, `z/2`, `t/+`, `u/μ`, `v/ν`.

**Conversion UX:**

- **Live mode:** a ghost typeset preview fades in under the handwriting. Tap to accept.
- **Keep-ink mode (default for students):** handwriting stays visible and the recognized semantic AST is attached invisibly. Handwritten equations can then be **computed in place**: write `= ` and the result appears in a handwriting-styled font.
- **Replace mode:** ink becomes a typeset math region (original strokes are kept in history).
- **Correction:** tap a symbol to see its alternatives (n-best per symbol) or re-write over it. Scratch-out deletes. A caret gesture inserts.
- **Search:** recognized text and math are indexed, so handwritten notes become searchable.

#### Handwrite-to-solve bridge (P1 → P3) — new in v0.3

There's no new data model: a recognized ink group *is* a math region (`origin.type: "ink"`, `presentation: "ink"`, SPEC-001 §2.5). It joins the dependency graph like typed math. The bridge is UX plus safety gating:

1. **Write definitions** (`F = 12.5 kN`, `A = 250 mm²`). As soon as a group parses, it is live. `=` after an undefined name becomes `≔`, as with typing.
2. **Write `σ = F/A =`.** The result appears to the right in a handwriting-styled font, with units, and **updates live** when any input changes, whether typed or handwritten.
3. **Solve:** lasso several handwritten equations → **"Solve for…"** → pick unknowns. This creates a solve block whose constraints are those ink regions.
4. **"Convert to digital"** at any time → editable typed math. Region IDs and definitions are kept, so dependents stay bound and undo works.

**Safety:**
- An **"interpreted as"** typeset line sits under each live ink region (toggle; always shown in Student mode and on hover).
- **Confidence gating:** a region is *not evaluated* until confirmed (one tap) if either:
  - any symbol's calibrated confidence is < τ (initial τ = 0.85, tuned on the S5 benchmark); or
  - the top-2 recognition candidates would give different results.
- Units in ink are rescored against the unit DB; ambiguous `m` gets the same chip as typing.

**Latency target:** pen-up → recognized → evaluated → shown in ≤ 1 s p95.

### 2.2 Frictionless Keyboard Math Entry (P2) **[UX] [ARCH]**

**Principle:** *type linear, see 2D instantly, never fight the cursor.* The editor is a structured tree editor (like Mathcad Prime or MathType). It is not a LaTeX textbox and not a free-text parser.

#### Editor model

- The tree is made of rows (`Row` = sequence of atoms) and templates (`Frac(num,den)`, `Sup`, `Sub`, `Sqrt(index?, radicand)`, `Matrix(r×c)`, `BigOp(sum|int|prod, lower, upper, body)`, `Fenced`, `Quantity(number, unit)`).
- **Caret = (row path, index).** Every op is invertible (needed for undo and sync). The editor model lives in core (Rust) and is exposed to the UI through ops, so HWR, paste and typing all mutate the same tree.
- **Layout** is TeX-style, computed in the Rust core (`lemma-layout`, D14) from OpenType `MATH` constants (STIX Two). The UI draws the resulting glyph runs, and the exporters, CLI and MCP previews use the same output.

#### Input rules (the "feels like typing text" set)

| Typed | Result | Notes |
|-------|--------|-------|
| `a+b/` | `a + b/□` | Fraction captures the **previous operand** only |
| `(a+b)/` | `(a+b)/□` → parens dropped | Fenced group becomes the numerator |
| `^` / `_` | Superscript / subscript slot | `→` or `Space` exits |
| `x_net` | `x_net` (literal subscript = part of the name) | Distinct from an **index** `x[2` → `x₂` element access (Mathcad's literal-vs-index split, made visible) |
| `sqrt`, `root3` | √□, ∛□ | Auto-converts at a word boundary |
| `alpha`, `Delta`, `mu` | α, Δ, μ | **Backspace immediately after** reverts to the text |
| `\alpha`, `\frac` | LaTeX commands accepted | For LaTeX users |
| `Ctrl+G` then a letter | Greek of that letter (`a`→α, `D`→Δ) | Mathcad muscle memory |
| `<=` `>=` `!=` `+-` `->` `~=` `inf` | ≤ ≥ ≠ ± → ≈ ∞ | |
| `*` | `·` (configurable: ·, ×, or implicit) | |
| `int`, `sum`, `lim`, `d/dx` | Templates with Tab-navigable slots | |
| `[[1,2],[3,4]]` or `Ctrl+M` → `3x3` | Matrix | Tab/Shift+Tab between cells; `Ctrl+Enter` adds a row, `Ctrl+Shift+Enter` adds a column |
| `5 kN` / `5'kN` | Quantity with unit token | See the unit rules below |
| `:=` or `:` | Definition | `=` evaluates; `->` at the end of a line evaluates symbolically (`expand((x + 1)²) ->`) |
| `Tab` | Next empty placeholder | |
| `Ctrl+K` | **Command palette**: fuzzy search over every symbol, template, unit and command by name ("nabla", "partial", "approx", "newton meter") | |
| `/` at the start of a block | **Slash commands**: `/matrix 3x3`, `/plot`, `/table`, `/solve`, `/units`, `/text`, `/page grid` | |

#### Text vs math

- Notebooks contain **blocks** (math, text, plot, table, image, ink).
- In an empty block, typing defaults to **math**. Typing a word followed by a space (`The `) converts the block to text, as Mathcad does.
- `Ctrl+T` / `Ctrl+E` toggle explicitly. Inside text, `$…$` creates inline math.

#### Identifiers and implicit multiplication

- Identifiers are **multi-letter** (`Re`, `Nu`, `F_net`); engineers need this.
- `xy` is the identifier `xy` unless `xy` is undefined while `x` and `y` are both defined. In that case a dotted underline offers "x·y?" and one keystroke accepts.
- `2x` means `2·x`. Function application requires known function names or parentheses (`sin x`, `f(x)`).
- Typography follows ISO 80000-2: variables italic, units upright, constants (e, i, π) upright.

#### Units in the editor

- After a number, `Space` or `'` enters **unit context**: autocomplete lists units, and when the expected dimension is known (a placeholder `F = ? ` in a force context) it is filtered by that dimension.
- Units render upright and in a distinct color, so they are visibly not variables.
- Ambiguity: if a variable `m` is defined and the user types `2 m`, a chip asks "meter or variable m?" The choice is remembered per document. **Until the chip exists (2026-12-05):** a space after the number means the unit and no space means the name (`50 m` is metres, `3L` is 3·L); a compound ending in a defined name (`30 K/R`) is an explicit error. See SPEC-001 §5.1a.

**Status (2026-12-05): subscripts and engineering symbols (stage 20).** *Math ▾ Templates* has a subscript template (`□_□`) and a subscript with a power (`□_□^(□)`), and two sections of symbols, *Materials* (σ, τ, ε, γ, E, G, ν, σ_y, σ_u, σ_allow, ρ, α, K_IC, k, c_p, n) and *Mechanics* (F, P, V, M, T, w, A, I, J, S, δ, θ, k_s, μ, ω, ω_n, ζ, η, Δ). Each is drawn as textbook math and its tooltip says what it usually means and its usual unit. As in SMath Studio, a dot inside a name writes a subscript: `σ.y` is `σ_y` (SPEC-001 §5.5). Empty subscript boxes are empty slots.

**Discoverability.** A collapsible **symbol palette** (Greek, operators, relations, calculus, matrices, units by dimension) shows the keyboard shortcut on hover, so mouse users learn to type. An optional on-screen keypad serves touch devices.

**Clipboard.** Copy as LaTeX, MathML, Unicode plain text (`F = m·a`) or image. Paste parses LaTeX, MathML, AsciiMath and Word equations.

**Accessibility.**
- Every region exposes speech via MathCAT ("F sub net equals m times a").
- The editor is fully keyboard-navigable, including region-to-region.
- High-contrast themes, and a WCAG 2.1 AA target for app chrome.

**Status (2026-12-11): accessibility audit (stage 38).** The page passes axe-core's WCAG 2.1 A/AA rules in 36 states (light and dark), and a script checks the keyboard paths; both run in CI. The audit fixed contrast, moved results out of an `aria-hidden` layer, labelled each by its line, and added a live region that reads the caret line's result. It gave every menu one keyboard pattern and made text boxes, box moving and resizing, dialogs and figures work from the keyboard. It added a skip link, reduced motion and forced colors. Details, keys and gaps are in [docs/accessibility.md](accessibility.md). **Not yet:** MathCAT speech (formulas are read as typed), region-to-region navigation beyond Tab, testing with screen readers by people, and an audit of the exports.

### 2.3 Unit-Aware Solver Engine (P3) **[MATH]**

#### Value model

```rust
enum Number  { Exact(BigRational), Float(f64), Complex(Complex<f64>) }   // promote exact→float on transcendental ops
struct Dim   { exps: [Rational8; 9] }   // L, M, T, I, Θ, N, J  + angle (quasi), + count/info (extensible)
struct Quantity { value: Number, dim: Dim }   // value stored in coherent SI
struct Unit  { scale: BigRational, offset: Option<BigRational>, dim: Dim, symbol, kind: Absolute|Delta }
enum Value   { Quantity, Bool, String, Matrix<Quantity per element>, Function, Range, Error }
```

- **Conversion factors are exact rationals** wherever the definition is exact (`in = 254/10000 m`, `lbf = 0.45359237 kg × 9.80665 m/s²`). Compound conversions compose exactly, and only the final result is rounded to f64. This removes a whole class of accumulated conversion error.
- **Rational exponents** (`√(m²) = m`, `Hz^½` in noise-density units).
- **Matrices carry a dimension per element.** Heterogeneous unit matrices occur in engineering (state vectors, stiffness matrices with mixed DOFs).

#### Unit database

- Data-driven (`units.toml`), generated from **NIST SP 811 Appendix B** and **ISO 80000**, and cross-checked against QUDT and Pint definitions.
- Includes SI prefixes, SI, US customary and Imperial units, CGS, and named derived units.
- Explicit variants where real-world confusion exists:
  - BTU (IT vs thermochemical), calorie (IT / th / food kcal), horsepower (mechanical / metric / electric)
  - ton (short / long / metric, plus ton of refrigeration), gallon (US / Imperial)
  - US survey foot (flagged deprecated since 2023)
  - psi vs psia/psig, kgf, slug, poundal
- Physical constants from **CODATA 2022**, with uncertainty stored.
- User-defined units: `furlong := 201.168 m`.

#### Hard semantic cases (decided up front)

| Case | Rule |
|------|------|
| Temperature °C / °F | Absolute vs **Δ** units. abs − abs = Δ; abs + Δ = abs; abs + abs → error; inside compound units (`J/(kg·°C)`) treated as Δ. `20 °C` converts to `293.15 K`; `Δ20 °C` converts to `20 K` |
| Gauge pressure | `psig`/`barg` are absolute-offset units against a configurable atmospheric reference (default 101.325 kPa), with a warning badge |
| Angles | Radian is dimensionless in SI but tracked as a **quasi-dimension**. `sin(5 m)` → error; `sin(30)` with no unit → warn "radians assumed"; `deg` is a unit; `rpm` vs `rad/s` converts correctly |
| Torque vs energy | Both are N·m = J. Display defaults to N·m when derived from force × length; user override allowed |
| Hz vs rad/s vs Bq | Not auto-substituted for each other; display follows provenance |
| Transcendental args | `exp`, `ln`, `sin`, etc. require dimensionless arguments → error otherwise. `ln(p/p0)` is fine |
| Non-integer powers | `x^0.5` allowed if the resulting exponents are rational with small denominators; otherwise error |
| Logarithmic units (dB, Np) | Out of MVP scope |

#### Dimension checking as a static type system

Before any numbers exist, a **type-check pass** infers dimensions over the AST:

- Dimensions propagate through operators and through user functions (polymorphic: `f(x) := x²` is generic over dimensions).
- For solve blocks, unknowns get dimensions by **unification** against the equations. In `F = m·a` with F in N and m in kg, `a` is inferred as m/s².
- Errors appear **as you type** with a precise message: "Cannot add `kg·m/s²` (force) to `m/s` (velocity) in `E := m·v² + v`."
- Students get immediate feedback on dimensional mistakes. Engineers get a safety net.

#### Evaluation semantics & live recalculation

- **Order:** worksheet reading order, as in Mathcad (flow order; on free canvases, top-to-bottom then left-to-right with a y-tolerance band). Redefinition is allowed. Each definition is a versioned SSA node (`x#1`, `x#2`), so the graph is acyclic by construction.
- **Global definitions** (`≡`) are available for constants used above their definition.
- **Reactive DAG:**
  - nodes = regions;
  - edges = symbol uses resolved to the nearest preceding SSA definition;
  - on edit, the region is reparsed, its edges diffed, dirty descendants marked and recomputed in topological order;
  - results are memoized by input hash.
- Each region shows a status: ✓ fresh, ⟳ computing, ⚠ warning, ✕ error, ◌ stale (waiting on a slow upstream).
- **Budget:** a 500-region worksheet recomputes incrementally in < 50 ms for typical numeric edits.
- Anything slower than 100 ms (symbolic, large solves) runs async and can be cancelled. It never blocks typing.

#### Live dependency UX (R1) — "a spreadsheet that reads like a calc document"

- **Recalc on every edit** that leaves the tree parseable. While a value is mid-typing (`3.`), dependents keep their last good values, greyed.
- **Scheduling:**
  - `instant`-class work recomputes inside the frame budget;
  - `heavy`/`external` work is debounced 150 ms after the last keystroke and is cancellable;
  - plots render a fast preview first, then refine.
- **Visible change:** results that changed flash briefly (respects reduced-motion). A "7 values changed" pill jumps through them.
- **Inputs panel:** lists every top-level definition with a literal value (`L := 2.5 m`) as an editable field. **Alt+drag or Ctrl+wheel on any number scrubs it** with live updates, and an optional slider has a min/max. This is the what-if workflow engineers use spreadsheets for.
- **Dependency highlighting:** select a definition to highlight its uses (downstream) and its inputs (upstream), with margin arrows. **"Why this value?"** shows the chain of definitions that produced a result.
- If an input's unit changes (2.5 m → 98 in), dependents keep their chosen display units.
- **Budget:** a top-of-sheet input change → all dependents recomputed and repainted in **≤ 100 ms p95** on a 500-region sheet. Plot previews within the same 100 ms; full refinement ≤ 500 ms.

**Status (2026-12-03).** In the playground:
- **Inputs panel:** every name defined as a typed value (`L = 2.5 m`), as a field with ↑/↓ and Ctrl+wheel steps, and a slider whose range stays put while dragging. Changing a value edits that line.
- **Scrubbing:** Alt+drag on any number in a calculation scrubs it, about 1% of its size per pixel.
- **Visible change:** results whose line did not change but whose value did flash (an outline instead with reduced motion). A "N values changed" pill steps through them.
- **Dependencies:** the engine reports what each line defines and uses (`defines`, `uses`, `input` per sheet line; bound variables excluded). With the caret on a line, its inputs (upstream, blue) and its uses (downstream, orange, until a name is redefined) are marked. A result's ▾ menu has **Why this value?**, the chain of definitions behind it with their values.
- **Speed:** each change re-evaluates only the lines it affects (stage 27, below); the rest come from a memo. A 500-line sheet whose top input every line uses takes about 14 ms in the engine afresh (`cargo run --release -p lemma-core --example sheet_speed`), and the browser smoke test measures top input → last dependent repainted at about 53 ms median and 65 ms p95. Plots follow a deferred copy of the page and keep their curves when their inputs did not change, so results paint first.
- **Not yet:** greying dependents while a value is mid-typing, margin arrows, display units kept when an input's unit changes, and plots, which still evaluate the whole page for their scope.

#### Numeric solvers (owned in Rust)

| Problem | Method |
|---------|--------|
| Scalar root | Brent (bracketed), falling back to safeguarded Newton from a guess |
| Polynomial roots | Companion-matrix eigenvalues (faer) + Newton polish |
| Linear systems | LU with partial pivoting, QR for least squares; report the condition-number estimate |
| Nonlinear systems (solve blocks) | Newton with line search → **Levenberg–Marquardt** fallback. Analytic Jacobian via symbolic diff when available, else forward-mode AD on the AST |
| Definite integrals | Adaptive Gauss–Kronrod (G7K15); tanh-sinh for endpoint singularities |
| Derivatives (numeric) | Forward-mode AD (exact to rounding), not finite differences |
| ODEs (v1.x) | Dormand–Prince RK45; BDF for stiff systems |
| Optimization (v1.x) | minimize/maximize with constraints (SLSQP-style) |

**Unit-aware conditioning.** Before solving, unknowns are **nondimensionalized** by the scale of their guess or units. A system mixing MPa and mm would otherwise be badly scaled in SI; this is a real accuracy win that a units-unaware solver cannot make.

**Status (2026-12-03).** First version in `lemma-core` (`numeric.rs`, evaluator and sheet):
- **Scalar roots:** `root(f, x, a, b)` / `root(w(x) = L/250, x)` (a plain `=` inside parentheses is an equation). Brent on a sign change in the range, or on the one nearest the guess (searching outward from the current value of `x`). Otherwise Levenberg–Marquardt finds roots that touch zero, and a pole is rejected by checking the residual.
- **Solve blocks:** `⟦x ← g; …⟧`, or in a calculation box `solve a ≈ 5 m/s², t:` followed by indented equations, or `solve x: x² = 2` on one line. Levenberg–Marquardt with a finite-difference Jacobian works on unknowns scaled by their guesses and equations scaled by their size; near the solution it is Newton's method, so linear systems take one step.
- **Integrals, sums, derivatives:** `∫_a^b f dx` / `integral(f, x, a, b)` use adaptive Gauss–Kronrod 7–15 with units (`W-INTEGRAL-ACCURACY` when the error estimate is large); `Σ_{k=1}^{n}` is exact; `d/dx(f)` at the current value of `x` uses Ridders' extrapolation.
- **Units:** guesses come from `x ← …`, the latest definition, or 1 in the inferred dimension (`W-SOLVE-DEFAULT-GUESS`, an error in Engineer mode). Dimension inference (SPEC-001 §8.4) solves the linear systems over the unknowns' exponent vectors, angle ignored; a contradiction is `E-DIM-SOLVE-INCONSISTENT`, too few equations `E-SOLVE-COUNT`.
- SPEC-001 cases 44–49 pass.
- Not yet: the polynomial companion-matrix path, condition-number reports, symbolic Jacobians, ODEs and optimization (v1.x), and the `heavy` cost class (§7.3).

#### Symbolic path

- `SymbolicBackend` trait: `simplify`, `expand`, `factor`, `solve`, `diff`, `integrate`, `limit`, `series`, `substitute`.
- **Units are stripped before symbolic manipulation** (the plan; as built, units go in as base-unit symbols: see the status below and ADR-0005). The expression is dimension-checked by the type system first, converted to coherent SI, manipulated unit-free, and the result's dimension is re-attached from type inference. This avoids the classic "units as symbols" mess, where `m` the meter collides with `m` the mass.
- **v1 backend: SymPy sidecar.**
  - Bundled CPython (embeddable distribution, not PyInstaller, to reduce antivirus false positives), started lazily and kept warm.
  - Talks JSON-RPC over stdio, exchanging ASTs as MathJSON ↔ SymPy `srepr`.
  - Per-call timeout (default 5 s) with "simplify further" retry.
  - Web uses Pyodide in a Worker (lazy ~10–20 MB download), or a server endpoint.
- **Later:** benchmark Giac (needs a commercial license — GPL-3 otherwise) and Symbolica (source-available, commercial license) on our test corpus, then pick based on speed, coverage and license cost.
- **Status (2026-12-10, stage 31): first version.** `lemma-symbolic` runs `sidecar/sympy/lemma_sympy.py` with the Python in `LEMMA_PYTHON` (else `python3`, `python`), started on first use and kept; the script is built into the binary and passed with `-c`. Requests and answers are JSON lines with expression trees (`["Add", a, b]`, `["Fn", "sin", a]`); the sidecar builds SymPy objects with constructors, so no text is ever parsed or evaluated there. 5 s per call (30 s for the first, which imports SymPy); a call that runs over kills the process and the next starts a new one. Operations: `simplify`, `expand`, `factor`, `diff`, `integrate` (antiderivative) and `solve` (real solutions). **Every result is checked by the engine's own evaluator** at up to 5 of 12 sample points (names set to plain numbers between 0.3 and 2.9): the same value for simplify/expand/factor, the engine's numeric derivative for diff, a numeric derivative equal to the integrand for integrate, the equation satisfied for each solution. One disagreement and the result is refused; fewer than 3 points where both are defined and it is refused too. Front ends: `lemma sym <op> "<formula>" [--var x]` and the MCP read tool `symbolic`. Tests: the trees both ways and the check (no Python needed), and the whole path with SymPy, which CI runs in a job of its own (`LEMMA_REQUIRE_SYMPY=1`). Units and `->` lines came in stage 34 (next paragraph).
- **Status (2026-12-10, stage 34): units and symbolic lines.** Units are not stripped (ADR-0005). After the usual dimension check, each name with a known dimension is sent as its magnitude times base-unit symbols (`⟨m⟩`, `⟨kg⟩`…, created positive, so no clash with a user's `m`), each typed unit as its factor times them; the sidecar turns the answer back to the names and tidies it per operation (a derivative is divided by the variable's units, an integral multiplied, a solution multiplied), and the engine gathers each product's unit symbols into one coherent SI unit. An undefined variable's dimension is inferred from the formula where it can be. The numeric check runs with units. **`->` lines:** `expr ->` (or `→`) at the end of a line asks for a symbolic answer; the operation is the outer call (`expand(…)`, `factor(…)`, `diff(…, x)`, `integrate(…, x)`, `solve(… = …, x)`), else `simplify`. The engine marks the line (`I-SYMBOLIC`) and gives each request with the user functions above put in (`w(x)` becomes its formula) and the names' dimensions (`symbolic_requests`). The command line (`lemma eval`, `export`), the MCP server and the exports answer it and draw `formula → answer` (`⇒ x = …` for solve); a failure is `W-SYMBOLIC` with the reason. Exam mode answers none. **Not yet:** answers in the app itself (the page has no Python; the desktop app's bundled Python, or Pyodide in a Worker, which a page opened from `file://` can't load), `limit`/`series`, and display units for symbolic answers (they are in coherent SI).

#### Results display

- Significant figures or fixed decimals, engineering notation aligned to SI prefixes (`12.5 kN`, not `1.25×10⁴ N`), complex form, and fractions for exact results.
- A **unit placeholder** after `=` lets the user type the result unit (`F = 12.5 kN`); it is checked for dimensional compatibility.
- `≈` is shown when a displayed result is rounded from an exact one.

### 2.4 Dual solver modes: Student & Engineer (R2) **[MATH] [UX]**

`settings.mode` is set per notebook and can be overridden per region. **Hard rule: a mode never changes a computed value.** It changes what is shown and how strict the diagnostics are. Strict mode can *withhold* a value by turning a warning into an error, but never alters one.

| Aspect | Student mode | Engineer mode |
|--------|--------------|---------------|
| Step-by-step derivations | Shown (expandable) under supported results | Hidden; "Show steps" on demand |
| Substitution line (`σ = F/A = 12.5 kN / 250 mm² = 50 MPa`) | On | Off on screen; on in the "Calc report" export |
| Unit-conversion working | Shown as a factor-label chain (`12 in × 25.4 mm/in = 304.8 mm`) | Silent conversion |
| Dual units | Off | **On:** secondary system in parentheses, e.g. `50 MPa (7.252 ksi)` (`settings.secondaryUnitSystem`) |
| Diagnostics | Standard severities, with explanations and concept links | **Strict:** `W-AFFINE-SCALE`, `W-ANGLE-HZ`, `W-AMBIGUOUS-SLASH`, `W-UNIT-DEPRECATED`, `W-SOLVE-DEFAULT-GUESS` → **errors**; `I-ANGLE-RAD-ASSUMED`, `I-UNIT-VARIANT` → warnings. Terse messages with codes |
| "Check my work" | On | Off (available) |
| Exam mode (admin/teacher) | Steps, symbolic and "check my work" **disabled**; numeric evaluation and units configurable | n/a |

**Status (2026-12-04): dual units and US display units.**
- **Dual units:** setting `secondaryUnitSystem` (`SI`, `SI-mm`, `US`, `none`). By default Engineer mode shows the other system (SI ↔ US) and Student mode shows none. Each result carries a `secondary` reading, left out for plain numbers and when it would read the same. A value already shown in the secondary system (`2 ft` typed in an SI notebook) gets the notebook's own reading (`609.6 mm`).
- **Where it shows:** the playground shows it as `≈ 31.26 mm (1.231 in)`, with a *2nd units* menu in Engineer mode; it is saved with the notebook. The exports, `lemma eval` (and `--json`), and MCP results (`also`) show it too.
- **US display units** follow the size, as engineers write them: in → ft, lbf → kip, psi → ksi, in·lbf → ft·lbf → kip·ft, in²/in³/in⁴ for section properties, choosing the largest unit in which the value is at least 1.
- **Defaults:** a notebook without a `mode` setting is in Student mode in the exports too, as in the app.
- **Show steps:** see *steps v1* below. (Engineer-mode severities and short coded messages: see the status block below.)

**Status (2026-12-04): the substitution line.**
- **What it is:** for a formula, the engine replaces each name by its shown result (as shown: `8.33×10⁶ mm⁴`, `20 °C`; powers of a quantity in parentheses, `(2.5 m)³`) and evaluates that expression again. The line is kept only when it gives the shown result: to the digits shown when rounded, exactly otherwise. So the step is one a student can check by hand, and unverified working is never displayed. When `1/3` shows as 0.3333, `3·a` gets no working line.
- **Left out:** inputs, lone names, function definitions, solve blocks, and formulas with integrals, sums, derivatives or `root`.
- **When it shows:** setting `showWorking` (by default on in Student mode). Exports have `--profile calc-report` (on) and `clean` (off). The playground shows `σ = F/A = 12.5 kN / 250 mm²  ≈ 50 MPa`, and the print view too.
- **Speed:** to stay in the speed budget, the page is evaluated first without working lines and again with them when changes pause (150 ms). A working line shows only while its line and result are the ones it was worked out for. Boxes over 60 lines also typeset only the lines near the visible part of the page.
- **Derivations:** the rule-based steps for linear equations are in *steps v1* below. Unit chains and "check my work" follow below.

**Status (2026-12-04): factor-label unit chains.**
- **What it is:** when a typed value is shown in another unit (`L == mm` with `L = 12 in`, or `12 in == mm`), the working line is the conversion written out with factors equal to 1: `12 in · 25.4 mm / 1 in = 304.8 mm`; `90 km/h · 1000 m / 1 km · 1 h / 3600 s = 25 m/s`; `250 mm² · (1 cm / 10 mm)² = 2.5 cm²`.
- **How:** both units are split into symbols with powers (`unit_factors`). Each symbol of the typed unit pairs with the shown unit's symbol of the same dimension and power, and each pair gives one factor. The larger side of a factor gets the number, so it reads `1 ft / 304.8 mm` rather than `0.00328 ft / 1 mm`. Factors are exact when they have few digits, otherwise 6 significant digits (`1 kN / 224.809 lbf`).
- **Same rule as the substitution line:** the chain is evaluated and kept only when it gives the shown result. Conversions that do not split into pairs (`N·m` → `J`) and units with an offset (°C, °F) get no chain.
- **Where it shows:** wherever the substitution line shows (Student mode, `--profile calc-report`).

**Status (2026-12-04): "check my work" for expressions.**
- **How it is written:** a line starting with `=` or `≈` under a calculation is a step of the student's own working (`Region::Step`). It continues the line above: a formula, an expression or the previous step.
- **What is checked:** each step against the line directly above, so a correct step after a wrong one is ✓ ("follows from the line above", as error-carried-forward marking does). The first wrong line is the one marked ✗.
- **Numbers:** a step must give the value of the line above to the digits written. A number with a decimal point or an exponent (`33.3`, `8.33e6`) is taken as rounded, and so is a step that is just a number (`= 33 MPa`); at least 2 significant digits count. Whole numbers inside a calculation, and numbers already typed above (an input copied into the step), are exact. So `= 12.5 kN / 251 mm²` is ✗ where the area is 250 mm².
- **Algebra:** names not defined above are variables (`(x + 1)²` → `= x² + 2x + 1`). Both lines are evaluated at 5 sample values; points where a side cannot be evaluated (√ of a negative) are skipped, and fewer than 3 usable points leave the step unchecked.
- **Hints, never the answer:** the units do not fit (naming the two kinds of quantity), this line is 10ⁿ times the line above (powers of ten and unit conversions), or check the sign. A step's own errors are shown as usual.
- **The answer stays hidden:** the line a chain of steps starts from shows no result, no substitution line and no second units.
- **Setting `checkWork`:** on by default in Student mode. Off (Engineer mode), steps show their values instead, a plain derivation (`= 0.05 kN/mm²  = 50 MPa`).
- **Where it shows:** ✓ / ✗ beside each step in the playground (steps indented in the Math view) and in the print view, `lemma eval` (and `check` in `--json`), MCP results (`check`, `hint`), and the LaTeX, Markdown, HTML and Word exports.
- **Not yet:** the hint ladder and exam mode. Equation steps follow below.

**Status (2026-12-04): equation steps.**
- **How it is written:** a line `2x + 3 = 7` (an `=` after something that is not a name) is an equation; it no longer gives `E-PARSE-NESTED-ASSIGN`. Steps of solving it start with `⇔` (typed `<=>`, or from *Operators ▾ Your working*): `⇔ 2x = 4`, `⇔ x = 2`. A definition above (`y = 2x + 3`) counts as an equation too, and a name whose definition failed because it uses a variable is a variable.
- **What is checked:** each `⇔` line must have the same solutions as the equation above. First test: is `lhs − rhs` of the step a constant multiple of the line above, at 8 sample points? That covers adding to, subtracting from, multiplying and dividing both sides by a number, and rearranging. Otherwise, with one unknown, the real solutions of both equations between −1000 and 1000 are found (sign changes on a grid that is fine near 0, refined by bisection; jumps such as `1/x` are not solutions) and compared, to the digits written in the step (`⇔ x = 0.667` for `3x = 2` is ✓).
- **Hints:** a step that loses a solution ("did you divide by something that can be zero?", `x² = 3x ⇔ x = 3`) or adds one ("did you square both sides?", `√(x + 2) = x ⇔ x + 2 = x²`). Neither hint names a solution.
- **Not checked rather than guessed:** two or more unknowns when the step is not a constant multiple (`x·y = 6 ⇔ x = 6/y`), and unknowns with units (variables are plain numbers).
- **Everywhere steps show:** the same ✓ / ✗ marks in the playground, print view, CLI, MCP and exports; LaTeX writes `\Leftrightarrow`. In Engineer mode `⇔` lines are shown without a check.

**Status (2026-12-04): exam mode.**
- **Setting `examMode`** (`true`/`false`, saved in the notebook). It turns off the substitution lines, unit chains and "check my work", whatever `showWorking`, `checkWork` or an export profile say: an exam exported as a calc report still has no working. Steps (`=`, `⇔`) show nothing, and the formula they continue keeps its result hidden. Other results show as usual, so numeric evaluation and units stay available.
- **Where:** the playground's **Exam** button (with a banner while it is on; the print view and exports say "exam" in their header), `lemma eval` / `export` / `check`, and MCP, which all read the notebook's setting.
- **Locking it (stage 33, 2026-12-10):** with Exam on, **Lock…** sets a teacher's password (12 characters or 4 words). Exam mode then can't be turned off, and answer boxes can't be changed, until the password is given; the lock is the notebook setting `examLock` (a PBKDF2-SHA-256 verifier, ADR-0004). It is a setting in an open file: the dialog says that editing the file elsewhere can remove it (signatures that detect this are not built yet). Symbolic features have nothing to turn off yet.

**Status (2026-12-05): Engineer-mode severities and messages.**
- **Severity comes from the engine, per mode** (SPEC-001 §7.8). Each result carries `severities`, parallel to its diagnostic codes. Engineer mode turns `W-AFFINE-SCALE`, `W-ANGLE-HZ`, `W-AMBIGUOUS-SLASH`, `W-UNIT-DEPRECATED` and `W-SOLVE-DEFAULT-GUESS` into errors (value withheld, dependents get `E-UPSTREAM`), and `I-ANGLE-RAD-ASSUMED` and `I-UNIT-VARIANT` into warnings. The code itself never changes, so it always leads to the same explanation. The playground, print view, CLI (exit codes, `--json`), exports and MCP read the severity instead of the code prefix.
- **Messages:** Engineer mode gets the short coded message (`I-ANGLE-RAD-ASSUMED: argument of `sin` has no angle unit; radians assumed`). Student mode adds what it means and what to do, from a catalog in `lemma-core` (`diag::CATALOG`, one entry per code; a test fails if a code raised anywhere has none).
- **Help:** in the playground the code in a message is a link; it opens Help at the **Messages** table, which lists every code with its explanation and, where it differs, its Engineer-mode severity. The table comes from the engine (`diagnostic_catalog()` in wasm), so there is one source.
- **Tests:** SPEC-001 cases 61–68 run the same lines in both modes (same values, stricter severities; an error withholds the value).
- **Cost:** the catalog text adds about 12 KB to the engine (433 KB of the 450 KB budget).

**Status (2026-12-05): steps v1, linear equations.**
- **Solved on its line:** an equation in one name that is not defined (`2x + 3 = 7`, `3(x − 1) = 2x + 5`, `σ·A = F == mm²`) is solved when it is linear in that name, and reads `⇒ x = 2` like a solve block. The unknown's unit is inferred (§8.4), so `A` comes out as an area. Not linear (`x² = 4`, `1/x`, `sin x`) is `E-SOLVE-NONLINEAR`, which points to `solve` blocks and `root(…)`. The unknown cancelling gives `E-EQ-NO-SOLUTION` or `I-EQ-ALWAYS-TRUE`. Exam mode does not solve it, and neither does the head of the student's own `⇔` steps.
- **The steps** (`lemma-core/src/eval/steps.rs`): put in the known values / expand and collect like terms → move the x terms left → move the numbers right → divide by the coefficient (multiply by its reciprocal for `x/3`, by −1 for `−x`) → work out the value, in the result unit asked for. Each step is an equation with its reason. Exact fractions stay fractions (`2/3`); other numbers are shown as results are.
- **Verification:** every step is checked before any is shown. At three values of the unknown, each step's `lhs − rhs` must be the same non-zero multiple of the equation's, which means it has the same solution. A step that contains a rounded number is checked to display precision. If any step fails, none is shown: the answer stays, without steps. This is the numeric half of the design below. It uses three fixed points rather than five random ones, so results are reproducible; there is no symbolic check yet.
- **Where it shows:** in the playground, **▸ steps** next to the answer opens the steps under the line (Student mode). In Engineer mode, *Show steps* is in the result's ▾ menu. Exports (LaTeX, Markdown, HTML, DOCX, PDF), the print view and `lemma eval` list the steps under the line when the notebook setting `showSteps` is on. It defaults to on in Student mode and off in Engineer mode, and exam mode forces it off. `lemma eval --json` and MCP results carry `solvedFor` and `steps` (`why`, `math`).
- **Design change:** the rules live in `lemma-core` (`eval::steps`), not in a separate `lemma-steps` crate, because they need the evaluator and the evaluator would need them back (a dependency cycle). The output is `DerivStep { why, pretty }`, without the rule IDs, i18n keys or highlight paths sketched below. Those come with the next rule sets.
- **Cost:** about 19 KB of engine code, of which verification is about 3 KB. The engine is 454 KB. The budget is now 500 KB ([ADR-0002](adr/0002-units-engine.md), amendment of 2026-12-05).
- **Not yet:** systems and "steps not available" as a visible note. Quadratics and isolating a variable came in stage 19 (below).

**Status (2026-12-05): steps for derivatives (stage 17b).**
- **What:** `d/dx(…)` (and `θ = d/dz(w(z))`) gets steps (`lemma-core/src/eval/calculus.rs`). Functions defined above are put in first ("put in the definition of w"). Then one rule at a time, applied everywhere it fits so the list stays short: constant, `x`, sum, constant factor, product, quotient, power (`xⁿ`, `x^a` with a constant exponent), chain, `aᵘ` and `eᵘ`, `√u`, sin, cos, tan, exp, ln. Then *simplify* (`·1`, `+ 0`, whole numbers multiplied out, a product written `2P·z·(3L − z)`, `x · 1/x` cancelled), and last the value *at x = 2.5 m* as the line shows it. Each step is `= …` with its reason.
- **Verification:** the engine's derivative stays numeric. Every step must equal it at three values of `x` near the current one (0.83, 1.07 and 1.29 times it), within 1e-6 of the values' size. If any step fails, none is shown. Expressions the rules do not cover (`|x|`, `x^x`, integrals inside) get the value without steps. Not in exam mode.
- **Where it shows:** as for linear equations (*steps v1* above): ▸ steps in Student mode, the ▾ menu in Engineer mode, and exports and `lemma eval` with `showSteps`.
- **Cost:** about 27 KB of engine code. The engine is 481 KB of the 500 KB budget.
- **Not yet:** a symbolic simplifier (the last tidied form can still hold `x − 1 − (x + 1)`), and integrals (§2.4: through the symbolic backend).

**Status (2026-12-05): steps for quadratics and for solving a formula for a name (stage 19).**
- **Quadratics on their line:** an equation in one name that is not defined and quadratic in it (`x² − 5x + 6 = 0`, `x(x − 3) = 10`, `20 m = v·t − g·t²/2`) reads `⇒ x = 2 or x = 3`. The coefficients come from the sides at −1, 0 and 1, and three more values confirm it is a quadratic. Steps: bring every term to the left (`a·x² + b·x + c = 0`, leading coefficient made positive); then **factor** when the roots are whole numbers or fractions and the unknown is a plain number (`(2x − 1)(x − 1) = 0`, `3x(x − 4) = 0`, `(x − 3)² = 0`), with "a product is zero when one of its factors is zero"; otherwise the **quadratic formula** with the numbers put in and `±`; with no x term, `x² = q` (in the square of the answer's unit: `V² = 16000 V²`) and the square root of both sides. Last, both solutions, "or" between them; a double root is one solution. A negative discriminant is `E-EQ-NO-REAL-SOLUTION`. A quadratic line defines nothing.
- **Solving a formula for a name:** a `solve` block with one unknown and one equation in which it appears once (`solve A:` / `σ = F/A`) undoes the operations around it from the outside in, one step each: add ↔ subtract, multiply ↔ divide, −, a square ↔ the positive square root, √ ↔ square, an n-th power ↔ the power 1/n; since stage 24 also `e^x` or `exp(x)` ↔ `ln`, `10^x` ↔ `log`, another base `aˣ` ↔ `ln` (giving `x·ln(a)`, then a division), `ln` ↔ `exp`, `log` ↔ `10^`, and a power `uⁿ` with n a name ↔ the power 1/n. If other names in it are not defined, the result is the formula (`⇒ A = F/σ`, `t = (v − u)/a`, `v = √(2E/m)`, `h = v²/(2g)` with `g` defined) and nothing is defined. If they are all defined, the solver gives the number as before (with `W-SOLVE-DEFAULT-GUESS` without a guess until stage 24), and the steps lead to it: rearrange, put in the known values, the value. Exam mode shows neither. When every operation is undone one-to-one (no square, no even power), the equation has one solution, so there is no `W-SOLVE-DEFAULT-GUESS` (stage 24; SPEC-001 cases 49 and 69).
- **Verification:** quadratic steps as for linear ones (each a constant multiple of the equation), each written form of the formula evaluated to its root, and every root put back into the original equation. Rearranging: at the defined values, or at two sets of sample values in the dimensions the equation implies, the formula's value must satisfy the equation and every step. If any check fails, no steps are shown (for a formula, no formula either).
- **Display:** a sum in brackets is written against a number or another bracket (`2(x − 1)`, `(x − 2)(x − 3)`, `3x(x − 4)`), and plain text writes `1/R_1` without spaces. "or" is a new text kind (`word`), set upright in the app and every export.
- **Cost:** quadratics about 18 KB, rearranging about 9 KB of engine. The engine is 514 KB; the budget is now 540 KB ([ADR-0002](adr/0002-units-engine.md), amendment for stage 19).
- **Not yet:** a quadratic in a solve block (the name appears twice) and systems of equations (both stage 22); logarithms and exponentials when rearranging (stage 24).

**Status (2026-12-06): steps in solve blocks, and linear systems (stage 22).**
- **One equation, the unknown more than once:** `solve x:` with `x² − 5x + 6 = 0`, `15 m = v_0·t − g·t²/2` or `2z + 3 = z + 5` gets the steps of the equation on its line (factor, the quadratic formula, collect terms). A block keeps one value, so a quadratic's steps end with "the solve block takes the solution its guess leads to", and `I-SOLVE-OTHER-ROOT` names the other root with a guess for it (`solve x ≈ 3:`).
- **Two linear equations in two unknowns** (`lemma-core/src/eval/system.rs`): each is read as `a·x + b·y + c = 0` at 0 and 1 of each unknown's dimension (checked linear at two more points). The steps: put in the known values and write each as `a·x + b·y = c`; multiply one equation and add or subtract it to eliminate an unknown (the simplest multiple: 1, a whole number, a fraction; `2x + 3y = 12`, `x − y = 1` gives `5y = 10`), or use an equation that has only one unknown (`R_B·4 m = F·1 m`); solve for it with the one-equation steps; put its value into the equation where the other unknown is simplest and solve that. Units throughout. Every equation shown is checked at sample values to be the right combination of the typed equations; the last values must match the block's answer as shown.
- **Not independent:** linear equations, as many as unknowns (any number), that have infinitely many solutions (`x + y = 3`, `2x + 2y = 6`) were given an arbitrary one, silently. They are now `E-SOLVE-DEPENDENT`, and contradictory ones (`x + y = 3`, `x + y = 4`) `E-SOLVE-INCONSISTENT`; elimination with scaled rows and columns decides. Independent linear systems no longer warn `W-SOLVE-DEFAULT-GUESS` (the guess cannot change the answer), so Engineer mode shows beam reactions without a guess.
- **Exam mode:** no steps, and the other root is not named.
- **Cost:** about 24 KB of engine. The engine is 539.7 KB; the budget is now 600 KB ([ADR-0002](adr/0002-units-engine.md), amendment for stage 22).
- **Not yet:** steps for three equations (stage 24), four or more, and nonlinear systems (the numeric solver answers them as before).

**Status (2026-12-06): three linear equations, and logarithms when rearranging (stage 24).**
- **Three linear equations in three unknowns:** the unknown and the pivot equation are chosen for the simplest multiples (an equation without the unknown needs none and is used as it is); the unknown is eliminated from the other two, giving equations (4) and (5) ("subtract the first equation from the second equation: equation (4)"); those two are solved as for two unknowns; both values go into the pivot. A multiple with a unit is a division ("divide the second equation by 1 m and add it to equation (4)"). With rounded values put back (`2.333 m`), the last step shows the block's value when the two agree within 2e-3. Each equation is checked as before.
- **Logarithms and exponentials when rearranging:** `solve t:` with `T = T_0·e^(−t/τ)` gives `⇒ t = −τ · ln(T/T_0)`: divide by T_0, take ln of both sides, multiply by −1, multiply by τ. Also `exp(−λ·t)`, `P_0·2^n` (`n = ln(P/P_0)/ln(2)`), `10·log(x/x_0)` (`x = x_0 · 10^(L/10)`), `ln(x/a)` (`x = a · exp(y)`), `P·(1 + r)^n`. A formula with a value only on part of the samples (`x = ln(a − y)`) is checked at the sample sets where it has one (two needed, of six).
- **Dimension inference:** an unknown in an exponent (`e^(−t/τ)`) makes the exponent dimensionless, so `t` is inferred as a time from `τ = 8 min`; before, the solver started from a plain 1 and did not converge.
- **No guess needed for one solution:** a one-equation solve block whose unknown appears once and is undone one-to-one gets no `W-SOLVE-DEFAULT-GUESS`, so Engineer mode shows `F = m·a` solved for a and the cooling time without a guess. A square still warns (SPEC-001 case 69).
- **Display:** a negated product is written `−2b`, not `−(2b)`; `ln(P/P_0)/ln(2)` without a bracket around `ln(2)`.
- **Cost:** about 11 KB of engine. The engine is 550.5 KB, under the 600 KB budget.

**Status (2026-12-09): engine size (stage 26).** Rust's float printer is no longer linked into the engine: display rounding starts from a shortest decimal found with exact rationals (the same digits as Rust's), messages use `float_text`, and the plot JSON is written from whole numbers. The engine is 532.1 KB (−18.4 KB). Measurements and what did not help are in [ADR-0002](adr/0002-units-engine.md) (note of 2026-12-09).

**Status (2026-12-09): reactive engine (stage 27).** Recomputation follows SPEC-001 §7.3 by memo rather than an explicit graph:
- **What is reused:** the engine keeps, per settings, each line of the last evaluation with its result and the names it defined. A line is evaluated again only if its text, its result unit or one of its inputs changed: an input is a name it uses, compared by value (a function by its definition). Since a line's inputs are what the lines above left, an edit dirties exactly its dependents; lines are still visited in reading order, an unchanged one costing a lookup.
- **Not reused:** steps of working (`= …`, `⇔ …`): they read the line above and every number typed above. Globals (`≡`) are evaluated first as before.
- **In the app:** the WebAssembly engine keeps one memo, so typing in a line re-evaluates that line and what uses it. The app's two passes (results first, then substitution lines) have a table each.
- **Speed** (release build, `sheet_speed`): an edit near the bottom of a 500-line sheet 14 → 6 ms (half of it reading the text); of a sheet of 40 integrals and 40 solve blocks 12.5 → 1.6 ms. An edit that every line depends on costs about 10% more than without the memo (13.4 → 14.8 ms).
- **Checked:** every line of the 200 reference worksheets and of 14 tricky sheets (redefinitions, functions and what they capture, solve blocks, steps, globals) is changed, removed and moved, in four settings, with one memo throughout: each result is the same as a fresh evaluation's (`tests/conformance/tests/memo.rs`).
- **Also:** display rounding of a float no longer runs the exact shortest-decimal search of stage 26 when it cannot change the digits (a decimal of up to 15 digits found in float arithmetic; otherwise the float's exact value is rounded, which gives the same digits to 14 or fewer). Stage 26 had made a 500-line sheet about 30% slower; this takes it back to before.
- **Cost:** about 11 KB of engine (the memo's tables); the engine is 542.8 KB. A first version keyed the settings by their `Debug` text, which linked Rust's float printer back in (+37 KB); they are now compared as values ([ADR-0002](adr/0002-units-engine.md), note of 2026-12-09).

#### Steps engine (`lemma-steps`, Rust)

- **Input:** semantic AST + operation (solve for x, simplify, differentiate, evaluate-with-substitution, convert units).
- **Output:** `Step { rule, explanation (i18n key + params), before: tree, after: tree, highlight: path range }`. Rendered as a derivation block; exportable (§1.4).
- **Rule library v1:**

| Area | Coverage |
|------|----------|
| Equations | Linear (collect terms, inverse operations on both sides); quadratic (factor when roots are rational, otherwise the quadratic formula with discriminant); 2×2 and 3×3 linear systems (substitution / elimination); isolate a variable in a product/quotient formula (`σ = F/A`, solve for A) |
| Algebra | Fraction arithmetic and common denominators, expand, collect like terms, simple factoring, exponent and log laws |
| Calculus | Derivatives: power, product, quotient, chain, trig, exp/log rules (recursive trace). Integrals via SymPy `integral_steps`, mapped into our step format and labelled as backend-sourced |
| Units | Factor-label conversion chains; dimensional-consistency explanation ("N/mm² is MPa because…") |
| Substitution | Values with units substituted, then the result |

- **Verification:** every step's before/after is checked for equivalence. The check is symbolic (`simplify(before − after) = 0` via the backend) where available, and **always numeric**: 5 random points in the domain plus a dimension check. If any step fails, the whole derivation is suppressed and "steps not available" is shown. **Unverified steps are never displayed.**
- **"Check my work":** the student writes their own steps as consecutive lines. The engine checks each consecutive pair for equivalence and marks the **first** incorrect line, without revealing the answer.

### 2.5 Inline 2D graphing & plotting (R3) **[MATH] [UX]**

**Creation.**
- Typing a function definition, `w(x) ≔ …`, inserts a plot **directly beneath** it automatically. The setting "Auto-plot new functions" is on by default; Ctrl+Z removes the plot.
- Typing `y = sin(x)` where `y` and `x` are undefined is converted by the editor into `y(x) ≔ sin(x)` (Backspace reverts) and plotted. SPEC-001 §5.6.
- Other ways to create plots: `/plot`, or dragging a function name onto an existing plot to add a trace.

**Default x-range (stored as an expression, so it stays live):**
- If the body uses a defined variable with the same dimension as `x`, the range is `0 ‥ L`. For the beam formula `w(x) ≔ P·x²·(3L − x)/(6·E·I)`, the plot spans the beam and **follows `L`** when it changes.
- Otherwise: angle → `0 ‥ 2π`; dimensionless → `−10 ‥ 10`.

**Plot region (file):**

```json
{
  "id": "01JE…", "kind": "plot",
  "anchor": { "flow": "a3" },
  "traces": [
    { "y": ["w(x)"], "x": "x", "style": { "color": 0, "dash": "solid" } }
  ],
  "x": { "range": ["0‥L"], "unit": ["m"], "scale": "linear" },
  "y": { "range": "auto", "unit": ["mm"], "scale": "linear", "invert": true },
  "markers": [ { "at": ["L"], "label": "δ_max" } ],
  "refLines": [ { "axis": "y", "value": ["L/250"], "label": "limit L/250" } ],
  "view": null
}
```

Range, marker and reference-line fields are **math trees** (here in linear shorthand), so they take part in dependency tracking like any expression. Plot samples are derived and cached (`cache/`), never stored as source.

**v1 trace types:**
- function `y(x)`, multiple traces;
- data from vectors or tables;
- markers;
- horizontal and vertical reference lines (allowable stress, deflection limit);
- **log axes** (Bode plots, S-N curves);
- secondary y-axis.

**v1.x:** parametric, polar, implicit `f(x,y)=0`, contour, 3D.

**Units on axes:**
- Each axis has a display unit (default from the unit system with auto-prefix; user-changeable, e.g. MPa vs ksi).
- All traces on one axis must share a dimension; otherwise `E-PLOT-DIM-MISMATCH`, with a "move to secondary axis" fix.

**Sampling (core):**
- Compile the body once to a fast f64 closure. Plots use float arithmetic, not exact; they are visual.
- **Status (2026-12-09, stage 30):** `Scope::compile` (in `lemma-core`, beside the evaluator) turns a trace into a tree of float operations over the variable in SI. Every part that does not depend on the variable (names, units, `3·E·I`, a function's parameters given constants) is evaluated once by the exact evaluator; user functions are put in. Operations call the same `Number` routines as the evaluator (powers with exact exponents, real cube roots, the domain rules of `sqrt`, `ln`, `asin` …), so a compiled trace gives the evaluator's value bit for bit and is undefined where it errs. Before use, `lemma-plot` checks this at seven points of the range; a trace that is not covered (a unit applied to the variable, `x!`, comparisons, an integral over it) or that disagrees is sampled with the evaluator as before. 4,000 samples of a beam deflection: 23 ms → 0.25 ms (`cargo run --release -p lemma-plot --example plot_speed`); a plot of two traces takes about 0.3 ms. About 9.5 KB of engine (552.2 KB).
- Start with 200 uniform points. Subdivide adaptively where the screen-space turning angle exceeds 5° or values become non-finite. Cap at 4,000 points per trace.
- **Discontinuities** (jump + sign change, e.g. `tan x`, `1/x`, `floor`) break the polyline; no false vertical connectors.
- **Domain gaps** (`√` of a negative) are drawn as gaps.
- **Aliasing** (oscillation faster than the resolution, `sin(1/x)` near 0) → `W-PLOT-ALIASING`.
- Ticks use 1-2-5 "nice numbers" in the axis display unit.

**Interaction:**
- Pan and zoom (wheel, pinch, pen); hover readout with units; a trace cursor that snaps to the curve.
- Click to drop a labelled marker, optionally "Create definition" → `x₁ ≔ 1.25 m`.
- Drag axis ends to edit the stored range; double-click resets.
- Zoom resamples at the new resolution. The stored `view` is separate from the default range.

**Live:** a plot is a DAG node like any region. A dependency change resamples it (preview first, refine after).

**Rendering:**
- Core emits a **scene** (polylines, ticks, labels as laid-out glyphs).
- The UI draws it with Canvas2D at 60 fps (cached transform while panning, then resample).
- Exporters render **the same scene** to SVG/PDF.
- Colorblind-safe palette, with dash patterns also distinguishing traces for black-and-white printing.
- Every plot has an auto-generated text description and a data-table view (accessibility).

**Status (2026-12-02).** First version in the playground. `lemma-plot` checks units exactly at a few points, then samples with the engine's own evaluator in float mode (200 uniform points, midpoint refinement up to 4,000, breaks at jumps, gaps where undefined, robust y-range against asymptotes, `W-PLOT-ALIASING`), picks axis units as results do, and makes 1-2-5 ticks. The app draws SVG (hover readout, colorblind-safe colors with dashes) and saves `plot` regions as above (traces, `x.range`, units; other fields kept). 📈 next to a one-variable function inserts a plot with the default range rule above. `lemma export` includes plots: SVG in HTML, pgfplots in LaTeX, a value table at the ticks in Markdown. Reference lines (`y = L/250`, `x = a`) and markers (`at L`) are expressions in the same scope, unit-checked against their axis (a mismatch is `W-PLOT-REF` and the curves are still drawn), and widen the axis to stay visible; the app also states where each curve first reaches each horizontal line. **Log axes** (`x.scale` / `y.scale: "log"`, a *scale* menu in the app): sampling and refinement happen in log₁₀ coordinates, so a straight line on log–log paper needs no extra points; on a log value axis, values at or below zero are gaps. The value axis ends on whole decades. Ticks are decades, with 2 and 5 × 10ⁿ added when the axis spans 2.5 decades or fewer and every n-th decade when it spans more than 8; 2–9 × 10ⁿ are minor grid lines. A range from 0 or a °C axis is `E-PLOT-LOG`, and limit lines or markers at or below zero are `W-PLOT-REF`. Exports use pgfplots `xmode=log` with the app's tick labels. **Pan and zoom:** drag moves the view; Ctrl+wheel, trackpad pinch (which arrives as Ctrl+wheel) and the + / − buttons zoom around the pointer or the centre; a plain wheel still scrolls the page. Double-click or *fit* goes back to the whole range. While the view changes, only that plot is resampled, once per frame; the page is updated when the gesture ends. The view is stored apart from the range, as values with units in the axes' display units (`"view": {"x": ["1[m] ‥ 2[m]"], "y": ["5[mm] ‥ 25[mm]"]}`), so it survives unit changes. The engine samples only the visible part and refines to the visible height. A zoomed side axis keeps exactly its ends, and limit lines no longer stretch it. A view that does not fit the axis is `W-PLOT-VIEW` and is ignored. Exports show the view. **Secondary axis:** curves are placed on axes by their dimension. The first kind of value goes on the left; a second kind, such as a moment next to a deflection, gets a right axis with its own unit (setting *right*), ticks, title and view. A third kind is `E-PLOT-DIM-MISMATCH`. This replaces the planned "move to secondary axis" fix: nothing has to be moved by hand. Horizontal limit lines go on the axis whose dimension they match, and markers show each curve's value in its own unit. The right axis is saved as a `y2` axis, with `view.y2`. In exports, the SVG gets right-hand tick labels and LaTeX uses a second pgfplots axis (`axis y line*=right`). **Auto-plot:** a one-variable function that appears in the box being edited, and stays for about a second, gets a plot under the box. The editor keeps the focus, and a toast offers Undo. Functions already on an opened page are not plotted, nor is one that already has a plot. *File ▾ Auto-plot new functions* turns this off. It is the notebook's `settings.autoPlot` (stage 29, 2026-12-09): saved in the `.lemma` file when off, read back on opening it, and on for a new page or an example. **Markers → definitions:** Shift+click on a plot drops a marker at a round position (about 1/500 of the axis). Its *define* button writes `x₁ = 1.25[m]` and `w(x₁) ==` for each curve into the calculation above the plot, and the marker then follows `x₁`. Not yet: the compiled f64 closure (a pure speed-up).

**Trade-off:** building our own instead of using uPlot/Plotly costs about 6–8 engineer-weeks. In exchange we get units on axes, determinism, identical export output, and headless rendering for CLI/MCP.

### 2.6 Geometry sketch & proof module (G1–G5) **[MATH] [UX] [QA]**

The full data model, validation rules and conformance cases are in [SPEC-011](specs/SPEC-011-geometry-and-proofs.md). This section covers the product and UX design.

**Where it lives.**
- Two new region kinds: `geometry` (an interactive diagram) and `proof` (Given / Prove + steps), linked by ID.
- A teacher's **problem block** groups text + diagram + proof skeleton.
- Proof checking is a Student-mode feature and is disabled in exam mode.

#### Layout

```
┌ Problem 3 ────────────────────────────────────────────────────────────────┐
│ Given: M is the midpoint of AB; AC ≅ BC.     Prove: △AMC ≅ △BMC             │
├────────────────────────────────┬──────────────────────────────────────────┤
│              C                 │  #  Statement        Reason            │  │
│             ╱│╲                │  1  M is midpt of AB  Given ▾          ✓  │
│          ╲ ╱ │ ╲ ╱             │  2  AM ≅ BM           Def. of midpoint ▾✓  │
│           ╱  │  ╲              │      uses: 1                              │
│          ╱   │   ╲             │  3  CM ≅ CM           Reflexive Prop. ▾ ✓  │
│       A ╱────┼────╲ B          │  4  △AMC ≅ △BMC▌      SSS ▾             ?  │
│           |  M  |              │      uses: Given 2, 2, 3                  │
│                                │  [+ step]  [¶ paragraph]  [Check proof]   │
│ ▸ • ╱ → ↔ △ ○ ⊥ ∥ ·M ∠½ │ ⫶ ⌒ ∟ ⇉ ▒ │ A↔P                              │
└────────────────────────────────┴──────────────────────────────────────────┘
```

- **Wide screens:** diagram on the left, proof on the right. The diagram stays pinned while a long proof scrolls.
- **Portrait / narrow:** the diagram goes on top and is collapsible; a floating mini-diagram appears once it scrolls out of view, so click-to-insert keeps working.

#### Sketch tool (G1)

- **Toolbar** (appears when the diagram has focus; single-key shortcuts):
  - Select/Move `V` · Point `P` · Segment `S` · Ray `R` · Line `L` · Polygon `G` · Circle `C`
  - Perpendicular `⇧P` · Parallel `⇧L` · Midpoint `M` · Angle bisector `B` · Angle `A`
  - Markup: Ticks `T`, Arcs `⇧A`, Right angle `Q`, Parallel arrows `⇧R`, Highlight `H` · Rename `F2`
- **Construction is tap-tap:** a segment is two points (existing or new); a perpendicular is a line, then a point; a midpoint is two points or a segment.
- **Auto-labels:** `A, B, C …` in creation order, skipping used letters. Rename with `F2` or by double-tapping a label. A rename updates every reference everywhere (D21).
- **Snapping:** to points, objects (gliders), intersections and an optional grid.
  - **Inference guides** show a dashed "⊥ / ∥ / midpoint" hint when you are close.
  - A guide never creates a hidden constraint; a **"Make perpendicular"** chip converts it into a real construction.
- **Pen:** rough strokes are converted to objects by the ink shape recognizer (line, circle, polygon). A tap selects; the barrel button opens the markup palette.
- **Dragging:** free points drag at 60 fps with live dependents. Intersections keep continuity (no flipping). Degenerate states hide dependents until resolved.
- **Teacher authoring:** lock objects, hide construction aids, choose what students may drag, set the validation policy and allowed theorems, write an answer key (stripped by **Export → Student version**). Answers, auto-check, guides and password protection are covered under *Teacher tools* below.

#### Constrained (CAD) mode and the dimension tool (G6–G7)

```
┌ Diagram 1 ─ Constrained ── 0 DOF ✓ fully constrained ───── [Fit] [Dims ▾] ┐
│                                                                            │
│         D ┌──────────────── 8 cm ───────────────┐ C                        │
│           │                                     │                          │
│        5 cm                                     ⟂                          │
│           │                                     │                          │
│         A ●─────────────────────────────────────┘ B      ⚓ = fixed         │
│ [⚓ fix][═ coincident][— horiz][| vert][∥][⟂][= equal][◯ tangent][⊙ conc]   │
│ [↔ dimension] [∠ angle dim] [⌀ radius]                                     │
└────────────────────────────────────────────────────────────────────────────┘
```

- **Constraints** are applied from the toolbar or by right-clicking two objects ("make parallel"). Each shows a small glyph next to its objects; click a glyph to select or delete it.
- **Auto-constraints while drawing:** snapping to horizontal, vertical, coincident or on-curve *offers* the constraint; accepting it is one tap. Nothing is added silently.
- **Dimension tool:**
  1. click a segment, two points, a circle or two lines;
  2. drag to place the dimension line;
  3. type the value — `8 cm`, `30°`, or an expression such as `L/2` or `2x + 3`.
  - Reference (driven) dimensions are shown in parentheses.
- **Status bar:** DOF count and status, drawn with the usual CAD conventions. Movable geometry is drawn in the "free" color; fully constrained geometry is in normal ink. Redundant constraints get a warning listing them. A conflicting edit is refused, and the smallest conflicting set is highlighted.
- **Scale that looks good:** real units in the diagram, **Fit** on load and on demand, an optional scale bar, and a "not to scale" flag for figures that are intentionally distorted.
- **Hide or show dimensions** (`Dims ▾`): all, none or chosen. Each dimension can be shown as its value, as a name (`x`), or as `?`. Teachers hide the unknown in the student view; a hidden dimension still constrains.
- **Live link to calculations:** a dimension `L` follows the notebook variable `L`. Change it, and the figure re-solves and every `m∠…` / `AB` measure downstream updates.
- **Markup becomes enforceable:** tick marks, arcs, right-angle marks and parallel arrows can be **enforced** as constraints. That is what lets validation say ✗ (V4) on constrained figures.

#### Teacher tools: answers, auto-check, guided answers, protection (G8–G10)

- **Answer box:** select a region → **Set answer**. The kinds are:
  - **value:** a quantity with tolerance; any compatible unit is accepted and converted, or one unit can be required;
  - **expression:** equivalence;
  - **multiple choice**;
  - **proof:** the proof completes with every step ✓.
  - Students press **Check**. They get ✓ / ✗ / "≈ check significant figures" / "your answer is a length, expected a force", and attempts are optionally limited.
- **Guided answer:** a step-by-step solution with hints and diagram highlights. Released **always**, **after n attempts**, **after correct**, **with a release code**, or **never**. Students open one step at a time, and the file records how many steps they opened.
- **Password lock:**
  - The answer key and guides are **encrypted** with the teacher's password (Argon2id + XChaCha20-Poly1305).
  - Locked content (problem, diagram, givens, answer settings) is **signed** with the teacher's key (Ed25519).
  - Auto-check uses **salted slow-hash commitments**, so it works offline without the answer being readable.
  - The UI is explicit about the limits:
    - "Students can't read the key without the password."
    - "Edits to locked content are **detected**, not prevented."
    - "Multiple-choice and small whole-number answers can be found by trial and error."
- **Student version export** can leave the key out entirely; checking then works from the commitments alone.
- **Submit** freezes the student's answers with a snapshot, and later changes show up as post-submission edits.

**Status (2026-12-10): first teacher tools (stage 33).**
- **Answer boxes, kind `value`:** on the active calculation box, **Answer…** asks for the name the student defines (suggested: the last name the box defines), the expected value (it may use names above, so `P·L/4` works), significant figures (3) and an optional number of tries. The region gets `props.answer` (SPEC-011 §8.2) with two commitments and no readable answer. Under the box, **Check** evaluates the page up to the box and asks the engine (`answer_probe`) for the student's value in coherent SI rounded down, to nearest and up, with its dimension; the verdict is ✓, "≈ right to n − 1 significant figures, check your rounding", "your answer is a length, expected a force" (the expected kind is stored in clear) or ✗. Any unit of the right kind is accepted. Tries used and the last verdict are saved in the file.
- **Protection:** PBKDF2-SHA-256 from WebCrypto, 300 000 iterations (~50 ms a guess) for commitments and 600 000 for the Exam lock (ADR-0004, instead of Argon2id for now). A plain whole number as the answer asks for confirmation, since it can be found by trying values; the dialog says a script could find any answer the same way.
- **Tests:** `lemma-core::answer` (canonical forms, carries at a power of ten, rounding boundaries); `app/scripts/answers.test.mjs` (commitments, verdicts, the lock); the smoke test sets an answer, checks four values, locks Exam mode, saves and reopens, and unlocks.
- **Not yet (after stage 33):** the rest came in stage 35 (below), except `proof` answers, a required unit and checking answers from the CLI or MCP.

**Status (2026-12-10): teacher tools, second part (stage 35).**
- **Answer kinds:** **Answer…** offers *A value*, *A formula* and *A choice*. A formula answer is a function the student defines (`f(x) = …`): its canonical form is its values at five fixed sample points, at 6 significant figures, with units, from the engine's `answer::function_probe` (`answer_function_probe` in WASM). Any equal formula and any parameter name match (`t² + 2t + 1` for `(x + 1)²`); the parameters' units are part of the answer (`w(x)` with x in m). A choice answer works on a text box too: the options are in clear, which one is right is a commitment, and the dialog says that trying each option finds it.
- **Check on Submit:** `feedback: "on-submit"` hides Check; **Submit** checks those answers and records a snapshot (`submissions`: time and SHA-256 of the answer boxes). A later change shows "changed after submission".
- **Guided answers:** steps (Markdown) with a policy: always, after n tries, after a correct answer, with a release code, never. The last three are sealed with AES-256-GCM (ADR-0006): the release code (80 bits, `K7QD-9M2X-…`) or the right answer's canonical form opens them; the teacher's key always does. Students show one step at a time (`revealed` counts them). The dialog says that "always" and "after n tries" steps are readable from the file.
- **Teacher password and signatures:** **Teacher ▾** signs in (or sets the password), signs and locks the page, and exports the student version. Sign and lock marks every calculation and text box that is not an answer box `locked` and signs the locked boxes, the answers' settings and Exam mode with Ed25519 (the key sealed in the file under the password). Without the teacher signed in, a locked box can't be edited or deleted by any route (typing, Inputs, undo, an AI client). A banner shows "✓ Signed by the teacher (your key) · key 34D5 FE91 28B8", or "⚠ Changed since the teacher locked it: Calculation 2, the answer of …". The Exam lock uses the same password; locking Exam signs the teacher out.
- **Student version:** without the signing key, the guides' teacher keys and codes, `never` guides, tries and submissions; the signature stays valid.
- **Engine fix on the way:** in a function's own line its parameters are names, so `f(t) = t² + 2t + 1` is 2·t, not two tonnes, and `g(L) = 3L` is 3·L (a unit symbol written against a number was read as the unit).
- **Tests:** `lemma-core::answer` (formula forms: equal formulas, units, two parameters); `app/scripts/teacher.test.mjs` (formula and choice answers, guides by policy, signatures and change detection, the student version, submission hashes); smoke step 36 (a formula answer with a code-released guide, a choice on a text box, Sign and lock, a locked box refusing edits, the code, Submit, reopening).
- **Not yet:** `proof` answers (they need the proof region, G-M2/G-M3), required forms ("factored"), a required unit, diagram highlights in guides, Argon2id / XChaCha20-Poly1305 in the desktop app, the teacher key in the app profile instead of the file, and checking answers from the CLI or MCP.

#### Given markup (G2)

- **Ticks:** with the Ticks tool, tap a segment for one tick, then tap the matching segment for the same count. Press `T` again for the next group (two ticks).
- **Arcs, right-angle squares and parallel arrows** work the same way on angles and lines.
- **Each fact-bearing mark shows a small "+ Given" chip.** Accepting it adds `AB ≅ CD` to the proof's Given list, and adding a Given offers to mark the diagram (two-way sync).
- **Colors are only for emphasis;** meaning is always carried by mark counts (accessibility).

#### Click-to-insert (G3)

- **Hover** (mouse or pen) highlights an element and previews what would be inserted (`insert AB`).
- **A tap inserts a `geo` reference at the caret** of the active solution line or proof cell, without moving focus.
- **Context decides the form:**
  - after `≅`, `∥`, `⊥`, or at the start of a proof statement → the figure (segment `AB` with overline);
  - after `=` or in a calculation → the measure (`AB`, `m∠ABC`).
- **Shift-tap** cycles candidates (segment → line → endpoint); a long-press opens a chooser with previews. Taps in crowded spots always show the chooser instead of guessing.
- **Links work both ways:** hovering a reference in the solution highlights its object on the diagram.
- **Keyboard parity:** typing `AB` offers a "link to Diagram 1" chip. `Alt+Arrow` walks objects and `Enter` inserts.
- **Live measures:** `m∠ABC =` in an ordinary math region evaluates from the diagram and updates while dragging. With diagram units set, lengths are quantities.

#### Proofs (G4)

- **Given and Prove** headers sit at the top; the Prove statement is built with click-to-insert like any other line.
- **Two-column table** (default):
  - `Enter` adds a row, and `Tab` moves to the Reason cell.
  - Under each reason, **"uses"** chips list the premises. They are auto-filled from matching earlier lines, and you can click to change them; hovering highlights them in the proof and on the diagram.
  - Each row gets a status badge after **Check proof** (or live, by teacher policy).
- **¶ Paragraph:** generates prose from the steps ("Since M is the midpoint of AB, AM ≅ BM by the Definition of Midpoint. …").
  - It stays linked to the structured steps until the student edits it freely. From then on it is an unvalidated free-form paragraph, and switching back asks which version to keep.

#### Reason dropdown (G5)

```
┌ Reason ─────────────── 🔍 vert ─┐
│ GIVEN                            │
│   AC ≅ BC                        │
│ ANGLES                           │
│ ▸ Vertical Angles Theorem        │
│     vertical angles are ≅        │
│ RECENT                           │
│   Definition of Midpoint         │
└──────────────────────────────────┘
```

- **Organization:**
  - Fuzzy search over names and aliases; collapsible categories.
  - Given items come first, shown by their statements; then recently used reasons.
  - Each entry has a one-line statement and a tiny schematic.
- **Contents:** about 70 v1 entries:
  - properties of equality and congruence; definitions; postulates;
  - angle theorems; parallel-line theorems and converses;
  - SSS / SAS / ASA / AAS / HL, CPCTC; triangle theorems; similarity.
- **Curriculum profiles** (`us-hs-common`, `uk-gcse`, `generic`) set names and the postulate-vs-theorem split. All wording is our own.
- **"Suggest reasons"** (ranks theorems that fit the statement) is **off by default**, so the dropdown doesn't give away answers. Teachers can turn it on.

#### Smart validation (Student mode)

| Level | Example catch | Verdict rules |
|-------|---------------|---------------|
| V1 Form | "SAS" cited for `AM ≅ BM` (SAS concludes triangle congruence) | ✗ allowed |
| V2 Premises & correspondence | SAS citing ∠C, which is not between the two sides used; CPCTC before any triangle congruence; "Given" on a statement that isn't a Given | ✗ allowed; names the missing or mismatched premise |
| V3 Configuration | Student taps ∠1 and ∠2 and picks *Vertical Angles*, but they are a linear pair (shared arm), which the construction shows; *Alternate Interior Angles* where the angles are on the same side of the transversal | ✗ only on constructed figures; **?** on approximate ones |
| V4 Truth in figure | `AB ≅ CD` but the lengths in the drawing differ by 30% | ✗ on constrained figures that enforce the givens; **?** ("looks false in your drawing") on free or "not to scale" figures |
| V5 Generic truth (v1.x) | A statement that is true only because of how this figure happens to be drawn | Random perturbations that respect the givens |

- **Why click-to-insert makes validation reliable:** statements built by tapping carry exact object IDs, so the checker never guesses which `AB` is meant. Typed, unlinked names give **?** for V2/V3.
- **Feedback is a ladder of hints, each shown on request:** "Step 4 needs another look" → "SAS needs the angle *between* the sides you used" → highlight ∠B vs ∠C on the diagram. The answer is never shown.
- **Gates:** zero false ✗ on a corpus of 300 correct teacher-written proofs, and ≥ 80% of seeded errors caught.
- Everything runs locally; nothing is reported anywhere.

**Engine choice.** We build our own `lemma-geometry` crate (Rust core, WASM in the app, native in the CLI) for four reasons:
1. The data model needs stable IDs, constructions and facts.
2. Diagrams must export identically and render headlessly (PDF/DOCX/TikZ, MCP `render`).
3. It shares the plot scene renderer.
4. Existing dynamic-geometry apps either have licenses incompatible with our MIT/Apache distribution or are UI-first libraries without a headless core.

We design our own tool and UI, not a recreation of an existing product.

**Status (2026-12-10): geometry sketch and proofs, first version (stage 36).** Built in the app in TypeScript, not in `lemma-geometry` (ADR-0007: the engine budget, and only the app needs to run constructions); the file keeps each measure's value and the drawing, so the CLI, MCP and exporters need no geometry code.
- **Figures (`+ Figure`, region `geometry`):** points (free, on a line or circle, on a crossing), segments, lines, rays, circles, polygons with real side segments, midpoints, parallels, perpendiculars, perpendicular bisectors, angles. Dragging moves what is built on a point; a crossing keeps the solution nearest where it was, so it doesn't jump sides (G3); undefined objects are hidden and named. Auto labels (`A`, `B` …, `ℓ`, `m` …); renaming to a label in use swaps the two. Marks: ticks, arcs, right angle, parallel arrows (click again for more). Pan by dragging the background, zoom, Fit, a resize grip.
- **Measures into the calculator:** the 📏 tool (or clicking a part while writing a calculation) adds `AB = 5.25[cm]`, `m∠ABC = 37.5°`, `r_O`, `area_ABC` to the sheet where the figure is; `∠` is now a letter in names, so `m∠ABC` is one name. Calculations below follow a drag (G2, G5).
- **Click-to-insert:** with the caret in a calculation or a proof cell, a click on the figure writes the part there (`AB`, `∠ABC`, `△ABC`, or the measure name in a calculation) and the caret stays (G4).
- **Proofs (`+ Proof`, region `proof`):** Given, Prove, numbered steps with a reason from the library (Given items, 22 theorems: properties of congruence, definitions of midpoint, angle bisector, perpendicular, right angles, vertical angles, alternate interior/exterior and corresponding angles and converses, SSS, SAS, ASA, AAS, HL, CPCTC, the isosceles theorem and converse), *from step n*, or own words. **Check** (Student mode, not Exam mode): V1 form, V2 premises with correspondence (SAS with a non-included angle names the included one, G7), V3 configuration from the constructions (✗ only when the points are constructed, G6), V4 truth in the drawing (only **?** in a free figure, G9), own words **?** (G8); completion up to symmetric forms (G10); the uses of each step; feedback one level at a time (message, why, show me on the figure). Paragraph layout written from the steps.
- **Export:** SVG in HTML, TikZ in LaTeX, vectors in PDF, a DrawingML group in Word (alt text: the description), proofs as numbered tables or the paragraph; Markdown gives the description and the table. MCP `read` lists a figure's description and measures and a proof's steps.
- **Example:** *Triangle proof* (an isosceles triangle, its measures used in a calculation, a proof to finish).
- **Tests:** `app/scripts/geometry.test.mjs` (G2, G3, G6–G10, drawing, hit testing, the stored form); `lemma-export/tests/figures.rs` (measures in the sheet, every writer); smoke step 37 (drag, measures, click-to-insert, Check, rename, the segment tool, save and reopen).
- **Not yet:** constrained (CAD) mode and dimensions (§2.4, with `lemma-geometry`), `geo` references in math trees (statements are text; a rename rewrites them), the "+ Given" chips and two-way markup sync, typed-name linking chips, keyboard walking of the figure (Alt+Arrow), notation profiles, curriculum profiles, `proof` answers, V5.

---

## 3. Phased Roadmap (Windows MVP)

**Status of M1 undo/redo in the playground (2026-12-04).** Page-wide history in `app/src/history.ts`. Every change of the page's boxes is recorded in one place, whatever made it: typing, the Inputs panel, Alt+drag, markers, auto-plot, moves, deletes, plot settings, AI accepts. Changes to the same boxes less than a second apart merge into one step (at most 4 s for text; a drag merges however long), and 200 steps are kept. Ctrl+Z and Ctrl+Y / Ctrl+Shift+Z work everywhere except the title field, replacing the text boxes' own undo, which misses the changes the page makes for them; the caret returns to where the text changed. Opening, creating or loading a page starts a fresh history.

**Status (2026-12-09): op log (stage 28).** The history is now the op log of SPEC-001 §9 instead of copies of the page. The one recording point stays: the difference between the page before and after a change is turned into notebook-level ops (create, delete, move, set props, a splice of a box's text, reorder), and a change that merges with the one before adds its ops to the same transaction. A transaction has an id, an actor (`ai` when it adds an MCP client's draft), a time and a label ("typing", "move", "delete box" …), which the Undo and Redo buttons show. Undo applies the inverse ops in reverse order to the page as it is; redo applies the ops again. A typing burst now keeps its splices rather than a copy of every box on the page. `npm test` (`app/scripts/history.test.mjs`, run in CI): the ops of 1000 random changes (typing, moves, props, adds, deletes, pastes, reorders) turn each page into the next and back, and 50 random histories undo to every earlier page and redo to the last. **Not yet:** splices of the math tree (the playground's math boxes hold text), and keeping the log in the file.

**Assumed team:** 2 Rust core, 2 front-end/editor, 1 math/numerics, 1 ML, 1 designer, 1 QA/domain, plus the PM/founder (or equivalent contributor time). About 9 months to a public 1.0 at full-time capacity. With mostly part-time volunteers, expect 1.5–2× longer. Milestones overlap.

*v0.3 changes are in **bold**. Net effect: +4 weeks to 1.0 (≈ week 42) at the same team size.*

| Milestone | Weeks | Scope | Exit criteria (measurable) |
|-----------|-------|-------|----------------------------|
| **M0 — Spikes & gates** | 0–**5** | (1) WebView2 ink latency spike with Delegated Ink Trails; (2) editor prototype covering fractions, scripts and matrices; (3) units core + dimension checker prototype; (4) SymPy sidecar packaging; (5) HWR: dataset license audit, baseline own model, launch the community data drive; (6) file format v0 per SPEC-001; **(7) export + Rust math layout spike; (8) CLI + MCP spike** | Ink: app-attributable latency ≤ 16.7 ms p95 on 3 reference devices, **or** decide the native overlay. Editor: 50 scripted expression-entry tasks with zero "stuck cursor" states. Sidecar: cold start < 1.5 s, installer delta < 40 MB. HWR: baseline ExpRate measured on an engineering test set; v1 target fixed. **Export: one sample notebook → PDF, DOCX (opens in Word and LibreOffice with editable equations) and LaTeX (compiles with tectonic). Layout ≤ 1 ms per typical formula in WASM. MCP: an MCP client reads a notebook and evaluates an expression with units** |
| **M1 — Notebook foundation** | 3–12 | Doc model + op log + undo/redo, pages and templates, text blocks, **raw ink capture/render/erase/lasso**, `.lemma` v1 with autosave and recovery, MSIX + signed installer, auto-update, opt-in crash reporting, ARM64 build, **public repo + CI + contributor docs**, **headless core + `lemma` CLI skeleton (`check`, `eval`, `export pdf`), core-native PDF export, offline-mode switch + air-gap CI job, portable mode** | 1,000-page stress notebook opens in < 2 s; zero data loss in 10k-iteration kill-during-save test; ink tools usable for a full lecture; **air-gap CI job green with 0 outbound connection attempts** |
| **M2 — Keyboard math (P2)** | 8–18 | Structured editor, all input rules in §2.2, palette, Ctrl+K, slash commands, LaTeX/MathML copy-paste, unit tokens (display + conversion only), MathCAT speech, **`lemma-layout` in production, LaTeX export, `.lemma.md` text form (read/write)** | **Private alpha** (30 students + 10 engineers). Median time to enter a 20-expression benchmark sheet ≤ 1.5× a LaTeX expert and ≤ 0.7× Word equation editor. **Exported LaTeX of the benchmark sheet compiles with no edits** |
| **M3 — Live calc + units + plots (P3 core)** | 14–**28** | Evaluator, reactive DAG, dimension type checker, unit DB v1, numeric solvers (scalar, linear, nonlinear solve blocks, integrals), result formatting, **live-dependency UX (§2.3), Engineer mode (strict severities, dual units), inline plots v1 (§2.5), DOCX export, headless MCP server v1 (read/evaluate/check/convert/solve/insert/export)** | 100% pass on the units golden corpus; 200 engineering reference worksheets match their references within tolerance. **A top-input change updates all dependents ≤ 100 ms p95 on a 500-region sheet. The plot sampler passes the discontinuity corpus (tan, 1/x, floor, √ gaps; sin(1/x) warns). DOCX passes the Open XML validator and renders in Word + LibreOffice.** **Closed beta** |
| **M4 — Handwriting + handwrite-to-solve (P1→P3)** | 18–**34** (ML from week 0) | Stroke grouping, math/text zone classifier, own math HWR model integration, keep-ink/replace/live modes, per-symbol correction, context rescoring, text HWR via Windows recognizer, ink search, **handwrite-to-solve bridge (§2.1): live evaluation in ink, lasso → solve block, "interpreted as", confidence gating** | ExpRate ≥ target set in M0 on held-out *engineering* set; median time-to-correct an error < 3 s; p95 recognition latency < 300 ms. **Pen-up → result ≤ 1 s p95; 0 evaluations of below-threshold recognitions without confirmation (audit log)** |
| **M5 — Symbolic + Student mode + hardening → 1.0** | **28–42** | SymPy backend (simplify, solve, diff, integrate), explicit-substitution "calc report" view, **Student mode: `lemma-steps` v1 + "check my work" + exam mode, MCP attach-to-running-app + review queue, export profiles + PDF/A**, open-source 1.0 release work (dependency license audit, signed builds, winget/Store listing), onboarding, templates, performance pass, accessibility audit, docs | Zero P0/P1 bugs; crash-free sessions ≥ 99.5%; accuracy suite green; external domain review signed off. **0 unverified steps displayed across a 1,000-problem corpus; steps available for ≥ 90% of problems in the v1 coverage list.** **Public 1.0 on Windows (~week 42)** |

**Cut lines if the schedule slips** (in this order; each moves to 1.1):
1. MCP attach-to-running-app (headless MCP stays).
2. DOCX export (PDF + LaTeX stay).
3. Secondary-axis, log-axis and data-trace plots (function plots stay).
4. Step coverage reduced to equations, derivatives and unit chains.

**Geometry & proof track (v0.4, parallel; needs +1 geometry/UX engineer plus part-time design and education QA):**

| Track milestone | Weeks | Scope | Exit criteria |
|-----------------|-------|-------|---------------|
| **G-M1 Engine + sketch + constraints** | 16–**30** (after M2's editor model is stable) | `lemma-geometry` construction DAG with all v1 object types; dragging with branch continuity; auto-labels; snapping and inference guides; pen shape conversion; markup tools; **constraint solver + DOF analysis, constraint tools, dimension tool (values as math trees / notebook variables), Fit / scale bar / not-to-scale, show/hide dimensions, enforceable markup**; `geometry` region in the file format; vector export | SPEC-011 G1–G3, **G13–G18** pass; 60 fps drag on a 200-object diagram (**solve ≤ 4 ms per frame** for 100 constraints); 5 teachers build 10 standard figures each, median < 2 min per figure |
| **G-M2 Linking + proofs** | 24–34 | `geo` reference atoms; click-to-insert with keyboard parity; notation profiles; `proof` region (two-column + generated paragraph); `theorems.toml` v1 (~70 entries, 2 profiles); reason dropdown; Given ↔ markup sync | G4, G5, G10–G12 pass; a 6-step benchmark proof takes ≥ 50% fewer keystrokes than typing it |
| **G-M3 Validation + authoring** | 30–42 | V1–V4 validation and the hint ladder; teacher authoring (locks, policy, allowed theorems, answer keys, Student-version export); **answer boxes + auto-check, guided answers with release rules, password sealing + signatures, Submit snapshots**; TikZ export; accessibility (descriptions, keyboard navigation) | G6–G9, **G19–G22** pass; **0 false ✗** on 300 correct teacher-written proofs; ≥ 80% of seeded errors flagged; an external security review of the protection model, with its stated limits confirmed |

- **Without the extra engineer,** the whole track moves to 1.1 (≈ +10 weeks after 1.0) rather than delaying 1.0.
- **Geometry cut lines (to 1.1, in order):** V3 configuration checks (keep V1–V2) → paragraph generation → TikZ export → circle/arc references.
- **v1.x:** V5 generic-truth sampling (if it doesn't make the 1.0 stretch), transformations, circle and quadrilateral theorem sets, compass-and-straightedge mode, required answer forms ("factored").
- **Added geometry cut lines (v0.5, before the existing ones):** guided-answer release codes → enforceable markup → expression answers (value, choice and proof answers stay).

**Out of MVP (explicit):** cloud sync and collaboration, macOS/Web/Android, ODEs and optimization, programming constructs (loops, if/else), engineering data libraries, Mathcad import, uncertainty propagation, **in-app AI chat panel, parametric/polar/implicit/3D plots**.

**Post-1.0 sequence:**
1. **macOS** (Tauri; Electron fallback). Mostly packaging plus pen/trackpad input.
2. **Web** (same UI, core in WASM, Pyodide/cloud symbolic, cloud HWR or WebGPU model). This milestone also adds sync with the CRDT.
3. **Android** (WebView shell; native low-latency ink via `androidx.graphics` front-buffered rendering if WebView latency is insufficient).

### 3.1 Key technical risks **[ARCH] [MATH] [ML]**

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| WebView ink latency or feel is not good enough | Medium | High (P1 credibility) | M0 gate; native DirectComposition overlay as a pre-designed fallback; ink layer isolated behind an interface |
| Structured math editor complexity (cursor and selection edge cases) | High | High | Own the model in Rust; fuzz random keystroke sequences (tree stays valid, undo is exact inverse); scripted UX benchmarks |
| HWR accuracy on engineering notation | Medium | High | Context rescoring; domain synthetic data; vendor fallback; keep-ink mode makes errors non-destructive |
| No commercial HWR fallback (open model only) | Medium | High | Keep-ink mode makes misrecognition harmless; label HWR "beta" until it meets the accuracy gate; optional bring-your-own-key cloud plugin |
| Maintainer capacity / funding | Medium | High | Narrow MVP; grants; strong contributor onboarding; modules with named owners; specs written down so contributors can work independently |
| Numerical wrong answer used in a real design | Low | **Severe** (trust, safety) | §3.3 accuracy program; dimension checks; visible assumptions (radians assumed, gauge reference); calc-report substitution view so humans can verify; the license's no-warranty clause plus clear in-app guidance that results must be checked |
| Scope creep toward "Mathcad parity" | High | High | Each milestone has explicit out-of-scope lists; PM owns cuts |
| Sidecar Python: size, antivirus false positives, startup | Medium | Medium | Embeddable CPython, code signing, lazy start, backend trait allows a swap |
| Unit ambiguity annoys users (m = meter or mass?) | High | Medium | Distinct unit styling, disambiguation chips, per-document memory, usability tests in M2 |
| Large-worksheet performance | Medium | Medium | Incremental DAG, memoization, Worker isolation, perf CI with budgets |
| File corruption / data loss | Low | Severe | Atomic saves, journal, recovery, round-trip corpus in CI |
| **(v0.3)** A wrong derivation step shown to a student | Medium | High (trust, learning harm) | Every step verified symbolically + numerically; suppress the whole derivation on any failure; limited, tested coverage list |
| **(v0.3)** Steps engine scope creep ("show steps for everything") | High | High | Fixed v1 coverage list (§2.4); "steps not available" is an acceptable answer; cut line 4 |
| **(v0.3)** Live recalc makes the UI janky on big sheets | Medium | Medium | Cost classes, debounce for heavy work, preview-then-refine plots, perf CI with the 100 ms budget |
| **(v0.3)** Plot misleads (false connectors at asymptotes, aliasing) | Medium | Medium | Discontinuity-aware sampler, aliasing warning, test corpus of pathological functions |
| **(v0.3)** Export fidelity across three formats | High | Medium | One Export IR; logged per-construct fallbacks; tectonic / Open XML SDK / LibreOffice / veraPDF gates in CI |
| **(v0.3)** Typst dependency churn (0.x) | Medium | Medium | Pin the version; `PdfBackend` trait; golden PDFs catch regressions on upgrade |
| **(v0.3)** Handwrite-to-solve gives confident wrong answers | Medium | High | Confidence gating, top-2 disagreement check, "interpreted as" line, Student mode always shows the interpretation |
| **(v0.3)** Prompt injection via shared notebooks driving an AI client | Medium | High | Notebook text returned as delimited data; shared files read-only over MCP until trusted; review queue; no shell/network tools; destructive ops need confirmation |
| **(v0.3)** AI writes plausible but wrong equations | High | Medium | "AI-drafted" badges, unaccepted regions excluded from calc reports, dimension checking catches a large class of errors, `lemma check` in CI |
| **(v0.3)** Schedule growth from six new requirements | High | Medium | +4 weeks budgeted; explicit cut lines (§3) |
| **(v0.4)** Proof checker marks a correct step wrong | Medium | High (students lose trust) | ✗ only for certain V1–V2 and constructed-figure V3 results; corpus gate of 0 false ✗; teachers can turn validation off |
| **(v0.4)** Curriculum variation (theorem names, postulate vs theorem, notation) | High | Medium | Curriculum and notation profiles chosen per worksheet; our own wording |
| **(v0.4)** Scope creep toward a full dynamic-geometry system | High | Medium | Fixed v1 object list; constraint solver and transformations are v1.x |
| **(v0.4)** Degenerate constructions, intersection flips while dragging | Medium | Medium | Continuity rule, explicit undefined state, fuzzed drag tests |
| **(v0.4)** Answers leak to students (keys in files, reason suggestions) | Medium | Medium | Encrypted key regions (v0.5), Student-version export without keys; "suggest reasons" off by default |
| **(v0.5)** Teachers expect a password to make files tamper-proof | High | Medium | Plain wording in the UI ("detected, not prevented"), signatures verified on collection, external security review |
| **(v0.5)** Small answer spaces brute-forced through auto-check | Medium | Low–Medium | Slow hashing, attempt limits, a warning on multiple-choice/integer answers, Student version without keys |
| **(v0.5)** Lost teacher password locks content forever | Medium | Medium | Printable recovery key at first lock; unsealed teacher master copy recommended |
| **(v0.5)** Solver jumps or fails to converge while dragging | Medium | Medium | Minimal-change Levenberg–Marquardt from the current state, last-good-state fallback, fuzzed drag tests, per-frame time budget |
| **(v0.5)** CAD concepts confuse students | Medium | Medium | Free mode is the student default; constraints offered, never imposed; DOF status in plain language |

### 3.2 Licensing considerations **[ARCH] [CPO]**

**Outbound license**
- First-party code is `MIT OR Apache-2.0`.
- Contributions come in under the same license (inbound = outbound) with DCO sign-off, so there is no CLA.
- Every file carries an SPDX header (REUSE-compliant).

**Dependency policy (enforced in CI)**

| License class | Allowed where |
|---------------|---------------|
| MIT, BSD, Apache-2.0, ISC, Zlib, OFL (fonts), GUST (fonts) | Anywhere |
| MPL-2.0 (e.g., Pyodide) | Anywhere, unmodified, or with modified files published |
| LGPL (e.g., GMP/MPFR, Qt) | Native builds only, dynamically linked. Avoided in WASM by using pure-Rust bignum |
| GPL-3 (e.g., Giac, Maxima) | **Never linked into the core.** Only as an optional plugin, distributed separately and running as its own process over JSON-RPC. That separation is generally treated as not forming a combined work; confirm with an open-source legal clinic (e.g., the Software Freedom Conservancy) before shipping |
| Proprietary SDKs (MyScript) / paid APIs (Mathpix) | Never bundled. Optional user-installed plugins with the user's own key |

**Data and services**
- **ML training data:** each dataset's license must allow publishing the trained weights. Every dataset is tracked in `DATA_LICENSES.md`, with a model card for each released model.
- **Unit and constant data:** NIST publications are US-government works (public domain in the US). QUDT (CC BY 4.0) and Pint (BSD) are used for cross-checking, with attribution.
- **Student privacy:** FERPA (US), GDPR (EU), and COPPA if under 13. Processing is on-device by default, there is no telemetry, and any cloud plugin is opt-in and disclosed.

**Automation:** `cargo-deny` (licenses + security advisories) and `license-checker` (npm) run in CI and fail on disallowed licenses. A third-party notices file is generated with `cargo-about`.

### 3.3 QA & testing strategy **[QA] [MATH]**

**Numerical accuracy & unit safety (highest priority)**

1. **Units golden corpus:** every unit in the DB is checked against NIST SP 811 factors at relative tolerance 1e-15, or exact equality for exact definitions. Also covers prefix × unit combinations, affine round-trips (°F ↔ °C ↔ K) and Δ semantics.
2. **Property-based tests (proptest):**
   - conversion round-trips;
   - dimension algebra laws (associativity, inverses);
   - `eval(simplify(e)) ≈ eval(e)` at random points (symbolic vs numeric differential testing);
   - `d/dx ∫ f = f` numerically;
   - AD Jacobian vs finite differences.
3. **Reference datasets:** NIST StRD (linear and nonlinear regression certified values), CODATA constants, integral and root test suites with known closed forms, ill-conditioned systems (Hilbert matrices) to verify that condition warnings fire.
4. **Engineering reference worksheets:** 200 worked problems from statics, mechanics of materials, thermodynamics, fluids, heat transfer, circuits and controls. Answers are cross-checked in at least two independent tools (e.g., SMath plus SymPy/hand calculation). The domain specialist signs off on each.
   **Status (2026-12-05):** `tests/conformance/cases/reference-worksheets.toml` has the 200 worked problems of the target, with 289 checked results: statics 23, mechanics of materials 24, thermodynamics 23, fluids 24, heat transfer 23, circuits 24, dynamics 25, unit conversions 22, controls 12. They include solve blocks (beam reactions, the Colebrook friction factor), an integral, °C readings (a heat-pump COP), rpm, a capstan with an angle in the exponent, and US customary inputs. Reference values come from plain SI arithmetic, independent of MathForge (`docs/plans/reference-values.py`); a result must match to its 4 shown digits, in the named unit, with no errors on the sheet. First run (stage 9), three engine problems found and fixed: the micro sign µ (U+00B5) was not a prefix; `9.81 m/s²` after a mass `m` was refused (in a compound the unit now wins, unless its last symbol is a name, which stays an explicit error); and an unknown name that is also a unit now says how to write the unit. Stage 18, two more: `r = 50 m` after a mass `m = 1500 kg` was read as 50·m = 75 000 kg, a silent wrong answer (a spaced lone symbol after a number is now the unit; `3L` against the number is still 3·L); and `287 J/(kg·K)` read the bracketed denominator as names (it is now part of the unit). Stage 21 added 60 problems (a pin fin, lumped capacitance, radiation, a heat exchanger, an RL transient, series RLC, power-factor correction, a Venturi meter, Hagen–Poiseuille, water hammer, pump affinity laws, a parabolic cable, von Mises stress, axial load plus bending, Brayton and polytropic processes, entropy, an orbit, a gear train, and US customary units) and found four more: `F_1²` was read as one name; `25 K/R_tot`, `10 ms/τ` and `325 V/sqrt(2)` were refused as possible units (a name that is not a unit, or a function, now divides; the error is kept for names that are also units); `100 mm·10 mm` was read as the unit `mm·10`; and `50 N·m·0.95` silently gave 0 N·m, read as the unit `N·m·0` (a digit never starts a unit symbol now). Stage 23 added 71 (controls: first- and second-order responses, overshoot, settling and rise time, steady-state error, Bode magnitude and phase, PID output and Ziegler–Nichols tuning, a DC motor; and two-cable and overhanging-beam solve blocks, a two-mesh circuit, Euler buckling, Mohr's circle, Dittus–Boelter, LMTD, fuel economy, centistokes) and found five: `5 m/s²` after a mass `m` and a distance `s` silently gave 5·m/s² (kg/m²) because every symbol was a defined name, so the ambiguity error never fired (now `E-UNIT-OR-NAME` whatever the other symbols are, with both bracketed forms, instead of a misleading "`N` is not defined"); `T_h_in` was a parse error (a subscript of two parts, shown T with h,in); `W-ANGLE-HZ` warned on a settling time `4/(ζ·ω_n)` and on torques and energies from rpm (now only frequencies); and the stokes was missing (`cSt`). Stage 25 added the **second tool**: `docs/plans/cross-check-pint.py` translates each sheet's own text to Python and evaluates it with Pint (BSD-3-Clause, its own unit definitions; SciPy for the five solve blocks and the integral), reading it by MathForge's rules (a unit after a number and a space, `2[m]`, `30°`, a °C reading as a point on the absolute scale, `log` base 10). All 289 results agree with the plain-SI values to 1e-7, so each answer has two independent tools behind it, and MathForge matches them to 4 digits. A planted wrong value, a `cm^4` typed as `mm^4` and a 384 typed as 348 are all caught. CI runs it on every push (job *Reference worksheets, second tool*). It writes `docs/plans/reference-signoff.md`: every problem with its formula, both tools' values and an empty *Signed off* column, which regenerating keeps. Still to do: a domain specialist (a person) signing each problem off in that sheet.
5. **Negative corpus:** dimensionally wrong expressions that **must** error, and ambiguous ones that **must** warn. A missed error is a P0 bug.
6. **Display correctness:** rounding modes, sig-fig rules, engineering notation, locale decimal separators. `0.1+0.2` must display `0.3`.

**Editor & HWR**

- Editor: fuzzing of keystroke and op sequences (tree invariants, undo/redo inverse, serialization round-trip), golden layout snapshots (SVG diff), and keystroke benchmarks.
- HWR: held-out test sets by device (Surface Pen, Wacom, finger, mouse) and by writer population, a regression gate on ExpRate per release, and latency benchmarks in CI on reference hardware.

**File format & platform**

- Round-trip corpus (every version ever shipped must open), corruption injection, kill-during-save, and large-file stress.
- Windows matrix: Windows 10 22H2 and Windows 11 (x64 + ARM64), 100/150/200% DPI, multi-monitor DPI changes, pen + touch + mouse.

**Usability**

- Monthly moderated sessions with students (homework, lecture notes) and engineers (calc packages).
- Instrumented (opt-in) metrics: time-to-first-calculation, correction rate, unit-error encounters.

---

## 4. Strategic Recommendations & Missing Pieces

Ranked by expected impact for the target users.

**High impact for engineers**
1. **Calc-report view with explicit substitution.** `σ = F/A = (12.5 kN)/(250 mm²) = 50 MPa`, auto-generated. Engineers submit calculations for checking; this is the single most-requested Mathcad-class feature. It also teaches students.
2. **2D plots with unit-aware axes** — *now in scope (§2.5).* Function plots, data plots, parametric plots, with axis units chosen by the user (plot in MPa vs mm).
3. **Tables with per-column units** + CSV/Excel import. Engineers live in tabulated data.
4. **Reusable calc modules:** include another worksheet's definitions (`include "beam-formulas.lemma"`) with versioning. This makes firm-internal libraries possible.
5. **Audit trail:** version history, worksheet diff (semantic diff of definitions and results), region locking/protection, and "checked by" sign-off metadata.
6. **Engineering data libraries** (post-1.0): material properties, steam tables (IAPWS-IF97), standard sections — each value with a cited source.
7. **Uncertainty propagation** (`5.0 ± 0.1 mm`), first-order linear propagation. Strong for lab courses and metrology.
8. **Locale-aware numbers:** decimal comma, plus argument separator `;` in those locales. Critical for EU engineering markets and often done badly.

**High impact for students**

9. **PDF import + annotation with ink.** Students handwrite on lecture slides and problem sets. This is likely the #1 daily-use driver for P1.
10. **Exam / practice mode:** an instructor-shareable setting that disables solver and symbolic features (only notation and units remain). This turns academic-integrity concern into an adoption argument for schools.
11. **Step-by-step for symbolic solve** and "check my work" — *now in scope (§2.4)*: the user writes their own steps and the engine verifies each line's equivalence. This is pedagogically valuable and avoids being only an answer machine.
12. **Handwritten math that computes** (keep-ink mode with `=`) — *now in scope (§2.1 handwrite-to-solve)*. A memorable demo that no mainstream notebook does well.

**Platform & polish**

13. **Search across ink, text and math**, including structural search ("where did I use `σ_y`?").
14. **Diagram tools for free-body diagrams and circuits:** shape snapping, arrows, labels that bind to variables.
15. **Pen ergonomics:** pressure curve calibration, hover cursor preview, barrel-button mapping, left-handed layout, zoom-to-write box for writing small.
16. **Deployment for schools and firms:** MSI/Intune and winget packages, plus an admin policy file (disable modules, set the default unit system, set exam mode). No telemetry, so data-protection reviews are short.
17. **AI assistant, used carefully** — *now in scope as CLI + MCP (§1.6); in-app chat is post-1.0.* An LLM may *draft* (natural language → worksheet skeleton, or explain a step). The **engine computes and verifies** every number, and the UI marks any LLM-drafted region until a human accepts it. Never present LLM arithmetic as results.
18. **Interop credibility:** Mathcad `.mcdx` / SMath `.sm` import (best effort) lowers switching cost for the engineers we most want.

---

## 5. Next Artifact

> ✅ Draft written: [SPEC-001 — Math Document Model](specs/SPEC-001-math-document-model.md).

**Write `docs/specs/SPEC-001-math-document-model.md` first.**

Every pillar converges on one thing: the **semantic math document model**. HWR produces it, the keyboard editor edits it, the solver evaluates it, the file format stores it and every exporter reads it. If it is wrong, all four teams build on sand. A PRD matters too, but MVP scope is mostly settled in §3; the model spec is what unblocks M0 engineering.

Proposed outline:

1. Region & block model (flow vs absolute anchors, IDs, ordering rules)
2. Math AST: node catalog (MathJSON-based + extensions), canonical forms, invariants
3. Lexical rules: identifiers, literal vs index subscripts, implicit multiplication, unit tokens, disambiguation
4. Dimension system: base dims, rational exponents, Δ/absolute units, angles, type-inference rules, error catalog
5. Evaluation semantics: reading order, SSA redefinition, global defs, DAG invalidation, async/cancel, caching keys
6. Editor op set: the invertible operations (insert, delete, wrap-in-template, unwrap, move) shared by typing, HWR and paste
7. Serialization: `.lemma` parts, JSON Schema, stroke binary layout, versioning and migration policy
8. Conformance test list: the first 100 expressions that must parse, type-check and evaluate identically

Alongside it, a 1-page **M0 spike plan** gives each spike an owner, hypothesis, measurement method and go/no-go threshold.
