//! Display rounding (SPEC-001 §7.7).
//!
//! * Exact results that terminate within `exact_digits` significant digits are shown in full.
//! * Everything else is rounded to `sig_figs`, half away from zero. Floats are rounded from
//!   their **shortest round-trip decimal**, so `0.15` rounds to `0.2` at 1 s.f.
//! * [`Decimal::rounded`] is true when an *exact* value was rounded (the UI shows `≈`).

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

use crate::number::{Number, parse_decimal, pow10};

/// A decimal value `digits × 10^exp`, with `digits` free of trailing zeros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decimal {
    /// Sign.
    pub negative: bool,
    /// Significant digits (non-negative, no trailing zeros; zero for the value 0).
    pub digits: BigInt,
    /// Power of ten applied to `digits`.
    pub exp: i64,
    /// True if an exact value had to be rounded.
    pub rounded: bool,
}

impl Decimal {
    /// Decimal exponent of the leading digit (`1234 → 3`, `0.05 → -2`).
    pub fn magnitude(&self) -> i64 {
        self.exp + self.digits.to_string().len() as i64 - 1
    }

    /// The same value divided by `10^by`.
    pub fn shifted(&self, by: i64) -> Decimal {
        Decimal {
            exp: self.exp - by,
            ..self.clone()
        }
    }

    fn sign(&self) -> &'static str {
        if self.negative && !self.digits.is_zero() {
            "−"
        } else {
            ""
        }
    }

    /// Plain positional notation (`0.3333`, `2000`, `−4`).
    pub fn plain(&self) -> String {
        let s = self.digits.to_string();
        let body = if self.exp >= 0 {
            format!("{s}{}", "0".repeat(self.exp as usize))
        } else {
            let point = s.len() as i64 + self.exp;
            if point > 0 {
                let (int, frac) = s.split_at(point as usize);
                format!("{int}.{frac}")
            } else {
                format!("0.{}{s}", "0".repeat((-point) as usize))
            }
        };
        format!("{}{body}", self.sign())
    }

    /// Scientific notation with a superscript exponent (`1.235×10¹¹`).
    pub fn scientific(&self) -> String {
        let s = self.digits.to_string();
        let (first, rest) = s.split_at(1);
        let mantissa = if rest.is_empty() {
            first.to_string()
        } else {
            format!("{first}.{rest}")
        };
        format!(
            "{}{mantissa}×10{}",
            self.sign(),
            superscript(self.magnitude())
        )
    }
}

/// Superscript digits for an integer (`-2 → ⁻²`).
pub fn superscript(n: i64) -> String {
    n.to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            d => "⁰¹²³⁴⁵⁶⁷⁸⁹"
                .chars()
                .nth(d.to_digit(10).unwrap_or(0) as usize)
                .unwrap_or(d),
        })
        .collect()
}

fn strip_zeros(m: &mut BigInt, e: &mut i64) {
    let ten = BigInt::from(10);
    while !m.is_zero() && (&*m % &ten).is_zero() {
        *m = &*m / &ten;
        *e += 1;
    }
}

/// If `x > 0` has a terminating decimal expansion, returns it as `(digits, exp)`.
fn terminating(x: &BigRational) -> Option<(BigInt, i64)> {
    let (two, five) = (BigInt::from(2), BigInt::from(5));
    let mut d = x.denom().clone();
    let (mut twos, mut fives) = (0i64, 0i64);
    while d.is_even() {
        d = &d / &two;
        twos += 1;
    }
    while (&d % &five).is_zero() {
        d = &d / &five;
        fives += 1;
    }
    if !d.is_one() {
        return None;
    }
    let k = twos.max(fives);
    let mut m = (x * pow10(k)).to_integer();
    let mut e = -k;
    strip_zeros(&mut m, &mut e);
    Some((m, e))
}

fn floor_log10(x: &BigRational) -> i64 {
    let mut k = x.numer().to_string().len() as i64 - x.denom().to_string().len() as i64;
    while pow10(k) > *x {
        k -= 1;
    }
    while pow10(k + 1) <= *x {
        k += 1;
    }
    k
}

/// Rounds `x > 0` to `sig` significant digits, half away from zero.
fn round_sig(x: &BigRational, sig: u32) -> (BigInt, i64) {
    let mut k = floor_log10(x);
    let y = x * pow10(i64::from(sig) - 1 - k);
    let half = BigRational::new(BigInt::one(), BigInt::from(2));
    let mut m = (y + half).floor().to_integer();
    if m >= BigInt::from(10).pow(sig) {
        m = &m / BigInt::from(10);
        k += 1;
    }
    let mut e = k - (i64::from(sig) - 1);
    strip_zeros(&mut m, &mut e);
    (m, e)
}

/// Converts a number to its displayed decimal. `None` for NaN or infinity.
pub fn to_decimal(n: &Number, sig_figs: u32, exact_digits: u32) -> Option<Decimal> {
    let (r, exact) = match n {
        Number::Exact(r) => (r.clone(), true),
        Number::Float(f) if f.is_finite() => (parse_decimal(&format!("{f}"))?, false),
        Number::Float(_) => return None,
    };
    if r.is_zero() {
        return Some(Decimal {
            negative: false,
            digits: BigInt::zero(),
            exp: 0,
            rounded: false,
        });
    }
    let negative = r.is_negative();
    let x = r.abs();
    if exact {
        if let Some((digits, exp)) = terminating(&x) {
            if digits.to_string().len() <= exact_digits as usize {
                return Some(Decimal {
                    negative,
                    digits,
                    exp,
                    rounded: false,
                });
            }
        }
    }
    let (digits, exp) = round_sig(&x, sig_figs.max(1));
    Some(Decimal {
        negative,
        digits,
        exp,
        rounded: exact,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(n: Number) -> (String, bool) {
        let d = to_decimal(&n, 4, 10).unwrap();
        (d.plain(), d.rounded)
    }

    fn exact(s: &str) -> Number {
        Number::parse(s).unwrap()
    }

    #[test]
    fn exact_values_within_exact_digits_are_shown_in_full() {
        assert_eq!(show(exact("293.15")), ("293.15".into(), false));
        assert_eq!(show(exact("98.0665")), ("98.0665".into(), false));
        assert_eq!(show(exact("3.785411784")), ("3.785411784".into(), false));
        assert_eq!(show(exact("2000")), ("2000".into(), false));
        assert_eq!(show(exact("0.3")), ("0.3".into(), false));
    }

    #[test]
    fn other_exact_values_are_rounded_and_flagged() {
        assert_eq!(show(exact("1/3")), ("0.3333".into(), true));
        assert_eq!(show(exact("4.4482216152605")), ("4.448".into(), true));
        assert_eq!(show(exact("1200/3937")), ("0.3048".into(), true));
        assert_eq!(show(exact("-2/3")), ("−0.6667".into(), true));
    }

    #[test]
    fn floats_round_from_shortest_decimal() {
        assert_eq!(
            show(Number::Float(0.49999999999999994)),
            ("0.5".into(), false)
        );
        assert_eq!(
            show(Number::Float(std::f64::consts::LN_10)),
            ("2.303".into(), false)
        );
        assert_eq!(
            show(Number::Float(-0.37840124765396416)),
            ("−0.3784".into(), false)
        );
        let d = to_decimal(&Number::Float(0.15), 1, 10).unwrap();
        assert_eq!(d.plain(), "0.2");
        assert_eq!(show(Number::Float(999.96)), ("1000".into(), false));
    }

    #[test]
    fn notation_helpers() {
        let d = to_decimal(&exact("123456789012"), 4, 10).unwrap();
        assert_eq!(d.scientific(), "1.235×10¹¹");
        assert_eq!(d.magnitude(), 11);
        let small = to_decimal(&exact("0.00012"), 4, 10).unwrap();
        assert_eq!(small.plain(), "0.00012");
        assert_eq!(small.scientific(), "1.2×10⁻⁴");
        assert_eq!(superscript(-12), "⁻¹²");
    }
}
