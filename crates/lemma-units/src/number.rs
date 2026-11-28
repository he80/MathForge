//! Exact-or-float numbers (SPEC-001 §7.6).

use std::cmp::Ordering;

use num_bigint::BigInt;

use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// Exact results switch to `f64` once numerator or denominator exceed this many bits.
pub const MAX_EXACT_BITS: u64 = 256;

/// Largest decimal exponent accepted in a literal (keeps `1e999999` from allocating).
const MAX_LITERAL_EXP: i64 = 1000;

/// A number: an exact rational, or an IEEE-754 binary64 float.
#[derive(Clone, Debug, PartialEq)]
pub enum Number {
    /// Exact rational.
    Exact(BigRational),
    /// Binary64 float.
    Float(f64),
}

/// `10^e` as an exact rational.
pub(crate) fn pow10(e: i64) -> BigRational {
    let p = BigInt::from(10u32).pow(e.unsigned_abs() as u32);
    if e >= 0 {
        BigRational::from_integer(p)
    } else {
        BigRational::new(BigInt::one(), p)
    }
}

/// Parses a decimal literal exactly: `[-]digits[.digits][e[+|-]digits]`.
pub(crate) fn parse_decimal(s: &str) -> Option<BigRational> {
    let s = s.trim();
    let (neg, body) = match s.strip_prefix('-').or_else(|| s.strip_prefix('−')) {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let (mant, exp) = match body.find(['e', 'E']) {
        Some(i) => (
            &body[..i],
            body[i + 1..].replace('−', "-").parse::<i64>().ok()?,
        ),
        None => (body, 0),
    };
    if exp.abs() > MAX_LITERAL_EXP {
        return None;
    }
    let (ip, fp) = mant.split_once('.').unwrap_or((mant, ""));
    if ip.is_empty() && fp.is_empty() {
        return None;
    }
    if !ip.bytes().chain(fp.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut n: BigInt = format!("{ip}{fp}").parse().ok()?;
    if neg {
        n = -n;
    }
    Some(BigRational::from_integer(n) * pow10(exp - fp.len() as i64))
}

impl Number {
    /// An exact integer.
    pub fn int(i: i64) -> Number {
        Number::Exact(BigRational::from_integer(BigInt::from(i)))
    }

    /// An exact ratio `n/d`; `None` if `d == 0`.
    pub fn ratio(n: i64, d: i64) -> Option<Number> {
        (d != 0).then(|| Number::norm(BigRational::new(n.into(), d.into())))
    }

    /// π as a float (it is irrational).
    pub fn pi() -> Number {
        Number::Float(std::f64::consts::PI)
    }

    /// Parses a decimal literal (`0.1`, `-2.5e3`) or a ratio of two literals (`45967/180`), exactly.
    pub fn parse(s: &str) -> Option<Number> {
        if let Some((p, q)) = s.split_once('/') {
            return Number::parse(p)?.divide(&Number::parse(q)?);
        }
        parse_decimal(s).map(Number::norm)
    }

    pub(crate) fn norm(r: BigRational) -> Number {
        if r.numer().bits() > MAX_EXACT_BITS || r.denom().bits() > MAX_EXACT_BITS {
            Number::Float(r.to_f64().unwrap_or(f64::NAN))
        } else {
            Number::Exact(r)
        }
    }

    /// True for exact values.
    pub fn is_exact(&self) -> bool {
        matches!(self, Number::Exact(_))
    }

    /// The exact value, if any.
    pub fn as_exact(&self) -> Option<&BigRational> {
        match self {
            Number::Exact(r) => Some(r),
            Number::Float(_) => None,
        }
    }

    /// The value as an exact integer, if it is one.
    pub fn as_integer(&self) -> Option<BigInt> {
        match self {
            Number::Exact(r) if r.is_integer() => Some(r.to_integer()),
            _ => None,
        }
    }

    /// Nearest `f64`.
    pub fn to_f64(&self) -> f64 {
        match self {
            Number::Exact(r) => r.to_f64().unwrap_or(f64::NAN),
            Number::Float(f) => *f,
        }
    }

    /// True if zero.
    pub fn is_zero(&self) -> bool {
        match self {
            Number::Exact(r) => r.is_zero(),
            Number::Float(f) => *f == 0.0,
        }
    }

    /// True if strictly negative.
    pub fn is_negative(&self) -> bool {
        match self {
            Number::Exact(r) => r.is_negative(),
            Number::Float(f) => *f < 0.0,
        }
    }

    fn bin(
        &self,
        o: &Number,
        fe: fn(&BigRational, &BigRational) -> BigRational,
        ff: fn(f64, f64) -> f64,
    ) -> Number {
        match (self, o) {
            (Number::Exact(a), Number::Exact(b)) => Number::norm(fe(a, b)),
            _ => Number::Float(ff(self.to_f64(), o.to_f64())),
        }
    }

    /// Sum.
    pub fn plus(&self, o: &Number) -> Number {
        self.bin(o, |a, b| a + b, |a, b| a + b)
    }

    /// Difference.
    pub fn minus(&self, o: &Number) -> Number {
        self.bin(o, |a, b| a - b, |a, b| a - b)
    }

    /// Product.
    pub fn times(&self, o: &Number) -> Number {
        self.bin(o, |a, b| a * b, |a, b| a * b)
    }

    /// Quotient; `None` on division by zero.
    pub fn divide(&self, o: &Number) -> Option<Number> {
        (!o.is_zero()).then(|| self.bin(o, |a, b| a / b, |a, b| a / b))
    }

    /// Negation.
    pub fn negated(&self) -> Number {
        match self {
            Number::Exact(r) => Number::Exact(-r),
            Number::Float(f) => Number::Float(-f),
        }
    }

    /// Absolute value.
    pub fn abs(&self) -> Number {
        match self {
            Number::Exact(r) => Number::Exact(r.abs()),
            Number::Float(f) => Number::Float(f.abs()),
        }
    }

    /// Integer power; `None` for `0^negative`.
    pub fn powi(&self, n: i64) -> Option<Number> {
        if n < 0 && self.is_zero() {
            return None;
        }
        match self {
            Number::Exact(r) if n.unsigned_abs() <= 1024 => {
                let e = n.unsigned_abs() as u32;
                let (num, den) = (r.numer().pow(e), r.denom().pow(e));
                Some(Number::norm(if n >= 0 {
                    BigRational::new(num, den)
                } else {
                    BigRational::new(den, num)
                }))
            }
            _ => Some(Number::Float(self.to_f64().powf(n as f64))),
        }
    }

    /// Rational power `self^(num/den)`. Exact when the root is exact (`√(16/9) = 4/3`).
    /// `None` for an even root of a negative number or `0^negative`.
    pub fn pow_ratio(&self, num: i64, den: u32) -> Option<Number> {
        if den == 0 {
            return None;
        }
        if den == 1 {
            return self.powi(num);
        }
        let negative = self.is_negative();
        if negative && den % 2 == 0 {
            return None;
        }
        if let Number::Exact(r) = self {
            let (a, b) = (r.numer().abs(), r.denom().clone());
            let (ra, rb) = (a.nth_root(den), b.nth_root(den));
            if ra.pow(den) == a && rb.pow(den) == b {
                let root = BigRational::new(ra, rb);
                return Number::Exact(if negative { -root } else { root }).powi(num);
            }
        }
        if num < 0 && self.is_zero() {
            return None;
        }
        let x = self.to_f64().abs().powf(num as f64 / f64::from(den));
        // An odd root of a negative number keeps the sign when the numerator is odd.
        Some(Number::Float(if negative && num % 2 != 0 { -x } else { x }))
    }

    /// General power. Exact rational exponents use [`Number::pow_ratio`]; otherwise float.
    pub fn pow(&self, e: &Number) -> Option<Number> {
        if let Some(r) = e.as_exact() {
            if let (Some(n), Some(d)) = (r.numer().to_i64(), r.denom().to_u32()) {
                return self.pow_ratio(n, d);
            }
        }
        let b = self.to_f64();
        if b < 0.0 {
            return None;
        }
        Some(Number::Float(b.powf(e.to_f64())))
    }

    /// Ordering; `None` if a float is NaN.
    pub fn compare(&self, o: &Number) -> Option<Ordering> {
        match (self, o) {
            (Number::Exact(a), Number::Exact(b)) => Some(a.cmp(b)),
            _ => self.to_f64().partial_cmp(&o.to_f64()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Number {
        Number::parse(s).unwrap()
    }

    #[test]
    fn decimal_literals_are_exact() {
        assert_eq!(n("0.1").plus(&n("0.2")), n("0.3"));
        assert_eq!(n("2e3"), Number::int(2000));
        assert_eq!(n("1e-5"), Number::ratio(1, 100_000).unwrap());
        assert_eq!(n("45967/180"), Number::ratio(45967, 180).unwrap());
        assert_eq!(n("−2.5"), Number::ratio(-5, 2).unwrap());
        assert!(Number::parse("1.2.3").is_none());
        assert!(Number::parse("e5").is_none());
        assert!(Number::parse("1e99999").is_none());
    }

    #[test]
    fn exact_roots_stay_exact() {
        assert_eq!(n("16").pow_ratio(1, 2), Some(Number::int(4)));
        assert_eq!(
            n("16/9").pow_ratio(1, 2),
            Some(Number::ratio(4, 3).unwrap())
        );
        assert_eq!(n("8").pow_ratio(2, 3), Some(Number::int(4)));
        assert_eq!(n("-8").pow_ratio(1, 3), Some(Number::int(-2)));
        assert_eq!(n("-4").pow_ratio(1, 2), None);
        assert!(!n("2").pow_ratio(1, 2).unwrap().is_exact());
    }

    #[test]
    fn huge_values_fall_back_to_float() {
        let big = Number::int(10).powi(70).unwrap();
        assert!(big.is_exact());
        assert!(!big.times(&big).times(&big).is_exact());
    }

    #[test]
    fn division_by_zero() {
        assert_eq!(Number::int(1).divide(&Number::int(0)), None);
        assert_eq!(Number::int(0).powi(-1), None);
    }
}
