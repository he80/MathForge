# MathForge

Repository: <https://github.com/he80/MathForge>

**A free, open-source math notebook and unit-aware engineering solver.** Write math by hand or type it on a normal keyboard, get live results with full unit checking, plot inline, and export to PDF, Word and LaTeX — 100% offline.

> **Status: pre-alpha.** The browser playground and the `lemma` command line work, and the Windows desktop app builds from `shell/tauri` (no published release yet). The engine keeps its codename, Lemma: the `lemma` command, the `lemma-*` crates and `.lemma` files.

## Try it (no command line)

1. **Double-click `MathForge Playground.html`** in this folder. It opens in your browser and works offline: the calculation engine is inside the file.
2. **Click anywhere on the page and type** lines like `F = 12.5 kN`, `A = 250 mm²`, `σ = F / A`, `σ == MPa`. Results update as you type, and lines are shown as textbook math (fractions, powers, roots) except the one you are editing; switch **Math / Text** at the top. Use **Example** to load ready-made sheets, and **Help** for the syntax. **Student** mode writes out the working under each formula (`σ = F/A = 12.5 kN / 250 mm²`) and each unit conversion (`12 in · 25.4 mm / 1 in = 304.8 mm`), checked against the result, and checks your own working: lines starting with `=` under a formula, or `⇔` (type `<=>`) under an equation such as `2x + 3 = 7`, get ✓ or ✗ with a hint, without giving away the answer. An equation on its own, such as `2x + 3 = 7`, `σ·A = F == mm²` or the quadratic `x² − 5x + 6 = 0`, is solved on its line (`⇒ x = 2`, `⇒ x = 2 or x = 3`), and **▸ steps** shows the working, each step checked by the engine (in Engineer mode it is in the result's ▾ menu). **Exam** (for a teacher) turns these helps off and is saved with the page; **Lock…** keeps it on until the teacher's password is given. A teacher can make a calculation box an **answer box** (**Answer…** on the box): the student defines the asked-for value and presses **Check**, and gets ✓, a note about rounding, or which kind of quantity was expected. The answer is not stored in the file, only a slow hash of it. An answer can also be a formula the student defines (`f(x) = …`, any equal formula is right) or a choice (on a text box too), with an optional guided answer that opens step by step: always, after some tries, after a correct answer, or with a release code (sealed in the file). **Teacher ▾** signs and locks the page (locked boxes can't be edited, and changes made elsewhere show), and exports a student version; **Submit** records when the student handed in. **Engineer** mode is stricter (some warnings become errors, some notes become warnings), keeps messages short with their code, and shows each result in a second unit system too (`≈ 31.26 mm (1.231 in)`; **2nd units** chooses or turns it off). Click the code in any message to read what it means in Help.
3. **Undo / redo** (Ctrl+Z, Ctrl+Y, or ↶ ↷ next to File) cover everything on the page: typing, values changed in the Inputs panel or by dragging, moved and deleted boxes, plot settings. **File ▾ Save** (Ctrl+S) keeps your page as a `.lemma` file; **Open** (Ctrl+O) or drop a file on the page to load it. The command line reads the same files: `lemma eval page.lemma`, `lemma check page.lemma`.
4. **Math ▾ Templates** inserts a fraction, power, root, subscript… with empty boxes `□`; **Tab** jumps to the next box. It also lists common materials and mechanics symbols (σ_y, τ, ν, E, I, J, M …) with what each means. A subscript is `σ_y`, or `σ.y` as in SMath. **File ▾ Print / Save as PDF** (Ctrl+P) prints the page as a clean document; pick *Save as PDF* as the printer to get a PDF file.
5. **Plots:** click **📈 plot** next to a function such as `w(x) = P·x²·(3L − x)/(6·E·I)`, or **+ Plot**. Units are on the axes, the range can use names (`0` to `L`) and follows them, and pointing at the curve reads off values. **+ limit line** draws a limit such as `L/250` and says where the curve reaches it; **+ marker** labels a point such as `x = L`. The *Cantilever deflection* example has all of this. **scale** switches to log axes (log x, log value, log–log) for Bode plots and S-N curves; see the *RC filter (log axes)* example. Drag a plot to move it, Ctrl+wheel or pinch (or **+ / −**) to zoom, double-click or **fit** to see the whole range again; the view is saved with the file. A curve of a second kind of value (`w(x); P·(L − x)`: a deflection and a moment) gets its own axis on the right, with its own unit (**right**). A function you type is plotted automatically (File ▾ Auto-plot turns it off for the page, and is saved with it); Shift+click a plot to drop a marker, and **define** turns it into a value like `x₁ = 1.25[m]`.
6. **Geometry and proofs:** **+ Figure** adds a sketch: points, segments, lines, circles, polygons, midpoints, parallels and perpendiculars, angles, and tick / arc / right-angle / parallel marks. Drag a point and everything built on it follows. **📏** measures a length, angle, radius or area into the calculator by name (`AB`, `m∠ABC`), so a calculation below updates as you drag. **+ Proof** adds a two-column proof (Given, Prove, statements with reasons from a theorem library). **Math ▾ Geometry** has the symbols △ ∠ ≅ ∥ ⊥ °, and a proof cell turns `~=`, `||`, `_|_`, `<A`, `tri A` and `30 deg` into them as you type. **Constraints** keep a figure the way you want it while you drag: **H** and **V** keep a segment level or upright, **⊥** and **∥** keep two at a right angle or parallel, **=** keeps two segments equal, **📌** fixes a point. **|↔|** (dimension) sets a size by typing it: click a segment, a circle, an angle, or two points, and type `5 cm`, `25 mm` or `60°`; click the value on the figure to change it. **Labels** drag out from under a line. Click a segment or an angle and write at it (`50` at an angle shows `50°`, or `x`), or tick **size** to show its size on the figure. With the caret in a proof cell or a calculation, click a part of the figure to write its name there. In Student mode **Check** marks each step ✓, ? (can't be checked) or ✗ (only when it is certainly wrong), with hints one at a time. Exports draw the figure (SVG, TikZ, PDF, Word) and write the proof as a table. Try **Example ▾ Triangle proof**.
7. **Handwriting:** **✎ Write** turns the page into paper for a pen: write or draw anywhere with a stylus, a finger or the mouse, in black, blue, red or green, fine to thick, with a see-through highlighter, and an eraser that takes away whole strokes. Ctrl+Z takes back a stroke, Esc stops writing. The ink is saved in the file, printed, and exported (HTML, LaTeX, PDF, Word). It is ink, not recognized math: calculations are still typed.
8. **What if:** **Inputs** (top right) lists every typed value such as `L = 2.5 m` with a field and a slider; **Alt+drag** a number in a calculation to change it live. Results that change flash, a pill counts them, and with the caret on a line the lines it depends on (blue) and that depend on it (orange) are marked. A result's ▾ menu has **Why this value?**.
9. **Solve and integrate:** `root(w(x) = L/250, x, 0, L)` finds where an equation holds; a block `solve a ≈ 5 m/s², t:` with indented equations solves several at once (without a guess, an unknown's unit is inferred); `solve A:` with the one equation `σ = F/A` rearranges it to `A = F/σ`, with its steps; `solve t:` with `T = T_0·e^(−t/τ)` gives `t = −τ · ln(T/T_0)`; two or three linear equations (`solve x, y, z:`) get elimination steps, and equations that are not independent are an error rather than an arbitrary answer. `∫_0^L q(x) dx`, `Σ_{k=1}^{10} k²` and `d/dx(w(x))` work with units; a derivative's **▸ steps** shows the rules (product, chain …) one at a time. See the *Solve & integrate* example, and **Math ▾ Functions ▾ Solve & calculus**.
10. **AI assistants (MCP):** `lemma mcp --root <folder>` lets an MCP client such as Claude read notebooks, evaluate and solve with units, and add or change calculations (`--read-only` for reading only). Boxes an assistant writes show up in the page as **AI draft** until you press **Accept**. To let it work on the page you have open, run `lemma mcp --attach` and paste the address it prints into **File ▾ Connect AI client…**: its edits appear as you watch, each one undoable, and **Review** lists them to accept or reject.
11. **Command line:** `lemma set page.lemma L="3 m"` changes an input and lists what changed; `lemma sweep page.lemma --param L=2m..4m:0.5m --out δ --csv` makes a parameter study; `lemma diff a.lemma b.lemma` compares definitions and results; `lemma convert page.lemma -o page.lemma.md` writes the text form (readable in git and by AI tools), and back. `lemma sym diff "x²·sin(x)"` (also `simplify`, `expand`, `factor`, `integrate`, `solve "σ = F/A" --var A`) does symbolic algebra with SymPy, if Python with SymPy is installed (`LEMMA_PYTHON`), and checks every result numerically before printing it. Units work (`lemma sym expand "(x + 1 m)²"` gives `x² + 2 m · x + 1 m²`), and a line ending in `->` in a page, such as `diff(w(x), x) ->`, is answered by `lemma eval` and in exports (the app marks it; it has no Python). It can also write the page as a document: `lemma export page.lemma --to pdf` (A4, with the math, plots and fonts embedded; no browser or TeX needed), `--to docx` (Word, with editable equations and charts), `--to tex` (LaTeX), `--to md` (Markdown with math) or `--to html` (a web page with MathML).
12. After pulling new code, **double-click `Rebuild Playground.cmd`** to rebuild the file and open it. This needs Rust, Node.js and `wasm-bindgen` (see *Building*).

The playground previews the calculation engine. It is not the notebook app yet: handwriting is ink only (it is not turned into math).

**Accessibility.** The page aims at WCAG 2.1 AA and is checked for it in CI (axe-core and scripted keyboard paths). Everything works from the keyboard: menus, moving boxes, and walking a figure part by part. Screen readers hear each line's result. See [docs/accessibility.md](docs/accessibility.md) for the audit, the keys, and what is not done yet.

## Desktop app (Windows)

`shell/tauri` wraps the same page in a window of its own (Tauri 2 on WebView2). It ships as a per-user installer (`MathForge_<version>_x64-setup.exe`, no administrator rights) and an `.msi`. Files open, save and compute exactly as in the playground. To build it, see [shell/tauri/README.md](shell/tauri/README.md).

**Updates.** When it starts, the app checks GitHub Releases for a newer version (`latest.json` on the latest release). This is its only network request. If there is one, it asks first and downloads nothing unless you choose **Install**, and it checks the update's signature before running it. Set the environment variable **`MATHFORGE_NO_UPDATE=1`** to turn the check off.

The installers aren't code-signed yet, so Windows SmartScreen may warn the first time you install.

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
| [docs/RESOURCES.md](docs/RESOURCES.md) | Related tools (Mathcad, EngineeringPaper.xyz, Calcpad): what we learn from them, and how MathForge differs |
| [TODO.md](TODO.md) | The stages of work: done, current and next |

## Related tools

[PTC Mathcad Prime](https://www.ptc.com/en/products/mathcad) (proprietary), [EngineeringPaper.xyz](https://github.com/mgreminger/EngineeringPaper.xyz) (MIT, in the browser) and [Calcpad](https://en.wikipedia.org/wiki/Calcpad) / [CalcpadCE](https://github.com/imartincei/CalcpadCE) (MIT fork) also do engineering calculations with live math and units. [docs/RESOURCES.md](docs/RESOURCES.md) compares them with MathForge.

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
  lemma-export/   PDF / DOCX / LaTeX / Markdown / HTML export
  lemma-text/     linear syntax + .lemma.md                (stub)
  lemma-mcp/      MCP server                               (stub)
  lemma-cli/      the `lemma` binary (`calc` works)        (in progress)
  lemma-wasm/     WebAssembly bindings for the UI
app/              TypeScript UI (Vite + React)
tests/conformance/  data-driven SPEC conformance suite
shell/tauri/      desktop app: Tauri 2 shell, installers, updates (own Cargo workspace)
sidecar/sympy/    symbolic backend sidecar (spike S4)
ml/hwr/           handwriting recognition model (spike S5)
```

## Building

Requirements: [Rust](https://rustup.rs) (the toolchain in `rust-toolchain.toml` installs automatically) and Node.js LTS.

```sh
cargo test --workspace                      # Rust tests + conformance suite
cargo run -p lemma-cli -- calc "12 psi to kPa"   # unit-aware calculator
cargo build -p lemma-wasm --target wasm32-unknown-unknown --release

cargo install wasm-bindgen-cli --version 0.2.130   # once; must match Cargo.lock
cd app && npm ci && npm run dev             # UI dev server (builds the engine first)
npm run playground                          # writes "MathForge Playground.html" (single file)
cd ../shell/tauri && npm ci && npm run build  # desktop app + installers (see shell/tauri/README.md)
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

Code is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Documentation and specs are [CC BY 4.0](LICENSES/CC-BY-4.0.txt). Machine-learning data provenance is tracked in [DATA_LICENSES.md](DATA_LICENSES.md).

The PDF export embeds the [STIX Two](https://github.com/stipub/stixfonts) fonts, © The STIX Fonts Project Authors, under the [SIL Open Font License 1.1](crates/lemma-export/fonts/OFL.txt). They are bundled unmodified in `crates/lemma-export/fonts/`.

MathForge is engineering software provided **without warranty** (see the licenses). Always check results that matter.
