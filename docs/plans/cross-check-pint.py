# Second tool for the engineering reference worksheets (BLUEPRINT §3.2 item 4).
#
# Reproduce:
#   python -m venv .venv && .venv/bin/pip install pint scipy      (Windows: .venv\Scripts\pip)
#   .venv/bin/python docs/plans/cross-check-pint.py                 report
#   .venv/bin/python docs/plans/cross-check-pint.py --signoff       also write the sign-off sheet
#
# Each sheet's own text in tests/conformance/cases/reference-worksheets.toml is translated to
# Python and evaluated with Pint (https://github.com/hgrecco/pint, BSD-3-Clause), a units library
# with its own unit definitions. Pint does every unit conversion; no MathForge code is used. Each
# result is compared with the expected value in the case file, which comes from plain SI
# arithmetic (docs/plans/reference-values.py): two independent tools.
#
# How the text is read (MathForge's rules, SPEC-001 §5.1a): `x = expr` defines x; `expr == unit`
# shows a value in a unit; after a number and a space comes a unit (`5 kN/m`, `287 J/(kg·K)`);
# a later symbol of it that is a name defined above, or not a unit, ends the unit (`25 K/R_tot`);
# `2[m]` is always a unit; `30°` is an angle; `log` is base 10. In a solve block, an unknown's
# unit is the one its `X == unit` line asks for (or its guess's).

import math
import re
import sys
import tomllib
from pathlib import Path

import pint
from scipy.optimize import fsolve

sys.stdout.reconfigure(encoding="utf-8")
ROOT = Path(__file__).resolve().parents[2]
CASES = ROOT / "tests/conformance/cases/reference-worksheets.toml"
SIGNOFF = ROOT / "docs/plans/reference-signoff.md"

ureg = pint.UnitRegistry(autoconvert_offset_to_baseunit=True)
Q = ureg.Quantity

# MathForge unit symbols that Pint spells differently.
UNIT_NAMES = {
    "Ω": "ohm",
    "°C": "degC",
    "°F": "degF",
    "°": "degree",
    "deg": "degree",
    "galUS": "US_liquid_gallon",
    "BTU_IT": "international_british_thermal_unit",
    "kcal_th": "kilocalorie",
    "hp_mech": "horsepower",
    "kn": "knot",
    "rev": "revolution",
    "kgf": "kilogram_force",
    "lb": "pound",
    "lbf": "pound_force",
    "cSt": "centistokes",
    "cP": "centipoise",
    "St": "stokes",
    "L": "liter",
    "h": "hour",
    "min": "minute",
    "mi": "mile",
    "mmHg": "millimeter_Hg",
    "kWh": "kilowatt_hour",
}
PREFIXES = {"k": "kilo", "M": "mega", "G": "giga", "m": "milli", "µ": "micro", "μ": "micro",
            "n": "nano", "c": "centi"}
SUP = str.maketrans("⁰¹²³⁴⁵⁶⁷⁸⁹⁻", "0123456789-")
SUB = str.maketrans("₀₁₂₃₄₅₆₇₈₉", "0123456789")


def pint_symbol(sym):
    """One unit symbol (no power) as Pint reads it, or None."""
    if sym in UNIT_NAMES:
        return UNIT_NAMES[sym]
    if sym[:1] in PREFIXES and sym[1:] in UNIT_NAMES and sym[1:] not in ("°C", "°F", "°", "h"):
        return PREFIXES[sym[:1]] + UNIT_NAMES[sym[1:]]
    if sym in ("e", "E", "c", "G"):  # constants in Pint, names in a sheet
        return None
    try:
        ureg.parse_units(sym.replace("µ", "u").replace("μ", "u"))
        return sym.replace("µ", "u").replace("μ", "u")
    except Exception:
        return None


UNIT_SYM = r"(?:°[CF]|[A-Za-zµμΩ°][A-Za-zµμΩ_0-9]*)"
POWER = r"(?:\^\d+|[²³⁴])?"


def pint_unit(text):
    """A MathForge unit string (`kN/m`, `J/(kg·K)`, `mm⁴`) in Pint syntax."""
    if text.strip() == "":
        return "dimensionless"
    out = []
    for tok in re.findall(r"°[CF]|[A-Za-zµμΩ°][A-Za-zµμΩ_0-9]*|\^\d+|[²³⁴]|[·/()]|\d+", text):
        if tok == "·":
            out.append("*")
        elif tok in "/()":
            out.append(tok)
        elif tok.startswith("^"):
            out.append("**" + tok[1:])
        elif tok in "²³⁴":
            out.append("**" + tok.translate(SUP))
        elif tok.isdigit():
            out.append(tok)
        else:
            p = pint_symbol(tok)
            if p is None:
                raise ValueError(f"unit symbol {tok!r}")
            out.append(p)
    return " ".join(out)


def unit_at(s, i, names):
    """The longest unit starting at s[i] (after a number and a space): (pint text, end)."""
    end, best = i, None
    pos = i
    first = True
    while True:
        m = re.match(UNIT_SYM + POWER, s[pos:])
        if not m:
            break
        sym = re.match(UNIT_SYM, m.group(0)).group(0)
        if pint_symbol(sym) is None or (not first and sym in names):
            break
        pos += m.end()
        best = pos
        first = False
        # `·` or `/` followed by another symbol or a bracketed group of symbols.
        m2 = re.match(r"[·/]", s[pos:])
        if not m2:
            break
        nxt = s[pos + 1:]
        if nxt.startswith("("):
            close = nxt.find(")")
            inner = nxt[1:close]
            syms = re.findall(UNIT_SYM, inner)
            if close > 0 and syms and all(pint_symbol(x) and x not in names for x in syms) \
                    and re.fullmatch(r"(?:" + UNIT_SYM + POWER + r"[·/]?)+", inner):
                best = pos + 1 + close + 1
            break
        pos += 1
    if best is None:
        return None
    return pint_unit(s[i:best]), best


# A name: a letter (any script: σ, ṁ, ℓ), then letters, digits, `_`, `′`, subscript digits.
IDENT = r"[^\W\d_⁰¹²³⁴⁵⁶⁷⁸⁹₀₁₂₃₄₅₆₇₈₉](?:[^\W⁰¹²³⁴⁵⁶⁷⁸⁹]|′)*"


def py_name(n):
    return "v_" + "".join(c if c.isascii() and (c.isalnum() or c == "_") else f"u{ord(c):x}"
                          for c in n.translate(SUB))


FUNCS = {"sin", "cos", "tan", "asin", "acos", "atan", "ln", "log", "exp", "sqrt", "abs",
         "sinh", "cosh", "tanh", "max", "min"}


def translate(expr, names):
    """A MathForge expression in Python, with units as Q(number, unit)."""
    s, out, i = expr.strip(), [], 0
    prev = ""  # kind of the last token: num, name, close, op
    while i < len(s):
        c = s[i]
        m = re.match(r"\d+(?:\.\d+)?(?:[eE][+\-−]?\d+)?", s[i:])
        if m:
            num = m.group(0).replace("−", "-")
            j = i + m.end()
            if prev in ("name", "close", "num"):
                out.append("*")
            if s[j:j + 1] == "[":
                k = s.index("]", j)
                out.append(f"Q({num}, {pint_unit(s[j + 1:k])!r})")
                i, prev = k + 1, "close"
                continue
            if s[j:j + 1] == "°" and not re.match(r"°[CF]", s[j:]):
                out.append(f"Q({num}, 'degree')")
                i, prev = j + 1, "close"
                continue
            if s[j:j + 1] == " ":
                u = unit_at(s, j + 1, names)
                if u:
                    out.append(f"Q({num}, {u[0]!r})")
                    i, prev = u[1], "close"
                    continue
            out.append(num)
            i, prev = j, "num"
            continue
        m = re.match(IDENT, s[i:])
        if m:
            n = m.group(0)
            if prev in ("num", "close", "name"):
                out.append("*")
            if n == "integral" and s[i + m.end():i + m.end() + 1] == "(":
                # integral(body, x, a, b): the body as a function of x.
                j, depth, parts, start = i + m.end() + 1, 1, [], i + m.end() + 1
                while depth:
                    depth += s[j] == "("
                    depth -= s[j] == ")"
                    if (s[j] == "," and depth == 1) or depth == 0:
                        parts.append(s[start:j])
                        start = j + 1
                    j += 1
                body, var, lo, hi = parts
                inner = dict(names)
                inner[var.strip()] = True
                out.append(f"f_integral(lambda {py_name(var.strip())}: {translate(body, inner)}, "
                           f"{translate(lo, names)}, {translate(hi, names)})")
                i, prev = j, "close"
                continue
            if n in FUNCS and s[i + m.end():i + m.end() + 1] == "(":
                out.append("f_" + n)
            elif n in ("π", "pi"):
                out.append("math.pi")
            elif n == "e" and n not in names:
                out.append("math.e")
            elif n in names:
                out.append(py_name(n))
            else:
                raise NameError(n)
            i += m.end()
            prev = "name"
            continue
        if c == "√":
            if prev in ("num", "close", "name"):
                out.append("*")
            out.append("f_sqrt")
            if s[i + 1:i + 2] != "(":
                m = re.match(IDENT + r"|\d+(?:\.\d+)?", s[i + 1:])
                out.append("(" + translate(m.group(0), names) + ")")
                i += 1 + m.end()
                prev = "close"
                continue
            i += 1
            prev = "op"
            continue
        if c in "²³⁴":
            out.append("**" + c.translate(SUP))
        elif c == "^":
            out.append("**")
            # `x^-2`, `x^0.5`: one number as the exponent.
            m = re.match(r"[−-]?\d+(?:\.\d+)?", s[i + 1:])
            if m:
                out.append("(" + m.group(0).replace("−", "-") + ")")
                i += 1 + m.end()
                prev = "close"
                continue
            prev = "op"
            i += 1
            continue
        elif c in "·×*":
            out.append("*")
        elif c in "−-":
            out.append("-")
        elif c in "+/,":
            out.append(c)
        elif c == "(":
            if prev in ("num", "close"):
                out.append("*")
            out.append("(")
        elif c == ")":
            out.append(")")
            prev = "close"
            i += 1
            continue
        elif c == " ":
            i += 1
            continue
        else:
            raise SyntaxError(f"character {c!r} in {expr!r}")
        prev = "op"
        i += 1
    return "".join(out)


def reading(num, unit):
    """A number with a unit; a temperature reading in °C or °F is a point on the absolute scale
    (MathForge: `40 °C + 48 K` is 88 °C, a ratio of readings is a ratio of kelvins)."""
    q = Q(num, unit)
    return q.to("kelvin") if unit in ("degC", "degF") else q


def integral(f, lo, hi):
    """∫ f from lo to hi, with units: SciPy's quad on the numbers."""
    from scipy.integrate import quad

    # A bare 0 is zero in the other limit's unit.
    u = next((x.units for x in (lo, hi) if isinstance(x, Q)), ureg.dimensionless)
    a = lo.to(u).magnitude if isinstance(lo, Q) else lo
    b = hi.to(u).magnitude if isinstance(hi, Q) else hi
    mid = f(Q((a + b) / 2, u))
    fu = mid.units if isinstance(mid, Q) else ureg.dimensionless
    val, _ = quad(lambda t: Q(f(Q(t, u))).to(fu).magnitude, a, b, epsabs=0, epsrel=1e-12)
    return Q(val, fu * u)


def to_rad(x):
    return x.to("radian").magnitude if isinstance(x, Q) else x


def plain(x):
    return x.to("dimensionless").magnitude if isinstance(x, Q) else x


ENV = {
    "Q": reading,
    "f_integral": integral,
    "math": math,
    "f_sin": lambda x: math.sin(to_rad(x)),
    "f_cos": lambda x: math.cos(to_rad(x)),
    "f_tan": lambda x: math.tan(to_rad(x)),
    "f_sinh": lambda x: math.sinh(plain(x)),
    "f_cosh": lambda x: math.cosh(plain(x)),
    "f_tanh": lambda x: math.tanh(plain(x)),
    "f_asin": lambda x: Q(math.asin(plain(x)), "radian"),
    "f_acos": lambda x: Q(math.acos(plain(x)), "radian"),
    "f_atan": lambda x: Q(math.atan(plain(x)), "radian"),
    "f_ln": lambda x: math.log(plain(x)),
    "f_log": lambda x: math.log10(plain(x)),
    "f_exp": lambda x: math.exp(plain(x)),
    "f_sqrt": lambda x: x ** 0.5,
    "f_abs": abs,
    "f_max": max,
    "f_min": min,
}


def top_eq(s):
    """The place of a defining `=` at the top level of `s`, or -1."""
    depth = 0
    for i, c in enumerate(s):
        depth += c in "(["
        depth -= c in ")]"
        if c == "=" and depth == 0 and s[i - 1:i] not in "<>!=" and s[i + 1:i + 2] != "=":
            return i
    return -1


def run_sheet(sheet):
    """Each line's value (1-based), and each name's last value."""
    lines = sheet["text"].strip("\n").split("\n")
    names, env, values = {}, dict(ENV), {}
    # Units each unknown is shown in, for solve blocks.
    shown_units = {}
    for ln in lines:
        m = re.match(r"\s*(" + IDENT + r")\s*==\s*(.*)$", ln)
        if m:
            shown_units[m.group(1)] = m.group(2).strip()
    i = 0
    while i < len(lines):
        ln = lines[i].strip()
        if not ln:
            i += 1
            continue
        if ln.startswith("solve "):
            head = ln[len("solve "):].rstrip(":")
            unknowns = []
            for part in head.split(","):
                n, _, guess = part.partition("≈")
                unknowns.append((n.strip(), guess.strip()))
            eqs = []
            j = i + 1
            while j < len(lines) and lines[j].startswith("  "):
                eqs.append(lines[j].strip())
                j += 1
            local = dict(names)
            for n, _ in unknowns:
                local[n] = True
            units, start = [], []
            for n, guess in unknowns:
                if guess:
                    g = eval(translate(guess, local), env)
                    u = g.units if isinstance(g, Q) else ureg.dimensionless
                    start.append(g.to(u).magnitude if isinstance(g, Q) else g)
                else:
                    u = ureg.Unit(pint_unit(shown_units.get(n, "")))
                    start.append(1.0)
                units.append(u)
            code = []
            for e in eqs:
                k = top_eq(e)
                code.append(compile(f"({translate(e[:k], local)}) - ({translate(e[k + 1:], local)})",
                                    e, "eval"))

            def residual(x):
                e2 = dict(env)
                for (n, _), u, v in zip(unknowns, units, x):
                    e2[py_name(n)] = Q(v, u)
                out = []
                for cd in code:
                    r = eval(cd, e2)
                    out.append(r.to_base_units().magnitude if isinstance(r, Q) else r)
                return out

            sol = fsolve(residual, start, xtol=1e-13)
            for (n, _), u, v in zip(unknowns, units, sol):
                env[py_name(n)] = Q(v, u)
                names[n] = True
            values[i + 1] = None
            i = j
            continue
        show = None
        if "==" in ln:
            ln, show = (p.strip() for p in ln.split("==", 1))
        k = top_eq(ln)
        if k >= 0:
            name, expr = ln[:k].strip(), ln[k + 1:]
        else:
            name, expr = None, ln
        v = eval(translate(expr, names), env)
        if name:
            env[py_name(name)] = v
            names[name] = True
        values[i + 1] = (name, v)
        i += 1
    return values, env


def check(sheet):
    """Rows (what, expected, unit, Pint's value, relative difference or an error)."""
    rows = []
    lines = sheet["text"].strip("\n").split("\n")
    try:
        values, env = run_sheet(sheet)
        err = None
    except Exception as e:  # noqa: BLE001 - reported per sheet
        values, env, err = {}, {}, f"{type(e).__name__}: {e}"
    for ex in sheet["expect"]:
        # A line is named by its text left of `==` (`R_A`, `12 psi`).
        what = ex.get("name") or lines[ex["line"] - 1].split("==")[0].strip()
        if err:
            rows.append((what, ex["value"], ex["unit"], None, err))
            continue
        try:
            if "name" in ex:
                v = env[py_name(ex["name"])]
            else:
                v = values[ex["line"]][1]
            u = pint_unit(ex["unit"])
            got = v.to(u).magnitude if isinstance(v, Q) else Q(v).to(u).magnitude
            want = ex["value"]
            diff = abs(got - want) / max(abs(want), abs(got), 1e-300)
            rows.append((what, want, ex["unit"], got, diff))
        except Exception as e:  # noqa: BLE001
            rows.append((what, ex["value"], ex["unit"], None, f"{type(e).__name__}: {e}"))
    return rows


def main():
    sheets = tomllib.loads(CASES.read_text(encoding="utf-8"))["sheet"]
    exact = close = bad = 0
    report = []
    for s in sheets:
        rows = check(s)
        report.append((s, rows))
        for what, want, unit, got, diff in rows:
            if isinstance(diff, str) or diff > 1e-3:
                bad += 1
                print(f"✗ {s['id']} {what}: expected {want} {unit}, Pint {got} ({diff})")
            elif diff > 1e-7:
                close += 1
                print(f"~ {s['id']} {what}: expected {want} {unit}, Pint {got:.10g} "
                      f"(differs by {diff:.1e})")
            else:
                exact += 1
    total = exact + close + bad
    print(f"\n{total} results: {exact} agree to 1e-7, {close} to the 4 digits shown, {bad} differ")
    if "--signoff" in sys.argv:
        write_signoff(report)
    return 1 if bad else 0


def fmt(x):
    return "—" if x is None else f"{x:.7g}"


def signed(path):
    """The sign-offs already in the sheet, by (ID, result), so regenerating keeps them."""
    keep, sid = {}, None
    if not path.exists():
        return keep
    for row in path.read_text(encoding="utf-8").splitlines():
        cells = [c.strip() for c in row.strip().strip("|").split("|")]
        if not row.startswith("| ") or len(cells) != 8 or cells[0] == "ID":
            continue
        sid = cells[0] or sid
        if cells[7]:
            keep[(sid, cells[3])] = cells[7]
    return keep


def write_signoff(report, path=None):
    path = path or SIGNOFF
    keep = signed(path)
    out = [
        "# Reference worksheets: sign-off sheet",
        "",
        "Generated by `docs/plans/cross-check-pint.py --signoff`; do not edit the tables by hand",
        "except the last column. BLUEPRINT §3.2 item 4: each of the 200 worked problems has its",
        "answers checked in two independent tools, and a domain specialist signs each off.",
        "",
        "- **Tool 1:** plain SI arithmetic from the textbook formula (`docs/plans/reference-values.py`).",
        "- **Tool 2:** the sheet's own text evaluated with Pint, which does every unit conversion",
        "  (`docs/plans/cross-check-pint.py`).",
        "- **MathForge:** the conformance runner checks the engine's result against Tool 1 to the 4",
        "  digits shown (`cargo test -p lemma-conformance`).",
        "",
        "To sign off a problem, check that the formula in *Reference* is the right one for the",
        "*Problem* (assumptions, sign conventions, units), that the inputs in the case file are",
        "sensible, and put your initials and the date in the last column.",
        "",
    ]
    domain = None
    for s, rows in report:
        if s["domain"] != domain:
            domain = s["domain"]
            out += ["", f"## {domain[:1].upper()}{domain[1:]}", "",
                    "| ID | Problem | Reference | Result | Tool 1 | Tool 2 (Pint) | Agree | Signed off |",
                    "|---|---|---|---|---|---|---|---|"]
        for k, (what, want, unit, got, diff) in enumerate(rows):
            agree = "no" if isinstance(diff, str) or diff > 1e-3 else (
                "yes" if diff <= 1e-7 else f"4 digits ({diff:.0e})")
            first = k == 0
            result = (f"{what} [{unit}]" if unit else what).replace("|", "\\|")
            out.append("| " + " | ".join([
                s["id"] if first else "",
                s["title"].replace("|", "\\|") if first else "",
                f"`{s['reference']}`".replace("|", "\\|") if first else "",
                result,
                fmt(want),
                fmt(got),
                agree,
                keep.get((s["id"], result), ""),
            ]) + " |")
    path.write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {path}")


if __name__ == "__main__":
    sys.exit(main())
