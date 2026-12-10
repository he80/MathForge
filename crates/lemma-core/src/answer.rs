//! Answer boxes (SPEC-011 §8.2, §8.4): the canonical forms of a value answer. A teacher's answer
//! and a student's are both reduced to the quantity's value in coherent SI, rounded to the
//! answer's significant figures, with its dimension: `125e-1|1,1,-2,0,0,0,0,0` for 12.5 kN at
//! 3 s.f. The app stores only salted slow-hash commitments of these strings, so the answer is
//! not readable from the file. A student's value is probed rounded down, to nearest and up, so a
//! value near a rounding boundary is not marked wrong.

use crate::eval::{Settings, scope_after};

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
    // The lines as the engine reads them (`F = 12.5 kN` defines F).
    let rewritten: Vec<String> = crate::sheet::evaluate_sheet(source, settings)
        .into_iter()
        .map(|l| l.rewritten)
        .collect();
    let scope = scope_after(&rewritten, settings);
    let q = scope
        .quantity(name)
        .ok_or_else(|| format!("{name} has no value yet: define it in this box"))?;
    let v = q.value.to_f64();
    if !v.is_finite() {
        return Err(format!("{name} is not a finite number"));
    }
    let dim = q
        .dim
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
        .join(",");
    let sig = sig.clamp(1, 12) as i32;
    let form = |round: fn(f64) -> f64| -> String {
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
    };
    Ok(Probe {
        nearest: form(f64::round),
        down: form(f64::floor),
        up: form(f64::ceil),
        quantity: q.dim.describe(),
        dim,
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
}
