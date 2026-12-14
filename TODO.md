# MathForge — to-do

The stages of work, in order. Each stage ends with one commit on `main` after the Rust tests,
clippy, fmt and the browser smoke test pass. `[x]` is done, `[ ]` is still to do.
The design behind each stage is in [docs/BLUEPRINT.md](docs/BLUEPRINT.md).

## Now: stage 25 — sign-off of the reference worksheets

- [x] 1. A second tool: Pint evaluates each sheet's text (`docs/plans/cross-check-pint.py`, in CI);
      all 289 results agree with the plain-SI values to 1e-7
- [x] 2. A sign-off sheet for the specialist (`docs/plans/reference-signoff.md`)
- [ ] 3. A domain specialist signs each problem off in that sheet (needs a person: not something
      the code can do)

## Later (bigger pieces)

- [ ] Symbolic backend, later: `limit` and `series`, answers shown in the app itself (it has no
      Python: the bundled Python of the desktop app, or Pyodide in a Worker on the web), display
      units chosen for symbolic answers
- [ ] Teacher tools, later: proof answers (with the proof region), required forms ("factored")
      and units, diagram highlights in guides, Argon2id / XChaCha20-Poly1305 and the teacher key in
      the desktop app's profile, checking answers from the CLI or MCP
- [ ] Geometry, later: the rest of CAD mode (SPEC-011 §2.4: coincident, on, tangent, symmetric,
      dimensions from notebook variables, reference dimensions, the DOF status, enforced markup,
      constraints as facts for the proof checker, the solver in `lemma-geometry`),
      `geo` references in math trees, "+ Given" chips and two-way markup sync, typed-name linking,
      building figures from the keyboard, notation and curriculum profiles, `proof` answers, V5
- [ ] Handwriting recognition and handwrite-to-solve (ink is in, stage 42: recognizing it into
      math, stroke groups and keep-ink regions are not)
- [ ] Desktop app, later: code-signed installers (a free route such as SignPath for open source),
      opening `.lemma` files from Explorer (file associations; needs a small file API in the
      shell), symbolic answers with a bundled Python, the named pipe for `lemma mcp --attach`,
      macOS and Linux releases
- [ ] Accessibility, later (docs/accessibility.md): testing with NVDA, JAWS, Narrator and
      VoiceOver by people, math speech (MathCAT), plot data tables and keyboard panning, scrubbing
      in the line from the keyboard, reflow and text-spacing checks, an audit of the exports

## Done

- [x] 1. Playground: live unit-aware calc sheet, text and math boxes, Math view
- [x] 2. Save and open `.lemma` files; templates
- [x] 3. Export: LaTeX, Markdown, HTML, print / save as PDF
- [x] 4. Plots: units on axes, limit lines and markers, log axes, pan and zoom, right axis, auto-plot
- [x] 5. Numeric solver: `root`, solve blocks, integrals, sums, derivatives
- [x] 6. MCP server for AI clients; Word export with editable equations and charts
- [x] 7. What-if editing: Inputs panel, scrubbing, changed values, dependencies; page undo/redo
- [x] 8. CLI: `set`, `sweep`, `diff`, and the `.lemma.md` text form
- [x] 9. Engineer mode dual units; US units that follow the size; reference worksheets
- [x] 10. Student mode: the substitution line under each formula (`σ = F/A = 12.5 kN / 250 mm²`)
- [x] 11. Student mode: "check my work". Lines starting with `=` under a formula get ✓ or ✗ with
      a hint (units, powers of ten, sign) and the answer stays hidden; algebra is checked at
      sample values. Also fixed: `lemma export --to md` on a `.lemma.md` file overwrote it
- [x] Renamed the product to MathForge (engine, command and files keep the name `lemma`);
      [docs/RESOURCES.md](docs/RESOURCES.md) on Mathcad, EngineeringPaper.xyz and Calcpad;
      repository on GitHub: https://github.com/he80/MathForge
- [x] 12. Equation steps: `2x + 3 = 7` then `⇔ 2x = 4` (or `<=>`). Each line must have the same
      solutions as the line above; hints when a step loses a solution (dividing by x) or adds
      one (squaring)
- [x] 13. Unit conversions written out in Student mode: `12 in · 25.4 mm / 1 in = 304.8 mm`,
      compound units (`km/h` → `m/s`), powers (`(1 cm / 10 mm)²`)
- [x] 14. Exam mode: the teacher's **Exam** switch turns working, unit chains and ✓ / ✗ checks off,
      wins over export profiles, and is saved in the file (locking it comes with the teacher tools)
- [x] 15. Engineer mode: stricter severities from the engine (some warnings → errors, value
      withheld; `I-ANGLE-RAD-ASSUMED` and `I-UNIT-VARIANT` → warnings), short coded messages;
      Student mode says what to do. The code in a message opens its explanation in Help.
      SPEC-001 cases 61–68 test both modes
- [x] 16. PDF from the command line: `lemma export page.lemma --to pdf` (and MCP) writes A4 pages
      with the math laid out, plots as vectors and STIX Two fonts embedded; no browser or TeX
      ([ADR-0003](docs/adr/0003-pdf-writer.md)). Also fixed: MCP `export` could overwrite a
      `.lemma.md` notebook with `format: "md"`
- [x] 17. Steps for linear equations: `2x + 3 = 7` is solved on its line (`⇒ x = 2`, units too:
      `σ·A = F == mm²`), with its steps, each checked before any is shown. **▸ steps** in Student
      mode, the ▾ menu in Engineer mode; exports, print and `lemma eval` with `showSteps`. The rules
      live in `lemma-core` (`eval/steps.rs`), not a separate `lemma-steps` crate: they need the
      evaluator, which would need them back
- [x] 17b. Steps for derivatives: `d/dx(…)` shows the rules one at a time (functions defined
      above put in, sum, constant factor, product, quotient, power, chain, sin/cos/tan/exp/ln/√),
      tidied, then the value at x; every step checked against the engine's derivative.
      Engine size budget raised to 500 KB (engine 481 KB)
- [x] 18. Reference worksheets: 30 more problems (69 problems, 91 results; dynamics, thermodynamics,
      unit conversions first), each value from plain SI arithmetic. Two engine bugs found and fixed:
      `r = 50 m` after a mass `m` was read as 50·m (a space after the number now means the unit;
      `3L` is still 3·L; SPEC-001 §5.1a), and `287 J/(kg·K)` split off its bracketed denominator
- [x] 19. Quadratics solved on their line (`x² − 5x + 6 = 0` ⇒ `x = 2 or x = 3`), factored when the
      roots are rational, otherwise the quadratic formula; a one-equation `solve A:` block rearranges
      a formula (`σ = F/A` ⇒ `A = F/σ`) or shows the steps to its number. Engine budget 540 KB
- [x] 20. Templates: a subscript box (`σ_y`), a subscript with a power (`r_o²`), and materials and
      mechanics symbols with what each means. SMath's dot writes a subscript: `σ.y` is `σ_y`
- [x] 21. 60 more engineering reference worksheets (129 problems, 178 results, all checked against
      `docs/plans/reference-values.py`). Fixed what they found: `F_1²` was one name; `25 K/R_tot`
      and `325 V/sqrt(2)` were refused (a name that is not a unit now divides); `100 mm·10 mm` and
      `50 N·m·0.95` read the number into the unit, the second silently giving 0 N·m
- [x] 22. Steps in solve blocks: a quadratic (both roots, then the one the guess leads to, and a
      note with a guess for the other) and two linear equations (eliminate, solve, put back).
      Linear equations that are not independent were given an arbitrary answer; now
      `E-SOLVE-DEPENDENT` or `E-SOLVE-INCONSISTENT`. No default-guess warning for them
- [x] 23. 71 more reference worksheets: 200 problems (the target), 289 results, controls among
      them. Fixed: `5 m/s²` after names `m` and `s` was silently 5·m/s² (now `E-UNIT-OR-NAME`
      with both bracketed forms); `T_h_in` (subscript h,in); no 2π warning on times, torques and
      energies; the stokes (`cSt`). Engine budget 600 KB
- [x] 24. Steps for three linear equations (equations (4) and (5), then back-substitution), and
      logarithms and exponentials when rearranging (`T = T_0·e^(−t/τ)` gives
      `t = −τ · ln(T/T_0)`). An unknown in an exponent is inferred dimensionless there; no
      default-guess warning when the equation has one solution
- [x] 26. Engine size: Rust's float printer (about 20 KB) is no longer linked in; shortest
      decimals from exact rationals, the same digits as Rust's. Engine 550.5 → 532.1 KB
- [x] 27. Reactive engine: a line whose text, result unit, settings and inputs (the values of the
      names it uses) are unchanged is taken from a memo of the evaluation before, not evaluated
      again (SPEC-001 §7.3). An edit near the bottom of a sheet of integrals and solve blocks:
      12.5 → 1.6 ms. Every edit of the 200 reference worksheets gives what a fresh evaluation
      gives. Also: floats are rounded for display without the slow exact shortest-decimal search
      where it cannot change the digits (stage 26 had made sheets about 30% slower)
- [x] 28. Undo as an op log (SPEC-001 §9): each change of the page is a transaction of ops
      (create, delete, move, props, a text splice, reorder) with an actor and a label, undone by
      applying the inverse ops; no more copies of the whole page. The Undo button says what it
      undoes ("Undo typing"). `npm test` checks 1000 random changes and 50 random histories
- [x] 29. Auto-plot is a notebook setting: *File ▾ Auto-plot new functions* is saved in the file
      (`settings.autoPlot`, written when off) and read back on opening it; a new page or an
      example starts with it on
- [x] 30. Faster plots: each trace is compiled for sampling (`Scope::compile`): what does not
      depend on the variable is evaluated once, exactly; the rest is float arithmetic giving the
      evaluator's values bit for bit (checked at seven points before use; otherwise the evaluator
      samples). 4000 samples of a beam deflection: 23 ms → 0.25 ms. Engine 552.2 KB
- [x] 31. Symbolic backend, first version: simplify, expand, factor, diff, integrate and solve
      through a SymPy sidecar (`sidecar/sympy/lemma_sympy.py`: JSON trees on stdio, nothing
      evaluated from text, 5 s per call). Every result is checked numerically by the engine before
      it is shown (a wrong one is refused). `lemma sym diff "x²·sin(x)"` and the MCP tool
      `symbolic`; needs Python with SymPy (`LEMMA_PYTHON`). Formulas without units for now
- [x] 32. MCP attached to the open page: `lemma mcp --attach` prints a loopback address with a
      token; *File ▾ Connect AI client…* links the page (WebSocket, no new dependencies). The page
      is the notebook `live.lemma`; a client's change arrives as what it changed, on top of the page
      as it is now, and is one undo step (*AI edit*). The review queue lists the drafts with before
      and after; Accept keeps one, Reject removes an added box or puts back the replaced text
- [x] 33. Teacher tools, first part: answer boxes (a value with units, checked to n significant
      figures in any unit of the right kind; a wrong kind of quantity is named; tries counted) whose
      answer is stored only as salted PBKDF2 commitments (ADR-0004), and Exam mode locked with a
      teacher's password. Engine 555.8 KB
- [x] 34. Symbolic backend with units, and symbolic lines: names with units and typed quantities go
      to SymPy as magnitudes times base-unit symbols (`⟨m⟩`, positive), never stripped (ADR-0005);
      the answer comes back in coherent SI units term by term (`expand((x + 1 m)²) → x² + 2 m·x +
      1 m²`) and is checked numerically with units. A line ending in `->` asks for a symbolic
      answer (`diff(w(x), x) ->`, `solve(P·s = 20 kN·m, s) ->`) with the functions above put in;
      the command line, the MCP server and the exports (PDF, Word, LaTeX, Markdown, HTML) answer
      it, the app marks it `I-SYMBOLIC`; Exam mode answers none. Engine 559.6 KB
- [x] 35. Teacher tools, second part: formula answers (values at sample points, with units) and
      choices (on text boxes too); check on Submit; guided answers released always, after n tries,
      after a correct answer, by a release code, or never (sealed with AES-256-GCM); a teacher
      password with an Ed25519 key that signs and locks the page (locked boxes refuse edits, and a
      banner names what changed); the student version; Submit snapshots (ADR-0006). Engine fix:
      a function's parameters are names in its own line (`f(t) = 2t` is 2·t, not two tonnes).
      Engine 564.4 KB
- [x] 36. Geometry sketch and proofs: **+ Figure** (constructions that follow a drag, crossings
      that keep their side, labels, marks, pan and zoom) and **+ Proof** (Given, Prove, steps with
      reasons from a library of 22 theorems, checked V1–V4 honestly: ✗ only when certain, ? when
      it can't tell; complete up to symmetric forms; hints one level at a time). Measures go into
      the calculator by name (`AB`, `m∠ABC`; `∠` is a letter in names); clicking the figure writes a
      part into the calculation or proof cell with the caret. Built in the app in TypeScript; the
      file keeps measure values and the drawing, so the CLI, MCP and every export (SVG, TikZ, PDF,
      Word, tables) need no geometry code (ADR-0007). Example *Triangle proof*. Engine 564.5 KB
- [x] 37. Desktop app: `shell/tauri`, a Tauri 2 shell (its own Cargo workspace) around the same
      page; a per-user NSIS installer and an MSI; signed updates from GitHub Releases, offered in a
      dialog at start and installed only when the user agrees (`MATHFORGE_NO_UPDATE=1` turns the
      check off); a strict CSP; a release workflow that makes a draft release on a `v*` tag
      (ADR-0008)
- [x] 38. Accessibility audit, WCAG 2.1 AA (docs/accessibility.md): axe-core in 36 states (every
      example, menus, dialogs, Help, Inputs, figures, proofs; light and dark) finds nothing, and 27
      keyboard checks pass (`npm run a11y`, in CI). Fixed: contrast (≈190 pairs), results reachable
      and labelled by line, the caret line's result announced, one keyboard menu pattern, keyboard
      editing of text boxes, moving and resizing boxes, focus-keeping dialogs, a skip link,
      reduced motion, forced colors; figures walked by keyboard (each part spoken with its size,
      Shift+arrows move a point, Enter writes it into the line, M measures)
- [x] 39. The page as paper: click anywhere and type to start a calculation there; calculations
      and text have no box or background by default (the grid shows through), ▢ adds a frame
      (`props.framed`); **Math ▾ Geometry** symbols (△ ∠ m∠ ⊙ ° ≅ ∼ ∥ ⊥ ↔), written into the
      proof cell or text box in use; proof cells turn `~=` `||` `_|_` `<A` `tri A` `30 deg` into
      symbols as you type
- [x] 40. Geometry constraints and dimensions: horizontal, vertical, perpendicular, parallel,
      equal and fixed; a dimension tool that sets a length, distance, radius or angle by typing
      it (other length units convert); a solver keeps them all while you drag; a conflicting
      constraint is refused, saying with what; marks and dimension lines are drawn and exported
- [x] 41. Figure labels and notes: drag a label (or Alt+arrows) to get it out from under a line;
      write at a segment, angle, circle or polygon (`50` at an angle shows `50°`, or `x`,
      `7 cm`), or show its size there, following a drag; saved, printed and exported
- [x] 42. Handwriting as ink: ✎ Write gives pen (four colours, three widths, pressure kept),
      highlighter and stroke eraser, with their own undo; palm rejection with a stylus; saved as
      the SPEC-001 §10.4 stroke stream (`ink/<page>.strokes`), read in Rust (`lemma_format::ink`),
      printed and exported (HTML, LaTeX, PDF, Word) in bands between the regions
