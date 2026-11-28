# Symbolic sidecar (SymPy)

Placeholder for **spike S4**. A bundled CPython (Windows embeddable distribution) + SymPy, started lazily by the host and spoken to over JSON-RPC on stdio. It exchanges MathJSON-style ASTs (SPEC-001 §4.4).

Runs as a separate process with per-call timeouts. It is optional: numeric evaluation, units and plots never depend on it (BLUEPRINT §2.3).
