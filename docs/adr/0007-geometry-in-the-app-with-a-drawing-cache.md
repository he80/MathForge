# ADR-0007: Figures and proofs are built in the app (TypeScript); the file keeps a drawing for the exporters

- **Status:** accepted
- **Date:** 2026-12-10
- **Deciders:** ARCH, MATH, UX
- **Related:** BLUEPRINT §2.6 *Engine choice*, G-M1–G-M3; SPEC-011 §2, §5, §7, §9; ADR-0002 (engine size budget); TODO stage 36

## Context

BLUEPRINT §2.6 planned the construction engine, the proof checker and the scene renderer as one Rust crate, `lemma-geometry`, compiled to WASM for the app and native for the CLI, so that every front end could run the constructions.

Three things push against doing that now:

- **The engine budget.** The WASM engine is 564 KB of its 600 KB budget (ADR-0002). Constructions, hit testing, labels, the theorem library and the validator would not fit, and the app would download them on every page, figures or not.
- **Where the work happens.** Dragging, hit testing, click-to-insert and the proof table are interaction: they run on every pointer move, in the page, next to the DOM. Crossing into WASM for each of them adds copying without adding anything the CLI needs.
- **What the other front ends need.** The exporters need to *draw* a figure and *write* a proof, and the calculator needs the figure's *measures*. None of them needs to re-run the constructions.

The existing `lemma-geometry` crate holds the M0 CAD-style constraint solver (Levenberg–Marquardt, DOF analysis). It is not used by the free-mode figures of this stage.

## Decision

- **The figure and proof engines are TypeScript modules of the app** (`app/src/geometry/figure.ts`, `proof.ts`): constructions evaluated in list order, intersections that keep their side while dragging, labels, hit testing, markup, measures, the drawing, a spoken description; statements read against the figure, a theorem library of 22 entries, and checks V1–V4 that are honest (✗ only when certain).
- **The file carries what readers without those engines need.** A `geometry` region keeps its constructions (`objects`, `markup`, `view`, `units`) and also:
  - `measures[].value`: each measure as engine text (`4[cm]`, `56.31°`), so the CLI, the MCP server and the exports add `AB = 4[cm]` to the sheet where the figure is, as the app does;
  - `drawing`: the shapes (segments, polylines, circles, points, labels) in px of the box, y down, exactly what the screen shows;
  - `description`: the spoken description (SPEC-011 §10), used as alt text.
  A `proof` region keeps each step's `reasonText` and, in the paragraph layout, the `paragraph`.
- **Rust reads, never recomputes.** `lemma-format` gives `Region::sheet_text()` (a sheet's text, or a figure's measure lines). `lemma-export::figures` turns the drawing and the proof into SVG (HTML), TikZ (LaTeX), vector paths (PDF), a DrawingML group (Word) and tables. A measure can't be changed with `lemma set` ("measured from a figure").
- **`lemma-geometry` stays** for the constrained (CAD) mode of SPEC-011 §2.4, which will need a solver on every drag: it can be loaded as its own WASM module only by pages that use constrained figures, outside the engine budget.

## Consequences

- The app's engine stays at 564 KB; the geometry code is ordinary app JavaScript, loaded with the page.
- Exports draw the same scene as the screen, including marks and labels, without any geometry code in Rust.
- A figure edited by hand in the JSON (or by an AI client over MCP) keeps its old drawing and measure values until the app saves it again. The app always recomputes them from the constructions when it opens a file.
- Proof checking runs only in the app (Student mode). The CLI and MCP see the proof's text, not its badges.
- Statements are stored as text in this version, not as math trees with `geo` references (SPEC-011 §4.1). Renaming a label rewrites the statements of the proofs about that figure, which keeps conformance case G1 true for the user. Moving to references is a later change of the stored form, not of the engines.
- Two implementations of figure drawing would be a risk; there is one (TypeScript), and Rust only replays its output.
