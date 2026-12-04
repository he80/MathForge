# ADR-0001: License first-party code as MIT OR Apache-2.0

- **Status:** accepted
- **Date:** 2026-11-27
- **Deciders:** project owner
- **Related:** BLUEPRINT §1.1 (open-source model), §3.2 (licensing), D13

## Context

MathForge is to be free and open source with no paid tiers. Schools, universities and engineering firms should be able to deploy it without legal friction, and parts (the units engine, the file format) should be reusable elsewhere. GPL-3 was considered: it keeps forks open and would allow linking Giac directly, but it discourages embedding and institutional reuse.

## Decision

First-party code is dual-licensed `MIT OR Apache-2.0`. Documentation, specs and the unit database are CC BY 4.0. GPL components (e.g. Giac) are allowed only as optional, separately distributed plugins running as their own process. Proprietary SDKs are never bundled.

## Consequences

- Maximum adoption and reuse; Apache-2.0 adds a patent grant.
- Proprietary forks are possible; mitigated by trademark policy on the project name.
- `cargo-deny` and `reuse lint` enforce the policy in CI.
