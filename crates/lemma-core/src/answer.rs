//! Answer boxes (SPEC-011 §8.2, §8.4): the canonical forms of a value answer. A teacher's answer
//! and a student's are both reduced to the quantity's value in coherent SI, rounded to the
//! answer's significant figures, with its dimension: `125e-1|1,1,-2,0,0,0,0,0` for 12.5 kN at
//! 3 s.f. The app stores only salted slow-hash commitments of these strings, so the answer is
//! not readable from the file. A student's value is probed rounded down, to nearest and up, so a
//! value near a rounding boundary is not marked wrong.
//!
//! An expression answer is a function the student defines (`f(x) = x² + 2x + 1`): its canonical
//! form is its values at fixed sample points, so any equivalent way of writing it gives the same
//! form (`(x + 1)²`), and units count (`w(x)` with x in metres).

use crate::ast::Expr;
use crate::eval::{Scope, Settings, scope_after};
use lemma_units::Quantity;

/// A quantity's canonical forms at some significant figures.
#[derive(Clone, Debug, PartialEq)]
pub struct Probe {
    /// Rounded to nearest, down and up (the same when the value is exact at that precision).
    pub nearest: String,
    /// Rounded down (toward −∞).
    pub down: String,
    /// Rounded up (toward +∞).
    pub up: String,
    /// "a force", for messages.
    pub quantity: String,
    /// The dimension's exponents (`1,1,-2,0,0,0,0,0`; `1/2` for a fractional one).
    pub dim: String,
}

/// The canonical forms of `name` as defined at the end of `source` (the page's calculations up to
/// and including the answer box), at `sig` significant figures.
pub fn probe(source: &str, settings: &Settings, name: &str, sig: u32) -> Result<Probe, String> {
    let scope = page_scope(source, settings);
    let q = scope
        .quantity(name)
        .ok_or_else(|| format!("{name} has no value yet: define it in this box"))?;
    let v = q.value.to_f64();
    if !v.is_finite() {
        return Err(format!("{name} is not a finite number"));
    }
    let dim = dim_text(q);
    let sig = sig.clamp(1, 12) as i32;
    Ok(Probe {
        nearest: form(v, sig, &dim, f64::round),
        down: form(v, sig, &dim, f64::floor),
        up: form(v, sig, &dim, f64::ceil),
        quantity: q.dim.describe(),
        dim,
    })
}

/// The scope at the end of `source`, its lines read as the engine reads them (`F = 12.5 kN`
/// defines F).
fn page_scope(source: &str, settings: &Settings) -> Scope {
    let rewritten: Vec<String> = crate::sheet::evaluate_sheet(source, settings)
        .into_iter()
        .map(|l| l.rewritten)
        .collect();
    scope_after(&rewritten, settings)
}

/// A dimension's exponents: `1,1,-2,0,0,0,0,0`, `1/2` for a fractional one.
fn dim_text(q: &Quantity) -> String {
    q.dim
        .exps()
        .iter()
        .map(|e| {
            if e.den() == 1 {
                e.num().to_string()
            } else {
                format!("{}/{}", e.num(), e.den())
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// `v` (coherent SI) as `<mantissa>e<exponent>|<dim>`, the mantissa holding `sig` digits.
fn form(v: f64, sig: i32, dim: &str, round: fn(f64) -> f64) -> String {
    if v == 0.0 {
        return format!("0|{dim}");
    }
    // v ≈ m · 10^e with m holding `sig` digits.
    let mut e = v.abs().log10().floor() as i32 - (sig - 1);
    let scaled = |e: i32| {
        if e >= 0 {
            v / 10f64.powi(e)
        } else {
            v * 10f64.powi(-e)
        }
    };
    let mut m = round(scaled(e)) as i64;
    // log10 can be off by one at a power of ten, and rounding can carry (9.996 → 10.0).
    let limit = 10i64.pow(sig as u32);
    while m.abs() >= limit {
        e += 1;
        m = round(scaled(e)) as i64;
    }
    while m != 0 && m.abs() < limit / 10 {
        e -= 1;
        m = round(scaled(e)) as i64;
    }
    format!("{m}e{e}|{dim}")
}

/// The sample points of an expression answer: fixed, so teacher and student agree, and not
/// special (no 0, 1, or simple fractions) so that different formulas rarely agree at all of them.
const SAMPLES: [&str; 7] = ["0.37", "0.81", "1.23", "1.69", "2.41", "0.53", "1.97"];

/// An expression answer's canonical form.
#[derive(Clone, Debug, PartialEq)]
pub struct FnProbe {
    /// `2|<value>;<value>;…`: the number of parameters, then the values at the sample points (6
    /// significant figures; `-` where the function has no value).
    pub form: String,
    /// The kind of quantity of its values ("a length"), for messages.
    pub quantity: String,
    /// The function's parameters, as the student named them.
    pub params: Vec<String>,
}

/// The canonical form of the function `name` defined at the end of `source`: its values at five
/// sample points, each parameter in its unit from `units` (`""` for a plain number).
pub fn function_probe(
    source: &str,
    settings: &Settings,
    name: &str,
    units: &[String],
) -> Result<FnProbe, String> {
    let scope = page_scope(source, settings);
    let params = scope
        .params(name)
        .ok_or_else(|| format!("{name} is not a function yet: define {name}(x) = … in this box"))?
        .to_vec();
    let mut values = Vec::new();
    let mut quantity = None;
    for i in 0..5 {
        let args = (0..params.len())
            .map(|j| {
                let k = Expr::Num(SAMPLES[(i + 2 * j) % SAMPLES.len()].into());
                match units.get(j).map(|u| u.trim()) {
                    Some(u) if !u.is_empty() => Expr::WithUnit(Box::new(k), u.into()),
                    _ => k,
                }
            })
            .collect();
        match scope.eval(&Expr::ApplyOrMul(name.into(), args)) {
            Ok(q) if q.value.to_f64().is_finite() => {
                values.push(form(q.value.to_f64(), 6, &dim_text(&q), f64::round));
                quantity.get_or_insert(q.dim.describe());
            }
            Ok(_) => values.push("-".into()),
            // A parameter in the wrong unit fails at every point: say so.
            Err(d) if matches!(d.code.split('-').nth(1), Some("DIM" | "UNIT")) => {
                return Err(d.to_string());
            }
            Err(_) => values.push("-".into()),
        }
    }
    let quantity = quantity.ok_or_else(|| format!("{name} has no value at any sample point"))?;
    Ok(FnProbe {
        form: format!("{}|{}", params.len(), values.join(";")),
        quantity,
        params,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(src: &str, name: &str, sig: u32) -> Probe {
        probe(src, &Settings::default(), name, sig).unwrap()
    }

    #[test]
    fn canonical_forms() {
        let a = p("F = 12.5 kN", "F", 3);
        assert_eq!(a.nearest, "125e2|1,1,-2,0,0,0,0,0");
        assert_eq!(a.quantity, "a force");
        // Any unit and any way of writing it gives the same form.
        assert_eq!(p("P = 2.5 kN\nF = 5·P", "F", 3).nearest, a.nearest);
        assert_eq!(p("F = 12500 N", "F", 3).nearest, a.nearest);
        assert_eq!(p("F = 12.5e3 kg·m/s²", "F", 3).nearest, a.nearest);
        // Near a rounding boundary, down or up still meets the teacher's nearest.
        let b = p("F = 12.549 kN", "F", 3);
        assert_eq!(
            (b.down.as_str(), b.nearest.as_str(), b.up.as_str()),
            (
                "125e2|1,1,-2,0,0,0,0,0",
                "125e2|1,1,-2,0,0,0,0,0",
                "126e2|1,1,-2,0,0,0,0,0"
            )
        );
        let c = p("F = 12.451 kN", "F", 3);
        assert_eq!(c.up, a.nearest);
        // A carry past the digits: 9.996 at 3 s.f. is 10.0.
        assert_eq!(p("x = 9.996", "x", 3).nearest, "100e-1|0,0,0,0,0,0,0,0");
        assert_eq!(p("x = 10", "x", 3).nearest, "100e-1|0,0,0,0,0,0,0,0");
        assert_eq!(p("x = -0.0123", "x", 2).nearest, "-12e-3|0,0,0,0,0,0,0,0");
        assert_eq!(p("x = 0", "x", 3).nearest, "0|0,0,0,0,0,0,0,0");
        // Another dimension is told apart.
        assert_eq!(p("F = 12.5 m", "F", 3).quantity, "a length");
        assert!(
            probe("G = 1", &Settings::default(), "F", 3)
                .unwrap_err()
                .contains("F has no value")
        );
    }

    #[test]
    fn expression_answers() {
        let f = |src: &str, units: &[&str]| {
            let units: Vec<String> = units.iter().map(|u| u.to_string()).collect();
            function_probe(src, &Settings::default(), "f", &units)
        };
        let teacher = f("f(x) = (x + 1)²", &[]).unwrap();
        assert_eq!(teacher.params, ["x"]);
        assert!(teacher.form.starts_with("1|"));
        // Any equivalent formula, and any name for the parameter.
        assert_eq!(f("f(t) = t² + 2t + 1", &[]).unwrap().form, teacher.form);
        assert_ne!(f("f(x) = x² + 1", &[]).unwrap().form, teacher.form);
        // Units: x in metres, names from above.
        let w = f("L = 2 m\nf(x) = x²·(3L − x)", &["m"]).unwrap();
        assert_eq!(w.quantity, "a volume");
        assert_eq!(f("f(x) = 6 m·x² − x³", &["m"]).unwrap().form, w.form);
        assert_eq!(f("f(x) = 6000 mm·x² − x³", &["m"]).unwrap().form, w.form);
        // Two parameters.
        let g = f("f(a, b) = a·b + a", &[]).unwrap();
        assert_eq!(f("f(p, q) = p·(q + 1)", &[]).unwrap().form, g.form);
        assert_ne!(f("f(p, q) = q·(p + 1)", &[]).unwrap().form, g.form);
        // Not a function, or a parameter in the wrong kind of unit.
        assert!(f("f = 3", &[]).unwrap_err().contains("not a function"));
        assert!(f("f(x) = x + 1 m", &["s"]).is_err());
    }
}
