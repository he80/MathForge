# Spike S3 — Units & dimension core: report

- **Status:** partially complete (core design proven; three measurements outstanding)
- **Date:** 2026-11-28
- **Plan:** [M0 spike plan, S3](../plans/M0-spike-plan.md#s3--units--dimension-core)
- **Decides:** BLUEPRINT D7 (own units engine) — **confirmed**

## What was built

| Piece | Where | Notes |
|-------|-------|-------|
| Exact-or-float numbers | `crates/lemma-units/src/number.rs` | Decimal literals exact; exact roots stay exact (`√(16/9) = 4/3`); float fallback past 256 bits (SPEC-001 §7.6) |
| Display rounding | `format.rs` | 4 s.f., `exactDigits` 10, half-away-from-zero on the shortest round-trip decimal, `≈` for rounded exact values (§7.7) |
| Unit expressions | `uexpr.rs` | Implicit product binds tighter than `/`, with `W-AMBIGUOUS-SLASH` (§5.4) |
| Unit database | `units.toml` (≈ 100 units, 24 prefixes, 5 variant names) | SI Brochure 2019 + NIST SP 811 App. B; exact definitions; every entry cites its source. Its header is the draft SPEC-003 format |
| Resolution | `db.rs` | Exact → prefix + symbol → variant rules → unknown with split suggestion (`Nm` → `N·m`); `Δ°C`; gauge units |
| Quantities | `quantity.rs` | Affine point/delta semantics (§6.4), dimension errors, rational powers |
| Display units | `system.rs` | SI / SI-mm / US preferred units, auto-prefix, energy-vs-torque kind hint, Hz↔rad/s warning (§6.7) |
| Prototype evaluator | `crates/lemma-core/src/{ast,eval,linear}.rs` | SSA definitions, globals, lexically-captured user functions, built-ins, Engineer-mode severity promotion. The linear parser is temporary (replaced by the tree parser) |
| `lemma calc` | `crates/lemma-cli` | `lemma calc "12 psi to kPa"` → `≈ 82.74 kPa` |

## Results against the pre-registered thresholds

| Threshold | Result | Verdict |
|-----------|--------|---------|
| All listed conformance cases pass (#5–#22, #25–#28, #50–#56) | All pass. Overall **51 / 61** SPEC-001 cases pass and are now `required`; the 10 remaining need complex numbers, matrices, calculus or solve blocks | ✅ |
| 1M random round-trip conversions, 0 property-test failures | **Not run yet.** Unit tests cover exact factors, affine round-trips and dimension laws, but there is no randomized property test | ⏳ outstanding |
| Every DB factor cross-checked against Pint, discrepancies explained | **Not done yet** | ⏳ outstanding |
| WASM ≤ 300 KB (release, `-Oz`) | **494 KB** raw / 176 KB gzipped with `opt-level = "z"`, `panic = "abort"`, stripped (no `wasm-opt` available; default release profile: 650 KB / 219 KB gz). Measured with the full evaluator exported, not the units crate alone | ❌ missed |

## Findings

1. **The design holds.** Exact rational conversion factors make every SPEC-001 unit case exact (`1 in = 25.4 mm`, `1 gal(US) = 3.785411784 L`, `68 °F = 20 °C`) with no tolerance fudging.
2. **Affine semantics work as specified.** The point/delta flag on `Quantity` covers °C, °F and gauge pressure with no special cases in the evaluator.
3. **One documented prefix shadow:** `ft` would also parse as femto-tonne. Exact symbols win (§5.4), so it reads as foot; a test pins this as the only shadow in the database.
4. **WASM size:** the most likely cost is parsing `units.toml` at runtime, which pulls in the `toml` + `serde` machinery. Mitigation: compile the database into static Rust data in a `build.rs` step, so no TOML parser ships. Verify with a size profiler (`twiggy`) before and after.
5. **Spec gap found:** conformance cases were written assuming standard severities, but the default mode is Engineer (strict). The suite now runs with `mode = "student"` by default, and Engineer-mode promotion is covered by `lemma-core` tests. SPEC-001 §11 updated.

## Follow-ups

- [ ] Randomized property tests for conversions and dimension algebra (proptest, 1M cases in CI's nightly job).
- [ ] Pint cross-check script → `docs/spikes/S3-pint-crosscheck.md`.
- [ ] Build-time unit database; re-measure WASM against the 300 KB threshold.
- [ ] Promote the `units.toml` header into SPEC-003.
- [ ] ADR "Units engine" once the outstanding measurements are in.
