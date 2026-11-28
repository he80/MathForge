# Lemma

**A free, open-source math notebook and unit-aware engineering solver.** Write math by hand or type it on a normal keyboard, get live results with full unit checking, plot inline, and export to PDF, Word and LaTeX — 100% offline.

> **Status: pre-alpha (M0 — spikes).** Nothing is usable yet. "Lemma" is a codename.

## What it will do

- **Handwritten notebook** — pen input on grid / lined / blank pages, with recognition that turns handwriting into editable math, and handwritten equations that compute.
- **Keyboard math** — type `F_net := m*a` or `sqrt`, `alpha`, `/` and see clean 2D math instantly.
- **Unit-aware solver** — live recalculation like a spreadsheet, dimension checking as you type, SI/US conversions, solve blocks, Student mode (verified step-by-step) and Engineer mode (strict units, dual-unit results).
- **Inline plots**, **PDF/DOCX/LaTeX export**, and a **`lemma` CLI + MCP server** so AI assistants can work with notebooks (*AI drafts, the engine computes*).

## Documents

| Document | What it covers |
|----------|----------------|
| [docs/BLUEPRINT.md](docs/BLUEPRINT.md) | Product strategy, architecture, technical design, roadmap, risks |
| [docs/specs/SPEC-001-math-document-model.md](docs/specs/SPEC-001-math-document-model.md) | The math document model: tree, grammar, units, evaluation, file format |
| [docs/plans/M0-spike-plan.md](docs/plans/M0-spike-plan.md) | The first five weeks: eight spikes with pass/fail thresholds |

## Repository layout

```
crates/
  lemma-units/    dimensions, units, unit DB, display     (working)
  lemma-tree/     math tree, JSON encoding, Splice ops     (working)
  lemma-geometry/ CAD constraint solver for diagrams       (prototype)
  lemma-core/     evaluator (prototype) + document model   (in progress)
  lemma-format/   .lemma file format                       (stub)
  lemma-layout/   math layout (OpenType MATH)              (stub)
  lemma-plot/     plot sampling + scenes                   (stub)
  lemma-steps/    Student-mode steps engine                (stub)
  lemma-export/   PDF / DOCX / LaTeX export                (stub)
  lemma-text/     linear syntax + .lemma.md                (stub)
  lemma-mcp/      MCP server                               (stub)
  lemma-cli/      the `lemma` binary (`calc` works)        (in progress)
  lemma-wasm/     WebAssembly bindings for the UI
app/              TypeScript UI (Vite + React)
tests/conformance/  data-driven SPEC conformance suite
shell/tauri/      desktop shell (arrives with spike S1)
sidecar/sympy/    symbolic backend sidecar (spike S4)
ml/hwr/           handwriting recognition model (spike S5)
```

## Building

Requirements: [Rust](https://rustup.rs) (the toolchain in `rust-toolchain.toml` installs automatically) and Node.js LTS.

```sh
cargo test --workspace                      # Rust tests + conformance suite
cargo run -p lemma-cli -- calc "12 psi to kPa"   # unit-aware calculator
cargo build -p lemma-wasm --target wasm32-unknown-unknown --release

cd app && npm ci && npm run dev             # UI dev server
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

Code is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Documentation and specs are [CC BY 4.0](LICENSES/CC-BY-4.0.txt). Machine-learning data provenance is tracked in [DATA_LICENSES.md](DATA_LICENSES.md).

Lemma is engineering software provided **without warranty** (see the licenses). Always check results that matter.
