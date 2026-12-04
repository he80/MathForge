# Security Policy

MathForge is pre-alpha and has no supported releases yet.

## Reporting a vulnerability

Please **do not** open a public issue. Once the repository is public, use GitHub's private vulnerability reporting ("Report a vulnerability" on the Security tab). Until then, contact the maintainers privately.

Areas of particular interest:

- the MCP server and CLI (scoped file access, read-only mode, prompt-injection handling — BLUEPRINT §1.6);
- parsing of untrusted `.lemma` files (ZIP handling, malformed JSON, stroke streams);
- the symbolic-math sidecar process boundary.

## Incorrect results

A calculation that produces a wrong value or misses a unit error is not a security issue, but it is treated as a top-priority (P0) bug. Please report it with a minimal notebook that reproduces it.
