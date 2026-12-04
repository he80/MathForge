# S3 — Pint cross-check

- **Date:** 2026-11-28
- **Tool:** Pint 0.26.2
- **Script:** [`tools/pint_crosscheck.py`](../../tools/pint_crosscheck.py)
- **Result:** **82 / 82 units agree** at relative tolerance 10⁻¹². That covers SI scale, dimension, and the offset of affine units (°C, °F). 0 unexplained mismatches.

## Reproduce

```sh
cargo run -q -p lemma-units --example dump_units > units.jsonl
pip install pint
python tools/pint_crosscheck.py units.jsonl
```

## Notes from the review

| Unit | Finding | Resolution |
|------|---------|------------|
| `mil` | Pint's `mil` is the **angular** (NATO) mil, 2π/6400 rad. MathForge's `mil` is the length unit 0.001 in, as in NIST SP 811 | Naming difference only; the mapping compares against Pint's `thou`. Follow-up: consider making `mil` a variant name (length vs. angular) if users hit it |
| Angle units (`deg`, `rev`, `rpm`) | Pint treats angle as dimensionless; MathForge tracks it as the soft dimension `A` (SPEC-001 §6.5) | The script compares only the seven SI base dimensions |
| Gauge units (`psig`, `barg`) | Pint has no gauge units | Compared by scale against `psi` / `bar`; the offset is the notebook reference (SPEC-001 §6.3) |
