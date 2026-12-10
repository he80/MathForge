//! Evaluator: SSA name resolution, globals, user functions, units (SPEC-001 §7).
//!
//! This is a direct AST interpreter. Static dimension inference (§6.6) comes later; dimension
//! errors are currently found while evaluating. Recomputation (§7.3) is by memo: a [`Memo`]
//! kept between evaluations skips each line whose text, result unit and inputs are unchanged.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use lemma_units::{
    BaseDim, Diag, Dim, DisplayOptions, Exp, Number, Quantity, System, Unit, UnitContext, db,
    format_quantity,
};
use num_bigint::BigInt;
use num_traits::{One, ToPrimitive};

use crate::RegionResult;
use crate::ast::{Expr, Region, RelOp, StepMark};
use crate::linear::parse_region;
use crate::numeric;

mod calculus;
mod isolate;
mod steps;
mod system;

/// Solver mode (SPEC-001 §7.8). Modes never change values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Standard severities, steps shown.
    Student,
    /// Strict severities.
    Engineer,
}

/// Diagnostics promoted to errors in Engineer mode (§7.8).
pub use crate::diag::ENGINEER_ERRORS as ENGINEER_PROMOTED;

/// Notebook settings relevant to evaluation and display.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Unit system for display and variant resolution.
    pub system: System,
    /// Solver mode.
    pub mode: Mode,
    /// Unit-resolution context.
    pub units: UnitContext,
    /// Display options.
    pub display: DisplayOptions,
    /// Unit system of the second value shown beside each result (dual units, BLUEPRINT §2.4).
    pub secondary: Option<System>,
    /// Show the substitution line under formulas (Student mode; a calc report).
    pub working: bool,
    /// Check steps of working (`= …` lines) against the line above, and hide the result of the
    /// line they start from ("check my work", Student mode). Off: steps show their values.
    pub check_work: bool,
    /// Exam mode (BLUEPRINT §2.4): a teacher's setting that turns the helps off. No working
    /// lines, no unit chains, steps neither checked nor evaluated. It wins over `showWorking`
    /// and `checkWork`.
    pub exam: bool,
    /// Show the steps that solve an equation (BLUEPRINT §2.4): in exports and the command line.
    /// On by default in Student mode; the playground offers them on demand in Engineer mode.
    pub show_steps: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            system: System::Si,
            mode: Mode::Engineer,
            units: UnitContext::default(),
            display: DisplayOptions::default(),
            secondary: None,
            working: false,
            check_work: false,
            exam: false,
            show_steps: false,
        }
    }
}

impl Settings {
    /// Builds settings from `key = value` pairs. Keys: `unitSystem`, `mode`,
    /// `secondaryUnitSystem` (`SI`, `SI-mm`, `US` or `none`; by default the other system in
    /// Engineer mode and none in Student mode), `pressureReference` (Pa), `sigFigs`,
    /// `exactDigits`, `unitVariant.<name>`, `showWorking` and `checkWork` (`true`/`false`; by
    /// default on in Student mode), `showSteps` (the same), `examMode` (`true`/`false`; turns
    /// them all off).
    pub fn from_pairs(pairs: &[(String, String)]) -> Result<Settings, String> {
        let mut s = Settings::default();
        let mut secondary: Option<Option<System>> = None;
        let mut working: Option<bool> = None;
        let mut check_work: Option<bool> = None;
        let mut show_steps: Option<bool> = None;
        for (k, v) in pairs {
            let bad = || format!("invalid value `{v}` for setting `{k}`");
            match k.as_str() {
                "unitSystem" => s.system = System::parse(v).ok_or_else(bad)?,
                "showWorking" => working = Some(v.parse().map_err(|_| bad())?),
                "checkWork" => check_work = Some(v.parse().map_err(|_| bad())?),
                "showSteps" => show_steps = Some(v.parse().map_err(|_| bad())?),
                "examMode" => s.exam = v.parse().map_err(|_| bad())?,
                "secondaryUnitSystem" => {
                    secondary = Some(match v.as_str() {
                        "none" | "" => None,
                        other => Some(System::parse(other).ok_or_else(bad)?),
                    })
                }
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
        s.secondary = match secondary {
            Some(explicit) => explicit,
            None if s.mode == Mode::Engineer => Some(match s.system {
                System::Us => System::Si,
                System::Si | System::SiMm => System::Us,
            }),
            None => None,
        };
        s.working = working.unwrap_or(s.mode == Mode::Student);
        s.check_work = check_work.unwrap_or(s.mode == Mode::Student);
        s.show_steps = show_steps.unwrap_or(s.mode == Mode::Student);
        if s.exam {
            s.working = false;
            s.check_work = false;
            s.show_steps = false;
        }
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

/// The same input to a line: equal quantities and truth values, the same function definition.
impl PartialEq for Binding {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Binding::Errored, Binding::Errored) => true,
            (Binding::Value(Value::Q(a)), Binding::Value(Value::Q(b))) => a == b,
            (Binding::Value(Value::Bool(a)), Binding::Value(Value::Bool(b))) => a == b,
            (Binding::Value(Value::Func(a)), Binding::Value(Value::Func(b))) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// A name as a line sees it, or leaves it: its binding and the text its value shows.
type NameState = (String, Option<Binding>, Option<String>);

fn name_states(names: &[String], env: &Env, shown: &HashMap<String, String>) -> Vec<NameState> {
    names
        .iter()
        .map(|n| (n.clone(), env.vars.get(n).cloned(), shown.get(n).cloned()))
        .collect()
}

/// Results of earlier evaluations, kept between them so that a line whose text, result unit
/// and inputs (the values of the names it uses) are unchanged is not evaluated again
/// (SPEC-001 §7.3). Each line is still visited in reading order; an unchanged one costs a
/// lookup. Only the last evaluation's lines are kept, per settings.
#[derive(Default)]
pub struct Memo {
    /// One table per settings, most recently used first; at most four.
    tables: Vec<(Settings, MemoTable)>,
    reused: usize,
}

impl Memo {
    /// Lines the last evaluation took from the memo instead of evaluating them.
    pub fn reused(&self) -> usize {
        self.reused
    }

    fn table(&mut self, settings: &Settings) -> &mut MemoTable {
        match self.tables.iter().position(|t| t.0 == *settings) {
            Some(k) => {
                let t = self.tables.remove(k);
                self.tables.insert(0, t);
            }
            None => {
                self.tables
                    .insert(0, (settings.clone(), MemoTable::default()));
                self.tables.truncate(4);
            }
        }
        let t = &mut self.tables[0].1;
        t.old = std::mem::take(&mut t.new);
        t
    }
}

#[derive(Default)]
struct MemoTable {
    /// Entries of the evaluation before, by line text.
    old: HashMap<String, Vec<MemoEntry>>,
    /// Entries of this evaluation.
    new: HashMap<String, Vec<MemoEntry>>,
}

#[derive(Clone)]
struct MemoEntry {
    unit: Option<String>,
    /// Whether the line heads steps of working.
    head: bool,
    inputs: Vec<NameState>,
    result: RegionResult,
    /// The names the line defines, as it leaves them.
    effects: Vec<NameState>,
}

impl MemoTable {
    fn find(
        &self,
        text: &str,
        unit: Option<&str>,
        head: bool,
        inputs: &[NameState],
    ) -> Option<MemoEntry> {
        [&self.new, &self.old]
            .iter()
            .filter_map(|m| m.get(text))
            .flatten()
            .find(|e| e.unit.as_deref() == unit && e.head == head && e.inputs == inputs)
            .cloned()
    }

    fn keep(&mut self, text: &str, e: MemoEntry) {
        let list = self.new.entry(text.to_string()).or_default();
        if !list
            .iter()
            .any(|x| x.unit == e.unit && x.head == e.head && x.inputs == e.inputs)
        {
            list.push(e);
        }
    }
}

/// The names a line reads and the names it defines, for lines worth keeping in the memo.
/// Steps of working are not kept: they read the line above and every number typed above.
fn memo_names(r: &Region) -> Option<(Vec<String>, Vec<String>)> {
    match r {
        Region::Define { name, expr, .. } => {
            let mut reads = expr.free_names();
            reads.push(name.clone());
            Some((reads, vec![name.clone()]))
        }
        Region::Solve {
            unknowns,
            constraints,
        } => {
            let writes: Vec<String> = unknowns.iter().map(|u| u.0.clone()).collect();
            let mut reads = writes.clone();
            for e in constraints
                .iter()
                .chain(unknowns.iter().filter_map(|u| u.1.as_ref()))
            {
                reads.extend(e.free_names());
            }
            Some((reads, writes))
        }
        Region::Evaluate(e) => Some((e.free_names(), Vec::new())),
        _ => None,
    }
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
            // `800 N/m` with a mass `m` defined (marked `[?N/m]` by the sheet).
            Expr::WithUnit(inner, text) if text.starts_with('?') => {
                let (n, u) = (
                    crate::pretty::plain(&crate::pretty::expr(inner, 0)),
                    &text[1..],
                );
                let k = u.rfind('/').unwrap_or(0);
                let name =
                    u[k + 1..].trim_end_matches(|c: char| "⁰¹²³⁴⁵⁶⁷⁸⁹⁻^-0123456789".contains(c));
                Err(d(
                    "E-UNIT-OR-NAME",
                    format!(
                        "`{name}` is a unit and also a name defined above, so `{n} {u}` has two readings: write {n}[{u}] for the unit, or ({n} {}){} for the name",
                        &u[..k],
                        &u[k..]
                    ),
                ))
            }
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
            Expr::Integral { var, lo, hi, body } => q(self.integral(var, lo, hi, body, env)?),
            Expr::Sum { var, lo, hi, body } => q(self.sum(var, lo, hi, body, env)?),
            Expr::Derivative { var, body } => q(self.derivative(var, body, env)?),
            Expr::Root { var, body, range } => {
                let start = match range {
                    Some((lo, hi)) => {
                        let (a, b) = self.limits(lo, hi, env)?;
                        Start::Range(a, b)
                    }
                    None => self.start_of(var, None, &[body], env)?,
                };
                q(self.root(var, body, start, env)?)
            }
        }
    }

    /// Limits of an integral or a search range: a plain 0 takes the other end's unit (`0 … L`).
    fn limits(&mut self, lo: &Expr, hi: &Expr, env: &Env) -> Result<(Quantity, Quantity), Diag> {
        let (mut a, mut b) = (self.quantity(lo, env)?, self.quantity(hi, env)?);
        let zero = |q: &Quantity| q.dim == Dim::DIMENSIONLESS && q.value.is_zero();
        if zero(&a) {
            a = Quantity {
                value: a.value.clone(),
                point: false,
                ..b.clone()
            };
        } else if zero(&b) {
            b = Quantity {
                value: b.value.clone(),
                point: false,
                ..a.clone()
            };
        }
        if !a.dim.compatible(&b.dim) {
            return Err(d(
                "E-DIM-LIMITS",
                format!(
                    "the limits are {} and {}",
                    a.dim.describe(),
                    b.dim.describe()
                ),
            ));
        }
        let (fa, fb) = (a.value.to_f64(), b.value.to_f64());
        if !(fa.is_finite() && fb.is_finite()) {
            return Err(d("E-DOMAIN", "the limits must be finite numbers"));
        }
        Ok((a, b))
    }

    /// `∫_lo^hi body dvar`: adaptive Gauss–Kronrod in SI; the result carries body·var units.
    fn integral(
        &mut self,
        var: &str,
        lo: &Expr,
        hi: &Expr,
        body: &Expr,
        env: &Env,
    ) -> Result<Quantity, Diag> {
        let (a, b) = self.limits(lo, hi, env)?;
        let like = Quantity {
            point: false,
            kind: None,
            ..b.clone()
        };
        let (fa, fb) = (a.value.to_f64(), b.value.to_f64());
        let mut local = env.clone();
        // The integrand's dimension (and its warnings, once) from the midpoint.
        bind(&mut local, var, &like, 0.5 * (fa + fb));
        let dim = self.quantity(body, &local)?.dim;
        let settings = self.settings;
        let mut f = |t: f64| -> Result<f64, Diag> {
            bind(&mut local, var, &like, t);
            let q = Ctx {
                settings,
                diags: Vec::new(),
            }
            .quantity(body, &local)?;
            let v = q.value.to_f64();
            if !q.dim.compatible(&dim) || !v.is_finite() {
                return Err(d(
                    "E-DOMAIN",
                    format!(
                        "the integrand is undefined or changes dimension at {var} = {} (SI)",
                        lemma_units::float_text(t)
                    ),
                ));
            }
            Ok(v)
        };
        let (v, err) = numeric::integrate(&mut f, fa, fb, 1e-10)?;
        if err > 1e-6 * v.abs().max(f64::MIN_POSITIVE) {
            self.diags.push(d(
                "W-INTEGRAL-ACCURACY",
                format!(
                    "the integral is uncertain by about {}% (the integrand may jump or blow up)",
                    percent(err, v)
                ),
            ));
        }
        let value = Quantity {
            value: Number::Float(v),
            dim,
            point: false,
            kind: None,
        };
        value.times(&unit_of(&like), &mut self.diags)
    }

    /// `Σ_{var=lo}^{hi} body`, exactly.
    fn sum(
        &mut self,
        var: &str,
        lo: &Expr,
        hi: &Expr,
        body: &Expr,
        env: &Env,
    ) -> Result<Quantity, Diag> {
        let whole = |q: Quantity| {
            q.value
                .as_integer()
                .filter(|_| q.dim == Dim::DIMENSIONLESS)
                .and_then(|n| n.to_i64())
                .ok_or_else(|| d("E-DOMAIN", "the limits of a sum must be whole numbers"))
        };
        let (a, b) = (
            whole(self.quantity(lo, env)?)?,
            whole(self.quantity(hi, env)?)?,
        );
        if b.saturating_sub(a) > 100_000 {
            return Err(d("E-DOMAIN", "a sum of more than 100000 terms"));
        }
        let mut local = env.clone();
        let mut total: Option<Quantity> = None;
        for k in a..=b {
            local.vars.insert(
                var.to_string(),
                Binding::Value(Value::Q(Quantity::number(Number::int(k)))),
            );
            let t = self.quantity(body, &local)?;
            total = Some(match total {
                None => t,
                Some(s) => s.plus(&t)?,
            });
        }
        Ok(total.unwrap_or_else(|| Quantity::number(Number::int(0))))
    }

    /// `d/dvar(body)` at the current value of `var` (Ridders' extrapolation).
    fn derivative(&mut self, var: &str, body: &Expr, env: &Env) -> Result<Quantity, Diag> {
        let x = match self.lookup(var, env) {
            Ok(Value::Q(q)) => q,
            Ok(_) => return Err(d("E-DOMAIN", format!("`{var}` is not a number"))),
            Err(_) => {
                return Err(d(
                    "E-UNDEFINED",
                    format!("define `{var}` above: the derivative is taken at its value"),
                ));
            }
        };
        let dim = self.quantity(body, env)?.dim;
        let x0 = x.value.to_f64();
        let like = Quantity {
            kind: None,
            ..x.clone()
        };
        let mut local = env.clone();
        let settings = self.settings;
        let mut f = |t: f64| -> Result<f64, Diag> {
            bind(&mut local, var, &like, t);
            let v = Ctx {
                settings,
                diags: Vec::new(),
            }
            .quantity(body, &local)?
            .value
            .to_f64();
            if v.is_finite() {
                Ok(v)
            } else {
                Err(d(
                    "E-DOMAIN",
                    "the expression is undefined next to this point",
                ))
            }
        };
        let h = if x0 == 0.0 { 1e-3 } else { 0.1 * x0.abs() };
        let (v, _) = numeric::derivative(&mut f, x0, h)?;
        let value = Quantity {
            value: Number::Float(v),
            dim,
            point: false,
            kind: None,
        };
        value.divided_by(&unit_of(&like), &mut self.diags)
    }

    /// Where a search for `var` starts: its guess, its current value, or 1 in the dimension
    /// inferred from `exprs` (with `W-SOLVE-DEFAULT-GUESS`).
    fn start_of(
        &mut self,
        var: &str,
        guess: Option<&Expr>,
        exprs: &[&Expr],
        env: &Env,
    ) -> Result<Start, Diag> {
        let given = match guess {
            Some(g) => Some(self.quantity(g, env)?),
            None => match env.vars.get(var) {
                Some(Binding::Value(Value::Q(q))) => Some(q.clone()),
                _ => None,
            },
        };
        match given {
            Some(q) if q.dim != Dim::DIMENSIONLESS => Ok(Start::Guess(q)),
            given => {
                let dims = self.infer_dims(&[var.to_string()], exprs, env)?;
                let value = given.map_or(Number::int(1), |q| q.value);
                if guess.is_none() {
                    self.diags.push(d(
                        "W-SOLVE-DEFAULT-GUESS",
                        format!(
                            "no guess for `{var}`: starting from {} in SI; define `{var}` above or give a range",
                            lemma_units::float_text(value.to_f64())
                        ),
                    ));
                }
                Ok(Start::Guess(Quantity {
                    value,
                    dim: dims[0],
                    point: false,
                    kind: None,
                }))
            }
        }
    }

    /// `lhs − rhs` of an equation (or the expression itself), and the size of its terms, with
    /// `var` set to `v` (SI). `None` where it cannot be evaluated.
    fn residual(
        &self,
        body: &Expr,
        local: &mut Env,
        var: &str,
        like: &Quantity,
        v: f64,
    ) -> Option<(f64, f64)> {
        bind(local, var, like, v);
        residual_in(self.settings, body, local)
    }

    /// The value of `var` where `body` (an equation `a ⩵ b`, or an expression) is zero:
    /// Brent on a sign change in the range or nearest the guess, else Levenberg–Marquardt (for
    /// roots that touch zero without crossing it).
    fn root(&mut self, var: &str, body: &Expr, start: Start, env: &Env) -> Result<Quantity, Diag> {
        let mut local = env.clone();
        let (like, guess, bracket) = match start {
            Start::Range(a, b) => {
                let like = Quantity {
                    point: false,
                    kind: None,
                    ..b.clone()
                };
                let (fa, fb) = (a.value.to_f64(), b.value.to_f64());
                let mut g = |v: f64| self.residual(body, &mut local, var, &like, v).map(|r| r.0);
                let bracket = numeric::scan_bracket(&mut g, fa, fb, 200);
                if bracket.is_none() {
                    return Err(d(
                        "E-SOLVE-NO-CONVERGE",
                        format!(
                            "no solution for `{var}` in this range (the two sides never cross)"
                        ),
                    ));
                }
                (like, 0.5 * (fa + fb), bracket)
            }
            Start::Guess(q) => {
                let x0 = q.value.to_f64();
                let like = Quantity { kind: None, ..q };
                let scale = if x0 == 0.0 { 1.0 } else { x0.abs() };
                let mut g = |v: f64| self.residual(body, &mut local, var, &like, v).map(|r| r.0);
                let bracket = numeric::bracket_near(&mut g, x0, scale);
                (like, x0, bracket)
            }
        };
        // The size against which "zero" is judged: the terms at the start, and at the answer.
        let size_at = |v: f64, local: &mut Env| {
            bind(local, var, &like, v);
            residual_in(self.settings, body, local).map_or(0.0, |r| r.0.abs().max(r.1))
        };
        let mut size = size_at(guess, &mut local);
        let found = match bracket {
            Some((a, b, fa, fb)) => {
                size = size.max(fa.abs()).max(fb.abs());
                let mut g = |v: f64| self.residual(body, &mut local, var, &like, v).map(|r| r.0);
                numeric::brent(&mut g, a, b, fa, fb)
            }
            None => {
                let s = if guess == 0.0 { 1.0 } else { guess.abs() };
                let r0 = size.max(f64::MIN_POSITIVE);
                let mut g = |u: &[f64]| {
                    self.residual(body, &mut local, var, &like, u[0] * s)
                        .map(|r| vec![r.0 / r0])
                };
                numeric::solve_system(&mut g, &[guess / s], 200).map(|sol| sol.x[0] * s)
            }
        };
        let accepted = found.filter(|&v| {
            let at = self.residual(body, &mut local, var, &like, v);
            at.is_some_and(|(res, terms)| {
                res.abs() <= 1e-8 * terms.max(size).max(f64::MIN_POSITIVE)
            })
        });
        match accepted {
            Some(v) => Ok(Quantity {
                value: Number::Float(v),
                ..like
            }),
            None => Err(d(
                "E-SOLVE-NO-CONVERGE",
                format!("no solution found for `{var}`; try another guess or give a range"),
            )),
        }
    }

    /// A solve block (SPEC-001 §8): one unknown and one equation goes through [`Self::root`];
    /// systems through Levenberg–Marquardt on unknowns scaled by their guesses.
    fn solve_block(
        &mut self,
        unknowns: &[(String, Option<Expr>)],
        constraints: &[Expr],
        env: &Env,
    ) -> Result<Vec<(String, Quantity)>, Diag> {
        let names: Vec<String> = unknowns.iter().map(|u| u.0.clone()).collect();
        if constraints.len() < unknowns.len() {
            return Err(d(
                "E-SOLVE-COUNT",
                format!(
                    "{} unknowns need at least {} equations, got {}",
                    unknowns.len(),
                    unknowns.len(),
                    constraints.len()
                ),
            ));
        }
        let exprs: Vec<&Expr> = constraints.iter().collect();
        if let ([(name, guess)], [one]) = (unknowns, constraints) {
            let start = self.start_of(name, guess.as_ref(), &exprs, env)?;
            return Ok(vec![(name.clone(), self.root(name, one, start, env)?)]);
        }
        // Guesses: given, the current value, or none (dimension inferred, value 1).
        let mut given: Vec<Option<Quantity>> = Vec::new();
        for (name, guess) in unknowns {
            given.push(match guess {
                Some(g) => Some(self.quantity(g, env)?),
                None => match env.vars.get(name) {
                    Some(Binding::Value(Value::Q(q))) => Some(q.clone()),
                    _ => None,
                },
            });
        }
        let open: Vec<String> = names
            .iter()
            .zip(&given)
            .filter(|(_, g)| g.as_ref().is_none_or(|q| q.dim == Dim::DIMENSIONLESS))
            .map(|(n, _)| n.clone())
            .collect();
        let mut known = env.clone();
        for (n, g) in names.iter().zip(&given) {
            if let Some(q) = g.as_ref().filter(|q| q.dim != Dim::DIMENSIONLESS) {
                known
                    .vars
                    .insert(n.clone(), Binding::Value(Value::Q(q.clone())));
            }
        }
        let inferred = if open.is_empty() {
            Vec::new()
        } else {
            self.infer_dims(&open, &exprs, &known)?
        };
        let mut likes = Vec::new();
        let mut defaulted = Vec::new();
        for (n, g) in names.iter().zip(&given) {
            let dim = open.iter().position(|o| o == n).map(|i| inferred[i]);
            likes.push(match (g, dim) {
                (Some(q), None) => Quantity {
                    kind: None,
                    ..q.clone()
                },
                (Some(q), Some(dim)) => Quantity {
                    value: q.value.clone(),
                    dim,
                    point: false,
                    kind: None,
                },
                (None, dim) => {
                    defaulted.push(n.clone());
                    Quantity {
                        value: Number::int(1),
                        dim: dim.unwrap_or(Dim::DIMENSIONLESS),
                        point: false,
                        kind: None,
                    }
                }
            });
        }
        if !defaulted.is_empty() {
            self.diags.push(d(
                "W-SOLVE-DEFAULT-GUESS",
                format!(
                    "no guess for {}: starting from 1 in SI; define them above or write `x ← guess`",
                    defaulted.join(", ")
                ),
            ));
        }
        let x0: Vec<f64> = likes.iter().map(|q| q.value.to_f64()).collect();
        let scales: Vec<f64> = x0
            .iter()
            .map(|v| if *v == 0.0 { 1.0 } else { v.abs() })
            .collect();
        let settings = self.settings;
        let mut local = env.clone();
        let eval_at = |x: &[f64], local: &mut Env| -> Option<Vec<(f64, f64)>> {
            for ((n, like), v) in names.iter().zip(&likes).zip(x) {
                bind(local, n, like, *v);
            }
            constraints
                .iter()
                .map(|c| residual_in(settings, c, local))
                .collect()
        };
        let sizes: Vec<f64> = match eval_at(&x0, &mut local) {
            Some(r) => r
                .iter()
                .map(|(res, t)| res.abs().max(*t))
                .map(|s| if s > 0.0 { s } else { 1.0 })
                .collect(),
            None => {
                return Err(d(
                    "E-SOLVE-NO-CONVERGE",
                    "the equations cannot be evaluated at the guess; give other guesses (`x ← …`)",
                ));
            }
        };
        let mut f = |u: &[f64]| -> Option<Vec<f64>> {
            let x: Vec<f64> = u.iter().zip(&scales).map(|(a, s)| a * s).collect();
            let r = eval_at(&x, &mut local)?;
            Some(r.iter().zip(&sizes).map(|((res, _), s)| res / s).collect())
        };
        let u0: Vec<f64> = x0.iter().zip(&scales).map(|(a, s)| a / s).collect();
        let sol = numeric::solve_system(&mut f, &u0, 200)
            .ok_or_else(|| d("E-SOLVE-NO-CONVERGE", "the solver could not continue"))?;
        let x: Vec<f64> = sol.x.iter().zip(&scales).map(|(a, s)| a * s).collect();
        let ok = eval_at(&x, &mut local).is_some_and(|r| {
            r.iter()
                .zip(&sizes)
                .all(|((res, terms), s)| res.abs() <= 1e-9 * terms.max(*s))
        });
        if !ok {
            return Err(d(
                "E-SOLVE-NO-CONVERGE",
                format!(
                    "no solution found (the equations still differ by about {}%); try other guesses",
                    percent(sol.residual, 1.0)
                ),
            ));
        }
        Ok(names
            .into_iter()
            .zip(likes)
            .zip(x)
            .map(|((n, like), v)| {
                (
                    n,
                    Quantity {
                        value: Number::Float(v),
                        ..like
                    },
                )
            })
            .collect())
    }

    /// Dimensions of the `unknowns` that make the `exprs` consistent (SPEC-001 §8.4): every
    /// sum, difference and equation equates two dimensions, each linear in the unknowns'
    /// dimension vectors; the linear systems (one per base dimension, angle ignored) are solved
    /// by elimination. Unknowns left free are plain numbers.
    fn infer_dims(
        &mut self,
        unknowns: &[String],
        exprs: &[&Expr],
        env: &Env,
    ) -> Result<Vec<Dim>, Diag> {
        let mut inf = Infer {
            unknowns,
            eqs: Vec::new(),
        };
        for e in exprs {
            inf.form(self.settings, e, env, &HashMap::new(), true);
        }
        let n = unknowns.len();
        let mut exps = vec![[0.0f64; 8]; n];
        for (b, _) in BaseDim::ALL.iter().enumerate().take(7) {
            // Rows: k·D = −c for this base dimension.
            let mut rows: Vec<Vec<f64>> = inf
                .eqs
                .iter()
                .filter(|f| f.k.iter().any(|v| *v != 0.0) || f.c[b] != 0.0)
                .map(|f| {
                    let mut r = f.k.clone();
                    r.push(-f.c[b]);
                    r
                })
                .collect();
            let mut pivots = Vec::new();
            let mut row = 0;
            for col in 0..n {
                let Some(p) = (row..rows.len())
                    .max_by(|&i, &j| rows[i][col].abs().total_cmp(&rows[j][col].abs()))
                else {
                    break;
                };
                if rows[p][col].abs() < 1e-9 {
                    continue;
                }
                rows.swap(row, p);
                let pv = rows[row][col];
                for v in rows[row].iter_mut() {
                    *v /= pv;
                }
                for i in 0..rows.len() {
                    if i != row && rows[i][col] != 0.0 {
                        let k = rows[i][col];
                        for c in 0..=n {
                            rows[i][c] -= k * rows[row][c];
                        }
                    }
                }
                pivots.push((row, col));
                row += 1;
            }
            if rows[row..].iter().any(|r| r[n].abs() > 1e-9) {
                return Err(d(
                    "E-DIM-SOLVE-INCONSISTENT",
                    "the equations need different dimensions for the same unknown (their units do not fit together)",
                ));
            }
            for (r, c) in pivots {
                exps[c][b] = rows[r][n];
            }
        }
        exps.iter()
            .map(|e| {
                let mut dim = Dim::DIMENSIONLESS;
                for (b, base) in BaseDim::ALL.iter().enumerate().take(7) {
                    let twelfths = (e[b] * 12.0).round() as i64;
                    if twelfths == 0 {
                        continue;
                    }
                    let exp = Exp::new(twelfths, 12)
                        .map_err(|_| d("E-DIM-SOLVE-INCONSISTENT", "unusable dimension"))?;
                    dim = dim
                        .mul(
                            &Dim::base(*base)
                                .pow(exp)
                                .map_err(|_| d("E-DIM-SOLVE-INCONSISTENT", "unusable dimension"))?,
                        )
                        .map_err(|_| d("E-DIM-SOLVE-INCONSISTENT", "unusable dimension"))?;
                }
                Ok(dim)
            })
            .collect()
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
                // A unit symbol read as a name (`30 K/R` with `R` defined): say how to write it.
                _ if db()
                    .parse(name, &self.settings.units, &mut Vec::new())
                    .is_ok() =>
                {
                    Err(d(
                        "E-UNDEFINED",
                        format!(
                            "`{name}` is not defined here; for the unit, put it in brackets: 30[{name}], or (30 {name})/…"
                        ),
                    ))
                }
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

/// `part` as a short percentage of `whole` (`0.3`, `12`), for messages.
fn percent(part: f64, whole: f64) -> String {
    let p = 100.0 * (part / whole.abs().max(f64::MIN_POSITIVE)).abs();
    lemma_units::float_text(if p >= 1.0 {
        p.round()
    } else {
        (p * 1000.0).round() / 1000.0
    })
}

/// Where a root search starts.
enum Start {
    /// Between two values.
    Range(Quantity, Quantity),
    /// Near a guess (its dimension is the unknown's).
    Guess(Quantity),
}

/// Sets `var` to `v` (SI) in the dimension of `like`.
fn bind(env: &mut Env, var: &str, like: &Quantity, v: f64) {
    env.vars.insert(
        var.to_string(),
        Binding::Value(Value::Q(Quantity {
            value: Number::Float(v),
            ..like.clone()
        })),
    );
}

/// One unit of `q`'s dimension (to give a result the units of `dx`).
fn unit_of(q: &Quantity) -> Quantity {
    Quantity {
        value: Number::int(1),
        dim: q.dim,
        point: false,
        kind: None,
    }
}

/// `lhs − rhs` of an equation `a ⩵ b` (or the value of an expression), and the size of its
/// sides, in SI. `None` where it cannot be evaluated or the sides do not fit together.
fn residual_in(settings: &Settings, body: &Expr, env: &Env) -> Option<(f64, f64)> {
    let mut cx = Ctx {
        settings,
        diags: Vec::new(),
    };
    let (l, r) = match body {
        Expr::Compare(a, chain) if chain.len() == 1 && chain[0].0 == RelOp::Eq => {
            let (lhs, rhs) = (
                cx.quantity(a, env).ok()?,
                cx.quantity(&chain[0].1, env).ok()?,
            );
            if !lhs.dim.compatible(&rhs.dim) {
                return None;
            }
            (lhs.value.to_f64(), rhs.value.to_f64())
        }
        e => (cx.quantity(e, env).ok()?.value.to_f64(), 0.0),
    };
    let res = l - r;
    res.is_finite().then_some((res, l.abs().max(r.abs())))
}

/// A dimension as `c + Σ kᵢ·Dᵢ`: a constant exponent vector plus multiples of the unknowns'
/// dimensions (SPEC-001 §8.4).
#[derive(Clone, Debug)]
struct Form {
    c: [f64; 8],
    k: Vec<f64>,
}

impl Form {
    fn zero(n: usize) -> Form {
        Form {
            c: [0.0; 8],
            k: vec![0.0; n],
        }
    }

    fn of(dim: &Dim, n: usize) -> Form {
        let mut f = Form::zero(n);
        for (c, e) in f.c.iter_mut().zip(dim.exps()) {
            *c = f64::from(e.num()) / f64::from(e.den());
        }
        f
    }

    fn unknown(i: usize, n: usize) -> Form {
        let mut f = Form::zero(n);
        f.k[i] = 1.0;
        f
    }

    fn combine(&self, o: &Form, s: f64) -> Form {
        Form {
            c: std::array::from_fn(|b| self.c[b] + s * o.c[b]),
            k: self.k.iter().zip(&o.k).map(|(a, b)| a + s * b).collect(),
        }
    }

    /// A plain number whatever the unknowns are (an angle counts as one).
    fn is_zero(&self) -> bool {
        self.c[..7].iter().chain(&self.k).all(|v| *v == 0.0)
    }

    fn scaled(&self, p: f64) -> Form {
        Form {
            c: self.c.map(|v| v * p),
            k: self.k.iter().map(|v| v * p).collect(),
        }
    }
}

/// Collects the dimension equations of expressions with unknowns.
struct Infer<'u> {
    unknowns: &'u [String],
    /// Forms that must be zero.
    eqs: Vec<Form>,
}

impl Infer<'_> {
    /// The dimension of `e` as a [`Form`]. `top`: names in `unknowns` are the unknowns here
    /// (inside a function's body, names are the function's own). `None`: not determinable.
    fn form(
        &mut self,
        settings: &Settings,
        e: &Expr,
        env: &Env,
        params: &HashMap<String, Form>,
        top: bool,
    ) -> Option<Form> {
        let n = self.unknowns.len();
        let involved = (top && self.unknowns.iter().any(|u| e.mentions(u)))
            || params.keys().any(|p| e.mentions(p));
        if !involved {
            let q = Ctx {
                settings,
                diags: Vec::new(),
            }
            .quantity(e, env)
            .ok()?;
            return Some(Form::of(&q.dim, n));
        }
        let sub = |me: &mut Self, x: &Expr| me.form(settings, x, env, params, top);
        let both = |a: Option<Form>, b: Option<Form>, s: f64| match (a, b) {
            (Some(a), Some(b)) => Some(a.combine(&b, s)),
            _ => None,
        };
        match e {
            Expr::Ident(name) => params.get(name).cloned().or_else(|| {
                top.then(|| self.unknowns.iter().position(|u| u == name))
                    .flatten()
                    .map(|i| Form::unknown(i, n))
            }),
            Expr::Num(_) => Some(Form::zero(n)),
            Expr::Hole => None,
            Expr::WithUnit(x, u) => {
                let unit = db().parse(u, &settings.units, &mut Vec::new()).ok()?;
                Some(sub(self, x)?.combine(&Form::of(&unit.dim, n), 1.0))
            }
            Expr::Degree(x) | Expr::Neg(x) | Expr::Percent(x) | Expr::Factorial(x) => sub(self, x),
            Expr::Add(a, b) | Expr::Sub(a, b) => {
                let (fa, fb) = (sub(self, a), sub(self, b));
                match (fa, fb) {
                    (Some(fa), Some(fb)) => {
                        self.eqs.push(fa.combine(&fb, -1.0));
                        Some(fa)
                    }
                    (Some(f), None) | (None, Some(f)) => Some(f),
                    (None, None) => None,
                }
            }
            Expr::Mul(a, b) => {
                let fa = sub(self, a);
                both(fa, sub(self, b), 1.0)
            }
            Expr::Div(a, b) => {
                let fa = sub(self, a);
                both(fa, sub(self, b), -1.0)
            }
            Expr::PowLit(a, p) => Some(sub(self, a)?.scaled(*p as f64)),
            Expr::Pow(a, b) => {
                if self.unknowns.iter().any(|u| b.mentions(u))
                    || params.keys().any(|p| b.mentions(p))
                {
                    // `e^(−t/τ)`: the exponent is a plain number, and so is the power of one.
                    if let Some(f) = sub(self, b) {
                        self.eqs.push(f);
                    }
                    let base = sub(self, a)?;
                    return base.is_zero().then_some(base);
                }
                let p = Ctx {
                    settings,
                    diags: Vec::new(),
                }
                .quantity(b, env)
                .ok()?
                .value
                .to_f64();
                Some(sub(self, a)?.scaled(p))
            }
            Expr::Sqrt(a) => Some(sub(self, a)?.scaled(0.5)),
            Expr::Call(name, args) => match (name.as_str(), args.as_slice()) {
                ("sqrt", [a]) => Some(sub(self, a)?.scaled(0.5)),
                ("abs", [a]) => sub(self, a),
                _ => {
                    for a in args {
                        if let Some(f) = sub(self, a) {
                            self.eqs.push(f);
                        }
                    }
                    Some(Form::zero(n))
                }
            },
            Expr::ApplyOrMul(name, args) => match env.vars.get(name) {
                Some(Binding::Value(Value::Func(f))) => {
                    let f = Rc::clone(f);
                    let mut inner = HashMap::new();
                    for (p, a) in f.params.iter().zip(args) {
                        inner.insert(p.clone(), sub(self, a)?);
                    }
                    self.form(settings, &f.body, &f.env, &inner, false)
                }
                _ => {
                    let [arg] = args.as_slice() else {
                        return None;
                    };
                    let fname = sub(self, &Expr::Ident(name.clone()));
                    both(fname, sub(self, arg), 1.0)
                }
            },
            Expr::Compare(a, chain) => {
                let mut prev = sub(self, a);
                for (_, x) in chain {
                    let next = sub(self, x);
                    if let (Some(p), Some(q)) = (&prev, &next) {
                        self.eqs.push(p.combine(q, -1.0));
                    }
                    prev = next;
                }
                Some(Form::zero(n))
            }
            Expr::Integral { var, lo, hi, body } => {
                let (fl, fh) = (sub(self, lo), sub(self, hi));
                if let (Some(a), Some(b)) = (&fl, &fh) {
                    self.eqs.push(a.combine(b, -1.0));
                }
                let fx = fl.or(fh)?;
                let mut inner = params.clone();
                inner.insert(var.clone(), fx.clone());
                let fb = self.form(settings, body, env, &inner, top)?;
                Some(fb.combine(&fx, 1.0))
            }
            Expr::Sum { var, body, .. } => {
                let mut inner = params.clone();
                inner.insert(var.clone(), Form::zero(n));
                self.form(settings, body, env, &inner, top)
            }
            Expr::Derivative { var, body } => {
                let fb = sub(self, body);
                both(fb, sub(self, &Expr::Ident(var.clone())), -1.0)
            }
            Expr::Root { range, .. } => sub(self, &range.as_ref()?.0),
        }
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

/// The result in the secondary unit system, when dual units are on, the value has a unit, and
/// it reads differently from the main display.
fn secondary_text(q: &Quantity, shown: Option<&str>, settings: &Settings) -> Option<String> {
    let system = settings.secondary.filter(|s| *s != settings.system)?;
    if q.dim.compatible(&Dim::DIMENSIONLESS) {
        return None;
    }
    let plain = |t: &str| t.trim_start_matches("≈ ").to_string();
    let shown = shown.map(plain);
    // The secondary system's reading; if the value is already shown in it (`2 ft` typed in an SI
    // notebook), the notebook's own system gives the other reading (`609.6 mm`).
    [system, settings.system]
        .into_iter()
        .filter_map(|sys| format_quantity(q, None, sys, settings.display, &mut Vec::new()).ok())
        .map(|t| plain(&t))
        .find(|t| Some(t) != shown.as_ref())
}

/// A shown result (`12.5 kN`, `≈ 8.33×10⁶ mm⁴`, `30°`, `−2 m`) as an expression to put into a
/// formula.
fn literal(shown: &str) -> Option<Expr> {
    let t = shown.trim_start_matches("≈ ").trim();
    let (num, unit) = match t.split_once(' ') {
        Some((n, u)) => (n, Some(u)),
        None => (t, None),
    };
    let (num, degree) = match num.strip_suffix('°') {
        Some(n) => (n, true),
        None => (num, false),
    };
    let (negative, num) = match num.strip_prefix(['−', '-']) {
        Some(n) => (true, n),
        None => (false, num),
    };
    let num = match num.split_once("×10") {
        Some((m, e)) => {
            let exp: String = e
                .chars()
                .map(|c| match c {
                    '⁻' => Some('-'),
                    c => "⁰¹²³⁴⁵⁶⁷⁸⁹"
                        .chars()
                        .position(|s| s == c)
                        .map(|p| char::from(b'0' + p as u8)),
                })
                .collect::<Option<String>>()?;
            format!("{m}e{exp}")
        }
        None => num.to_string(),
    };
    Number::parse(&num)?;
    let mut e = Expr::Num(num);
    if degree {
        e = Expr::Degree(Box::new(e));
    }
    if let Some(u) = unit {
        e = Expr::WithUnit(Box::new(e), u.to_string());
    }
    Some(if negative { Expr::Neg(Box::new(e)) } else { e })
}

/// `e` with every name replaced by its shown value; `None` when a name has none (an error, a
/// true/false value) or the formula has a bound variable (integrals, roots …). `any`: something
/// was replaced.
fn substitute(
    e: &Expr,
    env: &Env,
    shown: &HashMap<String, String>,
    any: &mut bool,
) -> Option<Expr> {
    use Expr::*;
    let mut s = |x: &Expr| substitute(x, env, shown, any);
    let b = |x: Expr| Box::new(x);
    Some(match e {
        Ident(n) => match (env.vars.get(n), shown.get(n)) {
            (Some(Binding::Value(Value::Func(_))), _) => Ident(n.clone()),
            (_, Some(t)) => {
                let lit = literal(t)?;
                *any = true;
                lit
            }
            (Some(_), None) => return None,
            (None, None) => Ident(n.clone()), // π, e
        },
        Num(_) | Hole => e.clone(),
        WithUnit(a, u) => WithUnit(b(s(a)?), u.clone()),
        Degree(a) => Degree(b(s(a)?)),
        Neg(a) => Neg(b(s(a)?)),
        PowLit(a, n) => PowLit(b(s(a)?), *n),
        Sqrt(a) => Sqrt(b(s(a)?)),
        Factorial(a) => Factorial(b(s(a)?)),
        Percent(a) => Percent(b(s(a)?)),
        Add(x, y) => Add(b(s(x)?), b(s(y)?)),
        Sub(x, y) => Sub(b(s(x)?), b(s(y)?)),
        Mul(x, y) => Mul(b(s(x)?), b(s(y)?)),
        Div(x, y) => Div(b(s(x)?), b(s(y)?)),
        Pow(x, y) => Pow(b(s(x)?), b(s(y)?)),
        Call(n, args) => Call(n.clone(), args.iter().map(&mut s).collect::<Option<_>>()?),
        ApplyOrMul(n, args) => match env.vars.get(n) {
            Some(Binding::Value(Value::Func(_))) => {
                ApplyOrMul(n.clone(), args.iter().map(&mut s).collect::<Option<_>>()?)
            }
            _ => {
                let [arg] = args.as_slice() else {
                    return None;
                };
                Mul(b(s(&Ident(n.clone()))?), b(s(arg)?))
            }
        },
        Compare(x, chain) => Compare(
            b(s(x)?),
            chain
                .iter()
                .map(|(op, y)| Some((*op, s(y)?)))
                .collect::<Option<_>>()?,
        ),
        Integral { .. } | Sum { .. } | Derivative { .. } | Root { .. } => return None,
    })
}

/// A unit as symbols with integer powers: `kN·m/s²` → `[(kN, 1), (m, 1), (s, −2)]`.
fn unit_factors(text: &str) -> Option<Vec<(String, i32)>> {
    fn walk(e: &lemma_units::UExpr, power: i32, out: &mut Vec<(String, i32)>) -> Option<()> {
        use lemma_units::UExpr;
        match e {
            UExpr::Sym(s) => match out.iter_mut().find(|(x, _)| x == s) {
                Some((_, p)) => *p += power,
                None => out.push((s.clone(), power)),
            },
            UExpr::Num(_) => return None,
            UExpr::Mul(a, b) => {
                walk(a, power, out)?;
                walk(b, power, out)?;
            }
            UExpr::Div(a, b) => {
                walk(a, power, out)?;
                walk(b, -power, out)?;
            }
            UExpr::Pow(a, x) => {
                if x.den() != 1 {
                    return None;
                }
                walk(a, power * i32::from(x.num()), out)?;
            }
        }
        Some(())
    }
    let text = text.replace('\u{00B5}', "\u{03BC}");
    let parsed = lemma_units::parse_unit_expr(&text).ok()?;
    let mut out = Vec::new();
    walk(&parsed.expr, 1, &mut out)?;
    out.retain(|(_, p)| *p != 0);
    Some(out)
}

/// A conversion factor as written in a chain: exact when it has few digits (`25.4`, `3600`,
/// `0.3048`), otherwise to 6 significant digits; `None` if it would need an exponent.
fn factor_text(n: &Number) -> Option<String> {
    let d = lemma_units::to_decimal(n, 6, 9)?;
    if d.negative || d.exp.abs() > 12 {
        return None;
    }
    let digits = d.digits.to_string();
    Some(if d.exp >= 0 {
        format!("{digits}{}", "0".repeat(d.exp as usize))
    } else {
        let point = digits.len() as i64 + d.exp;
        if point > 0 {
            format!(
                "{}.{}",
                &digits[..point as usize],
                &digits[point as usize..]
            )
        } else {
            format!("0.{}{digits}", "0".repeat((-point) as usize))
        }
    })
}

/// Unit-conversion working (BLUEPRINT §2.4, factor-label method): a typed value times a factor
/// equal to 1 for each unit that changes, `12 in · 25.4 mm / 1 in`, or for `90 km/h` in m/s,
/// `· 1000 m / 1 km · 1 h / 3600 s`. Units pair up by dimension and power; a conversion that
/// does not split that way (`N·m` → `J`), or one with an offset (°C), gets none. Kept only when
/// it gives the shown result.
fn conversion_chain(
    lit: &Expr,
    settings: &Settings,
    value: &Quantity,
    result: &str,
) -> Option<crate::pretty::Pretty> {
    let Expr::WithUnit(num, from) = lit else {
        return None;
    };
    if !matches!(**num, Expr::Num(_)) {
        return None;
    }
    let shown = result.trim_start_matches("≈ ");
    let (_, to) = shown.split_once(' ')?;
    if to.trim() == from.trim() {
        return None;
    }
    let (a, b) = (unit_factors(from)?, unit_factors(to)?);
    let resolve = |s: &str| {
        db().parse(s, &settings.units, &mut Vec::new())
            .ok()
            .filter(|u| u.shift.is_none())
    };
    let one = Number::int(1);
    let mut used = vec![false; b.len()];
    let mut chain = lit.clone();
    let mut changed = false;
    for (sa, pa) in &a {
        let ua = resolve(sa)?;
        // Its partner: the unit of the same dimension and power on the other side.
        let k = (0..b.len()).find(|&k| {
            !used[k] && b[k].1 == *pa && resolve(&b[k].0).is_some_and(|ub| ub.dim == ua.dim)
        })?;
        used[k] = true;
        let sb = &b[k].0;
        if sb == sa {
            continue;
        }
        let ub = resolve(sb)?;
        // How many `sb` in one `sa`; the factor is `r sb / 1 sa` (or `1 sb / (1/r) sa` when r
        // is below 1), turned over when `sa` is in the denominator.
        let r = ua.scale.divide(&ub.scale)?;
        let (num_b, num_a) = if r.compare(&one) == Some(std::cmp::Ordering::Less) {
            ("1".to_string(), factor_text(&one.divide(&r)?)?)
        } else {
            (factor_text(&r)?, "1".to_string())
        };
        let q =
            |n: String, u: &str| Box::new(Expr::WithUnit(Box::new(Expr::Num(n)), u.to_string()));
        let mut factor = if *pa > 0 {
            Expr::Div(q(num_b, sb), q(num_a, sa))
        } else {
            Expr::Div(q(num_a, sa), q(num_b, sb))
        };
        if pa.abs() > 1 {
            factor = Expr::PowLit(Box::new(factor), i64::from(pa.abs()));
        }
        chain = Expr::Mul(Box::new(chain), Box::new(factor));
        changed = true;
    }
    if !changed || used.iter().any(|u| !u) {
        return None;
    }
    let mut cx = Ctx {
        settings,
        diags: Vec::new(),
    };
    let Value::Q(v) = cx.eval(&chain, &Env::default()).ok()? else {
        return None;
    };
    let (x, y) = (v.value.to_f64(), value.value.to_f64());
    let tol = if result.starts_with('≈') {
        0.5 * 10f64.powi(y.abs().log10().floor() as i32 - 3)
    } else {
        1e-12 * y.abs()
    };
    (v.dim.compatible(&value.dim) && (x - y).abs() <= tol).then(|| crate::pretty::expr(&chain, 0))
}

/// The substitution line of a formula (BLUEPRINT §2.4): its names replaced by their shown values,
/// kept only when it gives the shown result, so it is a step a student can check by hand.
fn working(
    e: &Expr,
    env: &Env,
    shown: &HashMap<String, String>,
    settings: &Settings,
    value: &Quantity,
    result: &str,
) -> Option<crate::pretty::Pretty> {
    let mut any = false;
    let sub = substitute(e, env, shown, &mut any)?;
    // A name alone (`σ ==`) becomes just its value: nothing to work out.
    let bare = |x: &Expr| match x {
        Expr::Num(_) => true,
        Expr::WithUnit(a, _) | Expr::Degree(a) | Expr::Neg(a) => {
            matches!(**a, Expr::Num(_) | Expr::Degree(_) | Expr::WithUnit(..))
        }
        _ => false,
    };
    // A value shown in another unit (`L == mm` with `L = 12 in`): the factor-label chain.
    if bare(&sub) || (!any && bare(e)) {
        return conversion_chain(if any { &sub } else { e }, settings, value, result);
    }
    if !any {
        return None;
    }
    let mut cx = Ctx {
        settings,
        diags: Vec::new(),
    };
    let Value::Q(v) = cx.eval(&sub, env).ok()? else {
        return None;
    };
    // The working must give the shown result: the same to the 4 digits shown when it is
    // rounded (`≈`), exactly otherwise.
    let (a, b) = (v.value.to_f64(), value.value.to_f64());
    let tol = if result.starts_with('≈') {
        0.5 * 10f64.powi(b.abs().log10().floor() as i32 - 3)
    } else {
        1e-12 * b.abs()
    };
    (v.dim.compatible(&value.dim) && (a - b).abs() <= tol).then(|| crate::pretty::expr(&sub, 0))
}

/// The numbers typed in an expression, as written.
fn numbers<'a>(e: &'a Expr, out: &mut Vec<&'a str>) {
    use Expr::*;
    match e {
        Num(s) => out.push(s),
        WithUnit(a, _)
        | Degree(a)
        | Neg(a)
        | PowLit(a, _)
        | Sqrt(a)
        | Factorial(a)
        | Percent(a) => numbers(a, out),
        Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => {
            numbers(a, out);
            numbers(b, out);
        }
        Call(_, args) | ApplyOrMul(_, args) => args.iter().for_each(|a| numbers(a, out)),
        Compare(a, chain) => {
            numbers(a, out);
            chain.iter().for_each(|(_, b)| numbers(b, out));
        }
        Ident(_) | Hole => {}
        Integral { body, lo, hi, .. } | Sum { body, lo, hi, .. } => {
            numbers(body, out);
            numbers(lo, out);
            numbers(hi, out);
        }
        Derivative { body, .. } => numbers(body, out),
        Root { .. } => {}
    }
}

/// The numbers typed in a region.
fn region_numbers<'a>(r: &'a Region, out: &mut Vec<&'a str>) {
    match r {
        Region::Define { expr, .. }
        | Region::Global { expr, .. }
        | Region::Evaluate(expr)
        | Region::Display(expr)
        | Region::Step { expr, .. } => numbers(expr, out),
        Region::Solve {
            unknowns,
            constraints,
        } => {
            constraints.iter().for_each(|c| numbers(c, out));
            unknowns
                .iter()
                .filter_map(|u| u.1.as_ref())
                .for_each(|g| numbers(g, out));
        }
    }
}

/// How far a step may be from the line above because of the digits written in it, as a
/// relative error: the sum, over its rounded numbers, of half a unit in the last digit. A
/// number is rounded when it has a decimal point or an exponent (`33.3`, `8.33e6`), or when it
/// is the whole line (`= 33 MPa`); other whole numbers are exact, and so is a number typed
/// above (an input `F = 12.5 kN` copied into the step). At least 2 significant digits count.
fn rounding(e: &Expr, typed: &[&str]) -> f64 {
    fn number(e: &Expr) -> bool {
        match e {
            Expr::Num(_) => true,
            Expr::WithUnit(a, _) | Expr::Neg(a) | Expr::Degree(a) => number(a),
            _ => false,
        }
    }
    fn walk(e: &Expr, whole: bool, typed: &[&str], tol: &mut f64) {
        use Expr::*;
        let walk = |e: &Expr, whole: bool, tol: &mut f64| walk(e, whole, typed, tol);
        match e {
            Num(s) if typed.contains(&s.as_str()) => {}
            Num(s) => {
                let (mantissa, exp) = match s.split_once(['e', 'E']) {
                    Some((m, _)) => (m, true),
                    None => (s.as_str(), false),
                };
                let point = mantissa.contains('.');
                if !(point || exp || whole) {
                    return;
                }
                // The mantissa's value, from its digits (no float parser: it would add 6 KB to
                // the engine).
                let mut v = 0.0f64;
                let mut decimals = None;
                for c in mantissa.chars() {
                    match c.to_digit(10) {
                        Some(d) => {
                            v = v * 10.0 + f64::from(d);
                            decimals = decimals.map(|k: i32| k + 1);
                        }
                        None if c == '.' => decimals = Some(0),
                        None => return,
                    }
                }
                let v = v / 10f64.powi(decimals.unwrap_or(0));
                if v == 0.0 {
                    return;
                }
                // Position of the last significant digit: decimals after the point, or the
                // trailing zeros of a whole number (`30` → tens).
                let last = match mantissa.split_once('.') {
                    Some((_, f)) => -(f.len() as i32),
                    None => (mantissa.len() - mantissa.trim_end_matches('0').len()) as i32,
                };
                let lead = v.abs().log10().floor() as i32;
                // At least 2 significant digits.
                let last = last.min(lead - 1);
                *tol += 0.5 * 10f64.powi(last) / v.abs();
            }
            WithUnit(a, _)
            | Degree(a)
            | Neg(a)
            | PowLit(a, _)
            | Sqrt(a)
            | Factorial(a)
            | Percent(a) => walk(a, whole, tol),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => {
                walk(a, false, tol);
                walk(b, false, tol);
            }
            Call(_, args) | ApplyOrMul(_, args) => args.iter().for_each(|a| walk(a, false, tol)),
            Compare(a, chain) => {
                walk(a, false, tol);
                chain.iter().for_each(|(_, b)| walk(b, false, tol));
            }
            Ident(_) | Hole | Integral { .. } | Sum { .. } | Derivative { .. } | Root { .. } => {}
        }
    }
    let mut tol = 0.0;
    walk(e, number(e), typed, &mut tol);
    tol
}

/// `10³`, `10⁻⁶`.
fn power_of_ten(k: i32) -> String {
    let digits: String = k
        .to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            c => "⁰¹²³⁴⁵⁶⁷⁸⁹"
                .chars()
                .nth(c.to_digit(10).unwrap_or(0) as usize)
                .unwrap_or('⁰'),
        })
        .collect();
    format!("10{digits}")
}

/// Compares a step's value `b` with the line above, `a`, allowing a relative error `tol`.
fn compare_step(a: &Quantity, b: &Quantity, tol: f64) -> crate::StepCheck {
    let no = |hint: Option<String>| crate::StepCheck {
        follows: Some(false),
        hint,
    };
    if !a.dim.compatible(&b.dim) {
        return no(Some(format!(
            "The units do not fit the line above: this line is {}, the line above {}.",
            b.dim.describe(),
            a.dim.describe()
        )));
    }
    let (x, y) = (a.value.to_f64(), b.value.to_f64());
    let close = |x: f64, y: f64| (x - y).abs() <= tol * x.abs().max(y.abs()) || x == y;
    if close(x, y) {
        return crate::StepCheck {
            follows: Some(true),
            hint: None,
        };
    }
    if x != 0.0 && y != 0.0 && x.is_finite() && y.is_finite() {
        if close(x, -y) {
            return no(Some("Check the sign.".into()));
        }
        let k = (y / x).abs().log10().round() as i32;
        if k != 0 && k.abs() <= 30 && close(x * 10f64.powi(k), y) {
            return no(Some(format!(
                "This line is {} times the line above: check the powers of ten and the unit conversions.",
                power_of_ten(k)
            )));
        }
    }
    no(None)
}

/// Sample values for names that are not defined above, when a step is algebra (`(x + 1)²` →
/// `x² + 2x + 1`): odd values, so that different expressions rarely agree by chance.
const SAMPLES: [f64; 7] = [0.7316, 1.3779, 2.2591, 0.4127, 1.8843, 2.9461, 0.5683];

/// The variables of a chain of working: names neither defined above nor constants. A name whose
/// definition failed (`y = 2x + 3` with `x` a variable) is a variable too.
fn free_variables(exprs: &[&Expr], env: &Env) -> Vec<String> {
    let mut free: Vec<String> = Vec::new();
    for n in exprs.iter().flat_map(|e| e.free_names()) {
        let unbound = matches!(env.vars.get(&n), None | Some(Binding::Errored));
        if unbound && !matches!(n.as_str(), "π" | "pi" | "e") && !free.contains(&n) {
            free.push(n);
        }
    }
    free
}

/// `env` with the variables set to the `k`-th sample point.
fn bind_sample(at: &mut Env, free: &[String], k: usize) {
    for (j, n) in free.iter().enumerate() {
        let v = SAMPLES[(k + 3 * j) % SAMPLES.len()];
        let v = if (k + j) % 4 == 3 { -v } else { v };
        at.vars.insert(
            n.clone(),
            Binding::Value(Value::Q(Quantity::number(Number::Float(v)))),
        );
    }
}

/// `lhs − rhs` of an equation in SI, and the size of its sides; `None` where it cannot be
/// evaluated or the sides do not fit together.
fn residual(settings: &Settings, eq: &(Expr, Expr), env: &Env) -> Option<(f64, f64)> {
    let mut cx = Ctx {
        settings,
        diags: Vec::new(),
    };
    let l = cx.quantity(&eq.0, env).ok()?;
    let r = cx.quantity(&eq.1, env).ok()?;
    if !l.dim.compatible(&r.dim) {
        return None;
    }
    let (l, r) = (l.value.to_f64(), r.value.to_f64());
    let h = l - r;
    h.is_finite().then_some((h, l.abs().max(r.abs())))
}

/// The real solutions of a one-variable equation between −1000 and 1000: sign changes on a grid
/// that is fine near 0 (`x = 1000·t³`), refined by bisection; jumps (`1/x`) are not solutions.
fn solutions(settings: &Settings, eq: &(Expr, Expr), var: &str, env: &Env) -> Vec<f64> {
    let mut at = env.clone();
    let mut h = |x: f64| {
        at.vars.insert(
            var.to_string(),
            Binding::Value(Value::Q(Quantity::number(Number::Float(x)))),
        );
        residual(settings, eq, &at)
    };
    let mut out: Vec<f64> = Vec::new();
    let push = |x: f64, out: &mut Vec<f64>| {
        if !out.iter().any(|r| (r - x).abs() <= 1e-9 * x.abs().max(1.0)) {
            out.push(x);
        }
    };
    const N: i32 = 1000;
    let mut last: Option<(f64, f64)> = None;
    for k in -N..=N {
        let t = f64::from(k) / f64::from(N);
        let x = 1000.0 * t * t * t;
        let Some((y, _)) = h(x) else {
            last = None;
            continue;
        };
        if y == 0.0 {
            push(x, &mut out);
        } else if let Some((x0, y0)) = last {
            if y0 != 0.0 && y0.signum() != y.signum() {
                let (mut a, mut b, mut ya) = (x0, x, y0);
                let mut ok = true;
                for _ in 0..60 {
                    let m = 0.5 * (a + b);
                    let Some((ym, _)) = h(m) else {
                        ok = false;
                        break;
                    };
                    if ym == 0.0 || ym.signum() == ya.signum() {
                        if ym == 0.0 {
                            a = m;
                            b = m;
                            break;
                        }
                        a = m;
                        ya = ym;
                    } else {
                        b = m;
                    }
                }
                let c = 0.5 * (a + b);
                if ok {
                    if let Some((yc, size)) = h(c) {
                        if yc.abs() <= 1e-6 * size.max(1e-12) {
                            push(c, &mut out);
                        }
                    }
                }
            }
        }
        last = Some((x, y));
    }
    out
}

/// Checks an equation step (`⇔ 2x = 4`) against the equation above: they must have the same
/// solutions. First: is it the same equation multiplied by a number (what adding to or
/// multiplying both sides does)? Otherwise, with one unknown, compare their solutions.
fn check_equation(
    prev: &(Expr, Expr),
    step: &(Expr, Expr),
    env: &Env,
    settings: &Settings,
    typed: &[&str],
) -> crate::StepCheck {
    let verdict = |follows: Option<bool>, hint: Option<&str>| crate::StepCheck {
        follows,
        hint: hint.map(str::to_string),
    };
    let free = free_variables(&[&prev.0, &prev.1, &step.0, &step.1], env);
    let holds = |h: f64, size: f64| h.abs() <= 1e-12 * size.max(1e-300);
    let mut at = env.clone();
    let mut ratio: Option<f64> = None;
    let mut proportional = true;
    let mut usable = 0;
    for k in 0..15 {
        if usable == 8 || (free.is_empty() && usable == 1) {
            break;
        }
        bind_sample(&mut at, &free, k);
        let (Some((h1, s1)), Some((h2, s2))) =
            (residual(settings, prev, &at), residual(settings, step, &at))
        else {
            continue;
        };
        usable += 1;
        match (holds(h1, s1), holds(h2, s2)) {
            (true, true) => {}
            (false, false) => {
                let r = h2 / h1;
                match ratio {
                    None => ratio = Some(r),
                    Some(r0) if (r - r0).abs() <= 1e-9 * r0.abs() => {}
                    Some(_) => proportional = false,
                }
            }
            _ => proportional = false,
        }
    }
    if usable == 0 {
        return verdict(None, None);
    }
    if free.is_empty() {
        // No unknowns: both statements must be true, or both false.
        return verdict(Some(proportional), None);
    }
    if proportional && usable >= 3 {
        return verdict(Some(true), None);
    }
    let [var] = free.as_slice() else {
        return verdict(None, None);
    };
    // One unknown: compare the solutions, to the digits written in the step.
    let tol = rounding(&step.0, typed) + rounding(&step.1, typed) + 1e-6;
    let (a, b) = (
        solutions(settings, prev, var, env),
        solutions(settings, step, var, env),
    );
    let within = |x: &f64, ys: &[f64]| {
        ys.iter()
            .any(|y| (x - y).abs() <= tol * x.abs().max(y.abs()).max(1e-9))
    };
    let lost = a.iter().any(|x| !within(x, &b));
    let added = b.iter().any(|x| !within(x, &a));
    match (lost, added) {
        (false, false) => verdict(Some(true), None),
        (true, false) => verdict(
            Some(false),
            Some(
                "This step loses a solution of the line above: did you divide by something that can be zero?",
            ),
        ),
        (false, true) => verdict(
            Some(false),
            Some(
                "This step adds a solution that the line above does not have: did you square both sides?",
            ),
        ),
        (true, true) => verdict(Some(false), None),
    }
}

/// Checks a step of working against the line above ("check my work"). Returns the verdict and
/// the step's own diagnostics (an error in the step is the student's to see).
fn check_step(
    prev: &Expr,
    step: &Expr,
    env: &Env,
    settings: &Settings,
    typed: &[&str],
) -> (crate::StepCheck, Vec<Diag>) {
    let unchecked = crate::StepCheck {
        follows: None,
        hint: None,
    };
    let eval = |e: &Expr, env: &Env| -> (Result<Value, Diag>, Vec<Diag>) {
        let mut cx = Ctx {
            settings,
            diags: Vec::new(),
        };
        let r = cx.eval(e, env);
        (r, cx.diags)
    };
    let free = free_variables(&[prev, step], env);
    if free.is_empty() {
        let (b, mut diags) = eval(step, env);
        let b = match b {
            Ok(Value::Q(q)) => q,
            Ok(_) => return (unchecked, diags),
            Err(e) => {
                diags.push(e);
                return (unchecked, diags);
            }
        };
        let Ok(Value::Q(a)) = eval(prev, env).0 else {
            return (unchecked, diags);
        };
        let tol = rounding(step, typed) + 1e-9;
        return (compare_step(&a, &b, tol), diags);
    }
    // Algebra: the names not defined above are variables; both lines must agree at sample
    // values (5 points where both can be evaluated).
    let mut agree = 0;
    let mut step_error: Option<Diag> = None;
    for k in 0..15 {
        if agree == 5 {
            break;
        }
        let mut at = env.clone();
        bind_sample(&mut at, &free, k);
        let b = match eval(step, &at).0 {
            Ok(Value::Q(q)) if q.value.to_f64().is_finite() => q,
            Ok(_) => continue,
            Err(e) => {
                step_error.get_or_insert(e);
                continue;
            }
        };
        let Ok(Value::Q(a)) = eval(prev, &at).0 else {
            continue;
        };
        if !a.value.to_f64().is_finite() {
            continue;
        }
        let verdict = compare_step(&a, &b, 1e-9);
        if verdict.follows == Some(false) {
            return (verdict, Vec::new());
        }
        agree += 1;
    }
    if agree >= 3 {
        return (
            crate::StepCheck {
                follows: Some(true),
                hint: None,
            },
            Vec::new(),
        );
    }
    // Never evaluated: show the step's own error, unless it is only a name not defined.
    let diags = match step_error {
        Some(e) if agree == 0 && e.code != "E-DOMAIN" => vec![e],
        _ => Vec::new(),
    };
    (unchecked, diags)
}

/// Adds a diagnostic to a region result once per code, with its severity in the mode. Engineer
/// mode gets the short coded message; Student mode adds what it means and what to do.
/// Adds a diagnostic to a result, once, with its severity in `mode` and (in Student mode) its
/// explanation.
pub fn record(r: &mut RegionResult, x: &Diag, mode: Mode) {
    if !r.diagnostics.iter().any(|c| c == x.code) {
        r.diagnostics.push(x.code.to_string());
        r.severities.push(crate::diag::severity(x.code, mode));
        r.messages.push(match crate::diag::explain(x.code) {
            Some(why) if mode == Mode::Student => format!("{x}. {why}"),
            _ => x.to_string(),
        });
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
    run(regions, result_units, settings, None).0
}

/// [`evaluate_regions_with_units`], reusing the results of earlier evaluations kept in `memo`
/// for lines whose text, result unit and inputs are unchanged, and keeping this one's.
pub fn evaluate_regions_memo(
    regions: &[String],
    result_units: &[Option<String>],
    settings: &Settings,
    memo: &mut Memo,
) -> Vec<RegionResult> {
    run(regions, result_units, settings, Some(memo)).0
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
        env: run(regions, &[], settings, None).1,
        settings: settings.clone(),
    }
}

impl Scope {
    /// `e` with calls of functions defined in this scope replaced by their formulas; `None` for
    /// a function defined in terms of itself.
    pub fn inline(&self, e: &Expr) -> Option<Expr> {
        calculus::inline(e, &self.env, &mut Vec::new(), 0)
    }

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

    /// `e` as a function of `var` in SI floats, for sampling a plot (BLUEPRINT §2.5
    /// "Sampling"): what does not depend on `var` is evaluated once, exactly; the rest is a
    /// tree of float operations that gives the evaluator's values (the same `Number`
    /// operations; undefined where it is). `None` if `e` uses something it does not cover
    /// (units applied to `var`, comparisons, integrals over it …): then use [`Scope::binder`].
    pub fn compile(&self, e: &Expr, var: &str) -> Option<Compiled> {
        let mut c = Compiler {
            settings: &self.settings,
            depth: 0,
        };
        let mut dependent = HashMap::new();
        dependent.insert(var.to_string(), Node::X);
        Some(Compiled {
            root: c.node(e, &self.env, &dependent)?,
        })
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

/// An expression compiled for sampling: see [`Scope::compile`].
#[derive(Clone, Debug)]
pub struct Compiled {
    root: Node,
}

impl Compiled {
    /// The value at `x` (SI), or `None` where the expression is undefined.
    pub fn eval(&self, x: f64) -> Option<f64> {
        self.root.eval(x)
    }
}

#[derive(Clone, Debug)]
enum Node {
    X,
    Const(f64),
    Neg(Box<Node>),
    Add(Box<Node>, Box<Node>),
    Sub(Box<Node>, Box<Node>),
    Mul(Box<Node>, Box<Node>),
    Div(Box<Node>, Box<Node>),
    /// A power with an exact exponent `n/d`, as `Number::pow_ratio`.
    PowRatio(Box<Node>, i64, u32),
    /// A power whose exponent depends on the variable.
    Pow(Box<Node>, Box<Node>),
    Sqrt(Box<Node>),
    Call(&'static str, Box<Node>),
}

impl Node {
    fn eval(&self, x: f64) -> Option<f64> {
        Some(match self {
            Node::X => x,
            Node::Const(c) => *c,
            Node::Neg(a) => -a.eval(x)?,
            Node::Add(a, b) => a.eval(x)? + b.eval(x)?,
            Node::Sub(a, b) => a.eval(x)? - b.eval(x)?,
            Node::Mul(a, b) => a.eval(x)? * b.eval(x)?,
            Node::Div(a, b) => {
                let (a, b) = (a.eval(x)?, b.eval(x)?);
                if b == 0.0 {
                    return None;
                }
                a / b
            }
            Node::PowRatio(a, n, d) => Number::Float(a.eval(x)?).pow_ratio(*n, *d)?.to_f64(),
            Node::Pow(a, b) => Number::Float(a.eval(x)?)
                .pow(&Number::Float(b.eval(x)?))?
                .to_f64(),
            Node::Sqrt(a) => {
                let v = a.eval(x)?;
                if v < 0.0 {
                    return None;
                }
                Number::Float(v).pow_ratio(1, 2)?.to_f64()
            }
            Node::Call(name, a) => {
                let v = a.eval(x)?;
                match *name {
                    "abs" => v.abs(),
                    "sin" => v.sin(),
                    "cos" => v.cos(),
                    "tan" => v.tan(),
                    "ln" | "log" if v <= 0.0 => return None,
                    "ln" => v.ln(),
                    "log" => v.log10(),
                    "exp" => v.exp(),
                    "sinh" => v.sinh(),
                    "cosh" => v.cosh(),
                    "tanh" => v.tanh(),
                    _ => {
                        let r = match *name {
                            "asin" => v.asin(),
                            "acos" => v.acos(),
                            _ => v.atan(),
                        };
                        if r.is_nan() {
                            return None;
                        }
                        r
                    }
                }
            }
        })
    }
}

/// The built-in functions a compiled expression can call, as [`Ctx::call`] computes them.
const COMPILED_CALLS: [&str; 14] = [
    "abs", "sin", "cos", "tan", "ln", "log", "exp", "sinh", "cosh", "tanh", "asin", "acos", "atan",
    "sqrt",
];

struct Compiler<'a> {
    settings: &'a Settings,
    /// Nesting of user functions put in.
    depth: usize,
}

impl Compiler<'_> {
    fn sub(&mut self, e: &Expr, env: &Env, dependent: &HashMap<String, Node>) -> Option<Box<Node>> {
        self.node(e, env, dependent).map(Box::new)
    }

    /// `e` in `env`, where the names in `dependent` stand for the given nodes (the variable,
    /// and parameters given something that depends on it).
    fn node(&mut self, e: &Expr, env: &Env, dependent: &HashMap<String, Node>) -> Option<Node> {
        // Independent of the variable: its value, once, as the evaluator gives it.
        if !dependent.keys().any(|n| e.mentions(n)) {
            let mut cx = Ctx {
                settings: self.settings,
                diags: Vec::new(),
            };
            return Some(Node::Const(cx.quantity(e, env).ok()?.value.to_f64()));
        }
        Some(match e {
            Expr::Ident(n) => dependent.get(n)?.clone(),
            Expr::Neg(a) => Node::Neg(self.sub(a, env, dependent)?),
            Expr::Add(a, b) => {
                Node::Add(self.sub(a, env, dependent)?, self.sub(b, env, dependent)?)
            }
            Expr::Sub(a, b) => {
                Node::Sub(self.sub(a, env, dependent)?, self.sub(b, env, dependent)?)
            }
            Expr::Mul(a, b) => {
                Node::Mul(self.sub(a, env, dependent)?, self.sub(b, env, dependent)?)
            }
            Expr::Div(a, b) => {
                Node::Div(self.sub(a, env, dependent)?, self.sub(b, env, dependent)?)
            }
            Expr::Percent(a) => {
                Node::Mul(self.sub(a, env, dependent)?, Box::new(Node::Const(0.01)))
            }
            Expr::PowLit(a, n) => Node::PowRatio(self.sub(a, env, dependent)?, *n, 1),
            Expr::Sqrt(a) => Node::Sqrt(self.sub(a, env, dependent)?),
            Expr::Pow(a, b) => {
                let base = self.sub(a, env, dependent)?;
                if dependent.keys().any(|n| b.mentions(n)) {
                    Node::Pow(base, self.sub(b, env, dependent)?)
                } else {
                    // An exact exponent, as `Number::pow` reads it; otherwise a float one.
                    let mut cx = Ctx {
                        settings: self.settings,
                        diags: Vec::new(),
                    };
                    let p = cx.quantity(b, env).ok()?.value;
                    match p
                        .as_exact()
                        .map(|r| (r.numer().to_i64(), r.denom().to_u32()))
                    {
                        Some((Some(n), Some(d))) => Node::PowRatio(base, n, d),
                        _ => Node::Pow(base, Box::new(Node::Const(p.to_f64()))),
                    }
                }
            }
            Expr::Call(name, args) => {
                let [a] = args.as_slice() else { return None };
                let name = COMPILED_CALLS.iter().find(|c| **c == name)?;
                if *name == "sqrt" {
                    Node::Sqrt(self.sub(a, env, dependent)?)
                } else {
                    Node::Call(name, self.sub(a, env, dependent)?)
                }
            }
            Expr::ApplyOrMul(name, args) => {
                if let Some(Binding::Value(Value::Func(f))) = env.vars.get(name) {
                    if f.params.len() != args.len() || self.depth > 32 {
                        return None;
                    }
                    // Put the function in: parameters given something independent of the
                    // variable are bound to its value, the others stand for their nodes.
                    let mut local = f.env.clone();
                    let mut inner = HashMap::new();
                    for (p, a) in f.params.iter().zip(args) {
                        if dependent.keys().any(|n| a.mentions(n)) {
                            inner.insert(p.clone(), self.node(a, env, dependent)?);
                        } else {
                            let mut cx = Ctx {
                                settings: self.settings,
                                diags: Vec::new(),
                            };
                            let v = cx.eval(a, env).ok()?;
                            local.vars.insert(p.clone(), Binding::Value(v));
                        }
                    }
                    // The body sees its own scope and parameters, not the caller's names.
                    self.depth += 1;
                    let body = self.node(&f.body, &local, &inner);
                    self.depth -= 1;
                    body?
                } else {
                    // `a(b + c)`: a product (§5.5).
                    let [a] = args.as_slice() else { return None };
                    let left = match dependent.get(name) {
                        Some(n) => n.clone(),
                        None => {
                            let mut cx = Ctx {
                                settings: self.settings,
                                diags: Vec::new(),
                            };
                            match cx.lookup(name, env).ok()? {
                                Value::Q(q) => Node::Const(q.value.to_f64()),
                                _ => return None,
                            }
                        }
                    };
                    Node::Mul(Box::new(left), Box::new(self.node(a, env, dependent)?))
                }
            }
            _ => return None,
        })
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
    mut memo: Option<&mut Memo>,
) -> (Vec<RegionResult>, Env) {
    let mut reused = 0;
    let mut table = memo.as_deref_mut().map(|m| m.table(settings));
    // The line being evaluated, to keep in the memo once done: its index, entry so far, and
    // the names it defines.
    let mut pending: Option<(usize, MemoEntry, Vec<String>)> = None;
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
                record(&mut results[i], x, settings.mode);
            }
            global_values.insert(i, r);
        }
    }

    // What each name shows, for substitution lines.
    let mut shown: HashMap<String, String> = HashMap::new();
    // The line above, which a step of working continues: its expression, and its equation if
    // it is one (`2x + 3 = 7`, or `y = 2x + 3` read as an equation) for `⇔` steps.
    let mut chain: Option<(Expr, Option<(Expr, Expr)>)> = None;
    let as_equation = |e: &Expr| match e {
        Expr::Compare(a, rel) if rel.len() == 1 && rel[0].0 == RelOp::Eq => {
            Some(((**a).clone(), rel[0].1.clone()))
        }
        _ => None,
    };
    for (i, p) in parsed.iter().enumerate() {
        if let (Some(t), Some((k, mut e, writes))) = (table.as_deref_mut(), pending.take()) {
            e.result = results[k].clone();
            e.effects = name_states(&writes, &env, &shown);
            t.keep(&regions[k], e);
        }
        let prev = std::mem::replace(
            &mut chain,
            match p {
                Ok(Region::Evaluate(e) | Region::Display(e) | Region::Step { expr: e, .. }) => {
                    Some((e.clone(), as_equation(e)))
                }
                Ok(Region::Global { name, expr: e, .. })
                | Ok(Region::Define {
                    name,
                    params: None,
                    expr: e,
                    ..
                }) => Some((e.clone(), Some((Expr::Ident(name.clone()), e.clone())))),
                _ => None,
            },
        );
        // The line a chain of steps starts from shows no result while the steps are checked,
        // so the answer stays the student's to find.
        let head = (settings.check_work || settings.exam)
            && !matches!(p, Ok(Region::Step { .. }))
            && matches!(parsed.get(i + 1), Some(Ok(Region::Step { .. })));
        let unit = result_units.get(i).and_then(|u| u.as_deref());
        if let (Some(t), Ok(Some((reads, writes)))) =
            (table.as_deref_mut(), p.as_ref().map(memo_names))
        {
            let inputs = name_states(&reads, &env, &shown);
            if let Some(e) = t.find(&regions[i], unit, head, &inputs) {
                results[i] = e.result.clone();
                for (n, b, s) in &e.effects {
                    match b {
                        Some(b) => env.vars.insert(n.clone(), b.clone()),
                        None => env.vars.remove(n),
                    };
                    match s {
                        Some(s) => shown.insert(n.clone(), s.clone()),
                        None => shown.remove(n),
                    };
                }
                t.keep(&regions[i], e);
                reused += 1;
                continue;
            }
            let e = MemoEntry {
                unit: unit.map(str::to_string),
                head,
                inputs,
                result: RegionResult::default(),
                effects: Vec::new(),
            };
            pending = Some((i, e, writes));
        }
        let mut cx = Ctx {
            settings,
            diags: Vec::new(),
        };
        // The formula of a line, for its substitution line; the name it defines.
        let mut formula: Option<&Expr> = None;
        let mut defines: Option<&String> = None;
        let (value, show): (Option<Result<Value, Diag>>, bool) = match p {
            Err(e) => {
                record(
                    &mut results[i],
                    &Diag::new(e.code, e.message.clone()),
                    settings.mode,
                );
                continue;
            }
            Ok(Region::Solve {
                unknowns,
                constraints,
            }) => {
                // One unknown in one equation, with other names in it not defined: the formula
                // for the unknown (`solve A:` with `σ = F/A` gives `A = F/σ`), with its steps.
                let single = match (unknowns.as_slice(), constraints.as_slice()) {
                    ([(var, _)], [c]) => as_equation(c).map(|e| (var, e)),
                    _ => None,
                };
                if let Some((var, (l, r))) = &single {
                    if free_variables(&[l, r], &env).iter().any(|n| n != *var) {
                        if settings.exam {
                            continue;
                        }
                        if let Some((sentence, steps)) = isolate::formula(settings, var, l, r, &env)
                        {
                            let res = &mut results[i];
                            res.display = Some(sentence);
                            res.solved_for = Some(var.to_string());
                            res.steps = steps;
                            continue;
                        }
                    }
                }
                // Linear equations, as many as unknowns: an error if they are not independent
                // (no arbitrary answer), and steps for two.
                let names: Vec<String> = unknowns.iter().map(|u| u.0.clone()).collect();
                let mut before = env.clone();
                for n in &names {
                    before.vars.remove(n);
                }
                let eqs: Option<Vec<(Expr, Expr)>> = constraints.iter().map(as_equation).collect();
                let linear = eqs
                    .as_ref()
                    .and_then(|e| system::System::read(settings, &names, e, &before));
                if let Some(Err(e)) = linear.as_ref().map(system::System::independent) {
                    for n in &names {
                        env.vars.insert(n.clone(), Binding::Errored);
                    }
                    record(&mut results[i], &e, settings.mode);
                    continue;
                }
                // Defines each unknown at this position (SPEC-001 §8.2); shows `x = …, y = …`.
                let solved = cx.solve_block(unknowns, constraints, &env);
                // Independent linear equations have one solution, whatever the guess, and so
                // has `T = T_0·e^(−t/τ)` for t.
                let once = single
                    .as_ref()
                    .is_some_and(|(v, (l, r))| isolate::one_solution(v, l, r, &before));
                if linear.is_some() || once {
                    cx.diags.retain(|x| x.code != "W-SOLVE-DEFAULT-GUESS");
                }
                let solved = solved.and_then(|v| match promoted(settings, &cx.diags) {
                    Some(err) => Err(err),
                    None => Ok(v),
                });
                let mut errors = Vec::new();
                match solved {
                    Ok(values) => {
                        let mut parts = Vec::new();
                        for (n, q) in &values {
                            env.vars
                                .insert(n.clone(), Binding::Value(Value::Q(q.clone())));
                            match display(&Value::Q(q.clone()), None, settings, &mut cx.diags) {
                                Ok(Some(t)) => {
                                    shown.insert(n.clone(), t.clone());
                                    parts.push(format!("{n} = {t}"));
                                }
                                Ok(None) => {}
                                Err(e) => errors.push(e),
                            }
                        }
                        results[i].display = Some(parts.join(", "));
                        if let [(_, q)] = values.as_slice() {
                            results[i].dim = Some(q.dim);
                            let t = single.as_ref().and_then(|(var, _)| shown.get(*var));
                            if let (Some((var, (l, r))), Some(t), false) =
                                (&single, t, settings.exam)
                            {
                                results[i].steps =
                                    isolate::steps_to(settings, var, (l, r), &env, &shown, (q, t));
                                // The unknown more than once: a linear or quadratic equation.
                                if results[i].steps.is_empty() {
                                    if let Some((s, other)) =
                                        steps::in_block(settings, var, (l, r), &before, t)
                                    {
                                        results[i].steps = s;
                                        if let Some(o) = other {
                                            let guess = o.split_once([' ']).map_or("", |p| p.1);
                                            let guess = guess.trim_start_matches(['=', '≈']).trim();
                                            cx.diags.push(d(
                                                "I-SOLVE-OTHER-ROOT",
                                                format!(
                                                    "{o} also solves this equation; to get it, give a guess near it: `solve {var} ≈ {guess}:`"
                                                ),
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        let all: Option<Vec<String>> =
                            names.iter().map(|n| shown.get(n).cloned()).collect();
                        if let (Some(sys), Some(all), false) = (&linear, all, settings.exam) {
                            results[i].steps = sys.steps(&all).unwrap_or_default();
                        }
                    }
                    Err(e) => {
                        for (n, _) in unknowns {
                            env.vars.insert(n.clone(), Binding::Errored);
                        }
                        errors.push(e);
                    }
                }
                for x in cx.diags.iter().chain(&errors) {
                    record(&mut results[i], x, settings.mode);
                }
                continue;
            }
            Ok(Region::Display(_)) => (None, false),
            Ok(Region::Step {
                expr,
                mark: StepMark::Equivalent,
            }) => {
                let Some(prev) = prev.and_then(|p| p.1) else {
                    record(
                        &mut results[i],
                        &d(
                            "E-STEP-ALONE",
                            "a line starting with ⇔ continues an equation above it, and there is none",
                        ),
                        settings.mode,
                    );
                    continue;
                };
                if settings.check_work {
                    let mut typed = Vec::new();
                    for r in parsed[..i].iter().flatten() {
                        region_numbers(r, &mut typed);
                    }
                    let step = as_equation(expr).expect("an equation step is an equation");
                    results[i].check = Some(check_equation(&prev, &step, &env, settings, &typed));
                }
                continue;
            }
            Ok(Region::Step { expr, .. }) => {
                let Some((prev, _)) = prev else {
                    record(
                        &mut results[i],
                        &d(
                            "E-STEP-ALONE",
                            "a line starting with `=` continues the calculation above it, and there is none",
                        ),
                        settings.mode,
                    );
                    continue;
                };
                if settings.check_work {
                    // Numbers typed above: exact when a step copies them.
                    let mut typed = Vec::new();
                    for r in parsed[..i].iter().flatten() {
                        region_numbers(r, &mut typed);
                    }
                    let (check, diags) = check_step(&prev, expr, &env, settings, &typed);
                    results[i].check = Some(check);
                    for x in &diags {
                        record(&mut results[i], x, settings.mode);
                    }
                    continue;
                }
                // Exam mode: a step is the student's own; nothing is shown for it.
                if settings.exam {
                    continue;
                }
                // Not checking: a step shows its value, like `expr =`.
                formula = Some(expr);
                (Some(cx.eval(expr, &env)), true)
            }
            Ok(Region::Global { show, .. }) => (global_values.remove(&i), *show),
            Ok(Region::Evaluate(expr)) => {
                formula = Some(expr);
                let r = cx.eval(expr, &env);
                // `2x + 3 = 7` with `x` not defined: an equation to solve, with its steps.
                match (&r, as_equation(expr)) {
                    (Err(e), Some((lhs, rhs))) if e.code == "E-UNDEFINED" && !head => {
                        // Exam mode: solving it is the student's work; nothing is shown.
                        if settings.exam {
                            continue;
                        }
                        match steps::solve_linear(settings, &lhs, &rhs, unit, &env) {
                            steps::Outcome::Solved {
                                var,
                                value,
                                sentence,
                                steps,
                            } => {
                                let res = &mut results[i];
                                res.display = Some(sentence);
                                res.dim = Some(value.dim);
                                res.solved_for = Some(var);
                                res.steps = steps;
                                continue;
                            }
                            steps::Outcome::Fail(x) => {
                                record(&mut results[i], &x, settings.mode);
                                continue;
                            }
                            steps::Outcome::NotMine => (Some(r), true),
                        }
                    }
                    _ => (Some(r), true),
                }
            }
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
                shown.remove(name);
                (None, false)
            }
            Ok(Region::Define {
                name,
                params: None,
                expr,
                show,
            }) => {
                formula = Some(expr);
                defines = Some(name);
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
                        if let Value::Q(q) = &v {
                            results[i].dim = Some(q.dim);
                            results[i].secondary = secondary_text(q, text.as_deref(), settings);
                        }
                        if let (true, Some(e), Some(t), Value::Q(q)) =
                            (settings.working, formula, &text, &v)
                        {
                            results[i].working = working(e, &env, &shown, settings, q, t);
                        }
                        // `d/dx(…)`: the rules that give it, each checked (not in exam mode,
                        // nor for the head of the student's own steps).
                        if let (Some(Expr::Derivative { var, body }), Some(t), false) =
                            (formula, &text, settings.exam || head)
                        {
                            let at = shown.get(var).map(String::as_str);
                            results[i].steps =
                                calculus::derivative(settings, var, body, at, t, &env);
                        }
                        if let (Some(n), Some(t)) = (defines, &text) {
                            shown.insert(n.clone(), t.clone());
                        }
                        results[i].display = text;
                    }
                    Err(e) => errors.push(e),
                },
                Ok(_) => {}
                Err(e) => {
                    if let Some(n) = defines {
                        shown.remove(n);
                    }
                    errors.push(e);
                }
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
            record(&mut results[i], x, settings.mode);
        }
        if head {
            let r = &mut results[i];
            r.display = None;
            r.working = None;
            r.secondary = None;
            r.dim = None;
            // Algebra (`(x + 1)²` with x not defined): x is a variable, not a mistake.
            if r.diagnostics.iter().all(|c| c == "E-UNDEFINED") {
                r.diagnostics.clear();
                r.severities.clear();
                r.messages.clear();
            }
        }
    }
    if let (Some(t), Some((k, mut e, writes))) = (table, pending) {
        e.result = results[k].clone();
        e.effects = name_states(&writes, &env, &shown);
        t.keep(&regions[k], e);
    }
    if let Some(m) = memo {
        m.reused = reused;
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
    fn severities_and_messages_follow_the_mode() {
        use crate::Severity;
        let student = run(&["sin(1)=", "2·20[°C]="], None, &[("mode", "student")]);
        let engineer = run(&["sin(1)=", "2·20[°C]="], None, &[("mode", "engineer")]);
        // The same value; a note in Student mode, a warning in Engineer mode.
        assert_eq!(student[0].display, engineer[0].display);
        assert_eq!(student[0].severities, [Severity::Info]);
        assert_eq!(engineer[0].severities, [Severity::Warning]);
        assert_eq!(student[1].severity(), Some(Severity::Warning));
        assert!(engineer[1].has_error() && !student[1].has_error());
        // Engineer mode: the short coded message. Student mode adds what to do.
        let short = "I-ANGLE-RAD-ASSUMED: argument of `sin` has no angle unit; radians assumed";
        assert_eq!(engineer[0].messages, [short]);
        assert!(student[0].messages[0].starts_with(short));
        assert!(student[0].messages[0].contains("Write `30°` or `0.5 rad`"));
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
