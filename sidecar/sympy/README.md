# Symbolic sidecar (SymPy)

`lemma_sympy.py` is the symbolic backend of `lemma-symbolic` (BLUEPRINT §2.3 "Symbolic path"):
SymPy behind JSON lines on stdio. The Rust side builds the script into the binary and starts
`python -u -c <script>` with the Python in `LEMMA_PYTHON` (else `python3`, `python`), on first
use, and keeps it. Each call has a timeout (5 s); a call that runs over kills the process.

- **Requests:** `{"id": 1, "op": "diff", "expr": ["Mul", ["Sym", "x"], ["Fn", "sin", ["Sym", "x"]]], "var": "x"}`.
  Operations: `simplify`, `expand`, `factor`, `diff`, `integrate`, `solve`.
- **Answers:** `{"id": 1, "result": tree}`, `{"id": 1, "results": [tree, …]}` for solve, or
  `{"id": 1, "error": "…"}`.
- **No code from text:** expressions are trees built into SymPy objects with constructors; nothing
  is parsed with `sympify` or evaluated.
- **Not trusted to be right:** the engine checks every result numerically before showing it.

It is optional: numeric evaluation, units and plots never depend on it. To try it:

```
pip install sympy
lemma sym factor "x³ − 1"
```

Still to come: the bundled Python of the desktop app (Windows embeddable distribution) and
Pyodide in a Worker for the web.
