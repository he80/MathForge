//! Randomized property tests (spike S3). CI runs the proptest default (256 cases per property);
//! the nightly job sets `PROPTEST_CASES=200000` for about 1.2M cases in total.

use lemma_units::{Dim, Exp, Number, Quantity, Shift, UnitContext, db, to_decimal};
use proptest::prelude::*;

fn ratio() -> impl Strategy<Value = Number> {
    (-1_000_000_000i64..1_000_000_000, 1i64..100_000)
        .prop_map(|(p, q)| Number::ratio(p, q).unwrap())
}

fn unit(symbol: &str) -> lemma_units::Unit {
    db().parse(symbol, &UnitContext::default(), &mut Vec::new())
        .unwrap_or_else(|d| panic!("{symbol}: {d}"))
}

/// Exact, non-affine units (the ones whose conversion must round-trip bit-exactly).
fn exact_units() -> Vec<String> {
    db().units()
        .iter()
        .filter(|u| u.scale.is_exact() && u.shift == Shift::None)
        .map(|u| u.symbol.clone())
        .collect()
}

fn small_dim() -> impl Strategy<Value = Dim> {
    prop::array::uniform8(-4i8..=4).prop_map(Dim::from_ints)
}

proptest! {
    /// x [u] → SI → [u] is the identity for every exact unit.
    #[test]
    fn exact_units_round_trip(i in any::<prop::sample::Index>(), x in ratio()) {
        let units = exact_units();
        let u = unit(&units[i.index(units.len())]);
        let q = Quantity::of(&x, &u);
        prop_assert_eq!(q.value.divide(&u.scale).unwrap(), x);
    }

    /// Affine units (°C, °F, psig) round-trip through SI exactly.
    #[test]
    fn affine_units_round_trip(i in 0usize..3, x in ratio()) {
        let u = unit(["°C", "°F", "psig"][i]);
        let shift = u.shift.clone().unwrap();
        let q = Quantity::of(&x, &u);
        prop_assert!(q.point);
        prop_assert_eq!(q.value.minus(&shift).divide(&u.scale).unwrap(), x);
    }

    /// A prefixed unit's scale is exactly the unit's scale × 10^exp.
    #[test]
    fn prefixes_scale_exactly(pi in any::<prop::sample::Index>(), ui in any::<prop::sample::Index>()) {
        let d = db();
        let prefixable: Vec<_> = d.units().iter().filter(|u| u.prefixable).collect();
        let p = &d.prefixes()[pi.index(d.prefixes().len())];
        let u = prefixable[ui.index(prefixable.len())];
        let symbol = format!("{}{}", p.symbol, u.symbol);
        prop_assume!(symbol != "ft"); // documented shadow: foot wins over femto-tonne
        let scaled = unit(&symbol).scale;
        let expected = u.scale.times(&Number::ratio(10, 1).unwrap().powi(p.exp).unwrap());
        prop_assert_eq!(scaled, expected);
    }

    /// Dimension algebra: (a·b)/b = a, (a^n)^(1/n) = a, and compatibility ignores only angle.
    #[test]
    fn dimension_algebra(a in small_dim(), b in small_dim(), n in 1i64..=4) {
        prop_assert_eq!(a.mul(&b).unwrap().div(&b).unwrap(), a);
        let p = Exp::int(n).unwrap();
        let back = a.pow(p).unwrap().pow(Exp::new(1, n).unwrap()).unwrap();
        prop_assert_eq!(back, a);
        prop_assert_eq!(a.compatible(&b), b.compatible(&a));
        let mut ints = [0i8; 8];
        for (slot, e) in ints.iter_mut().zip(a.exps()) {
            *slot = e.num();
        }
        ints[7] = ints[7].wrapping_add(1).clamp(-4, 4);
        prop_assert!(a.compatible(&Dim::from_ints(ints)));
    }

    /// Exact arithmetic laws on rationals.
    #[test]
    fn exact_number_laws(a in ratio(), b in ratio()) {
        prop_assert_eq!(a.plus(&b).minus(&b), a.clone());
        if !b.is_zero() {
            prop_assert_eq!(a.times(&b).divide(&b).unwrap(), a.clone());
        }
        prop_assert_eq!(a.powi(2).unwrap().pow_ratio(1, 2).unwrap(), a.abs());
    }

    /// Exact terminating decimals within `exactDigits` display exactly and parse back to the same value.
    #[test]
    fn exact_decimals_display_exactly(m in -9_999_999_999i64..9_999_999_999, k in 0i64..8) {
        let x = Number::ratio(m, 10i64.pow(k as u32)).unwrap();
        let d = to_decimal(&x, 4, 10).unwrap();
        prop_assert!(!d.rounded);
        let text = d.plain().replace('−', "-");
        prop_assert_eq!(Number::parse(&text).unwrap(), x);
    }
}
