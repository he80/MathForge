//! Quantities with affine (point) semantics (SPEC-001 §6.2, §6.4).

use crate::Diag;
use crate::db::Unit;
use crate::dim::{Dim, Exp};
use crate::number::Number;

/// A value in coherent SI with its dimension.
#[derive(Clone, Debug, PartialEq)]
pub struct Quantity {
    /// Value in coherent SI (`20 °C` is stored as 293.15).
    pub value: Number,
    /// Dimension.
    pub dim: Dim,
    /// Entered on an offset scale (`°C`, `°F`, `psig`): an absolute point, not a difference.
    pub point: bool,
    /// Quantity-kind hint from the units used (`energy`, …).
    pub kind: Option<String>,
}

impl Quantity {
    /// A dimensionless number.
    pub fn number(value: Number) -> Quantity {
        Quantity {
            value,
            dim: Dim::DIMENSIONLESS,
            point: false,
            kind: None,
        }
    }

    /// `x` in unit `u`: `SI = scale·x + shift` (§6.3).
    pub fn of(x: &Number, u: &Unit) -> Quantity {
        let v = x.times(&u.scale);
        match &u.shift {
            Some(shift) => Quantity {
                value: v.plus(shift),
                dim: u.dim,
                point: true,
                kind: u.kind.clone(),
            },
            None => Quantity {
                value: v,
                dim: u.dim,
                point: false,
                kind: u.kind.clone(),
            },
        }
    }

    /// Sum (§6.4: point + point is an error).
    pub fn plus(&self, o: &Quantity) -> Result<Quantity, Diag> {
        self.add_sub(o, false)
    }

    /// Difference (point − point is a difference).
    pub fn minus(&self, o: &Quantity) -> Result<Quantity, Diag> {
        self.add_sub(o, true)
    }

    fn add_sub(&self, o: &Quantity, sub: bool) -> Result<Quantity, Diag> {
        if !self.dim.compatible(&o.dim) {
            return Err(Diag::new(
                "E-DIM-ADD",
                format!(
                    "cannot {} {} and {}",
                    if sub { "subtract" } else { "add" },
                    self.dim.describe(),
                    o.dim.describe()
                ),
            ));
        }
        let point = match (self.point, o.point, sub) {
            (true, true, false) => {
                return Err(Diag::new(
                    "E-AFFINE-ADD",
                    "cannot add two absolute temperatures (or gauge pressures)",
                ));
            }
            (false, true, true) => {
                return Err(Diag::new(
                    "E-AFFINE-ADD",
                    "cannot subtract an absolute temperature from a difference",
                ));
            }
            (true, true, true) | (false, false, _) => false,
            (true, false, _) | (false, true, false) => true,
        };
        Ok(Quantity {
            value: if sub {
                self.value.minus(&o.value)
            } else {
                self.value.plus(&o.value)
            },
            dim: self.dim,
            point,
            kind: if self.kind == o.kind {
                self.kind.clone()
            } else {
                None
            },
        })
    }

    /// Product. Multiplying a point warns `W-AFFINE-SCALE` (§6.4).
    pub fn times(&self, o: &Quantity, diags: &mut Vec<Diag>) -> Result<Quantity, Diag> {
        self.mul_div(o, false, diags)
    }

    /// Quotient; `E-DOMAIN` on division by zero.
    pub fn divided_by(&self, o: &Quantity, diags: &mut Vec<Diag>) -> Result<Quantity, Diag> {
        self.mul_div(o, true, diags)
    }

    fn mul_div(&self, o: &Quantity, div: bool, diags: &mut Vec<Diag>) -> Result<Quantity, Diag> {
        if self.point || o.point {
            diags.push(Diag::new(
                "W-AFFINE-SCALE",
                "an absolute temperature or gauge pressure is used multiplicatively; its absolute SI value is used",
            ));
        }
        let kind = if o.dim.is_dimensionless() {
            self.kind.clone()
        } else if !div && self.dim.is_dimensionless() {
            o.kind.clone()
        } else {
            None
        };
        Ok(Quantity {
            value: if div {
                self.value
                    .divide(&o.value)
                    .ok_or_else(|| Diag::new("E-DOMAIN", "division by zero"))?
            } else {
                self.value.times(&o.value)
            },
            dim: if div {
                self.dim.div(&o.dim)?
            } else {
                self.dim.mul(&o.dim)?
            },
            point: false,
            kind,
        })
    }

    /// Negation.
    pub fn negated(&self) -> Quantity {
        Quantity {
            value: self.value.negated(),
            ..self.clone()
        }
    }

    /// Power (§6.6): the exponent must be dimensionless, and a dimensional base needs an
    /// exact rational exponent.
    pub fn pow(&self, e: &Quantity) -> Result<Quantity, Diag> {
        if !e.dim.compatible(&Dim::DIMENSIONLESS) {
            return Err(Diag::new(
                "E-DIM-POW-EXP",
                format!(
                    "an exponent must be a plain number, not {}",
                    e.dim.describe()
                ),
            ));
        }
        let domain = || {
            Diag::new(
                "E-DOMAIN",
                "power is undefined here (complex results are not supported yet)",
            )
        };
        if self.dim == Dim::DIMENSIONLESS {
            return Ok(Quantity::number(
                self.value.pow(&e.value).ok_or_else(domain)?,
            ));
        }
        let ratio = e.value.as_exact().ok_or_else(|| {
            Diag::new(
                "E-DIM-POW-VAR",
                "a dimensional value needs an exact rational exponent",
            )
        })?;
        let (n, d) = (ratio.numer().clone(), ratio.denom().clone());
        let p = Exp::new(
            i64::try_from(n).map_err(|_| Diag::new("E-DIM-EXP-RANGE", "exponent too large"))?,
            i64::try_from(d).map_err(|_| Diag::new("E-DIM-EXP-RANGE", "exponent too large"))?,
        )?;
        Ok(Quantity {
            value: self
                .value
                .pow_ratio(i64::from(p.num()), u32::from(p.den()))
                .ok_or_else(domain)?,
            dim: self.dim.pow(p)?,
            point: false,
            kind: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{UnitContext, db};

    fn q(x: &str, unit: &str) -> Quantity {
        let u = db()
            .parse(unit, &UnitContext::default(), &mut Vec::new())
            .unwrap();
        Quantity::of(&Number::parse(x).unwrap(), &u)
    }

    #[test]
    fn celsius_points_and_deltas() {
        let a = q("30", "°C");
        let b = q("20", "°C");
        assert!(a.point);
        assert_eq!(a.value, Number::parse("303.15").unwrap());
        let d = a.minus(&b).unwrap();
        assert!(!d.point);
        assert_eq!(d.value, Number::int(10));
        assert_eq!(a.plus(&b).unwrap_err().code, "E-AFFINE-ADD");
        let back = b.plus(&d).unwrap();
        assert!(back.point);
        assert_eq!(d.minus(&b).unwrap_err().code, "E-AFFINE-ADD");
    }

    #[test]
    fn scaling_a_point_warns() {
        let mut diags = Vec::new();
        let r = Quantity::number(Number::int(2))
            .times(&q("20", "°C"), &mut diags)
            .unwrap();
        assert_eq!(r.value, Number::parse("586.3").unwrap());
        assert_eq!(diags[0].code, "W-AFFINE-SCALE");
    }

    #[test]
    fn dimension_errors() {
        assert_eq!(
            q("5", "m").plus(&q("3", "s")).unwrap_err().code,
            "E-DIM-ADD"
        );
        let two = Quantity::number(Number::int(2));
        assert_eq!(two.pow(&q("3", "m")).unwrap_err().code, "E-DIM-POW-EXP");
        let float_exp = Quantity::number(Number::Float(0.5));
        assert_eq!(
            q("4", "m").pow(&float_exp).unwrap_err().code,
            "E-DIM-POW-VAR"
        );
    }

    #[test]
    fn powers_and_roots_of_units() {
        let half = Quantity::number(Number::ratio(1, 2).unwrap());
        let r = q("16", "m²").pow(&half).unwrap();
        assert_eq!(r.value, Number::int(4));
        assert_eq!(r.dim, Dim::from_ints([1, 0, 0, 0, 0, 0, 0, 0]));
        let third = Quantity::number(Number::ratio(1, 3).unwrap());
        assert_eq!(q("8", "m³").pow(&third).unwrap().value, Number::int(2));
    }

    #[test]
    fn stress_from_force_and_area() {
        let mut diags = Vec::new();
        let s = q("12.5", "kN")
            .divided_by(&q("250", "mm²"), &mut diags)
            .unwrap();
        assert_eq!(s.value, Number::int(50_000_000));
        assert_eq!(s.dim, Dim::from_ints([-1, 1, -2, 0, 0, 0, 0, 0]));
        assert!(diags.is_empty());
    }
}
