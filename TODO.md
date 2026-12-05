# MathForge — to-do

The stages of work, in order. Each stage ends with one commit on `main` after the Rust tests,
clippy, fmt and the browser smoke test pass. `[x]` is done, `[ ]` is still to do.
The design behind each stage is in [docs/BLUEPRINT.md](docs/BLUEPRINT.md).

## Now: stage 16 — PDF export from the CLI (next, not started)

Today a PDF comes from the browser's print dialog. The command line should write one itself:

- [ ] 1. `lemma export --to pdf` from the same document model as the other exports, with no browser and no paid library (FOSS only)
- [ ] 2. Math laid out as in the print view: fractions, powers, roots, results lined up
- [ ] 3. Plots in the PDF
- [ ] 4. Tests (the PDF opens and has the text), docs, commit

## Next stages

- [ ] 17. Rule-based step-by-step derivations (`lemma-steps`): linear equations, derivatives
- [ ] 18. More engineering reference worksheets (39 now, 200 is the 1.0 target)

## Later (bigger pieces)

- [ ] Reactive engine: re-evaluate only what a change affects
- [ ] Undo as an op log with transactions (SPEC-001 §9), replacing the snapshot history
- [ ] Auto-plot as a notebook setting (`settings.autoPlot`), not only a playground preference
- [ ] Faster plots: compile functions to a closure for sampling
- [ ] Symbolic backend (simplify, solve, diff, integrate)
- [ ] MCP: attach to the running app, with a review queue
- [ ] Teacher tools: lock exam mode with a password, answer boxes and auto-check (SPEC-011 G8–G10)
- [ ] Geometry sketch & proof module (SPEC-011)
- [ ] Handwriting recognition and handwrite-to-solve
- [ ] Desktop app packaging (installer, auto-update), accessibility audit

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
