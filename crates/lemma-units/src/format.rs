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

use crate::number::{Number, pow10};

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

/// `2^e` as a rational.
fn pow2(e: i64) -> BigRational {
    let p = BigInt::one() << e.unsigned_abs();
    if e >= 0 {
        BigRational::from_integer(p)
    } else {
        BigRational::new(BigInt::one(), p)
    }
}

/// The exact value of a finite float.
fn exact_float(f: f64) -> BigRational {
    let bits = f.abs().to_bits();
    let (frac, field) = (bits & ((1 << 52) - 1), (bits >> 52) as i64);
    let (mant, e) = if field == 0 {
        (frac, -1074)
    } else {
        (frac | (1 << 52), field - 1075)
    };
    let x = BigRational::from_integer(BigInt::from(mant)) * pow2(e);
    if f < 0.0 { -x } else { x }
}

/// Powers of ten that are exact as `f64`.
const TENS: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// [`shortest`] for most values, in float arithmetic: `m·10^s` with at most 15 digits, read
/// back exactly (Clinger's fast path: `m` and `10^|s|` are exact floats, so one correctly
/// rounded `·` or `/` is the correctly rounded decimal). With 15 digits or fewer, decimals are
/// further apart than floats, so at most one reads back as `a`. `None`: more digits needed,
/// or `a` too large or small; the exact search decides.
fn shortest_fast(a: f64) -> Option<(i64, i64)> {
    if !a.is_normal() {
        return None;
    }
    // ⌊log₁₀ a⌋, perhaps one off: start one above.
    let k = a.log10().floor() as i64;
    for s in (k - 14..=k + 1).rev() {
        let t = *TENS.get(s.unsigned_abs() as usize)?;
        let m0 = if s >= 0 { a / t } else { a * t }.round();
        for m in [m0 - 1.0, m0, m0 + 1.0] {
            if m < 1.0 || m >= 9_007_199_254_740_992.0 {
                continue;
            }
            if (if s >= 0 { m * t } else { m / t }) == a {
                return Some((m as i64, s));
            }
        }
    }
    None
}

/// The shortest decimal that reads back as `f` (finite): the same digits as Rust's `{}` for
/// an `f64`, found with exact rationals rather than core's float printer (which is about
/// 20 KB of the WebAssembly engine). For p = 1, 2, … significant digits, the p-digit decimals
/// just below and above `f` are tried; the first one inside `f`'s rounding interval wins
/// (the nearer if both are, the upper on a tie).
pub fn shortest(f: f64) -> BigRational {
    if f == 0.0 {
        return BigRational::zero();
    }
    if let Some((m, s)) = shortest_fast(f.abs()) {
        let r = BigRational::from_integer(BigInt::from(m)) * pow10(s);
        return if f < 0.0 { -r } else { r };
    }
    let bits = f.abs().to_bits();
    let (frac, field) = (bits & ((1 << 52) - 1), (bits >> 52) as i64);
    let (mant, e) = if field == 0 {
        (frac, -1074)
    } else {
        (frac | (1 << 52), field - 1075)
    };
    let x = BigRational::from_integer(BigInt::from(mant)) * pow2(e);
    // Half the gap to the next float above and below (smaller below a power of two).
    let up = pow2(e - 1);
    let down = if frac == 0 && field > 1 {
        pow2(e - 2)
    } else {
        up.clone()
    };
    let even = mant % 2 == 0;
    let inside = |d: &BigRational| {
        let (lo, hi) = (&x - &down, &x + &up);
        if even {
            *d >= lo && *d <= hi
        } else {
            *d > lo && *d < hi
        }
    };
    let k = floor_log10(&x);
    // The p-digit decimal inside the interval, nearest to x.
    let at = |p: i64| -> Option<BigRational> {
        let scale = pow10(p - 1 - k);
        let y = &x * &scale;
        let lo = y.floor();
        let hi = if lo == y {
            lo.clone()
        } else {
            &lo + BigInt::one()
        };
        // Upper first: an exact tie between the two rounds up, as Rust's printer does.
        [hi, lo]
            .into_iter()
            .map(|m| m / &scale)
            .filter(|d| inside(d))
            .min_by(|a, b| (a - &x).abs().cmp(&(b - &x).abs()))
    };
    // A p-digit decimal is also a (p+1)-digit one, so the fewest digits can be found by
    // bisection; 17 always suffice.
    let (mut lo, mut hi) = (1i64, 17i64);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if at(mid).is_some() {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let best = at(lo).unwrap_or(x);
    if f < 0.0 { -best } else { best }
}

/// `f` as Rust's `{}` writes it (`0.1`, `1200`, `0.0000001`, `-0`), from [`shortest`]: the
/// engine uses this instead of formatting an `f64`, so core's float printer stays out of the
/// WebAssembly engine.
pub fn float_text(f: f64) -> String {
    if f.is_nan() {
        return "NaN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.into();
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0" } else { "0" }.into();
    }
    let r = shortest(f);
    let (digits, exp) = terminating(&r.abs()).unwrap_or_default();
    let body = Decimal {
        negative: false,
        digits,
        exp,
        rounded: false,
    }
    .plain();
    // Rust's ASCII minus, not the display's `−`.
    if f < 0.0 { format!("-{body}") } else { body }
}

/// Converts a number to its displayed decimal. `None` for NaN or infinity.
pub fn to_decimal(n: &Number, sig_figs: u32, exact_digits: u32) -> Option<Decimal> {
    let (r, exact) = match n {
        Number::Exact(r) => (r.clone(), true),
        // Rounded to 14 digits or fewer, the float's exact value gives the digits its shortest
        // decimal would: when that decimal needs more than 15 digits, no rounding boundary
        // (of 15 digits or fewer) lies between the two, or it would read back as `f`.
        Number::Float(f) if f.is_finite() && sig_figs <= 14 => match shortest_fast(f.abs()) {
            Some((m, s)) => {
                let r = BigRational::from_integer(BigInt::from(m)) * pow10(s);
                (if *f < 0.0 { -r } else { r }, false)
            }
            None => (exact_float(*f), false),
        },
        Number::Float(f) if f.is_finite() => (shortest(*f), false),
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
    use crate::number::parse_decimal;

    fn show(n: Number) -> (String, bool) {
        let d = to_decimal(&n, 4, 10).unwrap();
        (d.plain(), d.rounded)
    }

    fn exact(s: &str) -> Number {
        Number::parse(s).unwrap()
    }

    /// `shortest` gives Rust's own shortest round-trip digits.
    fn same_as_rust(f: f64) {
        assert_eq!(float_text(f), format!("{f}"));
        assert_eq!(
            shortest(f),
            parse_decimal(&format!("{f}")).unwrap(),
            "{f:e} ({:#x})",
            f.to_bits()
        );
    }

    #[test]
    fn shortest_matches_rust() {
        for f in [
            0.1,
            0.15,
            0.3,
            1.0 / 3.0,
            2.675,
            1e23,
            9007199254740993.0,
            5e-324,
            2.2250738585072014e-308,
            2.225073858507201e-308,
            f64::MAX,
            f64::MIN_POSITIVE,
            1.7976931348623157e308,
            123456.789,
            9.81,
            0.2 + 0.1,
            1e-7,
            4.35,
            0.5,
            1024.0,
            2f64.powi(-1022),
            2f64.powi(60),
            2f64.powi(-60),
        ] {
            same_as_rust(f);
            same_as_rust(-f);
        }
        // Powers of two (the gap below is half the gap above) and random bit patterns.
        for e in (-1074..1024).step_by(7) {
            same_as_rust(2f64.powi(e));
        }
        let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..3_000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let f = f64::from_bits(s);
            if f.is_finite() {
                same_as_rust(f);
            }
        }
        // Everyday magnitudes, as results are (about 20 µs each in a release build).
        for i in 1..=2000 {
            same_as_rust(f64::from(i) * 1.234_567_891_011e-3 * 10f64.powi(i % 13 - 6) / 7.0);
        }
    }

    /// `to_decimal` rounds a float as its shortest decimal would be rounded, even where it
    /// rounds the float's exact value instead.
    fn same_rounding(f: f64) {
        let x = shortest(f).abs();
        for sig in 1..=14 {
            let d = to_decimal(&Number::Float(f), sig, 10).unwrap();
            assert_eq!(
                (d.digits, d.exp),
                round_sig(&x, sig),
                "{f:e} to {sig} digits"
            );
        }
    }

    #[test]
    fn rounding_a_float_needs_no_shortest_decimal() {
        // Ties and the floats either side of them: 1.5, 0.15, 12.25, ….
        for m in 1..300u32 {
            for j in 1..6 {
                let f = f64::from(10 * m + 5) / 10f64.powi(j);
                for g in [
                    f,
                    f64::from_bits(f.to_bits() - 1),
                    f64::from_bits(f.to_bits() + 1),
                ] {
                    same_rounding(g);
                    same_rounding(-g);
                }
            }
        }
        // Results of arithmetic, which need 16 or 17 digits.
        for i in 1..=1000 {
            same_rounding(f64::from(i).sqrt() * 10f64.powi(i % 17 - 8));
            same_rounding(f64::from(i) * 1.234_567_891_011e-3 * 10f64.powi(i % 13 - 6) / 7.0);
        }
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
