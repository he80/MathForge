"""MathForge symbolic sidecar (BLUEPRINT §2.3 "Symbolic path"): SymPy behind JSON lines on stdio.

Each request is one line of JSON: {"id": n, "op": "simplify" | "expand" | "factor" | "diff" |
"integrate" | "solve", "expr": tree, "var": name}. Each answer is one line:
{"id": n, "result": tree} (or "results": [tree, ...] for solve), or {"id": n, "error": text}.

Trees are JSON arrays: ["Num", "2.5"], ["Sym", "x"], ["Neg", a], ["Add", a, b, ...],
["Sub", a, b], ["Mul", a, b, ...], ["Div", a, b], ["Pow", a, b], ["Fn", name, a],
["Eq", a, b]. SymPy objects are built from them with constructors; no text is parsed or
evaluated, so a request cannot run code. Units are stripped before a request is made (the
engine checks dimensions); names are plain symbols here.

The engine checks every result numerically before it shows it: this process is trusted to be
fast, not to be right.
"""

import json
import sys

import sympy as sp

FUNCS = {
    "sin": sp.sin,
    "cos": sp.cos,
    "tan": sp.tan,
    "asin": sp.asin,
    "acos": sp.acos,
    "atan": sp.atan,
    "sinh": sp.sinh,
    "cosh": sp.cosh,
    "tanh": sp.tanh,
    "exp": sp.exp,
    "ln": sp.log,
    "log": lambda a: sp.log(a, 10),
    "sqrt": sp.sqrt,
    "abs": sp.Abs,
}
BACK = {
    sp.sin: "sin",
    sp.cos: "cos",
    sp.tan: "tan",
    sp.asin: "asin",
    sp.acos: "acos",
    sp.atan: "atan",
    sp.sinh: "sinh",
    sp.cosh: "cosh",
    sp.tanh: "tanh",
    sp.exp: "exp",
    sp.log: "ln",
    sp.Abs: "abs",
}


class Unsupported(Exception):
    pass


def to_sympy(t, symbols):
    """A SymPy expression from a tree."""
    if not isinstance(t, list) or not t or not isinstance(t[0], str):
        raise Unsupported("malformed expression")
    head, args = t[0], t[1:]
    if head == "Num":
        return sp.Rational(str(args[0]))
    if head == "Sym":
        name = str(args[0])
        if name in ("π", "pi"):
            return sp.pi
        if name == "e":
            return sp.E
        if name not in symbols:
            # `⟨m⟩`: a base unit (positive, so √(⟨m⟩²) is ⟨m⟩).
            symbols[name] = sp.Symbol(name, positive=True) if name.startswith("⟨") else sp.Symbol(name, real=True)
        return symbols[name]
    if head == "Fn":
        f = FUNCS.get(args[0])
        if f is None:
            raise Unsupported(f"the function `{args[0]}`")
        return f(to_sympy(args[1], symbols))
    xs = [to_sympy(a, symbols) for a in args]
    if head == "Neg":
        return -xs[0]
    if head == "Add":
        return sp.Add(*xs)
    if head == "Sub":
        return xs[0] - xs[1]
    if head == "Mul":
        return sp.Mul(*xs)
    if head == "Div":
        return xs[0] / xs[1]
    if head == "Pow":
        return sp.Pow(xs[0], xs[1])
    if head == "Eq":
        return sp.Eq(xs[0], xs[1])
    raise Unsupported(f"`{head}`")


def num(r):
    """A rational as a tree: an integer, or a quotient of integers."""
    r = sp.Rational(r)
    if r.q == 1:
        return ["Num", str(r.p)] if r.p >= 0 else ["Neg", ["Num", str(-r.p)]]
    n = ["Div", ["Num", str(abs(r.p))], ["Num", str(r.q)]]
    return n if r.p > 0 else ["Neg", n]


def from_sympy(e):
    """A tree from a SymPy expression, written as a person would: `a − b`, `a/b`, `√a`."""
    if e.is_Integer or e.is_Rational:
        return num(e)
    if e.is_Float:
        v = float(e)
        return ["Num", repr(abs(v))] if v >= 0 else ["Neg", ["Num", repr(-v)]]
    if e is sp.pi:
        return ["Sym", "π"]
    if e is sp.E:
        return ["Sym", "e"]
    if e.is_Symbol:
        return ["Sym", e.name]
    if e.has(sp.I, sp.zoo, sp.oo, sp.nan):
        raise Unsupported("a complex or infinite result")
    if e.is_Add:
        terms = e.as_ordered_terms()
        out = from_sympy(terms[0])
        for t in terms[1:]:
            if t.could_extract_minus_sign():
                out = ["Sub", out, from_sympy(-t)]
            else:
                out = ["Add", out, from_sympy(t)]
        return out
    if e.is_Mul:
        if e.could_extract_minus_sign():
            return ["Neg", from_sympy(-e)]
        n, d = sp.fraction(e)
        if d != 1:
            return ["Div", from_sympy(n), from_sympy(d)]
        factors = e.as_ordered_factors()
        out = from_sympy(factors[0])
        for f in factors[1:]:
            out = ["Mul", out, from_sympy(f)]
        return out
    if e.is_Pow:
        b, x = e.args
        if x == sp.Rational(1, 2):
            return ["Fn", "sqrt", from_sympy(b)]
        if x.is_Rational and x < 0:
            return ["Div", ["Num", "1"], from_sympy(sp.Pow(b, -x))]
        if b is sp.E:
            return ["Fn", "exp", from_sympy(x)]
        return ["Pow", from_sympy(b), from_sympy(x)]
    if isinstance(e, sp.Function) and e.func in BACK and len(e.args) == 1:
        return ["Fn", BACK[e.func], from_sympy(e.args[0])]
    if isinstance(e, sp.Equality):
        return ["Eq", from_sympy(e.lhs), from_sympy(e.rhs)]
    raise Unsupported(f"a result with `{type(e).__name__}`")


def handle(req):
    symbols = {}
    # Units: `scale` says which names stand for a quantity, and its coherent SI unit as a
    # product of base-unit symbols (`⟨m⟩`). Here each such name is its magnitude times the unit,
    # so units typed in the formula (sent as factor × unit symbols) combine with the names. The
    # answer is turned back (magnitude → name / unit) and tidied once more.
    scale = {}
    for name, t in (req.get("scale") or {}).items():
        s = symbols.setdefault(name, sp.Symbol(name, real=True))
        scale[s] = to_sympy(t, symbols)
    expr = to_sympy(req["expr"], symbols)
    expr = expr.xreplace({s: s * u for s, u in scale.items()})

    def back(r):
        return r.xreplace({s: s / u for s, u in scale.items()})

    op = req["op"]
    var = req.get("var")
    v = None
    uv = 1
    if var:
        v = symbols.get(var) or sp.Symbol(var, real=True)
        uv = scale.get(v, 1)
    if op == "simplify":
        return {"result": from_sympy(sp.simplify(back(sp.simplify(expr))))}
    if op == "expand":
        return {"result": from_sympy(sp.expand(back(sp.expand(expr))))}
    if op == "factor":
        return {"result": from_sympy(sp.factor(back(sp.factor(expr))))}
    if op == "diff":
        # d/dx where x = magnitude · unit: divide by the unit.
        return {"result": from_sympy(sp.simplify(back(sp.diff(expr, v)) / uv))}
    if op == "integrate":
        r = sp.integrate(expr, v)
        if r.has(sp.Integral):
            raise Unsupported("this integral (no closed form found)")
        return {"result": from_sympy(sp.simplify(back(r) * uv))}
    if op == "solve":
        eq = expr if isinstance(expr, sp.Equality) else sp.Eq(expr, 0)
        sols = sp.solve(eq, v, dict=False)
        out = []
        for s in sols:
            try:
                out.append(from_sympy(sp.simplify(back(s) * uv)))
            except Unsupported:
                pass  # a complex solution: left out
        return {"results": out}
    raise Unsupported(f"the operation `{op}`")


def main():
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        rid = None
        try:
            req = json.loads(line)
            rid = req.get("id")
            out = handle(req)
        except Unsupported as e:
            out = {"error": f"not supported: {e}"}
        except Exception as e:  # noqa: BLE001 — any failure is an answer, not a crash
            out = {"error": f"{type(e).__name__}: {e}"}
        out["id"] = rid
        sys.stdout.write(json.dumps(out, ensure_ascii=False) + "\n")
        sys.stdout.flush()


if __name__ == "__main__":
    main()
