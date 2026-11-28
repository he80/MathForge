# Geometry constraint-solver prototype — report

- **Date:** 2026-11-28
- **Design:** [SPEC-011 §2.4](../specs/SPEC-011-geometry-and-proofs.md) (CAD mode), BLUEPRINT D24
- **Code:** `crates/lemma-geometry`
- **Status:** prototype working; per-frame target met with no margin

## What was built

- **Sketch model:** points and circles as unknowns (coordinates, radii).
- **15 constraint types:**
  - geometric: fix, coincident, horizontal, vertical, parallel, perpendicular, equal length, point on line, point on circle, midpoint, tangent, concentric, equal radius;
  - dimensions: distance, angle, radius.
- **Solver:** damped Gauss–Newton in **minimum-norm form**, `δ = −Jᵀ(JJᵀ + λsI)⁻¹r`, from the current positions, so each step is the smallest change that restores the constraints.
- **Degrees-of-freedom analysis:**
  - Jacobian rank by Gram–Schmidt gives the DOF count and names **redundant** constraints;
  - reduced row-echelon form tells which points are fully determined (drawn in normal ink vs. the "free" color).
- **Edits:** `add` (conflicting constraints are refused and the sketch is unchanged; the conflict set is reported), `set_value` (a dimension follows a notebook variable), `drag` (fixed points don't move; free points move minimally).

## Results

| Check | Result |
|-------|--------|
| SPEC-011 G13: 8×5 rectangle, fully constrained | ✅ `Full`, exact corners |
| G14: extra consistent constraint | ✅ `Redundant`, the constraint is named |
| G15: contradicting dimension | ✅ refused with a conflict set; sketch unchanged |
| G16: drag with a fixed base length | ✅ base length holds; the free point is untouched; the fixed point doesn't move |
| G17 (solver side): change a dimension | ✅ the midpoint follows the new length |
| 3-4-5 triangle has a right angle; 60° + equal sides gives an equilateral triangle; tangent; on-circle; parallel/perpendicular | ✅ |
| **Frame budget:** ≤ 4 ms per drag solve at 100 constraints (release) | ✅ **3.9985 ms** (100 constraints, 134 unknowns) — **no margin** |

## Findings

1. **The damping form matters.** The first version used Marquardt (diagonal) damping on the normal equations. On under-constrained sketches it crawled (200 iterations, residual 0.008) and *falsely reported a conflict*. The minimum-norm form converges in a few iterations and is the right model for "change as little as possible".
2. **Sparse Jacobian:** differencing each constraint over only its own 2–6 unknowns took the 100-constraint drag from 9.9 ms to 4.0 ms.
3. **False-conflict risk:** a solver that fails to converge can look like a conflict. The conflict check (remove one constraint, re-solve) only names constraints whose removal makes the sketch solvable. Convergence must stay robust, or users will be told their valid constraints conflict.

## Next steps (G-M1)

- [ ] Run the DOF analysis on drag **end**, not every frame (it currently runs on every solve).
- [ ] Analytic per-constraint derivatives and sparse linear algebra, to target ≤ 1 ms at 100 constraints.
- [ ] Mirror-solution handling: keep orientation (a triangle shouldn't flip through a degenerate state while dragging).
- [ ] Constraint values as math trees with units (SPEC-011 §2.4), wired to the notebook's dependency graph.
- [ ] Constructions (midpoint-of, intersection) solved together with constraints; labels; markup ↔ constraint enforcement.
