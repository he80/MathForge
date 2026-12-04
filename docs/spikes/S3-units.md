# Spike S3 — Units & dimension core: report

- **Status:** ✅ complete — all four thresholds met
- **Dates:** 2026-11-28
- **Plan:** [M0 spike plan, S3](../plans/M0-spike-plan.md#s3--units--dimension-core)
- **Decides:** BLUEPRINT D7 (own units engine) — **confirmed**, see [ADR-0002](../adr/0002-units-engine.md)

## What was built

| Piece | Where | Notes |
|-------|-------|-------|
| Exact-or-float numbers | `crates/lemma-units/src/number.rs` | Decimal literals exact; exact roots stay exact (`√(16/9) = 4/3`); float fallback past 256 bits (SPEC-001 §7.6) |
| Display rounding | `format.rs` | 4 s.f., `exactDigits` 10, half-away-from-zero on the shortest round-trip decimal, `≈` for rounded exact values (§7.7) |
| Unit expressions | `uexpr.rs` | Implicit product binds tighter than `/`, with `W-AMBIGUOUS-SLASH` (§5.4) |
| Unit database | `units.toml` (82 units, 24 prefixes, 5 variant names) | SI Brochure 2019 + NIST SP 811 App. B; exact definitions; every entry cites its source. **Compiled to Rust by `build.rs`**, so no TOML parser ships. Its header is the draft SPEC-003 format |
| Resolution | `db.rs` | Exact → prefix + symbol → variant rules → unknown with a split suggestion (`Nm` → `N·m`); `Δ°C`; gauge units |
| Quantities | `quantity.rs` | Affine point/delta semantics (§6.4), dimension errors, rational powers |
| Display units | `system.rs` | SI / SI-mm / US preferred units, auto-prefix, energy-vs-torque kind hint, Hz↔rad/s warning (§6.7) |
| Prototype evaluator | `crates/lemma-core/src/{ast,eval,linear}.rs` | SSA definitions, globals, lexically-captured user functions, built-ins, Engineer-mode severity promotion. The linear parser is temporary (replaced by the tree parser) |
| `lemma calc` | `crates/lemma-cli` | `lemma calc "12 psi to kPa"` → `≈ 82.74 kPa` |

## Results against the pre-registered thresholds

| Threshold | Result | Verdict |
|-----------|--------|---------|
| All listed conformance cases pass (#5–#22, #25–#28, #50–#56) | All pass. Overall **51 / 61** SPEC-001 cases pass and are `required`; the other 10 need complex numbers, matrices, calculus or solve blocks | ✅ |
| 1M random round-trip conversions, 0 property-test failures | **1,020,000 cases, 0 failures** (6 properties × 170,000, release build, 1.4 s): exact units, affine units, prefixes, dimension algebra, exact arithmetic, exact display. The nightly CI job runs 1.2M | ✅ |
| Every DB factor cross-checked against Pint; discrepancies explained | **82 / 82 agree** at 10⁻¹² ([report](S3-pint-crosscheck.md)); the one naming difference (`mil`) is explained | ✅ |
| WASM ≤ 300 KB (release, size-optimized) | **297,578 bytes** (111 KB gzipped) with the `wasm-release` profile, full evaluator exported. It was 494 KB before the database moved to build time. **CI now enforces the budget** | ✅ (narrow margin) |

## Findings

1. **The design holds.** Exact rational conversion factors make every SPEC-001 unit case exact (`1 in = 25.4 mm`, `1 gal(US) = 3.785411784 L`, `68 °F = 20 °C`) with no tolerance fudging.
2. **Affine semantics work as specified.** The point/delta flag on `Quantity` covers °C, °F and gauge pressure with no special cases in the evaluator.
3. **One documented prefix shadow:** `ft` would also parse as femto-tonne. Exact symbols win (§5.4), so it reads as foot; a test pins this as the only shadow.
4. **Runtime TOML was 40% of the WASM.** Compiling the database at build time took the bundle from 494 KB to 298 KB. The budget is now tight: the next engine features will need `wasm-opt` (not yet in the toolchain) or a deliberate budget change at M1.
5. **Spec gap found and fixed:** conformance cases assume standard severities, but the default mode is Engineer (strict). The suite runs with `mode = "student"`; Engineer-mode promotion is covered by `lemma-core` tests. SPEC-001 §11 updated.
6. **`mil` is ambiguous in the wider world** (length vs. angular mil). MathForge follows NIST (length); if that confuses users, it could become a variant name.

## Follow-ups

- [ ] Add `wasm-opt -Oz` to the WASM build and re-baseline the budget at M1.
- [ ] Promote the `units.toml` header into SPEC-003.
- [ ] Run the Pint cross-check in CI (Python job), so new units can't drift.
