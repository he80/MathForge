//! Rule-based steps for a linear equation in one unknown (BLUEPRINT §2.4, steps engine v1).
//!
//! `3(x − 1) = 2x + 5` is read as `a·x + b` on each side by evaluating both sides at two values
//! of `x` (in the unknown's own dimension, inferred from the units, so `A·200 MPa = F` works).
//! Two more values check that it is linear. The steps follow the textbook:
//! 1. expand and collect;
//! 2. bring the x terms to the left;
//! 3. bring the numbers to the right;
//! 4. divide by the coefficient;
//! 5. work out the value.
//!
//! The engine builds each step as an equation, then checks it independently. Evaluated at
//! sample values, its two sides must differ by a constant multiple of the original's
//! difference, so it has the same solution. If any step fails the check, no steps are shown:
//! the solution stays, but nothing unverified does.

use super::{Binding, Ctx, Env, Settings, Value, d, display, free_variables};
use crate::DerivStep;
use crate::ast::{Expr, RelOp};
use lemma_units::{Diag, Dim, Number, Quantity, format_quantity};
use num_traits::ToPrimitive;

/// The result of trying to solve an equation line.
pub(super) enum Outcome {
    /// `x = 2`, with the steps that get there.
    Solved {
        var: String,
        value: Quantity,
        sentence: String,
        steps: Vec<DerivStep>,
    },
    /// It is an equation in one unknown, but it has no single solution (or is not linear).
    Fail(Diag),
    /// Not an equation in one unknown, or the engine cannot read it: leave the line's own
    /// error.
    NotMine,
}

fn quantity(value: Number, dim: Dim) -> Quantity {
    Quantity {
        value,
        dim,
        point: false,
        kind: None,
    }
}

/// Both sides with the unknown set to `k` units of its dimension.
fn sides(
    settings: &Settings,
    eq: (&Expr, &Expr),
    var: &str,
    dim: Dim,
    k: &Number,
    env: &Env,
) -> Result<(Quantity, Quantity), Diag> {
    let mut at = env.clone();
    at.vars.insert(
        var.to_string(),
        Binding::Value(Value::Q(quantity(k.clone(), dim))),
    );
    let mut cx = Ctx {
        settings,
        diags: Vec::new(),
    };
    Ok((cx.quantity(eq.0, &at)?, cx.quantity(eq.1, &at)?))
}

fn close(a: f64, b: f64, tol: f64, scale: f64) -> bool {
    (a - b).abs() <= tol * a.abs().max(b.abs()).max(scale)
}

/// Solves `lhs = rhs` for its one unknown; the solution is shown in `unit` if one is asked for
/// (`A·200 MPa = F == mm²`).
pub(super) fn solve_linear(
    settings: &Settings,
    lhs: &Expr,
    rhs: &Expr,
    unit: Option<&str>,
    env: &Env,
) -> Outcome {
    let free = free_variables(&[lhs, rhs], env);
    let [var] = free.as_slice() else {
        return Outcome::NotMine;
    };
    let compare = Expr::Compare(Box::new(lhs.clone()), vec![(RelOp::Eq, rhs.clone())]);
    let mut cx = Ctx {
        settings,
        diags: Vec::new(),
    };
    let dim = match cx.infer_dims(std::slice::from_ref(var), &[&compare], env) {
        Ok(dims) => dims[0],
        Err(e) => return Outcome::Fail(e),
    };
    let nonlinear = || {
        Outcome::Fail(d(
            "E-SOLVE-NONLINEAR",
            format!(
                "`{var}` is not defined, and this equation is not linear in it, so it is not solved here; use `solve {var}:` or root(…, {var})"
            ),
        ))
    };
    let at = |k: &Number| sides(settings, (lhs, rhs), var, dim, k, env);
    let (zero, one) = (Number::int(0), Number::int(1));
    let ((l0, r0), (l1, r1)) = match (at(&zero), at(&one)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) if e.code == "E-DOMAIN" => return nonlinear(),
        _ => return Outcome::NotMine,
    };
    if !l0.dim.compatible(&r0.dim) {
        return Outcome::NotMine;
    }
    // Linear on each side: the values at 2 and −3.7 lie on the line through 0 and 1.
    for k in ["2", "-3.7"] {
        let kn = Number::parse(k).expect("a number");
        let Ok((l, r)) = at(&kn) else {
            return nonlinear();
        };
        let kf = kn.to_f64();
        for (v, v0, v1) in [(&l, &l0, &l1), (&r, &r0, &r1)] {
            let (v0, v1) = (v0.value.to_f64(), v1.value.to_f64());
            let scale = v0.abs().max(v1.abs()).max(1e-300);
            if !close(v.value.to_f64(), v0 + kf * (v1 - v0), 1e-9, scale) {
                return nonlinear();
            }
        }
    }
    let per = quantity(Number::int(1), dim);
    let coef = |v1: &Quantity, v0: &Quantity| -> Option<Quantity> {
        v1.minus(v0).ok()?.divided_by(&per, &mut Vec::new()).ok()
    };
    let (Some(al), Some(ar)) = (coef(&l1, &l0), coef(&r1, &r0)) else {
        return Outcome::NotMine;
    };
    let (bl, br) = (l0, r0);
    let (Ok(a), Ok(c)) = (al.minus(&ar), br.minus(&bl)) else {
        return Outcome::NotMine;
    };
    if a.value.is_zero() {
        return Outcome::Fail(if c.value.is_zero() {
            d(
                "I-EQ-ALWAYS-TRUE",
                format!("this equation holds for every value of `{var}`"),
            )
        } else {
            d(
                "E-EQ-NO-SOLUTION",
                format!("no value of `{var}` makes the two sides equal (the `{var}` terms cancel)"),
            )
        });
    }
    let Ok(x) = c.divided_by(&a, &mut Vec::new()) else {
        return Outcome::NotMine;
    };
    let shown = match display(&Value::Q(x.clone()), unit, settings, &mut Vec::new()) {
        Ok(Some(t)) => t,
        Err(e) => return Outcome::Fail(e),
        Ok(None) => return Outcome::NotMine,
    };
    let sentence = match shown.strip_prefix("≈ ") {
        Some(v) => format!("{var} ≈ {v}"),
        None => format!("{var} = {shown}"),
    };
    let lin = Linear {
        settings,
        var,
        al,
        bl,
        ar,
        br,
        a,
        c,
        x: x.clone(),
        shown: unit.is_some().then(|| shown.clone()),
        knowns: env
            .vars
            .keys()
            .any(|k| k != var && (lhs.mentions(k) || rhs.mentions(k))),
    };
    let steps = lin
        .steps(lhs, rhs)
        .filter(|steps| verify(settings, (lhs, rhs), var, dim, env, steps))
        .map(|steps| {
            steps
                .into_iter()
                .map(|s| DerivStep {
                    why: s.why,
                    pretty: crate::pretty::equation(&Expr::Compare(
                        Box::new(s.lhs),
                        vec![(RelOp::Eq, s.rhs)],
                    )),
                })
                .collect()
        })
        .unwrap_or_default();
    Outcome::Solved {
        var: var.clone(),
        value: x,
        sentence,
        steps,
    }
}

/// A step before it is checked.
struct Step {
    why: String,
    lhs: Expr,
    rhs: Expr,
    /// It contains a rounded number, so it is checked to display precision.
    rounded: bool,
}

/// `a_l·x + b_l = a_r·x + b_r`, and the solution `x = c / a`.
struct Linear<'a> {
    settings: &'a Settings,
    var: &'a str,
    al: Quantity,
    bl: Quantity,
    ar: Quantity,
    br: Quantity,
    a: Quantity,
    c: Quantity,
    x: Quantity,
    /// The solution as shown, when a result unit was asked for: the last step uses it.
    shown: Option<String>,
    /// The equation uses defined names, so the first step puts in their values.
    knowns: bool,
}

/// A number with its unit as written in a step: the expression, the text, and whether it is
/// rounded.
struct Lit {
    expr: Expr,
    text: String,
    rounded: bool,
}

fn is_one(q: &Quantity) -> bool {
    q.dim.compatible(&Dim::DIMENSIONLESS)
        && q.value.compare(&Number::int(1)) == Some(std::cmp::Ordering::Equal)
}

impl Linear<'_> {
    /// A quantity as a literal, in the unit the engine would show it in. Exact fractions stay
    /// fractions (`2/3`); other values are shown as the engine shows results.
    fn lit(&self, q: &Quantity) -> Option<Lit> {
        let negative = q.value.is_negative();
        let mag = Quantity {
            value: q.value.abs(),
            ..q.clone()
        };
        let neg = |e: Expr| if negative { Expr::Neg(Box::new(e)) } else { e };
        let sign = if negative { "−" } else { "" };
        if mag.dim.compatible(&Dim::DIMENSIONLESS) {
            if let Some(r) = mag.value.as_exact() {
                let (n, den) = (r.numer().to_i64()?, r.denom().to_i64()?);
                if den != 1 && den <= 10_000 {
                    return Some(Lit {
                        expr: neg(Expr::Div(
                            Box::new(Expr::Num(n.to_string())),
                            Box::new(Expr::Num(den.to_string())),
                        )),
                        text: format!("{sign}{n}/{den}"),
                        rounded: false,
                    });
                }
            }
        }
        let shown = format_quantity(
            &mag,
            None,
            self.settings.system,
            self.settings.display,
            &mut Vec::new(),
        )
        .ok()?;
        // A float is shown rounded even without `≈` (only rounded exact values get it), so it
        // is checked to display precision.
        let mut l = from_shown(&shown, negative)?;
        l.rounded |= !mag.value.is_exact();
        Some(l)
    }
}

/// A value as the engine shows it (`≈ 8.33×10⁶ mm⁴`, `62.5 mm²`) as a literal for a step.
fn from_shown(shown: &str, negative: bool) -> Option<Lit> {
    let (rounded, t) = match shown.strip_prefix("≈ ") {
        Some(t) => (true, t.to_string()),
        None => (false, shown.to_string()),
    };
    let (negative, t) = match t.strip_prefix(['−', '-']) {
        Some(rest) => (!negative, rest.to_string()),
        None => (negative, t),
    };
    // `8.33 × 10⁶ mm⁴` → `8.33e6` and `mm⁴`.
    let (num, unit) = match t.split_once("×10") {
        Some((mant, rest)) => {
            let exp: String = rest
                .chars()
                .take_while(|c| *c == '⁻' || "⁰¹²³⁴⁵⁶⁷⁸⁹".contains(*c))
                .collect();
            let unit = rest[exp.len()..].trim();
            let exp: Option<String> = exp
                .chars()
                .map(|c| match c {
                    '⁻' => Some('-'),
                    c => "⁰¹²³⁴⁵⁶⁷⁸⁹"
                        .chars()
                        .position(|s| s == c)
                        .and_then(|i| char::from_digit(i as u32, 10)),
                })
                .collect();
            (format!("{}e{}", mant.trim(), exp?), unit.to_string())
        }
        None => {
            let (n, u) = t.split_once(' ').unwrap_or((&t, ""));
            (n.to_string(), u.to_string())
        }
    };
    // `30°`: degrees are written against the number.
    let (num, degree) = match num.strip_suffix('°') {
        Some(n) => (n.to_string(), true),
        None => (num, false),
    };
    if !num.chars().all(|c| c.is_ascii_digit() || ".e-".contains(c)) || num.is_empty() {
        return None;
    }
    let n = Expr::Num(num);
    let e = if degree {
        Expr::Degree(Box::new(n))
    } else if unit.is_empty() {
        n
    } else {
        Expr::WithUnit(Box::new(n), unit.clone())
    };
    Some(Lit {
        expr: if negative { Expr::Neg(Box::new(e)) } else { e },
        text: format!("{}{t}", if negative { "−" } else { "" }),
        rounded,
    })
}

impl Linear<'_> {
    /// `a·x`: `x`, `−x`, `2x`, `200 MPa·A`.
    fn term(&self, a: &Quantity) -> Option<Lit> {
        let x = Expr::Ident(self.var.to_string());
        if is_one(a) {
            return Some(Lit {
                expr: x,
                text: self.var.to_string(),
                rounded: false,
            });
        }
        if is_one(&a.negated()) {
            return Some(Lit {
                expr: Expr::Neg(Box::new(x)),
                text: format!("−{}", self.var),
                rounded: false,
            });
        }
        let negative = a.value.is_negative();
        let sign = if negative { "−" } else { "" };
        let with_sign = |e: Expr| if negative { Expr::Neg(Box::new(e)) } else { e };
        // A fraction is written over its denominator: `x/3`, `2x/3`, not `1/3·x`.
        if a.dim.compatible(&Dim::DIMENSIONLESS) {
            if let Some(r) = a.value.abs().as_exact().filter(|r| !r.is_integer()) {
                let (n, den) = (r.numer().to_i64()?, r.denom().to_i64()?);
                let top = if n == 1 {
                    x
                } else {
                    Expr::Mul(Box::new(Expr::Num(n.to_string())), Box::new(x))
                };
                let n = if n == 1 { String::new() } else { n.to_string() };
                return Some(Lit {
                    expr: with_sign(Expr::Div(
                        Box::new(top),
                        Box::new(Expr::Num(den.to_string())),
                    )),
                    text: format!("{sign}{n}{}/{den}", self.var),
                    rounded: false,
                });
            }
        }
        let k = self.lit(&Quantity {
            value: a.value.abs(),
            ..a.clone()
        })?;
        let product = Expr::Mul(Box::new(k.expr), Box::new(x));
        let dot = if a.dim.compatible(&Dim::DIMENSIONLESS) && !k.text.contains('/') {
            ""
        } else {
            "·"
        };
        Some(Lit {
            expr: if negative {
                Expr::Neg(Box::new(product))
            } else {
                product
            },
            text: format!(
                "{}{}{dot}{}",
                if negative { "−" } else { "" },
                k.text,
                self.var
            ),
            rounded: k.rounded,
        })
    }

    /// One side `a·x + b`, leaving out a zero term.
    fn side(&self, a: &Quantity, b: &Quantity) -> Option<(Expr, bool)> {
        if a.value.is_zero() {
            let l = self.lit(b)?;
            return Some((l.expr, l.rounded));
        }
        let t = self.term(a)?;
        if b.value.is_zero() {
            return Some((t.expr, t.rounded));
        }
        let mag = self.lit(&Quantity {
            value: b.value.abs(),
            ..b.clone()
        })?;
        let e = if b.value.is_negative() {
            Expr::Sub(Box::new(t.expr), Box::new(mag.expr))
        } else {
            Expr::Add(Box::new(t.expr), Box::new(mag.expr))
        };
        Some((e, t.rounded || mag.rounded))
    }

    fn step(&self, why: String, l: (Expr, bool), r: (Expr, bool)) -> Step {
        Step {
            why,
            lhs: l.0,
            rhs: r.0,
            rounded: l.1 || r.1,
        }
    }

    /// "add 3 to both sides" or "subtract 3 from both sides", for removing `v` from the side
    /// it is on.
    fn move_text(&self, v: &Lit, negative: bool) -> String {
        let t = v.text.trim_start_matches('−');
        if negative {
            format!("add {t} to both sides")
        } else {
            format!("subtract {t} from both sides")
        }
    }

    fn steps(&self, lhs: &Expr, rhs: &Expr) -> Option<Vec<Step>> {
        let zero = |q: &Quantity| Quantity {
            value: Number::int(0),
            ..q.clone()
        };
        let mut out = Vec::new();
        let collect = !simple(lhs, self.var) || !simple(rhs, self.var);
        if collect || self.knowns {
            let why = match (self.knowns, collect) {
                (true, true) => "put in the known values, expand and collect like terms",
                (true, false) => "put in the known values",
                _ => "expand and collect like terms",
            };
            out.push(self.step(
                why.into(),
                self.side(&self.al, &self.bl)?,
                self.side(&self.ar, &self.br)?,
            ));
        }
        // The x terms to the left.
        if !self.ar.value.is_zero() {
            let t = self.term(&self.ar)?;
            out.push(self.step(
                self.move_text(&t, self.ar.value.is_negative()),
                self.side(&self.a, &self.bl)?,
                self.side(&zero(&self.ar), &self.br)?,
            ));
        }
        // The numbers to the right.
        if !self.bl.value.is_zero() {
            let b = self.lit(&self.bl)?;
            out.push(self.step(
                self.move_text(&b, self.bl.value.is_negative()),
                self.side(&self.a, &zero(&self.bl))?,
                self.side(&zero(&self.ar), &self.c)?,
            ));
        }
        let x = (Expr::Ident(self.var.to_string()), false);
        if !is_one(&self.a) {
            let value = match &self.shown {
                Some(shown) => {
                    let mut l = from_shown(shown, false)?;
                    l.rounded |= !self.x.value.is_exact();
                    l
                }
                None => self.lit(&self.x)?,
            };
            if is_one(&self.a.negated()) {
                out.push(self.step(
                    "multiply both sides by −1".into(),
                    x,
                    (value.expr, value.rounded),
                ));
                return Some(out);
            }
            let (a, c) = (self.lit(&self.a)?, self.lit(&self.c)?);
            // A fraction (`x/3`, `2x/3`): multiply by its reciprocal rather than divide by it.
            let fraction = self.a.dim.compatible(&Dim::DIMENSIONLESS)
                && self.a.value.as_exact().is_some_and(|r| !r.is_integer());
            if fraction {
                let one = quantity(Number::int(1), Dim::DIMENSIONLESS);
                let recip = self.lit(&one.divided_by(&self.a, &mut Vec::new()).ok()?)?;
                out.push(self.step(
                    format!("multiply both sides by {}", recip.text),
                    x.clone(),
                    (
                        Expr::Mul(Box::new(c.expr), Box::new(recip.expr)),
                        recip.rounded || c.rounded,
                    ),
                ));
                out.push(self.step("work out the value".into(), x, (value.expr, value.rounded)));
                return Some(out);
            }
            out.push(self.step(
                format!("divide both sides by {}", a.text),
                x.clone(),
                (
                    Expr::Div(Box::new(c.expr), Box::new(a.expr)),
                    a.rounded || c.rounded,
                ),
            ));
            out.push(self.step("work out the value".into(), x, (value.expr, value.rounded)));
        }
        Some(out)
    }
}

/// Already in the form `a·x + b` (at most one x term, no brackets around x): no expanding
/// step is needed.
fn simple(e: &Expr, var: &str) -> bool {
    // One term: `x`, `−x`, `2x`, `x/3`, `2x/3`, `200 MPa·A`, or a term without x.
    fn term(e: &Expr, var: &str) -> bool {
        let has = |e: &Expr| e.mentions(var);
        match e {
            Expr::Neg(a) => term(a, var),
            Expr::Mul(a, b) => (term(a, var) && !has(b)) || (term(b, var) && !has(a)),
            Expr::Div(a, b) => term(a, var) && !has(b),
            Expr::Add(..) | Expr::Sub(..) => !has(e),
            e => matches!(e, Expr::Ident(n) if n == var) || !has(e),
        }
    }
    let has = |e: &Expr| e.mentions(var);
    match e {
        Expr::Add(a, b) | Expr::Sub(a, b) => (term(a, var) && !has(b)) || (term(b, var) && !has(a)),
        e => term(e, var),
    }
}

/// Every step has the same solution as the equation: at sample values of the unknown, its
/// `lhs − rhs` is a fixed non-zero multiple of the equation's.
fn verify(
    settings: &Settings,
    eq: (&Expr, &Expr),
    var: &str,
    dim: Dim,
    env: &Env,
    steps: &[Step],
) -> bool {
    let points: Vec<Number> = ["0.37", "1.91", "4.3"]
        .iter()
        .map(|p| Number::parse(p).expect("a number"))
        .collect();
    let residual = |l: &Expr, r: &Expr, k: &Number| -> Option<f64> {
        let (a, b) = sides(settings, (l, r), var, dim, k, env).ok()?;
        a.dim
            .compatible(&b.dim)
            .then(|| a.value.to_f64() - b.value.to_f64())
    };
    let Some(base) = points
        .iter()
        .map(|k| residual(eq.0, eq.1, k))
        .collect::<Option<Vec<f64>>>()
    else {
        return false;
    };
    let pivot = (0..base.len())
        .max_by(|&i, &j| base[i].abs().total_cmp(&base[j].abs()))
        .expect("points");
    if base[pivot] == 0.0 {
        return false;
    }
    steps.iter().all(|s| {
        let tol = if s.rounded { 2e-3 } else { 1e-9 };
        let Some(r) = points
            .iter()
            .map(|k| residual(&s.lhs, &s.rhs, k))
            .collect::<Option<Vec<f64>>>()
        else {
            return false;
        };
        let k = r[pivot] / base[pivot];
        let scale = r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        k.is_finite()
            && k != 0.0
            && r.iter()
                .zip(&base)
                .all(|(v, b)| close(*v, k * b, tol, scale))
    })
}

#[cfg(test)]
mod tests {
    use crate::pretty::Pretty;
    use crate::{Settings, SheetLine, evaluate_sheet};

    fn sheet(src: &str, pairs: &[(&str, &str)]) -> Vec<SheetLine> {
        let pairs: Vec<_> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        evaluate_sheet(src, &Settings::from_pairs(&pairs).unwrap())
    }

    fn flat(p: &Pretty) -> String {
        match p {
            Pretty::Text(_, s) => s.clone(),
            Pretty::Row(v) => v.iter().map(flat).collect::<Vec<_>>().join(" "),
            Pretty::Frac(a, b) => format!("({})/({})", flat(a), flat(b)),
            Pretty::Sup(a, b) => format!("{}^{}", flat(a), flat(b)),
            Pretty::Sub(a, b) => format!("{}_{}", flat(a), flat(b)),
            Pretty::Sqrt(a) => format!("√({})", flat(a)),
            Pretty::Paren(a) => format!("({})", flat(a)),
            Pretty::Abs(a) => format!("|{}|", flat(a)),
        }
    }

    fn steps(l: &SheetLine) -> Vec<(String, String)> {
        l.result
            .steps
            .iter()
            .map(|s| (s.why.clone(), flat(&s.pretty)))
            .collect()
    }

    #[test]
    fn a_linear_equation_is_solved_with_its_steps() {
        let r = sheet("2x + 3 = 7", &[("mode", "student")]);
        assert_eq!(r[0].result.display.as_deref(), Some("x = 2"));
        assert_eq!(r[0].result.solved_for.as_deref(), Some("x"));
        assert!(r[0].result.diagnostics.is_empty(), "{:?}", r[0].result);
        let s = steps(&r[0]);
        let why: Vec<&str> = s.iter().map(|(w, _)| w.as_str()).collect();
        assert_eq!(
            why,
            [
                "subtract 3 from both sides",
                "divide both sides by 2",
                "work out the value"
            ]
        );
        assert_eq!(s.last().unwrap().1, "x = 2");
    }

    #[test]
    fn brackets_and_unknowns_on_both_sides() {
        let r = sheet("3(x − 1) = 2x + 5", &[("mode", "student")]);
        assert_eq!(r[0].result.display.as_deref(), Some("x = 8"));
        let s = steps(&r[0]);
        assert_eq!(s[0].0, "expand and collect like terms");
        assert_eq!(s[1].0, "subtract 2x from both sides");
        assert_eq!(s[2].0, "add 3 to both sides");
        assert_eq!(s.len(), 3, "{s:?}");
        // Fractions stay exact; the unknown on the right only.
        let r = sheet("2x + 1 = 2", &[("mode", "student")]);
        assert_eq!(r[0].result.display.as_deref(), Some("x = 0.5"));
        let r = sheet("x/3 + 1 = 2", &[("mode", "student")]);
        assert_eq!(r[0].result.display.as_deref(), Some("x = 3"));
        let r = sheet("10 = 4 − 3x", &[("mode", "student")]);
        assert_eq!(r[0].result.display.as_deref(), Some("x = −2"));
        assert!(!r[0].result.steps.is_empty());
    }

    #[test]
    fn the_unknown_can_have_a_unit() {
        let r = sheet("F = 12.5 kN\nA·200 MPa = F", &[("mode", "student")]);
        assert_eq!(r[1].result.display.as_deref(), Some("A = 6.25×10⁻⁵ m²"));
        assert!(!r[1].result.steps.is_empty());
        let r = sheet("F = 12.5 kN\nA·200 MPa = F == mm²", &[("mode", "student")]);
        assert_eq!(r[1].result.display.as_deref(), Some("A = 62.5 mm²"));
        let s = steps(&r[1]);
        assert!(
            s.iter().any(|(w, _)| w == "divide both sides by 200 MPa"),
            "{s:?}"
        );
        // The known values go in first; the last step is in the unit asked for.
        assert_eq!(s[0].0, "put in the known values");
        assert_eq!(s.last().unwrap().1, "A = 62.5 mm²");
        // A line solved on its own reads like a solve block.
        assert_eq!(r[1].kind, crate::LineKind::Solve);
    }

    #[test]
    fn fractions_are_multiplied_away() {
        let r = sheet("x/3 + 1 = 2\n5 − z/4 = 1\n2y/3 = 4", &[("mode", "student")]);
        let plain = |l: &SheetLine| -> Vec<(String, String)> {
            l.result
                .steps
                .iter()
                .map(|s| (s.why.clone(), crate::pretty::plain(&s.pretty)))
                .collect()
        };
        assert_eq!(
            plain(&r[0]),
            [
                ("subtract 1 from both sides".into(), "x/3 = 1".into()),
                ("multiply both sides by 3".into(), "x = 1 · 3".into()),
                ("work out the value".into(), "x = 3".into()),
            ]
        );
        let z = plain(&r[1]);
        assert_eq!(z[0].1, "−z/4 = −4", "{z:?}");
        assert_eq!(
            z[1],
            ("multiply both sides by −4".into(), "z = −4 · (−4)".into())
        );
        // Already `a·x = c`: no "collect" step.
        let y = plain(&r[2]);
        assert_eq!(y[0].0, "multiply both sides by 3/2", "{y:?}");
        assert_eq!(r[2].result.display.as_deref(), Some("y = 6"));
    }

    #[test]
    fn equations_it_does_not_solve() {
        let r = sheet(
            "x² = 4\nx + 1 = x + 2\n2x = x + x\nx + y = 3",
            &[("mode", "student")],
        );
        assert_eq!(r[0].result.diagnostics, ["E-SOLVE-NONLINEAR"]);
        assert_eq!(r[1].result.diagnostics, ["E-EQ-NO-SOLUTION"]);
        assert_eq!(r[2].result.diagnostics, ["I-EQ-ALWAYS-TRUE"]);
        assert_eq!(r[3].result.diagnostics, ["E-UNDEFINED"]);
        assert!(r.iter().all(|l| l.result.display.is_none()));
    }

    #[test]
    fn exam_mode_and_checked_working_keep_the_answer_hidden() {
        let exam = sheet("2x + 3 = 7", &[("mode", "student"), ("examMode", "true")]);
        assert_eq!(exam[0].result.display, None);
        assert!(exam[0].result.diagnostics.is_empty() && exam[0].result.steps.is_empty());
        // The student's own steps follow: the line shows nothing, the steps are checked.
        let own = sheet("2x + 3 = 7\n⇔ 2x = 4", &[("mode", "student")]);
        assert_eq!(own[0].result.display, None);
        assert!(own[0].result.steps.is_empty());
        assert_eq!(
            own[1].result.check.as_ref().and_then(|c| c.follows),
            Some(true)
        );
        // Engineer mode solves too; the steps are there for "show steps".
        let eng = sheet("2x + 3 = 7", &[("mode", "engineer")]);
        assert_eq!(eng[0].result.display.as_deref(), Some("x = 2"));
        assert!(!eng[0].result.steps.is_empty());
    }
}

#[cfg(test)]
#[test]
fn an_angle_unknown_keeps_its_steps() {
    let s = Settings::from_pairs(&[("mode".into(), "student".into())]).unwrap();
    let r = crate::evaluate_sheet("2θ + 10° = 70° == °", &s);
    assert_eq!(r[0].result.display.as_deref(), Some("θ = 30°"));
    let last = r[0]
        .result
        .steps
        .last()
        .map(|s| crate::pretty::plain(&s.pretty));
    assert_eq!(last.as_deref(), Some("θ = 30 °"));
}
