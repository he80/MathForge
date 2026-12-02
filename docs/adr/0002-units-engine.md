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
