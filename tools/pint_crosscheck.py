"""Cross-check MathForge's unit database against Pint (spike S3).

Usage:
    cargo run -q -p lemma-units --example dump_units > units.jsonl
    python tools/pint_crosscheck.py units.jsonl > report.md

Requires `pip install pint`. Compares each unit's SI scale (and offset for affine units) with
Pint's definition; prints a Markdown report. Exit code 1 if any unexplained mismatch remains.
"""

import json
import sys
from fractions import Fraction

import pint

# MathForge symbol -> Pint expression. None = no Pint equivalent (reported, not a failure).
PINT_NAMES = {
    "m": "meter", "g": "gram", "s": "second", "A": "ampere", "K": "kelvin", "mol": "mole",
    "cd": "candela", "rad": "radian", "sr": "steradian", "Hz": "hertz", "N": "newton",
    "Pa": "pascal", "J": "joule", "W": "watt", "C": "coulomb", "V": "volt", "F": "farad",
    "Ω": "ohm", "S": "siemens", "Wb": "weber", "T": "tesla", "H": "henry", "lm": "lumen",
    "lx": "lux", "Bq": "becquerel", "Gy": "gray", "Sv": "sievert", "kat": "katal",
    "°C": "degree_Celsius", "min": "minute", "h": "hour", "d": "day", "deg": "degree",
    "ha": "hectare", "L": "liter", "t": "metric_ton", "eV": "electron_volt", "bar": "bar",
    "Wh": "watt_hour", "rev": "revolution", "rpm": "revolutions_per_minute", "in": "inch",
    # Pint's `mil` is the angular (NATO) mil; the length mil (0.001 in, NIST SP 811) is `thou`.
    "ft": "foot", "yd": "yard", "mi": "mile", "mil": "thou", "nmi": "nautical_mile",
    "ftUS": "survey_foot", "Å": "angstrom", "acre": "acre", "galUS": "gallon",
    "galUK": "imperial_gallon", "lb": "pound", "oz": "ounce", "tonUS": "short_ton",
    "tonUK": "long_ton", "lbf": "pound_force", "kgf": "kilogram_force", "kip": "kip",
    "dyn": "dyne", "slug": "slug", "psi": "psi", "ksi": "ksi", "psig": "psi", "barg": "bar",
    "atm": "atmosphere", "Torr": "torr", "mmHg": "millimeter_Hg", "inHg": "inch_Hg",
    "cal_IT": "international_calorie", "cal_th": "thermochemical_calorie",
    "BTU_IT": "international_british_thermal_unit",
    "BTU_th": "thermochemical_british_thermal_unit", "erg": "erg",
    "hp_mech": "horsepower", "hp_metric": "metric_horsepower",
    "hp_e": "electrical_horsepower", "°F": "degree_Fahrenheit", "°R": "degree_Rankine",
    "mph": "mile_per_hour", "kn": "knot", "P": "poise",
}

# Known, reviewed differences (definition choices, not bugs).
EXPLAINED = {}

DIMS = ["[length]", "[mass]", "[time]", "[current]", "[temperature]", "[substance]",
        "[luminosity]"]
REL_TOL = 1e-12


def main(path):
    ureg = pint.UnitRegistry()
    rows, failures, missing = [], 0, []
    with open(path, encoding="utf-8") as f:
        units = [json.loads(line) for line in f if line.strip()]
    for u in units:
        sym = u["symbol"]
        name = PINT_NAMES.get(sym)
        if name is None:
            missing.append(sym)
            continue
        try:
            pu = ureg.Unit(name)
        except Exception as e:  # noqa: BLE001 - report any Pint lookup failure
            missing.append(f"{sym} (Pint: {e.__class__.__name__})")
            continue
        # Dimension check (angle is dimensionless in Pint; ours tracks it separately).
        ours = [float(Fraction(d)) for d in u["dim"]]
        pint_dims = pu.dimensionality
        dim_ok = all(abs(pint_dims.get(k, 0) - ours[i]) < 1e-12 for i, k in enumerate(DIMS))
        # Scale (and offset for affine units).
        if u["shift"] not in (None, "gauge"):
            zero_k = ureg.Quantity(0, name).to("kelvin").magnitude
            one_k = ureg.Quantity(1, name).to("kelvin").magnitude
            pint_scale, pint_shift = one_k - zero_k, zero_k
        else:
            pint_scale = ureg.Quantity(1, name).to_base_units().magnitude
            pint_shift = None
        scale = u["scale"]
        rel = abs(scale - pint_scale) / abs(pint_scale) if pint_scale else abs(scale)
        shift_ok = True
        if pint_shift is not None:
            shift_ok = abs(u["shift"] - pint_shift) <= REL_TOL * max(1.0, abs(pint_shift))
        ok = dim_ok and rel <= REL_TOL and shift_ok
        status = "ok" if ok else EXPLAINED.get(sym, "**MISMATCH**")
        if not ok and sym not in EXPLAINED:
            failures += 1
        if not ok:
            rows.append(f"| `{sym}` | {name} | {scale:.15g} | {pint_scale:.15g} | {rel:.2e} | "
                        f"{'yes' if dim_ok else '**no**'} | {status} |")
    print(f"# Pint cross-check\n\nPint {pint.__version__}; {len(units)} MathForge units; "
          f"relative tolerance {REL_TOL:g}.\n")
    print(f"- Compared: {len(units) - len(missing)}\n- Mismatches: {len(rows)} "
          f"({failures} unexplained)\n- Not compared: {len(missing)}\n")
    if rows:
        print("| MathForge | Pint | MathForge SI scale | Pint SI scale | rel. diff | dim ok | status |")
        print("|-------|------|----------------|---------------|-----------|--------|--------|")
        print("\n".join(rows))
    if missing:
        print("\nNot compared: " + ", ".join(f"`{m}`" for m in missing))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
