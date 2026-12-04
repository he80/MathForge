# Contributing to MathForge

Thanks for helping. MathForge is pre-alpha; the most useful contributions right now are the M0 spikes ([docs/plans/M0-spike-plan.md](docs/plans/M0-spike-plan.md)), spec review, and conformance cases.

## Ground rules

- **Specs first.** Behavior is defined in `docs/specs/`. A change to the file format, grammar, units semantics or evaluation rules starts as a spec change (a PR to the spec, labelled `rfc`) before code.
- **Correctness over features.** Wrong numbers are the worst bug this project can have. Anything touching units or evaluation needs tests, and dimensional mistakes must fail loudly.
- **Offline.** No feature may require the network (BLUEPRINT §1.5). No telemetry.
- **Decisions are recorded** as ADRs in `docs/adr/`.

## Development

```sh
cargo fmt --all
cargo clippy --workspace --all-targets      # CI runs with RUSTFLAGS="-D warnings"
cargo test --workspace
cd app && npm ci && npm run build
```

### Conformance cases

`tests/conformance/cases/*.toml` holds the behavior every engine build must match. Cases start as `expected-fail`. When your change makes a case pass, the suite fails with *unexpected pass* until you change that case to `status = "required"` in the same PR. That way progress is explicit and nothing regresses silently.

## Licensing of contributions

- Code: `MIT OR Apache-2.0`. Docs: CC BY 4.0. Your contribution is licensed the same way (inbound = outbound).
- Sign off every commit with the [Developer Certificate of Origin](https://developercertificate.org/): `git commit -s`.
- Licensing metadata is declared in `REUSE.toml`; CI runs `reuse lint`.
- New dependencies must pass `cargo deny check` (see `deny.toml`). GPL/LGPL and proprietary code may not be linked into the core; see BLUEPRINT §3.2.
- ML training data must be listed in [DATA_LICENSES.md](DATA_LICENSES.md) and must allow redistributing trained weights.

## AI-assisted contributions

Welcome, under the same standards: you are responsible for every line you submit, it must pass review and tests, and you must have the right to contribute it.
