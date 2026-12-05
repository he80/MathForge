//! Unit systems and result display (SPEC-001 §6.7, §7.7).

use crate::Diag;
use crate::db::{Unit, UnitContext, db};
use crate::dim::{BaseDim, Dim};
use crate::format::{Decimal, superscript, to_decimal};
use crate::number::Number;
use crate::quantity::Quantity;
use num_traits::Zero;

/// Common units to offer for a result of dimension `dim` (the result's unit menu).
/// Every entry resolves in the built-in database. Empty for dimensions without a list.
pub fn suggest_units(dim: &Dim) -> &'static [&'static str] {
    const LISTS: &[([i8; 8], &[&str])] = &[
        (
            [1, 0, 0, 0, 0, 0, 0, 0],
            &["mm", "cm", "m", "km", "μm", "in", "ft", "yd", "mi"],
        ),
        (
            [0, 1, 0, 0, 0, 0, 0, 0],
            &["g", "kg", "t", "lb", "oz", "tonUS"],
        ),
        ([0, 0, 1, 0, 0, 0, 0, 0], &["ms", "s", "min", "h", "d"]),
        ([0, 0, 0, 1, 0, 0, 0, 0], &["mA", "A", "kA"]),
        ([0, 0, 0, 0, 1, 0, 0, 0], &["K", "°C", "°F", "°R"]),
        ([0, 0, 0, 0, 0, 0, 0, 1], &["rad", "deg", "rev"]),
        (
            [2, 0, 0, 0, 0, 0, 0, 0],
            &["mm²", "cm²", "m²", "ha", "km²", "in²", "ft²", "acre"],
        ),
        (
            [3, 0, 0, 0, 0, 0, 0, 0],
            &[
                "mm³", "cm³", "L", "mL", "m³", "in³", "ft³", "galUS", "galUK",
            ],
        ),
        (
            [1, 0, -1, 0, 0, 0, 0, 0],
            &["m/s", "km/h", "mm/s", "mph", "ft/s", "kn"],
        ),
        ([1, 0, -2, 0, 0, 0, 0, 0], &["m/s²", "mm/s²", "ft/s²"]),
        ([0, 0, -1, 0, 0, 0, 0, 0], &["Hz", "kHz", "MHz", "1/min"]),
        ([0, 0, -1, 0, 0, 0, 0, 1], &["rad/s", "rpm", "deg/s"]),
        (
            [1, 1, -2, 0, 0, 0, 0, 0],
            &["N", "kN", "MN", "lbf", "kip", "kgf"],
        ),
        (
            [-1, 1, -2, 0, 0, 0, 0, 0],
            &[
                "Pa", "kPa", "MPa", "GPa", "N/mm²", "bar", "psi", "ksi", "atm",
            ],
        ),
        (
            [2, 1, -2, 0, 0, 0, 0, 0],
            &[
                "J", "kJ", "MJ", "N·m", "kN·m", "N·mm", "Wh", "kWh", "ft·lbf", "BTU_IT", "cal_th",
                "eV",
            ],
        ),
        (
            [2, 1, -3, 0, 0, 0, 0, 0],
            &["W", "kW", "MW", "hp_mech", "BTU_IT/h"],
        ),
        (
            [-3, 1, 0, 0, 0, 0, 0, 0],
            &["kg/m³", "g/cm³", "t/m³", "lb/ft³"],
        ),
        ([-1, 1, -1, 0, 0, 0, 0, 0], &["Pa·s", "mPa·s", "P", "cP"]),
        ([0, 0, 1, 1, 0, 0, 0, 0], &["C", "mA·h", "A·h"]),
        ([2, 1, -3, -1, 0, 0, 0, 0], &["mV", "V", "kV"]),
        ([2, 1, -3, -2, 0, 0, 0, 0], &["mΩ", "Ω", "kΩ", "MΩ"]),
        ([0, 0, 0, 0, 0, 0, 0, 0], &["%"]),
    ];
    LISTS
        .iter()
        .find(|(d, _)| Dim::from_ints(*d) == *dim)
        .map_or(&[], |(_, units)| units)
}

/// A notebook unit system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// SI with engineering prefixes.
    Si,
    /// SI with millimetres and MPa (structural / mechanical).
    SiMm,
    /// US customary.
    Us,
}

impl System {
    /// Parses `SI`, `SI-mm` or `US`.
    pub fn parse(s: &str) -> Option<System> {
        Some(match s {
            "SI" => System::Si,
            "SI-mm" => System::SiMm,
            "US" => System::Us,
            _ => return None,
        })
    }
}

/// Display settings (§7.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayOptions {
    /// Significant figures for rounded results.
    pub sig_figs: u32,
    /// Exact results terminating within this many digits are shown in full.
    pub exact_digits: u32,
}

impl Default for DisplayOptions {
    fn default() -> Self {
        DisplayOptions {
            sig_figs: 4,
            exact_digits: 10,
        }
    }
}

struct Pref {
    dim: [i8; 8],
    unit: &'static str,
    label: &'static str,
    auto_prefix: bool,
}

const fn p(dim: [i8; 8], unit: &'static str, auto_prefix: bool) -> Pref {
    Pref {
        dim,
        unit,
        label: unit,
        auto_prefix,
    }
}

const fn labelled(dim: [i8; 8], unit: &'static str, label: &'static str) -> Pref {
    Pref {
        dim,
        unit,
        label,
        auto_prefix: false,
    }
}

const ENERGY: [i8; 8] = [2, 1, -2, 0, 0, 0, 0, 0];
const TEMPERATURE: [i8; 8] = [0, 0, 0, 0, 1, 0, 0, 0];

// Dimension order: [L, M, T, I, Θ, N, J, A].
static SI: &[Pref] = &[
    p([1, 0, 0, 0, 0, 0, 0, 0], "m", true),
    p([0, 1, 0, 0, 0, 0, 0, 0], "kg", false),
    p([0, 0, 1, 0, 0, 0, 0, 0], "s", false),
    p([0, 0, 0, 1, 0, 0, 0, 0], "A", true),
    p([0, 0, 0, 0, 0, 1, 0, 0], "mol", true),
    p([0, 0, 0, 0, 0, 0, 1, 0], "cd", false),
    p([0, 0, 0, 0, 0, 0, 0, 1], "rad", false),
    p([0, 0, -1, 0, 0, 0, 0, 0], "Hz", true),
    p([1, 1, -2, 0, 0, 0, 0, 0], "N", true),
    p([-1, 1, -2, 0, 0, 0, 0, 0], "Pa", true),
    p(ENERGY, "N·m", false),
    p([2, 1, -3, 0, 0, 0, 0, 0], "W", true),
    p([0, 0, 1, 1, 0, 0, 0, 0], "C", true),
    p([2, 1, -3, -1, 0, 0, 0, 0], "V", true),
    p([2, 1, -3, -2, 0, 0, 0, 0], "Ω", true),
    p([-2, -1, 4, 2, 0, 0, 0, 0], "F", true),
    p([2, 1, -2, -2, 0, 0, 0, 0], "H", true),
    p([2, 1, -2, -1, 0, 0, 0, 0], "Wb", true),
    p([0, 1, -2, -1, 0, 0, 0, 0], "T", true),
    p([-2, -1, 3, 2, 0, 0, 0, 0], "S", true),
    p([2, 0, 0, 0, 0, 0, 0, 0], "m²", false),
    p([3, 0, 0, 0, 0, 0, 0, 0], "m³", false),
    p([1, 0, -1, 0, 0, 0, 0, 0], "m/s", false),
    p([1, 0, -2, 0, 0, 0, 0, 0], "m/s²", false),
    p([-3, 1, 0, 0, 0, 0, 0, 0], "kg/m³", false),
    p([-1, 1, -1, 0, 0, 0, 0, 0], "Pa·s", false),
    p([0, 0, -1, 0, 0, 0, 0, 1], "rad/s", false),
];

static SI_MM: &[Pref] = &[
    p([1, 0, 0, 0, 0, 0, 0, 0], "mm", false),
    p([2, 0, 0, 0, 0, 0, 0, 0], "mm²", false),
    p([3, 0, 0, 0, 0, 0, 0, 0], "mm³", false),
    p([-1, 1, -2, 0, 0, 0, 0, 0], "MPa", false),
    p(ENERGY, "N·mm", false),
];

static US: &[Pref] = &[
    p([1, 0, 0, 0, 0, 0, 0, 0], "ft", false),
    p([0, 1, 0, 0, 0, 0, 0, 0], "lb", false),
    p([2, 0, 0, 0, 0, 0, 0, 0], "ft²", false),
    p([3, 0, 0, 0, 0, 0, 0, 0], "ft³", false),
    p([1, 0, -1, 0, 0, 0, 0, 0], "ft/s", false),
    p([1, 0, -2, 0, 0, 0, 0, 0], "ft/s²", false),
    p([1, 1, -2, 0, 0, 0, 0, 0], "lbf", false),
    p([-1, 1, -2, 0, 0, 0, 0, 0], "psi", false),
    p(ENERGY, "ft·lbf", false),
    labelled([2, 1, -3, 0, 0, 0, 0, 0], "hp_mech", "hp"),
    p([-3, 1, 0, 0, 0, 0, 0, 0], "lb/ft³", false),
];

/// US units by size, smallest first (lengths, areas, volumes, second moments of area, forces,
/// stresses, moments).
static US_LADDERS: &[([i8; 8], &[&str])] = &[
    ([1, 0, 0, 0, 0, 0, 0, 0], &["in", "ft"]),
    ([2, 0, 0, 0, 0, 0, 0, 0], &["in²", "ft²"]),
    ([3, 0, 0, 0, 0, 0, 0, 0], &["in³", "ft³"]),
    ([4, 0, 0, 0, 0, 0, 0, 0], &["in⁴", "ft⁴"]),
    ([1, 1, -2, 0, 0, 0, 0, 0], &["lbf", "kip"]),
    ([-1, 1, -2, 0, 0, 0, 0, 0], &["psi", "ksi"]),
    (ENERGY, &["in·lbf", "ft·lbf", "kip·ft"]),
];

fn energy_pref(system: System) -> Pref {
    match system {
        System::Us => labelled(ENERGY, "BTU_IT", "BTU"),
        System::Si | System::SiMm => p(ENERGY, "J", true),
    }
}

fn prefix_symbol(exp: i64) -> &'static str {
    match exp {
        15 => "P",
        12 => "T",
        9 => "G",
        6 => "M",
        3 => "k",
        -3 => "m",
        -6 => "μ",
        -9 => "n",
        -12 => "p",
        -15 => "f",
        _ => "",
    }
}

/// Base-unit label for a dimension with no preferred unit (`kg·m/s³`, `1/(m·s)`).
pub fn composite_label(dim: &Dim) -> String {
    const ORDER: [(BaseDim, &str); 8] = [
        (BaseDim::Mass, "kg"),
        (BaseDim::Length, "m"),
        (BaseDim::Time, "s"),
        (BaseDim::Current, "A"),
        (BaseDim::Temperature, "K"),
        (BaseDim::Amount, "mol"),
        (BaseDim::Luminous, "cd"),
        (BaseDim::Angle, "rad"),
    ];
    let power = |sym: &str, num: i8, den: u8| match (num, den) {
        (1, 1) => sym.to_string(),
        (n, 1) => format!("{sym}{}", superscript(i64::from(n))),
        (n, d) => format!("{sym}^({n}/{d})"),
    };
    let (mut top, mut bottom) = (Vec::new(), Vec::new());
    for (b, sym) in ORDER {
        let e = dim.exp(b);
        if e.num() > 0 {
            top.push(power(sym, e.num(), e.den()));
        } else if e.num() < 0 {
            bottom.push(power(sym, -e.num(), e.den()));
        }
    }
    let top = if top.is_empty() {
        "1".to_string()
    } else {
        top.join("·")
    };
    match bottom.len() {
        0 => top,
        1 => format!("{top}/{}", bottom[0]),
        _ => format!("{top}/({})", bottom.join("·")),
    }
}

fn decimal(x: &Number, opts: DisplayOptions) -> Result<Decimal, Diag> {
    to_decimal(x, opts.sig_figs, opts.exact_digits)
        .ok_or_else(|| Diag::new("E-DOMAIN", "result is not a finite number"))
}

fn render(
    x: &Number,
    label: &str,
    auto_prefix: bool,
    opts: DisplayOptions,
) -> Result<String, Diag> {
    let mut dec = decimal(x, opts)?;
    let mut label = label.to_string();
    if auto_prefix && !dec.digits.is_zero() {
        let exp = (dec.magnitude().div_euclid(3) * 3).clamp(-15, 15);
        dec = dec.shifted(exp);
        label = format!("{}{label}", prefix_symbol(exp));
    }
    let approx = if dec.rounded { "≈ " } else { "" };
    let num = notation(&dec);
    // A plane angle in degrees is written against the number (`30°`, ISO 80000-3); `20 °C`
    // keeps its space.
    Ok(if label.is_empty() || label == "°" {
        format!("{approx}{num}{label}")
    } else {
        format!("{approx}{num} {label}")
    })
}

/// Plain or scientific notation (§7.7): scientific below 0.001, and from 10⁶ up when plain
/// notation would pad with zeros (`8.33×10⁶`); exact integers like `299792458` stay as typed.
fn notation(dec: &Decimal) -> String {
    let m = dec.magnitude();
    if !dec.digits.is_zero() && (m < -3 || (m >= 6 && dec.exp > 0)) {
        dec.scientific()
    } else {
        dec.plain()
    }
}

fn known_unit(text: &str) -> Unit {
    db().parse(text, &UnitContext::default(), &mut Vec::new())
        .unwrap_or_else(|d| panic!("display unit `{text}` must resolve: {d}"))
}

/// Formats a quantity for display (§6.7).
///
/// With `result_unit`, converts to it (dimension must match, ignoring angle). Otherwise picks the
/// notebook system's preferred unit for the dimension, falling back to SI, then to base units.
pub fn format_quantity(
    q: &Quantity,
    result_unit: Option<&Unit>,
    system: System,
    opts: DisplayOptions,
    diags: &mut Vec<Diag>,
) -> Result<String, Diag> {
    let to = |u: &Unit| -> Result<(Number, bool), Diag> {
        let div = |v: &Number| {
            v.divide(&u.scale)
                .ok_or_else(|| Diag::new("E-DOMAIN", "unit has zero scale"))
        };
        match &u.shift {
            Some(shift) if q.point => Ok((div(&q.value.minus(shift))?, false)),
            Some(_) => Ok((div(&q.value)?, true)),
            None => Ok((div(&q.value)?, false)),
        }
    };
    if let Some(u) = result_unit {
        if !q.dim.compatible(&u.dim) {
            return Err(Diag::new(
                "E-RESULT-UNIT-MISMATCH",
                format!(
                    "the result is {}, but `{}` is {}",
                    q.dim.describe(),
                    u.text,
                    u.dim.describe()
                ),
            ));
        }
        // A frequency (Hz ↔ rad/s, rpm ↔ 1/s): apart from angle, exactly 1/time. Not a time
        // (`4/(ζ·ω_n)` in s/rad is a settling time in s) and not an energy from rpm (`I·n²/2`).
        let angle = BaseDim::Angle;
        let frequency = BaseDim::ALL
            .iter()
            .all(|&b| b == angle || q.dim.exp(b).num() == if b == BaseDim::Time { -1 } else { 0 });
        if q.dim.exp(angle) != u.dim.exp(angle) && frequency {
            diags.push(Diag::new(
                "W-ANGLE-HZ",
                "converting between Hz and rad/s applies no factor of 2π",
            ));
        }
        let (x, delta) = to(u)?;
        let label = if delta {
            format!("Δ{}", u.text)
        } else {
            u.text.clone()
        };
        return render(&x, &label, false, opts);
    }
    if q.dim == Dim::DIMENSIONLESS {
        let dec = decimal(&q.value, opts)?;
        return Ok(format!(
            "{}{}",
            if dec.rounded { "≈ " } else { "" },
            notation(&dec)
        ));
    }
    if q.dim == Dim::from_ints(TEMPERATURE) {
        if system == System::Us {
            let (x, delta) = to(&known_unit("°F"))?;
            return render(&x, if delta { "Δ°F" } else { "°F" }, false, opts);
        }
        return render(&q.value, "K", false, opts);
    }
    let table = match system {
        System::Si => SI,
        System::SiMm => SI_MM,
        System::Us => US,
    };
    let energy = (q.dim == Dim::from_ints(ENERGY) && q.kind.as_deref() == Some("energy"))
        .then(|| energy_pref(system));
    // US customary has no prefixes: the unit follows the size, as engineers write it (1.231 in,
    // not 0.1026 ft; 7.252 ksi, not 7252 psi): the largest unit in which the value is at least 1.
    if let (System::Us, None) = (system, &energy) {
        if let Some((_, ladder)) = US_LADDERS.iter().find(|(d, _)| Dim::from_ints(*d) == q.dim) {
            let mut pick = ladder[0];
            for u in *ladder {
                if to(&known_unit(u))?.0.to_f64().abs() >= 1.0 {
                    pick = u;
                }
            }
            let (x, _) = to(&known_unit(pick))?;
            return render(&x, pick, false, opts);
        }
    }
    let pref = energy.as_ref().or_else(|| {
        table
            .iter()
            .chain(SI)
            .find(|p| Dim::from_ints(p.dim) == q.dim)
    });
    match pref {
        Some(p) => {
            let (x, _) = to(&known_unit(p.unit))?;
            render(&x, p.label, p.auto_prefix, opts)
        }
        None => render(&q.value, &composite_label(&q.dim), false, opts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(x: &str, unit: &str) -> Quantity {
        Quantity::of(&Number::parse(x).unwrap(), &known_unit(unit))
    }

    fn show(q: &Quantity, unit: Option<&str>, system: System) -> String {
        let u = unit.map(known_unit);
        format_quantity(
            q,
            u.as_ref(),
            system,
            DisplayOptions::default(),
            &mut Vec::new(),
        )
        .unwrap()
    }

    #[test]
    fn us_units_follow_the_size() {
        let us = |x: &str, unit: &str| show(&q(x, unit), None, System::Us);
        assert_eq!(us("31.26", "mm"), "≈ 1.231 in");
        assert_eq!(us("2.5", "m"), "≈ 8.202 ft");
        assert_eq!(us("50", "MPa"), "≈ 7.252 ksi");
        assert_eq!(us("100", "kPa"), "≈ 14.5 psi");
        assert_eq!(us("25", "kN·m"), "≈ 18.44 kip·ft");
        assert_eq!(us("0.5", "N·m"), "≈ 4.425 in·lbf");
        assert_eq!(us("10", "kN"), "≈ 2.248 kip");
        assert_eq!(us("100", "N"), "≈ 22.48 lbf");
        assert_eq!(us("8.33e6", "mm^4"), "≈ 20.01 in⁴");
        assert_eq!(us("0", "m"), "0 in");
    }

    #[test]
    fn auto_prefix_and_preferred_units() {
        assert_eq!(show(&q("50000000", "Pa"), None, System::Si), "50 MPa");
        assert_eq!(show(&q("12.5", "kN"), None, System::Si), "12.5 kN");
        assert_eq!(show(&q("0.0254", "m"), None, System::Si), "25.4 mm");
        assert_eq!(show(&q("9", "m²"), None, System::Si), "9 m²");
        assert_eq!(show(&q("98.0665", "N"), None, System::Si), "98.0665 N");
        assert_eq!(show(&q("50", "MPa"), None, System::SiMm), "50 MPa");
        assert_eq!(show(&q("1", "kWh"), None, System::Si), "3.6 MJ");
        assert_eq!(show(&q("1", "N·m"), None, System::Si), "1 N·m");
    }

    #[test]
    fn explicit_result_units() {
        assert_eq!(show(&q("1", "in"), Some("mm"), System::Si), "25.4 mm");
        assert_eq!(show(&q("1", "lbf"), Some("N"), System::Si), "≈ 4.448 N");
        assert_eq!(show(&q("20", "°C"), Some("K"), System::Si), "293.15 K");
        assert_eq!(show(&q("68", "°F"), Some("°C"), System::Si), "20 °C");
        assert_eq!(
            show(&q("10", "psig"), Some("kPa"), System::Si),
            "≈ 170.3 kPa"
        );
        let delta = q("30", "°C").minus(&q("20", "°C")).unwrap();
        assert_eq!(show(&delta, Some("°C"), System::Si), "10 Δ°C");
        assert_eq!(show(&delta, Some("K"), System::Si), "10 K");
    }

    #[test]
    fn mismatch_and_angle_warnings() {
        let err = format_quantity(
            &q("1", "m"),
            Some(&known_unit("s")),
            System::Si,
            DisplayOptions::default(),
            &mut Vec::new(),
        )
        .unwrap_err();
        assert_eq!(err.code, "E-RESULT-UNIT-MISMATCH");
        let mut diags = Vec::new();
        let s = format_quantity(
            &q("1", "Hz"),
            Some(&known_unit("rad/s")),
            System::Si,
            DisplayOptions::default(),
            &mut diags,
        )
        .unwrap();
        assert_eq!(s, "1 rad/s");
        assert_eq!(diags[0].code, "W-ANGLE-HZ");
        // A time in s/rad (a settling time 4/(ζ·ω_n)) is not a frequency: no warning.
        let mut diags = Vec::new();
        let s = format_quantity(
            &q("2", "s/rad"),
            Some(&known_unit("s")),
            System::Si,
            DisplayOptions::default(),
            &mut diags,
        )
        .unwrap();
        assert_eq!(s, "2 s");
        assert!(diags.is_empty(), "{diags:?}");
    }

    #[test]
    fn temperatures_in_each_system() {
        assert_eq!(show(&q("20", "°C"), None, System::Si), "293.15 K");
        assert_eq!(show(&q("20", "°C"), None, System::Us), "68 °F");
        let delta = q("30", "°C").minus(&q("20", "°C")).unwrap();
        assert_eq!(show(&delta, None, System::Us), "18 Δ°F");
    }

    #[test]
    fn composite_and_dimensionless() {
        let jerk = Dim::from_ints([1, 0, -3, 0, 0, 0, 0, 0]);
        assert_eq!(composite_label(&jerk), "m/s³");
        assert_eq!(
            composite_label(&Dim::from_ints([-1, 0, -1, 0, 0, 0, 0, 0])),
            "1/(m·s)"
        );
        let n = Quantity::number(Number::int(2_000_000));
        assert_eq!(show(&n, None, System::Si), "2×10⁶");
        assert_eq!(
            show(&Quantity::number(Number::int(2000)), None, System::Si),
            "2000"
        );
    }
}

#[cfg(test)]
mod suggest_tests {
    use super::*;

    /// Every suggested unit must resolve and match the dimension it is offered for.
    #[test]
    fn suggestions_resolve_to_their_dimension() {
        let probe = |dims: [i8; 8]| {
            let d = Dim::from_ints(dims);
            for u in suggest_units(&d) {
                if *u == "%" {
                    continue;
                }
                let unit = db()
                    .parse(u, &UnitContext::default(), &mut Vec::new())
                    .unwrap_or_else(|e| panic!("{u}: {e}"));
                assert!(unit.dim.compatible(&d), "{u} has {} not {d}", unit.dim);
            }
        };
        for dims in [
            [1, 0, 0, 0, 0, 0, 0, 0],
            [0, 1, 0, 0, 0, 0, 0, 0],
            [0, 0, 1, 0, 0, 0, 0, 0],
            [0, 0, 0, 1, 0, 0, 0, 0],
            [0, 0, 0, 0, 1, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 1],
            [2, 0, 0, 0, 0, 0, 0, 0],
            [3, 0, 0, 0, 0, 0, 0, 0],
            [1, 0, -1, 0, 0, 0, 0, 0],
            [1, 0, -2, 0, 0, 0, 0, 0],
            [0, 0, -1, 0, 0, 0, 0, 0],
            [0, 0, -1, 0, 0, 0, 0, 1],
            [1, 1, -2, 0, 0, 0, 0, 0],
            [-1, 1, -2, 0, 0, 0, 0, 0],
            [2, 1, -2, 0, 0, 0, 0, 0],
            [2, 1, -3, 0, 0, 0, 0, 0],
            [-3, 1, 0, 0, 0, 0, 0, 0],
            [-1, 1, -1, 0, 0, 0, 0, 0],
            [0, 0, 1, 1, 0, 0, 0, 0],
            [2, 1, -3, -1, 0, 0, 0, 0],
            [2, 1, -3, -2, 0, 0, 0, 0],
        ] {
            probe(dims);
        }
    }
}

#[cfg(test)]
mod notation_tests {
    use super::*;

    fn show(x: &str, unit: &str, result: Option<&str>) -> String {
        let q = Quantity::of(&Number::parse(x).unwrap(), &known_unit(unit));
        let u = result.map(known_unit);
        format_quantity(
            &q,
            u.as_ref(),
            System::Si,
            DisplayOptions::default(),
            &mut Vec::new(),
        )
        .unwrap()
    }

    #[test]
    fn scientific_for_tiny_and_padded_values() {
        assert_eq!(
            show("9.1093837139e-31", "kg", Some("kg")),
            "≈ 9.109×10⁻³¹ kg"
        );
        assert_eq!(show("8.1871e-14", "J", Some("J")), "8.1871×10⁻¹⁴ J");
        assert_eq!(show("8.33e6", "mm^4", Some("mm^4")), "8.33×10⁶ mm⁴");
        assert_eq!(show("299792458", "m/s", Some("m/s")), "299792458 m/s");
        assert_eq!(show("0.0254", "m", Some("m")), "0.0254 m");
    }
}
