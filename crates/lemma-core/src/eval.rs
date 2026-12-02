//! Evaluator: SSA name resolution, globals, user functions, units (SPEC-001 §7).
//!
//! This is a direct AST interpreter. Static dimension inference (§6.6) and the reactive DAG
//! (§7.3) come later; dimension errors are currently found while evaluating.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use lemma_units::{
    BaseDim, Diag, Dim, DisplayOptions, Number, Quantity, System, Unit, UnitContext, db,
    format_quantity,
};
use num_bigint::BigInt;
use num_traits::{One, ToPrimitive};

use crate::RegionResult;
use crate::ast::{Expr, Region, RelOp};
use crate::linear::parse_region;

/// Solver mode (SPEC-001 §7.8). Modes never change values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Standard severities, steps shown.
    Student,
    /// Strict severities.
    Engineer,
}

/// Diagnostics promoted to errors in Engineer mode (§7.8).
pub const ENGINEER_PROMOTED: &[&str] = &[
    "W-AFFINE-SCALE",
    "W-ANGLE-HZ",
    "W-AMBIGUOUS-SLASH",
    "W-UNIT-DEPRECATED",
    "W-SOLVE-DEFAULT-GUESS",
];

/// Notebook settings relevant to evaluation and display.
#[derive(Clone, Debug)]
pub struct Settings {
    /// Unit system for display and variant resolution.
    pub system: System,
    /// Solver mode.
    pub mode: Mode,
    /// Unit-resolution context.
    pub units: UnitContext,
    /// Display options.
    pub display: DisplayOptions,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            system: System::Si,
            mode: Mode::Engineer,
            units: UnitContext::default(),
            display: DisplayOptions::default(),
        }
    }
}

impl Settings {
    /// Builds settings from `key = value` pairs. Keys: `unitSystem`, `mode`,
    /// `pressureReference` (Pa), `sigFigs`, `exactDigits`, `unitVariant.<name>`.
    pub fn from_pairs(pairs: &[(String, String)]) -> Result<Settings, String> {
        let mut s = Settings::default();
        for (k, v) in pairs {
            let bad = || format!("invalid value `{v}` for setting `{k}`");
            match k.as_str() {
                "unitSystem" => s.system = System::parse(v).ok_or_else(bad)?,
                "mode" => {
                    s.mode = match v.as_str() {
                        "student" => Mode::Student,
                        "engineer" => Mode::Engineer,
                        _ => return Err(bad()),
                    }
                }
                "pressureReference" => {
                    s.units.pressure_reference = Number::parse(v).ok_or_else(bad)?
                }
                "sigFigs" => s.display.sig_figs = v.parse().map_err(|_| bad())?,
                "exactDigits" => s.display.exact_digits = v.parse().map_err(|_| bad())?,
                _ => match k.strip_prefix("unitVariant.") {
                    Some(name) => {
                        s.units.variants.insert(name.to_string(), v.clone());
                    }
                    None => return Err(format!("unknown setting `{k}`")),
                },
            }
        }
        s.units.us_system = s.system == System::Us;
        Ok(s)
    }
}

#[derive(Clone, Debug)]
enum Value {
    Q(Quantity),
    Bool(bool),
    Func(Rc<FuncDef>),
}

#[derive(Debug)]
struct FuncDef {
    params: Vec<String>,
    body: Expr,
    /// Definitions visible at the definition position (lexical capture, §7.2).
    env: Env,
}

#[derive(Clone, Debug)]
enum Binding {
    Value(Value),
    Errored,
}

#[derive(Clone, Debug, Default)]
struct Env {
    vars: HashMap<String, Binding>,
}

struct Ctx<'a> {
    settings: &'a Settings,
    diags: Vec<Diag>,
}

fn d(code: &'static str, msg: impl Into<String>) -> Diag {
    Diag::new(code, msg)
}

impl Ctx<'_> {
    fn quantity(&mut self, e: &Expr, env: &Env) -> Result<Quantity, Diag> {
        match self.eval(e, env)? {
            Value::Q(q) => Ok(q),
            Value::Bool(_) => Err(d("E-DOMAIN", "expected a number, got a true/false value")),
            Value::Func(_) => Err(d("E-PARSE-ARGS", "a function needs arguments")),
        }
    }

    fn unit(&mut self, text: &str) -> Result<Unit, Diag> {
        db().parse(text, &self.settings.units, &mut self.diags)
    }

    fn with_unit(&mut self, x: Quantity, u: &Unit) -> Result<Quantity, Diag> {
        if x.dim == Dim::DIMENSIONLESS && !x.point {
            Ok(Quantity::of(&x.value, u))
        } else {
            let one = Quantity::of(
                &Number::int(1),
                &Unit {
                    shift: None,
                    ..u.clone()
                },
            );
            x.times(&one, &mut self.diags)
        }
    }

    fn eval(&mut self, e: &Expr, env: &Env) -> Result<Value, Diag> {
        let q = |q: Quantity| Ok(Value::Q(q));
        match e {
            Expr::Num(s) => {
                q(Quantity::number(Number::parse(s).ok_or_else(|| {
                    d("E-PARSE", format!("bad number `{s}`"))
                })?))
            }
            Expr::Ident(name) => self.lookup(name, env),
            Expr::WithUnit(inner, text) => {
                let x = self.quantity(inner, env)?;
                let u = self.unit(text)?;
                q(self.with_unit(x, &u)?)
            }
            Expr::Degree(inner) => {
                let x = self.quantity(inner, env)?;
                let u = self.unit("deg")?;
                q(self.with_unit(x, &u)?)
            }
            Expr::Neg(a) => q(self.quantity(a, env)?.negated()),
            Expr::Add(a, b) => q(self.quantity(a, env)?.plus(&self.quantity(b, env)?)?),
            Expr::Sub(a, b) => q(self.quantity(a, env)?.minus(&self.quantity(b, env)?)?),
            Expr::Mul(a, b) => {
                let (a, b) = (self.quantity(a, env)?, self.quantity(b, env)?);
                q(a.times(&b, &mut self.diags)?)
            }
            Expr::Div(a, b) => {
                let (a, b) = (self.quantity(a, env)?, self.quantity(b, env)?);
                q(a.divided_by(&b, &mut self.diags)?)
            }
            Expr::Pow(a, b) => q(self.quantity(a, env)?.pow(&self.quantity(b, env)?)?),
            Expr::PowLit(a, n) => q(self
                .quantity(a, env)?
                .pow(&Quantity::number(Number::int(*n)))?),
            Expr::Sqrt(a) => {
                let x = self.quantity(a, env)?;
                q(sqrt(&x)?)
            }
            Expr::Factorial(a) => {
                let x = self.quantity(a, env)?;
                q(factorial(&x)?)
            }
            Expr::Percent(a) => {
                let x = self.quantity(a, env)?;
                let hundredth = Quantity::number(Number::ratio(1, 100).expect("nonzero"));
                q(x.times(&hundredth, &mut self.diags)?)
            }
            Expr::Call(name, args) => self.call(name, args, env),
            Expr::ApplyOrMul(name, args) => self.apply_or_mul(name, args, env),
            Expr::Compare(first, chain) => self.compare(first, chain, env),
            Expr::Hole => Err(d("E-PARSE-EMPTY-SLOT", "fill in the empty box □")),
        }
    }

    fn lookup(&mut self, name: &str, env: &Env) -> Result<Value, Diag> {
        match env.vars.get(name) {
            Some(Binding::Value(v)) => Ok(v.clone()),
            Some(Binding::Errored) => Err(d("E-UPSTREAM", format!("`{name}` has an error"))),
            None => match name {
                "π" | "pi" => Ok(Value::Q(Quantity::number(Number::pi()))),
                "e" => Ok(Value::Q(Quantity::number(Number::Float(
                    std::f64::consts::E,
                )))),
                _ => Err(d("E-UNDEFINED", format!("`{name}` is not defined here"))),
            },
        }
    }

    fn apply_or_mul(&mut self, name: &str, args: &[Expr], env: &Env) -> Result<Value, Diag> {
        if let Some(Binding::Value(Value::Func(f))) = env.vars.get(name) {
            let f = Rc::clone(f);
            if f.params.len() != args.len() {
                return Err(d(
                    "E-PARSE-ARGS",
                    format!(
                        "`{name}` takes {} argument(s), got {}",
                        f.params.len(),
                        args.len()
                    ),
                ));
            }
            let mut local = f.env.clone();
            for (p, a) in f.params.iter().zip(args) {
                let v = self.eval(a, env)?;
                local.vars.insert(p.clone(), Binding::Value(v));
            }
            return self.eval(&f.body, &local);
        }
        // Not a function: `a(b+c)` is a product (§5.5 rule 3).
        if args.len() != 1 {
            return Err(d("E-PARSE-ARGS", format!("`{name}` is not a function")));
        }
        let a = match self.lookup(name, env)? {
            Value::Q(q) => q,
            _ => return Err(d("E-DOMAIN", format!("`{name}` is not a number"))),
        };
        let b = self.quantity(&args[0], env)?;
        Ok(Value::Q(a.times(&b, &mut self.diags)?))
    }

    fn call(&mut self, name: &str, args: &[Expr], env: &Env) -> Result<Value, Diag> {
        let [arg] = args else {
            return Err(d("E-PARSE-ARGS", format!("`{name}` takes one argument")));
        };
        let x = self.quantity(arg, env)?;
        let fn_arg_err = || {
            d(
                "E-DIM-FN-ARG",
                format!(
                    "`{name}` needs a plain number (or an angle), not {}",
                    x.dim.describe()
                ),
            )
        };
        let float = |v: f64| Ok(Value::Q(Quantity::number(Number::Float(v))));
        match name {
            "sqrt" => Ok(Value::Q(sqrt(&x)?)),
            "abs" => Ok(Value::Q(Quantity {
                value: x.value.abs(),
                ..x
            })),
            "sin" | "cos" | "tan" => {
                let angle = x.dim.exp(BaseDim::Angle);
                if !x.dim.compatible(&Dim::DIMENSIONLESS)
                    || !(angle.is_zero() || angle == lemma_units::Exp::ONE)
                {
                    return Err(fn_arg_err());
                }
                if angle.is_zero() && !x.value.is_zero() {
                    self.diags.push(d(
                        "I-ANGLE-RAD-ASSUMED",
                        format!("argument of `{name}` has no angle unit; radians assumed"),
                    ));
                }
                let v = x.value.to_f64();
                float(match name {
                    "sin" => v.sin(),
                    "cos" => v.cos(),
                    _ => v.tan(),
                })
            }
            _ => {
                if !x.dim.compatible(&Dim::DIMENSIONLESS) {
                    return Err(fn_arg_err());
                }
                let v = x.value.to_f64();
                let r = match name {
                    "ln" | "log" if v <= 0.0 => {
                        return Err(d("E-DOMAIN", format!("`{name}` needs a positive argument")));
                    }
                    "ln" => v.ln(),
                    "log" => v.log10(),
                    "exp" => v.exp(),
                    "sinh" => v.sinh(),
                    "cosh" => v.cosh(),
                    "tanh" => v.tanh(),
                    "asin" | "acos" | "atan" => {
                        let r = match name {
                            "asin" => v.asin(),
                            "acos" => v.acos(),
                            _ => v.atan(),
                        };
                        if r.is_nan() {
                            return Err(d("E-DOMAIN", format!("`{name}` is undefined here")));
                        }
                        let rad = db()
                            .parse("rad", &UnitContext::default(), &mut Vec::new())
                            .expect("rad exists");
                        return Ok(Value::Q(Quantity::of(&Number::Float(r), &rad)));
                    }
                    _ => return Err(d("E-UNDEFINED", format!("unknown function `{name}`"))),
                };
                float(r)
            }
        }
    }

    fn compare(&mut self, first: &Expr, chain: &[(RelOp, Expr)], env: &Env) -> Result<Value, Diag> {
        let mut left = self.quantity(first, env)?;
        let mut all = true;
        for (op, e) in chain {
            let right = self.quantity(e, env)?;
            if !left.dim.compatible(&right.dim) {
                return Err(d(
                    "E-DIM-COMPARE",
                    format!(
                        "cannot compare {} with {}",
                        left.dim.describe(),
                        right.dim.describe()
                    ),
                ));
            }
            let ord = left
                .value
                .compare(&right.value)
                .ok_or_else(|| d("E-DOMAIN", "comparison with NaN"))?;
            let equal = if left.value.is_exact() && right.value.is_exact() {
                ord.is_eq()
            } else {
                let (a, b) = (left.value.to_f64(), right.value.to_f64());
                (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1e-300)
            };
            all &= match op {
                RelOp::Lt => ord.is_lt() && !equal,
                RelOp::Gt => ord.is_gt() && !equal,
                RelOp::Le => ord.is_le() || equal,
                RelOp::Ge => ord.is_ge() || equal,
                RelOp::Eq => equal,
                RelOp::Ne => !equal,
            };
            left = right;
        }
        Ok(Value::Bool(all))
    }
}

fn sqrt(x: &Quantity) -> Result<Quantity, Diag> {
    if x.value.is_negative() {
        return Err(d(
            "E-DOMAIN",
            "square root of a negative number (complex results are not supported yet)",
        ));
    }
    x.pow(&Quantity::number(Number::ratio(1, 2).expect("nonzero")))
}

fn factorial(x: &Quantity) -> Result<Quantity, Diag> {
    let n = x
        .value
        .as_integer()
        .and_then(|n| n.to_u32())
        .filter(|n| *n <= 1000 && x.dim == Dim::DIMENSIONLESS)
        .ok_or_else(|| {
            d(
                "E-DOMAIN",
                "factorial needs a dimensionless integer from 0 to 1000",
            )
        })?;
    let mut acc = BigInt::one();
    for i in 2..=n {
        acc *= i;
    }
    Ok(Quantity::number(
        Number::parse(&acc.to_string()).unwrap_or(Number::Float(f64::INFINITY)),
    ))
}

fn promoted(settings: &Settings, diags: &[Diag]) -> Option<Diag> {
    (settings.mode == Mode::Engineer)
        .then(|| {
            diags
                .iter()
                .find(|x| ENGINEER_PROMOTED.contains(&x.code))
                .cloned()
        })
        .flatten()
}

fn display(
    v: &Value,
    result_unit: Option<&str>,
    settings: &Settings,
    diags: &mut Vec<Diag>,
) -> Result<Option<String>, Diag> {
    match v {
        Value::Q(q) => {
            let unit = match result_unit {
                Some(text) => Some(db().parse(text, &settings.units, diags)?),
                None => None,
            };
            format_quantity(q, unit.as_ref(), settings.system, settings.display, diags).map(Some)
        }
        Value::Bool(b) => Ok(Some(b.to_string())),
        Value::Func(_) => Ok(None),
    }
}

/// Adds a diagnostic to a region result once per code.
fn record(r: &mut RegionResult, x: &Diag) {
    if !r.diagnostics.iter().any(|c| c == x.code) {
        r.diagnostics.push(x.code.to_string());
        r.messages.push(x.to_string());
    }
}

/// Evaluates regions (linear test notation) in reading order.
///
/// `result_unit` applies to the last region. Returns one result per region.
pub fn evaluate_regions(
    regions: &[String],
    result_unit: Option<&str>,
    settings: &Settings,
) -> Vec<RegionResult> {
    let mut units = vec![None; regions.len()];
    if let Some(last) = units.last_mut() {
        *last = result_unit.map(str::to_string);
    }
    evaluate_regions_with_units(regions, &units, settings)
}

/// Evaluates regions in reading order, each with its own optional result unit.
pub fn evaluate_regions_with_units(
    regions: &[String],
    result_units: &[Option<String>],
    settings: &Settings,
) -> Vec<RegionResult> {
    run(regions, result_units, settings).0
}

/// The names defined after evaluating regions in reading order, for evaluating further
/// expressions in the same scope (plots; later what-if studies).
#[derive(Clone, Debug)]
pub struct Scope {
    env: Env,
    settings: Settings,
}

/// The scope after `regions` (SPEC-001 §7.2).
pub fn scope_after(regions: &[String], settings: &Settings) -> Scope {
    Scope {
        env: run(regions, &[], settings).1,
        settings: settings.clone(),
    }
}

impl Scope {
    /// Value of a defined quantity.
    pub fn quantity(&self, name: &str) -> Option<&Quantity> {
        match self.env.vars.get(name) {
            Some(Binding::Value(Value::Q(q))) => Some(q),
            _ => None,
        }
    }

    /// Parameter names of a defined function.
    pub fn params(&self, name: &str) -> Option<&[String]> {
        match self.env.vars.get(name) {
            Some(Binding::Value(Value::Func(f))) => Some(&f.params),
            _ => None,
        }
    }

    /// Body of a defined function.
    pub fn body(&self, name: &str) -> Option<&Expr> {
        match self.env.vars.get(name) {
            Some(Binding::Value(Value::Func(f))) => Some(&f.body),
            _ => None,
        }
    }

    /// Whether `name` is defined (even if its definition has an error).
    pub fn defines(&self, name: &str) -> bool {
        self.env.vars.contains_key(name)
    }

    /// Evaluates an expression in this scope. Warnings are dropped.
    pub fn eval(&self, e: &Expr) -> Result<Quantity, Diag> {
        let mut cx = Ctx {
            settings: &self.settings,
            diags: Vec::new(),
        };
        cx.quantity(e, &self.env)
    }

    /// An evaluator with `var` bound, for evaluating one expression at many points.
    pub fn binder(&self, var: &str) -> Binder<'_> {
        Binder {
            settings: &self.settings,
            env: self.env.clone(),
            var: var.to_string(),
        }
    }
}

/// See [`Scope::binder`].
pub struct Binder<'a> {
    settings: &'a Settings,
    env: Env,
    var: String,
}

impl Binder<'_> {
    /// Evaluates `e` with the variable set to `x`. Warnings are dropped.
    pub fn eval(&mut self, e: &Expr, x: Quantity) -> Result<Quantity, Diag> {
        self.env
            .vars
            .insert(self.var.clone(), Binding::Value(Value::Q(x)));
        let mut cx = Ctx {
            settings: self.settings,
            diags: Vec::new(),
        };
        cx.quantity(e, &self.env)
    }
}

fn run(
    regions: &[String],
    result_units: &[Option<String>],
    settings: &Settings,
) -> (Vec<RegionResult>, Env) {
    let parsed: Vec<_> = regions.iter().map(|s| parse_region(s)).collect();
    let mut results = vec![RegionResult::default(); regions.len()];
    let mut env = Env::default();
    let mut global_values: BTreeMap<usize, Result<Value, Diag>> = BTreeMap::new();

    // Globals first, in their own reading order (§7.2). They see only other globals.
    for (i, p) in parsed.iter().enumerate() {
        if let Ok(Region::Global { name, expr, .. }) = p {
            let mut cx = Ctx {
                settings,
                diags: Vec::new(),
            };
            let r = cx
                .eval(expr, &env)
                .and_then(|v| match promoted(settings, &cx.diags) {
                    Some(err) => Err(err),
                    None => Ok(v),
                });
            env.vars.insert(
                name.clone(),
                match &r {
                    Ok(v) => Binding::Value(v.clone()),
                    Err(_) => Binding::Errored,
                },
            );
            for x in &cx.diags {
                record(&mut results[i], x);
            }
            global_values.insert(i, r);
        }
    }

    for (i, p) in parsed.iter().enumerate() {
        let unit = result_units.get(i).and_then(|u| u.as_deref());
        let mut cx = Ctx {
            settings,
            diags: Vec::new(),
        };
        let (value, show): (Option<Result<Value, Diag>>, bool) = match p {
            Err(e) => {
                record(&mut results[i], &Diag::new(e.code, e.message.clone()));
                continue;
            }
            Ok(Region::Display(_)) => (None, false),
            Ok(Region::Global { show, .. }) => (global_values.remove(&i), *show),
            Ok(Region::Evaluate(expr)) => (Some(cx.eval(expr, &env)), true),
            Ok(Region::Define {
                name,
                params: Some(params),
                expr,
                ..
            }) => {
                let f = FuncDef {
                    params: params.clone(),
                    body: expr.clone(),
                    env: env.clone(),
                };
                env.vars
                    .insert(name.clone(), Binding::Value(Value::Func(Rc::new(f))));
                (None, false)
            }
            Ok(Region::Define {
                name,
                params: None,
                expr,
                show,
            }) => {
                let r = cx
                    .eval(expr, &env)
                    .and_then(|v| match promoted(settings, &cx.diags) {
                        Some(err) => Err(err),
                        None => Ok(v),
                    });
                env.vars.insert(
                    name.clone(),
                    match &r {
                        Ok(v) => Binding::Value(v.clone()),
                        Err(_) => Binding::Errored,
                    },
                );
                (Some(r), *show)
            }
        };
        let mut errors = Vec::new();
        if let Some(r) = value {
            match r {
                Ok(v) if show => match display(&v, unit, settings, &mut cx.diags) {
                    Ok(text) => {
                        results[i].display = text;
                        if let Value::Q(q) = &v {
                            results[i].dim = Some(q.dim);
                        }
                    }
                    Err(e) => errors.push(e),
                },
                Ok(_) => {}
                Err(e) => errors.push(e),
            }
        }
        if let Some(err) = promoted(settings, &cx.diags) {
            results[i].display = None;
            results[i].dim = None;
            if !errors.iter().any(|e| e.code == err.code) {
                errors.push(err);
            }
        }
        for x in cx.diags.iter().chain(&errors) {
            record(&mut results[i], x);
        }
    }
    (results, env)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(regions: &[&str], unit: Option<&str>, pairs: &[(&str, &str)]) -> Vec<RegionResult> {
        let pairs: Vec<_> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let settings = Settings::from_pairs(&pairs).unwrap();
        let regions: Vec<String> = regions.iter().map(|s| s.to_string()).collect();
        evaluate_regions(&regions, unit, &settings)
    }

    #[test]
    fn engineer_mode_withholds_promoted_warnings() {
        let student = run(&["2·20[°C]="], None, &[("mode", "student")]);
        assert_eq!(student[0].display.as_deref(), Some("586.3 K"));
        assert_eq!(student[0].diagnostics, ["W-AFFINE-SCALE"]);
        let engineer = run(&["2·20[°C]="], None, &[("mode", "engineer")]);
        assert_eq!(engineer[0].display, None);
        assert_eq!(engineer[0].diagnostics, ["W-AFFINE-SCALE"]);
    }

    #[test]
    fn engineer_mode_promotes_display_phase_warnings() {
        let r = run(&["1[Hz]="], Some("rad/s"), &[("mode", "engineer")]);
        assert_eq!(r[0].display, None);
        assert_eq!(r[0].diagnostics, ["W-ANGLE-HZ"]);
    }

    #[test]
    fn errors_propagate_as_upstream() {
        let r = run(&["a:=5[m]+1[s]", "b:=a·2", "b="], None, &[]);
        assert_eq!(r[0].diagnostics, ["E-DIM-ADD"]);
        assert_eq!(r[2].diagnostics, ["E-UPSTREAM"]);
    }

    #[test]
    fn functions_capture_lexically() {
        let r = run(&["k:=2", "f(x):=k·x", "k:=100", "f(3)="], None, &[]);
        assert_eq!(r[3].display.as_deref(), Some("6"));
    }

    #[test]
    fn settings_are_validated() {
        assert!(Settings::from_pairs(&[("mode".into(), "chaos".into())]).is_err());
        assert!(Settings::from_pairs(&[("nope".into(), "1".into())]).is_err());
        let s = Settings::from_pairs(&[("unitVariant.gal".into(), "galUK".into())]).unwrap();
        assert_eq!(s.units.variants["gal"], "galUK");
    }
}
