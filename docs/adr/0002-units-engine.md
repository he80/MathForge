# ADR-0002: Own units engine with exact conversions and a build-time unit database

- **Status:** accepted
- **Date:** 2026-11-28
- **Deciders:** MATH, ARCH
- **Related:** BLUEPRINT D7, SPEC-001 §6–7, spike S3 ([report](../spikes/S3-units.md))

## Context

Unit safety is the product's core promise. Options were an existing units library (compile-time crates such as `uom` can't handle runtime, user-typed units; Pint is Python), or our own engine. Spike S3 built our own and measured it against four pre-registered thresholds.

## Decision

- Keep the own engine in `lemma-units`:
  - exact rational conversion factors;
  - a soft angle dimension;
  - affine point/delta quantities;
  - display rounding per SPEC-001 §7.7.
- The unit database is `units.toml`, with a cited source per entry, compiled into static Rust tables by `build.rs`.
- The WASM engine has a 300 KB size budget, enforced in CI.

## Consequences

- All S3 thresholds were met: conformance cases, 1M randomized round-trips, 82/82 agreement with Pint, WASM 298 KB.
- Adding a unit means editing `units.toml`. Format errors fail the build, and the Pint cross-check script verifies the value.
- The WASM budget is tight. `wasm-opt` or a budget revision is needed when the evaluator grows (M1).

## Amendment (2026-12-02): budget 350 KB

The 300 KB budget was set in spike S3 for the units engine alone (298 KB then). The shipped engine now also contains the sheet adapter, textbook display trees and plot sampling (BLUEPRINT §2.5), and was 301.5 KB after `wasm-opt -Oz --converge`. The budget is raised to **350 KB** and stays enforced in CI (today: 301.5 KB, 131 KB gzip-compressed). Before the next revision, measure where the bytes go (`twiggy`) and shrink the largest items first, such as the unit tables.

## Amendment (2026-12-03): budget 400 KB

The numeric solvers (BLUEPRINT §2.3, M3) took the engine from 322 KB to 384 KB (164 KB gzip-compressed). Where the bytes went, measured by stubbing each part out of the `wasm-opt -Oz` build:

| Part | Size |
|---|---|
| Solve blocks (systems, Levenberg–Marquardt) | ≈ 9 KB |
| Integrals, sums, derivatives | ≈ 8 KB |
| Dimension inference for unknowns (SPEC-001 §8.4) | ≈ 8 KB |
| `root` (Brent, bracket search) | ≈ 4 KB |
| Shared numerics, parser forms (`∫`, `Σ`, `d/dx`, `⟦…⟧`), display trees, sheet blocks | the rest (≈ 33 KB) |

The unit tables are not the lever the 2026-12-02 amendment expected: the whole data section is 46 KB, and the other 327 KB is code. Fat LTO made no difference after `wasm-opt`, and keeping one copy of the evaluator (`#[inline(never)]`) neither. The budget is raised to **400 KB** and stays enforced in CI. The next growth (live dependencies, M3) should come with a split of rarely used code into a lazily loaded module, or a reduction elsewhere, before another revision.

## Amendment (2026-12-04): no split; budget 450 KB

Decided with the project owner: the engine stays **one module**. The 2026-12-03 amendment asked for rarely used code (the solver) to move into a lazily loaded module before the next revision. That would not help today. The playground ships as a single HTML file with the engine inside, so a second module would be embedded too, and the shared code (units, evaluator) would be in it twice: the file would grow, not shrink. A split pays off only when the engine is downloaded separately (a hosted web app); revisit it then.

The engine is 388 KB (what-if editing added `defines`/`uses` per line). The budget is raised to **450 KB**, with room for the next M3 work (incremental evaluation, Student-mode steps). It stays enforced in CI by `app/scripts/build-engine.mjs`. Size work, when it is needed, starts from measurements of the code (327 KB of the 384 KB at the last count), not the unit tables.

## Amendment (2026-12-05): budget 500 KB

Decided with the project owner. Student-mode steps (BLUEPRINT §2.4, stage 17) came in at **454 KB**, 4.3 KB over the 450 KB the previous amendment set aside for them. Measured: the steps engine is about 19 KB, of which the verification of every step (no step is shown that the engine did not check) is about 3 KB. Fat LTO (+0.2 KB) and `opt-level = "s"` (+97 KB) do not help.

The budget is raised to **500 KB**, which leaves room for the next step rules (derivatives, stage 17b) and the M5 Student-mode work. What it costs: the playground embeds the engine as base64, so each KB of engine is about 1.33 KB of the HTML file (the engine is about 606 KB of the 950 KB file today; at 500 KB the file is about 1 MB). Compressed for download the engine is about 42 % of its size (192 KB today). Loading is not the issue: compiling the 454 KB module takes about 1–15 ms on a desktop (Node 26, V8 compiles lazily), so 50 KB more is not noticeable. The budget stays enforced by `app/scripts/build-engine.mjs`; the next revision should again come with measurements and a look at a split once the engine is served separately (hosted web app).

## Amendment (2026-12-05, stage 19): budget 540 KB

Decided with the project owner. Steps for quadratics and for solving a formula for one of its names (stage 19) brought the engine to **513.6 KB**. Measured with function names kept: the quadratic steps are about 18 KB and the rearranging about 9 KB; 18 KB more was `str::parse::<f64>`, which pulled Rust's float parser in and was removed. `wasm-opt -Oz` already runs, the unit tables are already compiled, and a rewrite for size would save a few KB, not 14. Compressed, the engine grows from 207 KB to 215 KB (about 4 %).

The budget is raised to **540 KB**, so the next step rules fit without another revision. As before, the revision after this one should start from measurements and consider splitting the engine once it is served separately.

## Amendment (2026-12-06, stage 22): budget 600 KB

Decided with the project owner. Steps in solve blocks and for two linear equations, and the check that linear equations are independent (stage 22), brought the engine to **539.7 KB**, 0.3 KB under the 540 KB budget. Measured with function names kept: the linear-system code is about 12 KB (reading and the independence check 4 KB, the steps 7 KB), and the one-equation steps it reuses are now a function of their own (11 KB) instead of being inlined. Merging two steps into one saved 1.5 KB; keeping functions apart (`#[inline(never)]`) did not help.

The budget is raised to **600 KB**, room for the fixes the remaining reference worksheets find and the next step rules. As before, the next revision should start from measurements, look for code that is linked in but not needed (Rust's float formatting is one candidate), and consider splitting the engine once it is served separately.

## Note (2026-12-09, stage 26): code linked in but not needed

Measured with function names kept (the per-function sizes grouped by crate): the engine's own code is about 37 %, `core` and `alloc` 34 %, exact rationals (`num_bigint`, `num_rational`) 9 %, libm 3 %, `hashbrown` 3 %. Rust's float printer (`core::fmt::float` and `flt2dec`, about 20 KB) was linked in by five places that wrote an `f64` with `{}`: the shortest decimal that display rounding starts from, the plot JSON, and three messages. It is now gone:

- `lemma_units::format::shortest` finds the shortest decimal that reads back as the float with the exact rationals the engine already has (the decimals just below and above, bisecting on the number of digits). It gives the same digits as Rust's printer (tested on 3,000 random bit patterns, powers of two and edge cases; 20,000 when written). About 20 µs a number in a release build.
- `lemma_units::float_text` writes a float as `{}` would, from it, for messages.
- The plot JSON writes its 6-digit numbers from a whole number and a power of ten.

The shipped engine went from 550.5 KB to **532.1 KB**. Tried and not kept: `BTreeMap` instead of `HashMap` (removes `hashbrown` but adds more B-tree code for the new key types: 548 KB); fat LTO (−0.2 KB); `opt-level = "s"` (658 KB). To find what pulls in a piece of `core`, emit LLVM IR for each engine crate (`cargo rustc -p <crate> --lib --target wasm32-unknown-unknown --profile wasm-release -- --emit=llvm-ir`) and look for the functions that refer to it: scanning the binary for table indices finds string lengths and enum tags too.

Stage 27 (reactive engine) adds about 11 KB: **542.8 KB**. Its first version keyed a memo by `format!("{settings:?}")`, and `Debug` on a struct with an `f64` inside links the float printer back in (+37 KB). Any `{:?}` or `{}` of a float, also derived `Debug` used at run time, has this cost; compare values instead.
