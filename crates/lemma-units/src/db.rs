//! The unit database and unit-expression resolution (SPEC-001 §5.4, §6.3).

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use crate::Diag;
use crate::dim::{BaseDim, Dim};
use crate::number::{Number, pow10};
use crate::uexpr::{UExpr, parse_unit_expr};

// `units.toml` is compiled into these tables by `build.rs`, so no TOML parser ships at runtime.
pub(crate) struct RawPrefix {
    pub symbol: &'static str,
    pub name: &'static str,
    pub exp: i64,
}

pub(crate) struct RawUnit {
    pub symbol: &'static str,
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub base: Option<&'static str>,
    pub def: Option<&'static str>,
    pub factor: Option<&'static str>,
    pub shift: Option<&'static str>,
    pub gauge: bool,
    pub prefixable: bool,
    pub deprecated: bool,
    pub kind: Option<&'static str>,
    pub source: Option<&'static str>,
}

pub(crate) struct RawVariant {
    pub name: &'static str,
    pub us: &'static str,
    pub options: &'static [&'static str],
}

mod raw {
    use super::{RawPrefix, RawUnit, RawVariant};
    include!(concat!(env!("OUT_DIR"), "/units_data.rs"));
}

/// Affine offset of a unit.
#[derive(Clone, Debug, PartialEq)]
pub enum Shift {
    /// Absolute unit.
    None,
    /// Fixed offset in SI units (`°C`: 273.15 K).
    Fixed(Number),
    /// Gauge pressure: offset is the notebook's pressure reference.
    Gauge,
}

/// One database unit.
#[derive(Clone, Debug)]
pub struct UnitDef {
    /// Primary symbol.
    pub symbol: String,
    /// Full name.
    pub name: String,
    /// SI value of one unit (before any shift).
    pub scale: Number,
    /// Dimension.
    pub dim: Dim,
    /// Affine offset.
    pub shift: Shift,
    /// Accepts SI prefixes.
    pub prefixable: bool,
    /// Emits `W-UNIT-DEPRECATED`.
    pub deprecated: bool,
    /// Quantity-kind hint (`energy`, `force`, …) used for display-unit choice.
    pub kind: Option<String>,
    /// Where the definition comes from.
    pub source: Option<String>,
}

/// An SI prefix.
#[derive(Clone, Debug)]
pub struct Prefix {
    /// Symbol (`k`, `da`, `μ`).
    pub symbol: String,
    /// Name.
    pub name: String,
    /// Power of ten.
    pub exp: i64,
}

/// An ambiguous unit name with several real-world meanings (`gal`).
#[derive(Clone, Debug)]
pub struct Variant {
    /// The ambiguous name.
    pub name: String,
    /// Meaning in US-system notebooks.
    pub us: String,
    /// All meanings.
    pub options: Vec<String>,
}

/// Notebook settings that affect unit resolution.
#[derive(Clone, Debug, PartialEq)]
pub struct UnitContext {
    /// The notebook uses the US unit system (variant names resolve to US meanings).
    pub us_system: bool,
    /// Per-notebook choices for variant names (`gal → galUK`).
    pub variants: BTreeMap<String, String>,
    /// Reference for gauge units, in Pa.
    pub pressure_reference: Number,
}

impl Default for UnitContext {
    fn default() -> Self {
        UnitContext {
            us_system: false,
            variants: BTreeMap::new(),
            pressure_reference: Number::int(101_325),
        }
    }
}

/// A resolved unit expression.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    /// SI value of one unit.
    pub scale: Number,
    /// Dimension.
    pub dim: Dim,
    /// Affine offset (only for a lone affine symbol such as `°C` or `psig`).
    pub shift: Option<Number>,
    /// Quantity-kind hint.
    pub kind: Option<String>,
    /// Canonical text (`kg/(m·s)`).
    pub text: String,
}

impl Unit {
    fn number(n: Number) -> Unit {
        Unit {
            scale: n,
            dim: Dim::DIMENSIONLESS,
            shift: None,
            kind: None,
            text: String::new(),
        }
    }
}

struct Found<'a> {
    def: &'a UnitDef,
    scale: Number,
    delta: bool,
}

/// The unit database.
#[derive(Debug)]
pub struct UnitDb {
    units: Vec<UnitDef>,
    index: HashMap<String, usize>,
    prefixes: Vec<Prefix>,
    variants: HashMap<String, Variant>,
}

/// The built-in database (`units.toml`), loaded once.
pub fn db() -> &'static UnitDb {
    static DB: OnceLock<UnitDb> = OnceLock::new();
    DB.get_or_init(|| {
        UnitDb::from_raw(raw::PREFIXES, raw::UNITS, raw::VARIANTS)
            .expect("built-in unit database must load")
    })
}

fn parse_base(s: &str) -> Option<BaseDim> {
    Some(match s {
        "L" => BaseDim::Length,
        "M" => BaseDim::Mass,
        "T" => BaseDim::Time,
        "I" => BaseDim::Current,
        "Θ" => BaseDim::Temperature,
        "N" => BaseDim::Amount,
        "J" => BaseDim::Luminous,
        "A" => BaseDim::Angle,
        _ => return None,
    })
}

impl UnitDb {
    /// Builds the database from the compiled tables. Definitions may only refer to units
    /// defined earlier.
    fn from_raw(
        raw_prefixes: &[RawPrefix],
        raw_units: &[RawUnit],
        raw_variants: &[RawVariant],
    ) -> Result<UnitDb, String> {
        let mut prefixes: Vec<Prefix> = raw_prefixes
            .iter()
            .map(|p| Prefix {
                symbol: p.symbol.to_string(),
                name: p.name.to_string(),
                exp: p.exp,
            })
            .collect();
        // Longest prefix first, so `da` wins over `d`.
        prefixes.sort_by_key(|p| std::cmp::Reverse(p.symbol.chars().count()));
        let mut db = UnitDb {
            units: Vec::new(),
            index: HashMap::new(),
            prefixes,
            variants: HashMap::new(),
        };
        let ctx = UnitContext::default();
        for u in raw_units {
            let err = |m: String| format!("unit `{}`: {m}", u.symbol);
            let (mut scale, dim) = match (u.base, u.def) {
                (Some(b), None) => {
                    let b = parse_base(b).ok_or_else(|| err(format!("unknown base `{b}`")))?;
                    (Number::int(1), Dim::base(b))
                }
                (None, Some(d)) => {
                    let parsed = parse_unit_expr(d).map_err(err)?;
                    let r = db
                        .resolve_inner(&parsed.expr, &ctx, &mut Vec::new(), false, true)
                        .map_err(|e| err(e.message))?;
                    (r.scale, r.dim)
                }
                _ => return Err(err("needs exactly one of `base` or `def`".into())),
            };
            if let Some(f) = u.factor {
                let f = Number::parse(f).ok_or_else(|| err(format!("bad factor `{f}`")))?;
                scale = scale.times(&f);
            }
            let shift = match (u.shift, u.gauge) {
                (None, false) => Shift::None,
                (Some(s), false) => {
                    Shift::Fixed(Number::parse(s).ok_or_else(|| err(format!("bad shift `{s}`")))?)
                }
                (None, true) => Shift::Gauge,
                (Some(_), true) => return Err(err("`shift` and `gauge` are exclusive".into())),
            };
            let idx = db.units.len();
            for name in std::iter::once(&u.symbol).chain(u.aliases) {
                if db.index.insert(name.to_string(), idx).is_some() {
                    return Err(err(format!("duplicate symbol `{name}`")));
                }
            }
            db.units.push(UnitDef {
                symbol: u.symbol.to_string(),
                name: u.name.to_string(),
                scale,
                dim,
                shift,
                prefixable: u.prefixable,
                deprecated: u.deprecated,
                kind: u.kind.map(str::to_string),
                source: u.source.map(str::to_string),
            });
        }
        for v in raw_variants {
            for o in v.options.iter().chain(std::iter::once(&v.us)) {
                if !db.index.contains_key(*o) {
                    return Err(format!("variant `{}` refers to unknown unit `{o}`", v.name));
                }
            }
            if db.index.contains_key(v.name) {
                return Err(format!("variant name `{}` is also a unit symbol", v.name));
            }
            db.variants.insert(
                v.name.to_string(),
                Variant {
                    name: v.name.to_string(),
                    us: v.us.to_string(),
                    options: v.options.iter().map(|o| o.to_string()).collect(),
                },
            );
        }
        Ok(db)
    }

    /// All units, in definition order.
    pub fn units(&self) -> &[UnitDef] {
        &self.units
    }

    /// All prefixes (longest symbol first).
    pub fn prefixes(&self) -> &[Prefix] {
        &self.prefixes
    }

    /// All variant names.
    pub fn variants(&self) -> impl Iterator<Item = &Variant> {
        self.variants.values()
    }

    /// Exact symbol or alias lookup, including variant names (§5.4 steps 1 and 5).
    fn exact(
        &self,
        sym: &str,
        ctx: &UnitContext,
        diags: &mut Vec<Diag>,
    ) -> Result<Option<&UnitDef>, Diag> {
        if let Some(&i) = self.index.get(sym) {
            let def = &self.units[i];
            if def.deprecated {
                diags.push(Diag::new(
                    "W-UNIT-DEPRECATED",
                    format!("`{sym}` ({}) is deprecated", def.name),
                ));
            }
            return Ok(Some(def));
        }
        let Some(v) = self.variants.get(sym) else {
            return Ok(None);
        };
        let choice = if let Some(c) = ctx.variants.get(sym) {
            c.clone()
        } else if ctx.us_system {
            diags.push(Diag::new(
                "I-UNIT-VARIANT",
                format!("`{sym}` read as `{}` (US notebook)", v.us),
            ));
            v.us.clone()
        } else {
            return Err(Diag::new(
                "E-UNIT-AMBIG",
                format!(
                    "`{sym}` is ambiguous: choose one of {}",
                    v.options.join(", ")
                ),
            ));
        };
        let i = *self
            .index
            .get(&choice)
            .ok_or_else(|| Diag::new("E-UNIT-UNKNOWN", format!("unknown unit `{choice}`")))?;
        Ok(Some(&self.units[i]))
    }

    fn lookup(
        &self,
        sym: &str,
        ctx: &UnitContext,
        diags: &mut Vec<Diag>,
    ) -> Result<Found<'_>, Diag> {
        if let Some(rest) = sym.strip_prefix('Δ') {
            let f = self.lookup(rest, ctx, diags)?;
            if !matches!(f.def.shift, Shift::Fixed(_)) {
                return Err(Diag::new(
                    "E-UNIT-UNKNOWN",
                    format!("`Δ` only applies to offset temperature units, not `{rest}`"),
                ));
            }
            return Ok(Found { delta: true, ..f });
        }
        if let Some(def) = self.exact(sym, ctx, diags)? {
            return Ok(Found {
                def,
                scale: def.scale.clone(),
                delta: false,
            });
        }
        for p in &self.prefixes {
            let Some(rest) = sym.strip_prefix(p.symbol.as_str()) else {
                continue;
            };
            if rest.is_empty() {
                continue;
            }
            if let Some(def) = self.exact(rest, ctx, diags)? {
                if def.prefixable {
                    return Ok(Found {
                        def,
                        scale: def.scale.times(&Number::Exact(pow10(p.exp))),
                        delta: false,
                    });
                }
            }
        }
        Err(self.unknown(sym))
    }

    fn unknown(&self, sym: &str) -> Diag {
        let quiet = |s: &str| {
            self.lookup(s, &UnitContext::default(), &mut Vec::new())
                .is_ok()
        };
        let split = sym
            .char_indices()
            .skip(1)
            .map(|(i, _)| sym.split_at(i))
            .find(|(a, b)| quiet(a) && quiet(b));
        match split {
            Some((a, b)) => Diag::new(
                "E-UNIT-UNKNOWN",
                format!("unknown unit `{sym}` — did you mean `{a}·{b}`?"),
            ),
            None => Diag::new("E-UNIT-UNKNOWN", format!("unknown unit `{sym}`")),
        }
    }

    fn resolve_inner(
        &self,
        e: &UExpr,
        ctx: &UnitContext,
        diags: &mut Vec<Diag>,
        top: bool,
        defs_mode: bool,
    ) -> Result<Unit, Diag> {
        let mut u = match e {
            UExpr::Sym(s) if defs_mode && s == "pi" => Unit::number(Number::pi()),
            UExpr::Sym(s) => {
                let f = self.lookup(s, ctx, diags)?;
                let shift = match (&f.def.shift, f.delta) {
                    (_, true) | (Shift::None, _) => None,
                    (Shift::Fixed(n), false) => Some(n.clone()),
                    (Shift::Gauge, false) => {
                        if top && !defs_mode {
                            diags.push(Diag::new(
                                "W-GAUGE-REF",
                                format!(
                                    "`{s}` is relative to the reference pressure {} Pa",
                                    crate::float_text(ctx.pressure_reference.to_f64())
                                ),
                            ));
                        }
                        Some(ctx.pressure_reference.clone())
                    }
                };
                let shift = if shift.is_some() && !top {
                    if !defs_mode {
                        diags.push(Diag::new(
                            "I-AFFINE-AS-DELTA",
                            format!("`{s}` inside a compound unit is read as a difference"),
                        ));
                    }
                    None
                } else {
                    shift
                };
                Unit {
                    scale: f.scale,
                    dim: f.def.dim,
                    shift,
                    kind: f.def.kind.clone(),
                    text: String::new(),
                }
            }
            UExpr::Num(s) => Unit::number(
                Number::parse(s)
                    .ok_or_else(|| Diag::new("E-UNIT-UNKNOWN", format!("bad number `{s}`")))?,
            ),
            UExpr::Mul(a, b) | UExpr::Div(a, b) => {
                let a = self.resolve_inner(a, ctx, diags, false, defs_mode)?;
                let b = self.resolve_inner(b, ctx, diags, false, defs_mode)?;
                let div = matches!(e, UExpr::Div(..));
                let kind = if b.dim.is_dimensionless() {
                    a.kind.clone()
                } else if !div && a.dim.is_dimensionless() {
                    b.kind.clone()
                } else {
                    None
                };
                Unit {
                    scale: if div {
                        a.scale
                            .divide(&b.scale)
                            .ok_or_else(|| Diag::new("E-DOMAIN", "unit divides by zero"))?
                    } else {
                        a.scale.times(&b.scale)
                    },
                    dim: if div {
                        a.dim.div(&b.dim)?
                    } else {
                        a.dim.mul(&b.dim)?
                    },
                    shift: None,
                    kind,
                    text: String::new(),
                }
            }
            UExpr::Pow(a, p) => {
                let a = self.resolve_inner(a, ctx, diags, false, defs_mode)?;
                Unit {
                    scale: a
                        .scale
                        .pow_ratio(i64::from(p.num()), u32::from(p.den()))
                        .ok_or_else(|| Diag::new("E-DOMAIN", "invalid unit power"))?,
                    dim: a.dim.pow(*p)?,
                    shift: None,
                    kind: None,
                    text: String::new(),
                }
            }
        };
        u.text = e.to_string();
        Ok(u)
    }

    /// Resolves a parsed unit expression.
    pub fn resolve(
        &self,
        e: &UExpr,
        ctx: &UnitContext,
        diags: &mut Vec<Diag>,
    ) -> Result<Unit, Diag> {
        self.resolve_inner(e, ctx, diags, true, false)
    }

    /// Parses and resolves unit text, adding `W-AMBIGUOUS-SLASH` when needed.
    pub fn parse(
        &self,
        text: &str,
        ctx: &UnitContext,
        diags: &mut Vec<Diag>,
    ) -> Result<Unit, Diag> {
        // The micro sign (U+00B5, what most keyboards type) is the prefix μ (U+03BC).
        let normalized = text.replace('\u{00B5}', "\u{03BC}");
        let text = normalized.as_str();
        let parsed = parse_unit_expr(text)
            .map_err(|m| Diag::new("E-UNIT-UNKNOWN", format!("`{text}`: {m}")))?;
        if parsed.ambiguous_slash {
            diags.push(Diag::new(
                "W-AMBIGUOUS-SLASH",
                format!("`{text}` was read as `{}`", parsed.expr),
            ));
        }
        self.resolve(&parsed.expr, ctx, diags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BaseDim;

    fn unit(s: &str) -> Unit {
        db().parse(s, &UnitContext::default(), &mut Vec::new())
            .unwrap_or_else(|d| panic!("{s}: {d}"))
    }

    fn codes(s: &str, ctx: &UnitContext) -> (Result<Unit, &'static str>, Vec<&'static str>) {
        let mut diags = Vec::new();
        let r = db().parse(s, ctx, &mut diags).map_err(|d| d.code);
        (r, diags.iter().map(|d| d.code).collect())
    }

    fn exact(s: &str) -> Number {
        Number::parse(s).unwrap()
    }

    #[test]
    fn database_loads() {
        assert!(db().units().len() > 80);
    }

    #[test]
    fn exact_si_factors() {
        assert_eq!(unit("in").scale, exact("0.0254"));
        assert_eq!(unit("lbf").scale, exact("4.4482216152605"));
        assert_eq!(unit("galUS").scale, exact("0.003785411784"));
        assert_eq!(unit("kN").scale, Number::int(1000));
        assert_eq!(unit("mm²").scale, exact("0.000001"));
        assert_eq!(unit("kg").scale, Number::int(1));
        assert_eq!(unit("min").scale, Number::int(60));
        assert_eq!(unit("ftUS").scale, Number::ratio(1200, 3937).unwrap());
        assert_eq!(unit("BTU_IT").scale, exact("1055.05585262"));
        assert_eq!(unit("Torr").scale, exact("101325/760"));
        assert_eq!(unit("dam").scale, Number::int(10));
        assert_eq!(unit("°F").shift, Some(exact("45967/180")));
    }

    #[test]
    fn dimensions() {
        let force = Dim::from_ints([1, 1, -2, 0, 0, 0, 0, 0]);
        assert_eq!(unit("N").dim, force);
        assert_eq!(unit("lbf").dim, force);
        assert_eq!(unit("kip").dim, force);
        assert_eq!(unit("Pa").dim, unit("psi").dim);
        assert_eq!(unit("J").dim, unit("N·m").dim);
        assert_eq!(unit("rad/s").dim.exp(BaseDim::Angle).num(), 1);
        assert!(unit("Hz").dim.compatible(&unit("rad/s").dim));
        assert_eq!(unit("Ω").dim, unit("ohm").dim);
    }

    #[test]
    fn affine_units() {
        assert_eq!(unit("°C").shift, Some(exact("273.15")));
        assert_eq!(unit("Δ°C").shift, None);
        assert_eq!(unit("psig").shift, Some(Number::int(101_325)));
        let (r, diags) = codes("J/(kg·°C)", &UnitContext::default());
        assert_eq!(r.unwrap().shift, None);
        assert_eq!(diags, vec!["I-AFFINE-AS-DELTA"]);
        assert!(
            db().parse("Δm", &UnitContext::default(), &mut Vec::new())
                .is_err()
        );
    }

    #[test]
    fn resolution_order_and_errors() {
        let ctx = UnitContext::default();
        // Exact match beats prefix split.
        assert_eq!(unit("min").scale, Number::int(60));
        assert_eq!(unit("cd").dim, Dim::base(BaseDim::Luminous));
        // Non-prefixable units refuse prefixes.
        assert_eq!(codes("kft", &ctx).0, Err("E-UNIT-UNKNOWN"));
        // Unknown with a split suggestion.
        let err = db().parse("Nm", &ctx, &mut Vec::new()).unwrap_err();
        assert_eq!(err.code, "E-UNIT-UNKNOWN");
        assert!(err.message.contains("N·m"), "{}", err.message);
        // Deprecated and ambiguous-slash warnings.
        assert_eq!(codes("ftUS", &ctx).1, vec!["W-UNIT-DEPRECATED"]);
        assert_eq!(codes("kg/m s", &ctx).1, vec!["W-AMBIGUOUS-SLASH"]);
    }

    #[test]
    fn variants_follow_the_unit_system() {
        let si = UnitContext::default();
        assert_eq!(codes("gal", &si).0, Err("E-UNIT-AMBIG"));
        let us = UnitContext {
            us_system: true,
            ..UnitContext::default()
        };
        let (r, diags) = codes("gal", &us);
        assert_eq!(r.unwrap().scale, exact("0.003785411784"));
        assert_eq!(diags, vec!["I-UNIT-VARIANT"]);
        let chosen = UnitContext {
            variants: [("gal".to_string(), "galUK".to_string())].into(),
            ..UnitContext::default()
        };
        assert_eq!(codes("gal", &chosen).0.unwrap().scale, exact("0.00454609"));
        // Prefixed variant: kcal needs a choice too.
        assert_eq!(codes("kcal", &si).0, Err("E-UNIT-AMBIG"));
        assert_eq!(codes("kcal", &us).0.unwrap().scale, Number::int(4184));
    }

    /// A prefixed form must never collide with an exact symbol, except the known, documented
    /// shadow `ft` (femto-tonne), where the exact symbol (foot) wins per §5.4.
    #[test]
    fn no_unexpected_prefix_shadowing() {
        let d = db();
        let mut shadowed = Vec::new();
        for p in d.prefixes() {
            for u in d.units().iter().filter(|u| u.prefixable) {
                let s = format!("{}{}", p.symbol, u.symbol);
                if d.index.contains_key(&s) {
                    shadowed.push(s);
                }
            }
        }
        assert_eq!(shadowed, vec!["ft".to_string()]);
    }
}
