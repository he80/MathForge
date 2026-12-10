# ADR-0005: Symbolic algebra with units: base units as positive symbols, not stripped

- **Status:** accepted
- **Date:** 2026-12-10
- **Deciders:** MATH, ARCH
- **Related:** BLUEPRINT D8 and §2.3 *Symbolic path*; TODO stages 31 and 34

## Context

BLUEPRINT §2.3 planned to strip units before symbolic work: check the formula's dimensions, convert it to coherent SI, let SymPy work without units, then put back the result's dimension from type inference.

That works when every name is a plain number in SI and the result has one dimension that inference can give. Two cases in real sheets break it:

- **Typed quantities in the formula.** In `expand((x + 1 m)²)`, the `1 m` must become `1` and `x` must be read as metres, but the answer `x² + 2x + 1` has terms whose units differ (m² from x², m from 2x). After expansion you can no longer tell which number carries which unit.
- **Solutions and derivatives.** `solve(P·s = 20 kN·m, s)` gives `s = 20000/P`: the number 20000 is in J. Re-attaching "the dimension of s" to the whole right-hand side is wrong when P has a dimension of its own.

Treating the unit names as SymPy symbols (`m`, `kg`) clashes with the user's own names. BLUEPRINT warns about exactly this: `m` the metre against `m` the mass.

## Decision

- Each base unit becomes a symbol whose name a user can't write: `⟨m⟩`, `⟨kg⟩`, `⟨s⟩` and so on. They are created `positive=True`, so SymPy simplifies `sqrt(⟨m⟩²)` to `⟨m⟩`.
- Before the call, the engine sends a `scale` map:
  - each name with a known dimension (from the sheet) maps to `name × its base units`;
  - each typed unit becomes `factor × base units`.
- The sidecar substitutes with `xreplace`, does the operation, then turns each name back (`name × units → name`). The tidying depends on the operation:
  - **diff:** the derivative is divided by the variable's units;
  - **integrate:** the integral is multiplied by them;
  - **solve:** each solution is multiplied by them.
- An undefined variable's dimension is inferred from the formula where it can be. Otherwise it is dimensionless.
- When the answer comes back, the engine gathers the unit symbols of each product into one coherent SI unit: `⟨kg⟩·⟨s⟩⁻²` becomes `kg·s⁻²`, and `⟨kg⟩⟨m⟩²⟨s⟩⁻²` becomes `J`.
- The engine checks the formula's dimensions first (`E-DIM-ADD` and so on, as for any line).
- The numeric check (stage 31) now runs with units, so a result whose units are wrong is refused like a wrong number.

## Consequences

- Answers keep their units term by term: `expand((x + 1 m)²) → x² + 2 m · x + 1 m²`, `solve(P·s = 20 kN·m, s) ⇒ s = (20000 J)/P`.
- No name clash: unit symbols live in their own namespace.
- Results are in coherent SI units (J, kg·s⁻²), not the units the user typed (kN·m). Choosing display units for symbolic answers is a later refinement.
- More work per call in the sidecar: one substitution before and one after the operation. This is negligible next to the SymPy operation itself.
- The check still catches any slip in this bookkeeping, because it evaluates the original formula with units at sample points.
