use std::fmt;

/// Errors from dimension arithmetic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimError {
    /// An exponent left the allowed range (numerator ±127, denominator 1..=12). `E-DIM-EXP-RANGE`.
    ExpRange,
}

impl fmt::Display for DimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DimError::ExpRange => write!(f, "dimension exponent out of range (E-DIM-EXP-RANGE)"),
        }
    }
}

impl std::error::Error for DimError {}

/// A reduced rational exponent with numerator in `-127..=127` and denominator in `1..=12`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Exp {
    num: i8,
    den: u8,
}

const MAX_NUM: i64 = 127;
const MAX_DEN: i64 = 12;

fn gcd(mut a: i64, mut b: i64) -> i64 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Exp {
    /// The zero exponent.
    pub const ZERO: Exp = Exp { num: 0, den: 1 };
    /// The exponent one.
    pub const ONE: Exp = Exp { num: 1, den: 1 };

    /// Builds `num/den`, reducing it. Fails if `den == 0` or the reduced value is out of range.
    pub fn new(num: i64, den: i64) -> Result<Exp, DimError> {
        if den == 0 {
            return Err(DimError::ExpRange);
        }
        if num == 0 {
            return Ok(Exp::ZERO);
        }
        let sign = if (num < 0) != (den < 0) { -1 } else { 1 };
        let g = gcd(num, den);
        let (n, d) = (sign * num.abs() / g, den.abs() / g);
        if n.abs() > MAX_NUM || d > MAX_DEN {
            return Err(DimError::ExpRange);
        }
        Ok(Exp {
            num: n as i8,
            den: d as u8,
        })
    }

    /// An integer exponent.
    pub fn int(n: i64) -> Result<Exp, DimError> {
        Exp::new(n, 1)
    }

    /// Numerator (sign-carrying).
    pub fn num(self) -> i8 {
        self.num
    }

    /// Denominator (always ≥ 1).
    pub fn den(self) -> u8 {
        self.den
    }

    /// True if the exponent is zero.
    pub fn is_zero(self) -> bool {
        self.num == 0
    }

    /// Sum of two exponents; fails if the result leaves the allowed range.
    pub fn checked_add(self, o: Exp) -> Result<Exp, DimError> {
        let (a, b, c, d) = (
            i64::from(self.num),
            i64::from(self.den),
            i64::from(o.num),
            i64::from(o.den),
        );
        Exp::new(a * d + c * b, b * d)
    }

    /// Product of two exponents; fails if the result leaves the allowed range.
    pub fn checked_mul(self, o: Exp) -> Result<Exp, DimError> {
        Exp::new(
            i64::from(self.num) * i64::from(o.num),
            i64::from(self.den) * i64::from(o.den),
        )
    }
}

impl std::ops::Neg for Exp {
    type Output = Exp;

    /// Negation never fails: the range is symmetric.
    fn neg(self) -> Exp {
        Exp {
            num: -self.num,
            den: self.den,
        }
    }
}

impl fmt::Display for Exp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

/// The base dimensions, in the canonical serialization order `[L, M, T, I, Θ, N, J, A]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BaseDim {
    /// Length.
    Length,
    /// Mass.
    Mass,
    /// Time.
    Time,
    /// Electric current.
    Current,
    /// Thermodynamic temperature.
    Temperature,
    /// Amount of substance.
    Amount,
    /// Luminous intensity.
    Luminous,
    /// Plane angle — a *soft* quasi-dimension (SPEC-001 §6.5).
    Angle,
}

impl BaseDim {
    /// All base dimensions in canonical order.
    pub const ALL: [BaseDim; 8] = [
        BaseDim::Length,
        BaseDim::Mass,
        BaseDim::Time,
        BaseDim::Current,
        BaseDim::Temperature,
        BaseDim::Amount,
        BaseDim::Luminous,
        BaseDim::Angle,
    ];

    /// Short symbol used in diagnostics.
    pub fn symbol(self) -> &'static str {
        match self {
            BaseDim::Length => "L",
            BaseDim::Mass => "M",
            BaseDim::Time => "T",
            BaseDim::Current => "I",
            BaseDim::Temperature => "Θ",
            BaseDim::Amount => "N",
            BaseDim::Luminous => "J",
            BaseDim::Angle => "A",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// A dimension: one rational exponent per base dimension.
///
/// Extension dimensions (`ext` in SPEC-001 §6.1) are not implemented yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Dim {
    exps: [Exp; 8],
}

impl Dim {
    /// The dimensionless dimension.
    pub const DIMENSIONLESS: Dim = Dim {
        exps: [Exp::ZERO; 8],
    };

    /// A single base dimension to the first power.
    pub fn base(b: BaseDim) -> Dim {
        let mut d = Dim::DIMENSIONLESS;
        d.exps[b.index()] = Exp::ONE;
        d
    }

    /// Builds a dimension from integer exponents in canonical order `[L, M, T, I, Θ, N, J, A]`.
    pub fn from_ints(e: [i8; 8]) -> Dim {
        let mut d = Dim::DIMENSIONLESS;
        for (slot, v) in d.exps.iter_mut().zip(e) {
            *slot = Exp { num: v, den: 1 };
        }
        d
    }

    /// Exponent of one base dimension.
    pub fn exp(&self, b: BaseDim) -> Exp {
        self.exps[b.index()]
    }

    /// Exponents in canonical order.
    pub fn exps(&self) -> [Exp; 8] {
        self.exps
    }

    /// True if every exponent (including angle) is zero.
    pub fn is_dimensionless(&self) -> bool {
        self.exps.iter().all(|e| e.is_zero())
    }

    /// Dimension of a product.
    pub fn mul(&self, o: &Dim) -> Result<Dim, DimError> {
        let mut out = Dim::DIMENSIONLESS;
        for i in 0..8 {
            out.exps[i] = self.exps[i].checked_add(o.exps[i])?;
        }
        Ok(out)
    }

    /// Dimension of a quotient.
    pub fn div(&self, o: &Dim) -> Result<Dim, DimError> {
        self.mul(&o.recip())
    }

    /// Dimension of a reciprocal.
    pub fn recip(&self) -> Dim {
        let mut out = *self;
        for e in &mut out.exps {
            *e = -*e;
        }
        out
    }

    /// Dimension raised to a rational power.
    pub fn pow(&self, p: Exp) -> Result<Dim, DimError> {
        let mut out = Dim::DIMENSIONLESS;
        for i in 0..8 {
            out.exps[i] = self.exps[i].checked_mul(p)?;
        }
        Ok(out)
    }

    /// Compatibility for `+`, `−`, comparison and conversion: equal **ignoring angle** (SPEC-001 §6.5).
    pub fn compatible(&self, o: &Dim) -> bool {
        self.exps[..7] == o.exps[..7]
    }

    /// Plain-language name for messages: "a length", "a force", "a plain number", or the
    /// dimension formula for anything uncommon ("a quantity of dimension L·T^-3").
    pub fn describe(&self) -> String {
        const NAMES: &[([i8; 8], &str)] = &[
            ([0, 0, 0, 0, 0, 0, 0, 0], "a plain number"),
            ([1, 0, 0, 0, 0, 0, 0, 0], "a length"),
            ([0, 1, 0, 0, 0, 0, 0, 0], "a mass"),
            ([0, 0, 1, 0, 0, 0, 0, 0], "a time"),
            ([0, 0, 0, 1, 0, 0, 0, 0], "an electric current"),
            ([0, 0, 0, 0, 1, 0, 0, 0], "a temperature"),
            ([0, 0, 0, 0, 0, 1, 0, 0], "an amount of substance"),
            ([0, 0, 0, 0, 0, 0, 1, 0], "a luminous intensity"),
            ([0, 0, 0, 0, 0, 0, 0, 1], "an angle"),
            ([2, 0, 0, 0, 0, 0, 0, 0], "an area"),
            ([3, 0, 0, 0, 0, 0, 0, 0], "a volume"),
            ([1, 0, -1, 0, 0, 0, 0, 0], "a velocity"),
            ([1, 0, -2, 0, 0, 0, 0, 0], "an acceleration"),
            ([0, 0, -1, 0, 0, 0, 0, 0], "a frequency"),
            ([0, 0, -1, 0, 0, 0, 0, 1], "an angular velocity"),
            ([1, 1, -2, 0, 0, 0, 0, 0], "a force"),
            ([-1, 1, -2, 0, 0, 0, 0, 0], "a pressure or stress"),
            ([2, 1, -2, 0, 0, 0, 0, 0], "an energy or torque"),
            ([2, 1, -3, 0, 0, 0, 0, 0], "a power"),
            ([-3, 1, 0, 0, 0, 0, 0, 0], "a density"),
            ([2, 1, -3, -1, 0, 0, 0, 0], "a voltage"),
            ([2, 1, -3, -2, 0, 0, 0, 0], "a resistance"),
            ([0, 0, 1, 1, 0, 0, 0, 0], "an electric charge"),
        ];
        NAMES
            .iter()
            .find(|(d, _)| Dim::from_ints(*d) == *self)
            .map(|(_, n)| n.to_string())
            .unwrap_or_else(|| format!("a quantity of dimension {self}"))
    }
}

impl fmt::Display for Dim {
    /// Formats like `L·M·T^-2`; `1` for dimensionless.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for b in BaseDim::ALL {
            let e = self.exp(b);
            if e.is_zero() {
                continue;
            }
            if !first {
                write!(f, "·")?;
            }
            first = false;
            if e == Exp::ONE {
                write!(f, "{}", b.symbol())?;
            } else {
                write!(f, "{}^{}", b.symbol(), e)?;
            }
        }
        if first {
            write!(f, "1")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn force() -> Dim {
        Dim::from_ints([1, 1, -2, 0, 0, 0, 0, 0])
    }

    #[test]
    fn exp_reduces_and_normalizes_sign() {
        assert_eq!(Exp::new(2, 4).unwrap(), Exp::new(1, 2).unwrap());
        assert_eq!(Exp::new(1, -2).unwrap(), Exp::new(-1, 2).unwrap());
        assert_eq!(Exp::new(-3, -6).unwrap(), Exp::new(1, 2).unwrap());
        assert_eq!(Exp::new(0, 7).unwrap(), Exp::ZERO);
    }

    #[test]
    fn exp_range_is_enforced() {
        assert_eq!(Exp::new(1, 13), Err(DimError::ExpRange));
        assert_eq!(Exp::new(128, 1), Err(DimError::ExpRange));
        assert_eq!(Exp::new(1, 0), Err(DimError::ExpRange));
        assert!(Exp::new(-127, 12).is_ok());
        let big = Exp::int(100).unwrap();
        assert_eq!(big.checked_add(big), Err(DimError::ExpRange));
    }

    #[test]
    fn force_is_mass_times_acceleration() {
        let l = Dim::base(BaseDim::Length);
        let t = Dim::base(BaseDim::Time);
        let m = Dim::base(BaseDim::Mass);
        let accel = l.div(&t.pow(Exp::int(2).unwrap()).unwrap()).unwrap();
        assert_eq!(m.mul(&accel).unwrap(), force());
        assert_eq!(force().to_string(), "L·M·T^-2");
    }

    #[test]
    fn mul_div_are_inverse() {
        let a = force();
        let b = Dim::from_ints([2, 0, -1, 1, 0, 0, 0, 1]);
        assert_eq!(a.mul(&b).unwrap().div(&b).unwrap(), a);
        assert!(a.div(&a).unwrap().is_dimensionless());
    }

    #[test]
    fn rational_powers() {
        let area = Dim::from_ints([2, 0, 0, 0, 0, 0, 0, 0]);
        let half = Exp::new(1, 2).unwrap();
        assert_eq!(area.pow(half).unwrap(), Dim::base(BaseDim::Length));
        let sqrt_hz = Dim::base(BaseDim::Time)
            .pow(Exp::new(-1, 2).unwrap())
            .unwrap();
        assert_eq!(sqrt_hz.to_string(), "T^-1/2");
    }

    #[test]
    fn angle_is_soft_for_compatibility() {
        let rad_per_s = Dim::from_ints([0, 0, -1, 0, 0, 0, 0, 1]);
        let hz = Dim::from_ints([0, 0, -1, 0, 0, 0, 0, 0]);
        assert!(rad_per_s.compatible(&hz));
        assert_ne!(rad_per_s, hz);
        assert!(!force().compatible(&hz));
    }

    #[test]
    fn dimensionless_display() {
        assert_eq!(Dim::DIMENSIONLESS.to_string(), "1");
    }
}
