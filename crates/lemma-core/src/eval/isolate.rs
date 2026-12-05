//! Getting the unknown of a one-equation `solve` block on its own (BLUEPRINT §2.4): `σ = F/A`,
//! solved for A, gives `A = F/σ`. The unknown must appear once. The operations around it are
//! undone from the outside in, one step each: add ↔ subtract, multiply ↔ divide, a power ↔ its
//! root, `e^x` or `exp(x)` ↔ `ln`, `10^x` ↔ `log` (another base `a^x` becomes `x·ln(a)`). With the other names defined, the block keeps its numeric answer and the steps lead to
//! it; with some not defined, the answer is the formula.
//!
//! Every step is checked: with values for the other names (theirs, or sample values in the
//! dimensions the equation implies), the formula's value must satisfy the equation and each
//! step. If any check fails, there are no steps (and no formula).

use super::{Binding, Ctx, Env, Settings, Value, calculus, literal};
use crate::DerivStep;
use crate::ast::{Expr, RelOp};
use crate::pretty::{equation, expr as pretty_expr, plain};
use lemma_units::{Dim, Number, Quantity};

fn b(e: Expr) -> Box<Expr> {
    Box::new(e)
}

fn eq(l: Expr, r: Expr) -> Expr {
    Expr::Compare(b(l), vec![(RelOp::Eq, r)])
}

/// An expression as it reads in a reason: `2E`, `F/A`, `(1/R_1 + 1/R_2)`.
fn text(e: &Expr) -> String {
    let t = plain(&pretty_expr(e, 1));
    if matches!(e, Expr::Add(..) | Expr::Sub(..)) {
        format!("({t})")
    } else {
        t
    }
}

/// `−e`, without a double sign: `−(p − q)` is `q − p`.
fn neg(e: Expr) -> Expr {
    match e {
        Expr::Neg(x) => *x,
        Expr::Sub(p, q) => Expr::Sub(q, p),
        e => Expr::Neg(b(e)),
    }
}

fn call(f: &str, x: Expr) -> Expr {
    Expr::Call(f.into(), vec![x])
}

const LN: &str = "take the natural logarithm (ln) of both sides";

/// Undoes the outermost operation around `var` in `v`, the side that holds it: the new side
/// with `var`, the new other side, and why.
fn undo(var: &str, v: &Expr, o: Expr) -> Option<(Expr, Expr, String)> {
    use Expr::*;
    let has = |e: &Expr| e.mentions(var);
    let one = |x: &Expr, y: &Expr| has(x) != has(y);
    Some(match v {
        Add(x, y) if one(x, y) => {
            let (v, k) = if has(x) { (x, y) } else { (y, x) };
            let why = format!("subtract {} from both sides", text(k));
            (*v.clone(), Sub(b(o), k.clone()), why)
        }
        Sub(x, y) if one(x, y) && has(x) => {
            let why = format!("add {} to both sides", text(y));
            (*x.clone(), Add(b(o), y.clone()), why)
        }
        Sub(x, y) if one(x, y) => {
            let why = format!("subtract {} from both sides", text(x));
            (neg(*y.clone()), Sub(b(o), x.clone()), why)
        }
        Neg(x) => (*x.clone(), neg(o), "multiply both sides by −1".into()),
        Mul(x, y) if one(x, y) => {
            let (v, k) = if has(x) { (x, y) } else { (y, x) };
            let why = format!("divide both sides by {}", text(k));
            (*v.clone(), Div(b(o), k.clone()), why)
        }
        Div(x, y) if one(x, y) => {
            let why = format!("multiply both sides by {}", text(y));
            if has(x) {
                (*x.clone(), Mul(b(o), y.clone()), why)
            } else {
                // `F/A = σ`: times A gives `σ·A = F`; the next step divides.
                (Mul(b(o), y.clone()), *x.clone(), why)
            }
        }
        PowLit(x, 2) => (
            *x.clone(),
            Sqrt(b(o)),
            "take the square root of both sides (the positive root)".into(),
        ),
        PowLit(x, n) if *n > 2 => (
            *x.clone(),
            Pow(b(o), b(Div(b(Num("1".into())), b(Num(n.to_string()))))),
            format!("raise both sides to the power 1/{n}"),
        ),
        Sqrt(x) => (*x.clone(), PowLit(b(o), 2), "square both sides".into()),
        Call(f, a) if a.len() == 1 && f == "exp" => (a[0].clone(), call("ln", o), LN.into()),
        Call(f, a) if a.len() == 1 && f == "ln" => (
            a[0].clone(),
            call("exp", o),
            "raise e to the power of each side (exp undoes ln)".into(),
        ),
        Call(f, a) if a.len() == 1 && f == "log" => (
            a[0].clone(),
            Pow(b(Num("10".into())), b(o)),
            "raise 10 to the power of each side (it undoes log)".into(),
        ),
        Pow(x, y) if !has(x) => match &**x {
            Ident(e) if e == "e" => (*y.clone(), call("ln", o), LN.into()),
            Num(t) if t == "10" => (
                *y.clone(),
                call("log", o),
                "take log (base 10) of both sides".into(),
            ),
            // `ln(aˣ) = x·ln(a)`; the next step divides.
            _ => (
                Mul(y.clone(), b(call("ln", *x.clone()))),
                call("ln", o),
                LN.into(),
            ),
        },
        Pow(x, y) if !has(y) => {
            let t = text(y);
            let t = if matches!(**y, Mul(..) | Div(..) | Neg(..)) {
                format!("({t})")
            } else {
                t
            };
            (
                *x.clone(),
                Pow(b(o), b(Div(b(Num("1".into())), y.clone()))),
                format!("raise both sides to the power 1/{t}"),
            )
        }
        _ => return None,
    })
}

/// A step: why, the side with the unknown, the other side.
type Step = (String, Expr, Expr);

/// The steps that get `var` on its own, each `(why, side with var, other side)`, and the
/// formula it equals.
fn rearrange(var: &str, lhs: &Expr, rhs: &Expr) -> Option<(Vec<Step>, Expr)> {
    let (mut v, mut o) = match (lhs.mentions(var), rhs.mentions(var)) {
        (true, false) => (lhs.clone(), rhs.clone()),
        (false, true) => (rhs.clone(), lhs.clone()),
        _ => return None,
    };
    let mut steps = Vec::new();
    while !matches!(&v, Expr::Ident(n) if n == var) {
        let (nv, no, why) = undo(var, &calculus::simplify(&v), o)?;
        (v, o) = (nv, calculus::simplify(&no));
        steps.push((why, v.clone(), o.clone()));
        if steps.len() > 12 {
            return None;
        }
    }
    Some((steps, o))
}

/// The equation holds with `var` = `x`: its sides agree to 1e-9 of their size.
fn holds(settings: &Settings, var: &str, (l, r): (&Expr, &Expr), at: &Env, x: &Quantity) -> bool {
    let mut at = at.clone();
    at.vars
        .insert(var.to_string(), Binding::Value(Value::Q(x.clone())));
    let mut cx = Ctx {
        settings,
        diags: Vec::new(),
    };
    match (cx.quantity(l, &at), cx.quantity(r, &at)) {
        (Ok(l), Ok(r)) if l.dim.compatible(&r.dim) => {
            let (l, r) = (l.value.to_f64(), r.value.to_f64());
            (l - r).abs() <= 1e-9 * l.abs().max(r.abs()).max(1e-300)
        }
        _ => false,
    }
}

/// The formula's value at `at`, if it satisfies the equation and every step there.
fn check(
    settings: &Settings,
    var: &str,
    eq: (&Expr, &Expr),
    (steps, f): &(Vec<Step>, Expr),
    at: &Env,
) -> Option<Quantity> {
    let mut cx = Ctx {
        settings,
        diags: Vec::new(),
    };
    let x = cx.quantity(f, at).ok()?;
    let all = holds(settings, var, eq, at, &x)
        && steps
            .iter()
            .all(|(_, v, o)| holds(settings, var, (v, o), at, &x));
    all.then_some(x)
}

fn deriv_steps(steps: Vec<Step>) -> Vec<DerivStep> {
    steps
        .into_iter()
        .map(|(why, v, o)| DerivStep {
            why,
            pretty: equation(&eq(v, o)),
        })
        .collect()
}

/// Both sides with functions defined above put in, and `a(b)` that is not a call as a product.
fn inlined(lhs: &Expr, rhs: &Expr, env: &Env) -> Option<(Expr, Expr)> {
    let mut names = Vec::new();
    Some((
        calculus::inline(lhs, env, &mut names, 0)?,
        calculus::inline(rhs, env, &mut names, 0)?,
    ))
}

/// The unknown appears once and each operation around it is undone one-to-one (no square
/// root, no even power): the equation has one solution at most, whatever the guess.
pub(super) fn one_solution(var: &str, lhs: &Expr, rhs: &Expr, env: &Env) -> bool {
    inlined(lhs, rhs, env)
        .and_then(|(l, r)| rearrange(var, &l, &r))
        .is_some_and(|(steps, _)| {
            steps.iter().all(|(why, ..)| {
                !why.contains("root") && !why.starts_with("raise both sides to the power")
            })
        })
}

/// `solve A:` with the one equation `σ = F/A`, where other names are not defined: the formula
/// `A = F/σ` and its steps.
pub(super) fn formula(
    settings: &Settings,
    var: &str,
    lhs: &Expr,
    rhs: &Expr,
    env: &Env,
) -> Option<(String, Vec<DerivStep>)> {
    let (lhs, rhs) = inlined(lhs, rhs, env)?;
    let done = rearrange(var, &lhs, &rhs)?;
    let mut others = super::free_variables(&[&lhs, &rhs], env);
    others.retain(|n| n != var);
    let mut cx = Ctx {
        settings,
        diags: Vec::new(),
    };
    let compare = eq(lhs.clone(), rhs.clone());
    let dims = cx
        .infer_dims(&others, &[&compare], env)
        .unwrap_or_else(|_| vec![Dim::DIMENSIONLESS; others.len()]);
    const SAMPLES: [f64; 6] = [1.37, 2.71, 0.53, 4.19, 1.83, 3.07];
    // Two sets where the formula has a value (`ln(a − y)` has none with y > a): the first
    // three sets, then the same numbers the other way round.
    let mut good = 0;
    for set in 0..6usize {
        let mut at = env.clone();
        for (j, (n, dim)) in others.iter().zip(&dims).enumerate() {
            let k = if set < 3 {
                2 * set + j
            } else {
                (2 * set + 1 + 6 * j).wrapping_sub(j)
            };
            let q = Quantity {
                value: Number::Float(SAMPLES[k % SAMPLES.len()]),
                dim: *dim,
                point: false,
                kind: None,
            };
            at.vars.insert(n.clone(), Binding::Value(Value::Q(q)));
        }
        if cx.quantity(&done.1, &at).is_err() {
            continue;
        }
        check(settings, var, (&lhs, &rhs), &done, &at)?;
        good += 1;
        if good == 2 {
            break;
        }
    }
    (good == 2).then_some(())?;
    let (steps, f) = done;
    let sentence = plain(&equation(&eq(Expr::Ident(var.to_string()), f)));
    Some((sentence, deriv_steps(steps)))
}

/// The steps to the numeric answer of `solve A:` with the one equation `50 MPa = F/A` and `F`
/// defined: get A on its own, put in the known values (as `shown`), then the answer `value`
/// (`answer` as shown). Empty when a step fails its check.
pub(super) fn steps_to(
    settings: &Settings,
    var: &str,
    (lhs, rhs): (&Expr, &Expr),
    env: &Env,
    shown: &std::collections::HashMap<String, String>,
    (value, answer): (&Quantity, &str),
) -> Vec<DerivStep> {
    (|| {
        let (lhs, rhs) = inlined(lhs, rhs, env)?;
        let done = rearrange(var, &lhs, &rhs)?;
        let x = check(settings, var, (&lhs, &rhs), &done, env)?;
        let (vx, sx) = (x.value.to_f64(), value.value.to_f64());
        if (vx - sx).abs() > 1e-6 * vx.abs().max(sx.abs()).max(1e-300) {
            return None;
        }
        let (mut steps, f) = done;
        let name = || Expr::Ident(var.to_string());
        // The known values put in, as the sheet shows them.
        let mut put = f.clone();
        for n in f.free_names() {
            if let (Some(Binding::Value(Value::Q(_))), Some(t)) = (env.vars.get(&n), shown.get(&n))
            {
                put = calculus::replace(&put, &n, &literal(t)?)?;
            }
        }
        if put != f {
            let mut cx = Ctx {
                settings,
                diags: Vec::new(),
            };
            let v = cx.quantity(&put, env).ok()?.value.to_f64();
            if (v - sx).abs() > 2e-3 * v.abs().max(sx.abs()).max(1e-300) {
                return None;
            }
            steps.push(("put in the known values".into(), name(), put));
        }
        steps.push(("work out the value".into(), name(), literal(answer)?));
        Some(deriv_steps(steps))
    })()
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use crate::{Settings, SheetLine, evaluate_sheet};

    fn sheet(src: &str) -> Vec<SheetLine> {
        let pairs = [("mode".to_string(), "student".to_string())];
        evaluate_sheet(src, &Settings::from_pairs(&pairs).unwrap())
    }

    fn steps(l: &SheetLine) -> Vec<(String, String)> {
        l.result
            .steps
            .iter()
            .map(|s| (s.why.clone(), crate::pretty::plain(&s.pretty)))
            .collect()
    }

    #[test]
    fn a_formula_solved_for_one_of_its_names() {
        let r = sheet("solve A:\n  σ = F/A");
        assert_eq!(r[0].result.display.as_deref(), Some("A = F/σ"));
        assert_eq!(r[0].result.solved_for.as_deref(), Some("A"));
        assert!(r[0].result.diagnostics.is_empty(), "{:?}", r[0].result);
        assert_eq!(
            steps(&r[0]),
            [
                ("multiply both sides by A".into(), "σ · A = F".into()),
                ("divide both sides by σ".into(), "A = F/σ".into()),
            ]
        );
        let r = sheet("solve t:\n  v = u + a·t");
        assert_eq!(r[0].result.display.as_deref(), Some("t = (v − u)/a"));
        let r = sheet("solve v:\n  E = m·v²/2");
        assert_eq!(r[0].result.display.as_deref(), Some("v = √(2E/m)"));
        let s = steps(&r[0]);
        assert_eq!(
            s.last().unwrap().0,
            "take the square root of both sides (the positive root)"
        );
        // A name defined above stays a name, with its dimension.
        let r = sheet("g = 9.81 m/s²\nsolve h:\n  v = √(2g·h)");
        assert_eq!(r[1].result.display.as_deref(), Some("h = v²/(2g)"));
        let r = sheet("solve R:\n  1/R = 1/R_1 + 1/R_2");
        assert_eq!(steps(&r[0])[1].0, "divide both sides by (1/R_1 + 1/R_2)");
        // Twice in the equation: not rearranged.
        let r = sheet("solve x:\n  x·y = x + 2");
        assert_eq!(r[0].result.solved_for, None);
        // Exam mode: the student's work.
        let exam = Settings::from_pairs(&[
            ("mode".to_string(), "student".to_string()),
            ("examMode".to_string(), "true".to_string()),
        ])
        .unwrap();
        let r = evaluate_sheet("solve A:\n  σ = F/A", &exam);
        assert_eq!(r[0].result.display, None);
    }

    #[test]
    fn logarithms_and_exponentials() {
        let r = sheet("solve t:\n  T = T_0·e^(−t/τ)");
        assert_eq!(r[0].result.display.as_deref(), Some("t = −τ · ln(T/T_0)"));
        assert_eq!(
            steps(&r[0]),
            [
                ("divide both sides by T_0".into(), "e^(−t/τ) = T/T_0".into()),
                (
                    "take the natural logarithm (ln) of both sides".into(),
                    "−t/τ = ln(T/T_0)".into()
                ),
                (
                    "multiply both sides by −1".into(),
                    "t/τ = −ln(T/T_0)".into()
                ),
                (
                    "multiply both sides by τ".into(),
                    "t = −τ · ln(T/T_0)".into()
                ),
            ]
        );
        let r = sheet("solve t:\n  N = N_0·exp(−λ·t)");
        assert_eq!(r[0].result.display.as_deref(), Some("t = −ln(N/N_0)/λ"));
        // Another base: ln(2ⁿ) = n·ln(2).
        let r = sheet("solve n:\n  P = P_0·2^n");
        assert_eq!(r[0].result.display.as_deref(), Some("n = ln(P/P_0)/ln(2)"));
        // log is base 10; ln is undone by exp.
        let r = sheet("solve x:\n  L = 10·log(x/x_0)");
        assert_eq!(r[0].result.display.as_deref(), Some("x = x_0 · 10^(L/10)"));
        let r = sheet("solve x:\n  y = ln(x/a)");
        assert_eq!(r[0].result.display.as_deref(), Some("x = a · exp(y)"));
        // The formula has a value only where a > y: other sample values are tried.
        let r = sheet("solve x:\n  y = a − e^x");
        assert_eq!(r[0].result.display.as_deref(), Some("x = ln(a − y)"));
        // A power with the unknown in its base.
        let r = sheet("solve r:\n  A = P·(1 + r)^n");
        assert_eq!(r[0].result.display.as_deref(), Some("r = (A/P)^(1/n) − 1"));
        // With values: the time to cool from 70 K above ambient to 30 K, and no warning
        // about a guess (one solution).
        let r = sheet("θ_0 = 70 K\nτ = 8 min\nsolve t:\n  30 K = θ_0·e^(−t/τ)");
        assert_eq!(r[2].result.display.as_deref(), Some("t = 406.7 s"));
        assert!(r[2].result.diagnostics.is_empty(), "{:?}", r[2].result);
        let s = steps(&r[2]);
        assert_eq!(
            s[s.len() - 2].1,
            "t = −8 min · ln((30 K)/(70 K))".to_string()
        );
    }

    #[test]
    fn with_the_values_known_the_steps_lead_to_the_number() {
        let r = sheet("F = 10 kN\nsolve A:\n  50 MPa = F/A");
        assert_eq!(r[1].result.display.as_deref(), Some("A = 2×10⁻⁴ m²"));
        assert_eq!(
            steps(&r[1]),
            [
                ("multiply both sides by A".into(), "50 MPa · A = F".into()),
                (
                    "divide both sides by 50 MPa".into(),
                    "A = F/(50 MPa)".into()
                ),
                (
                    "put in the known values".into(),
                    "A = (10 kN)/(50 MPa)".into()
                ),
                ("work out the value".into(), "A = 2 × 10⁻⁴ m²".into()),
            ]
        );
        // Twice in the equation: the steps for a linear equation (eval/steps.rs).
        let r = sheet("solve z:\n  2z + 3 = z + 5");
        assert_eq!(steps(&r[0]).last().unwrap().1, "z = 2");
    }
}
