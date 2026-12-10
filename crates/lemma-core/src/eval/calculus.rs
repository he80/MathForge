//! Rule-based steps for a derivative `d/dx(…)` (BLUEPRINT §2.4, steps v1, stage 17b).
//!
//! The engine takes `d/dx` numerically, at the current value of `x`. The steps show the same
//! derivative by the textbook rules: functions defined above are put in, then one rule at a
//! time (sum, constant factor, product, quotient, power, chain, sin/cos/tan/exp/ln/√),
//! applied wherever it fits in the expression, then the result is tidied and evaluated at `x`.
//!
//! Every step is checked before any is shown: at three values of `x` near the current one, it
//! must have the same value as the engine's numeric derivative. If one does not, no step is
//! shown.

use super::{Binding, Ctx, Env, Settings, Value, bind, literal};
use crate::DerivStep;
use crate::ast::Expr;
use crate::pretty::{Pretty, expr as pretty};

fn b(e: Expr) -> Box<Expr> {
    Box::new(e)
}

fn num(n: i64) -> Expr {
    if n < 0 {
        Expr::Neg(b(Expr::Num((-n).to_string())))
    } else {
        Expr::Num(n.to_string())
    }
}

fn int(e: &Expr) -> Option<i64> {
    match e {
        Expr::Num(s) => s.parse().ok(),
        Expr::Neg(a) => int(a).map(|n| -n),
        _ => None,
    }
}

/// The steps for `d/dvar(body)`, whose value is shown as `value`; empty when the rules do not
/// cover it or a step fails its check.
pub(super) fn derivative(
    settings: &Settings,
    var: &str,
    body: &Expr,
    at: Option<&str>,
    value: &str,
    env: &Env,
) -> Vec<DerivStep> {
    let d = |e: Expr| Expr::Derivative {
        var: var.to_string(),
        body: b(e),
    };
    let mut out: Vec<(String, Expr)> = Vec::new();
    // Functions defined above are put in first (`w(x)` → its formula).
    let mut names = Vec::new();
    let Some(open) = inline(body, env, &mut names, 0) else {
        return Vec::new();
    };
    let mut cur = d(open);
    if !names.is_empty() {
        out.push((
            format!("put in the definition of {}", names.join(", ")),
            cur.clone(),
        ));
    }
    for _ in 0..24 {
        let Some(first) = first_rule(&cur, var) else {
            break;
        };
        let Some((why, _)) = first else {
            return Vec::new();
        };
        cur = apply(&cur, var, &why);
        out.push((why, cur.clone()));
    }
    if first_rule(&cur, var).is_some() {
        return Vec::new();
    }
    let tidy = simplify(&cur);
    if tidy != cur {
        out.push(("simplify".into(), tidy));
    }
    if !verify(settings, var, body, env, &out) {
        return Vec::new();
    }
    let mut steps: Vec<DerivStep> = out
        .into_iter()
        .map(|(why, e)| DerivStep {
            why,
            pretty: Pretty::Row(vec![Pretty::Text("eq", "=".into()), pretty(&e, 0)]),
        })
        .collect();
    // The value at the current x, as the line shows it.
    if let (Some(x), Some(v)) = (at, literal(value)) {
        let rel = if value.starts_with('≈') { "≈" } else { "=" };
        steps.push(DerivStep {
            why: format!("at {var} = {x}"),
            pretty: Pretty::Row(vec![Pretty::Text("eq", rel.into()), pretty(&v, 0)]),
        });
    }
    steps
}

/// `e` with calls of functions defined above replaced by their formulas (arguments put in for
/// the parameters), and `a(b)` that is not a call written as the product it is.
pub(super) fn inline(e: &Expr, env: &Env, names: &mut Vec<String>, depth: u8) -> Option<Expr> {
    use Expr::*;
    let mut s = |x: &Expr| inline(x, env, names, depth);
    Some(match e {
        ApplyOrMul(f, args) => match env.vars.get(f) {
            Some(Binding::Value(Value::Func(def))) if depth < 4 => {
                if def.params.len() != args.len() {
                    return None;
                }
                let args: Vec<Expr> = args.iter().map(&mut s).collect::<Option<_>>()?;
                let mut body = def.body.clone();
                for (p, a) in def.params.iter().zip(&args) {
                    body = replace(&body, p, a)?;
                }
                if !names.contains(f) {
                    names.push(f.clone());
                }
                inline(&body, env, names, depth + 1)?
            }
            Some(Binding::Value(Value::Func(_))) => return None,
            _ => {
                let [arg] = args.as_slice() else {
                    return None;
                };
                Mul(b(Ident(f.clone())), b(s(arg)?))
            }
        },
        Num(_) | Ident(_) | Hole => e.clone(),
        WithUnit(a, u) => WithUnit(b(s(a)?), u.clone()),
        Degree(a) => Degree(b(s(a)?)),
        Neg(a) => Neg(b(s(a)?)),
        PowLit(a, n) => PowLit(b(s(a)?), *n),
        Sqrt(a) => Sqrt(b(s(a)?)),
        Add(x, y) => Add(b(s(x)?), b(s(y)?)),
        Sub(x, y) => Sub(b(s(x)?), b(s(y)?)),
        Mul(x, y) => Mul(b(s(x)?), b(s(y)?)),
        Div(x, y) => Div(b(s(x)?), b(s(y)?)),
        Pow(x, y) => Pow(b(s(x)?), b(s(y)?)),
        Call(n, args) => Call(n.clone(), args.iter().map(&mut s).collect::<Option<_>>()?),
        Percent(a) => Percent(b(s(a)?)),
        Factorial(a) => Factorial(b(s(a)?)),
        Compare(a, chain) => {
            let first = s(a)?;
            let mut rest = Vec::new();
            for (op, x) in chain {
                rest.push((*op, s(x)?));
            }
            Compare(b(first), rest)
        }
        _ => return None,
    })
}

/// `e` with the name `p` replaced by `a` (a function's parameter by its argument).
pub(super) fn replace(e: &Expr, p: &str, a: &Expr) -> Option<Expr> {
    use Expr::*;
    let s = |x: &Expr| replace(x, p, a);
    Some(match e {
        Ident(n) if n == p => a.clone(),
        Num(_) | Ident(_) | Hole => e.clone(),
        WithUnit(x, u) => WithUnit(b(s(x)?), u.clone()),
        Degree(x) => Degree(b(s(x)?)),
        Neg(x) => Neg(b(s(x)?)),
        PowLit(x, n) => PowLit(b(s(x)?), *n),
        Sqrt(x) => Sqrt(b(s(x)?)),
        Add(x, y) => Add(b(s(x)?), b(s(y)?)),
        Sub(x, y) => Sub(b(s(x)?), b(s(y)?)),
        Mul(x, y) => Mul(b(s(x)?), b(s(y)?)),
        Div(x, y) => Div(b(s(x)?), b(s(y)?)),
        Pow(x, y) => Pow(b(s(x)?), b(s(y)?)),
        Call(n, args) => Call(n.clone(), args.iter().map(s).collect::<Option<_>>()?),
        ApplyOrMul(f, args) if f != p => {
            ApplyOrMul(f.clone(), args.iter().map(s).collect::<Option<_>>()?)
        }
        _ => return None,
    })
}

/// The rule for `d/dvar(u)` and what it gives; `None` when no rule covers `u`.
fn rule(u: &Expr, var: &str) -> Option<(String, Expr)> {
    use Expr::*;
    let d = |e: &Expr| Derivative {
        var: var.to_string(),
        body: b(e.clone()),
    };
    let c = |e: &Expr| !e.mentions(var);
    let is_x = |e: &Expr| matches!(e, Ident(n) if n == var);
    // `f′(a)·a′`, without `·d/dx(x)` when `a` is `x` itself.
    let chain = |outer: Expr, a: &Expr| {
        if is_x(a) {
            outer
        } else {
            Mul(b(outer), b(d(a)))
        }
    };
    let named = |f: &str, a: &Expr, rest: &str| {
        if is_x(a) {
            format!("the derivative of {f} {var} is {rest} {var}")
        } else {
            format!("chain rule: the derivative of {f} u is {rest} u · u′")
        }
    };
    let constant = "the derivative of a constant is 0";
    Some(match u {
        e if c(e) => (constant.into(), Num("0".into())),
        Ident(_) => (format!("the derivative of {var} is 1"), Num("1".into())),
        Add(a, x) => ("sum rule".into(), Add(b(d(a)), b(d(x)))),
        Sub(a, x) => ("sum rule".into(), Sub(b(d(a)), b(d(x)))),
        Neg(a) => ("constant factor rule".into(), Neg(b(d(a)))),
        Mul(a, x) if c(a) => ("constant factor rule".into(), Mul(a.clone(), b(d(x)))),
        Mul(a, x) if c(x) => ("constant factor rule".into(), Mul(b(d(a)), x.clone())),
        Mul(a, x) => (
            "product rule: (u·v)′ = u′·v + u·v′".into(),
            Add(b(Mul(b(d(a)), x.clone())), b(Mul(a.clone(), b(d(x))))),
        ),
        Div(a, x) if c(x) => ("constant factor rule".into(), Div(b(d(a)), x.clone())),
        Div(a, x) => (
            "quotient rule: (u/v)′ = (u′·v − u·v′)/v²".into(),
            Div(
                b(Sub(b(Mul(b(d(a)), x.clone())), b(Mul(a.clone(), b(d(x)))))),
                b(PowLit(x.clone(), 2)),
            ),
        ),
        PowLit(a, n) => {
            let down = match n - 1 {
                1 => (**a).clone(),
                0 => Num("1".into()),
                k => PowLit(a.clone(), k),
            };
            let outer = Mul(b(num(*n)), b(down));
            let why = if is_x(a) {
                format!("power rule: ({var}ⁿ)′ = n·{var}ⁿ⁻¹")
            } else {
                "chain rule with the power rule: (uⁿ)′ = n·uⁿ⁻¹ · u′".into()
            };
            (why, chain(outer, a))
        }
        Pow(a, n) if c(n) => {
            let outer = Mul(n.clone(), b(Pow(a.clone(), b(Sub(n.clone(), b(num(1)))))));
            let why = if is_x(a) {
                format!("power rule: ({var}ⁿ)′ = n·{var}ⁿ⁻¹")
            } else {
                "chain rule with the power rule: (uⁿ)′ = n·uⁿ⁻¹ · u′".into()
            };
            (why, chain(outer, a))
        }
        Pow(a, n) if c(a) => {
            let e = matches!(&**a, Ident(n) if n == "e");
            let outer = if e {
                u.clone()
            } else {
                Mul(b(u.clone()), b(Call("ln".into(), vec![(**a).clone()])))
            };
            let why = if e {
                "the derivative of eᵘ is eᵘ · u′".into()
            } else {
                "the derivative of aᵘ is aᵘ · ln a · u′".into()
            };
            (why, Mul(b(outer), b(d(n))))
        }
        Sqrt(a) => (
            "the derivative of √u is u′/(2√u)".into(),
            Div(b(d(a)), b(Mul(b(num(2)), b(u.clone())))),
        ),
        Call(f, args) if args.len() == 1 => {
            let a = &args[0];
            let call = |g: &str| Call(g.into(), vec![a.clone()]);
            match f.as_str() {
                "sin" => (named("sin", a, "cos"), chain(call("cos"), a)),
                "cos" => (named("cos", a, "−sin"), Neg(b(chain(call("sin"), a)))),
                "tan" => (
                    named("tan", a, "1/cos²"),
                    chain(Div(b(num(1)), b(PowLit(b(call("cos")), 2))), a),
                ),
                "exp" => (named("exp", a, "exp"), chain(call("exp"), a)),
                "ln" => (
                    if is_x(a) {
                        format!("the derivative of ln {var} is 1/{var}")
                    } else {
                        "chain rule: the derivative of ln u is u′/u".into()
                    },
                    Div(b(if is_x(a) { num(1) } else { d(a) }), b(a.clone())),
                ),
                "sqrt" => (
                    "the derivative of √u is u′/(2√u)".into(),
                    Div(b(d(a)), b(Mul(b(num(2)), b(Sqrt(b(a.clone())))))),
                ),
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// The rule for the first `d/dx` left in `e` (reading order): `None` when there is none,
/// `Some(None)` when there is one that no rule covers.
fn first_rule(e: &Expr, var: &str) -> Option<Option<(String, Expr)>> {
    use Expr::*;
    match e {
        Derivative { var: v, body } if v == var => Some(rule(body, var)),
        Derivative { .. } | Integral { .. } | Sum { .. } | Root { .. } => Some(None),
        Num(_) | Ident(_) | Hole => None,
        WithUnit(a, _)
        | Degree(a)
        | Neg(a)
        | PowLit(a, _)
        | Sqrt(a)
        | Factorial(a)
        | Percent(a) => first_rule(a, var),
        Add(x, y) | Sub(x, y) | Mul(x, y) | Div(x, y) | Pow(x, y) => {
            first_rule(x, var).or_else(|| first_rule(y, var))
        }
        Call(_, args) | ApplyOrMul(_, args) => args.iter().find_map(|a| first_rule(a, var)),
        Compare(..) => Some(None),
    }
}

/// `e` with the rule `why` applied to every `d/dx` it fits.
fn apply(e: &Expr, var: &str, why: &str) -> Expr {
    use Expr::*;
    let s = |x: &Expr| b(apply(x, var, why));
    match e {
        Derivative { var: v, body } if v == var => match rule(body, var) {
            Some((w, r)) if w == why => r,
            _ => e.clone(),
        },
        Neg(a) => Neg(s(a)),
        PowLit(a, n) => PowLit(s(a), *n),
        Sqrt(a) => Sqrt(s(a)),
        Add(x, y) => Add(s(x), s(y)),
        Sub(x, y) => Sub(s(x), s(y)),
        Mul(x, y) => Mul(s(x), s(y)),
        Div(x, y) => Div(s(x), s(y)),
        Pow(x, y) => Pow(s(x), s(y)),
        Call(n, args) => Call(n.clone(), args.iter().map(|a| apply(a, var, why)).collect()),
        _ => e.clone(),
    }
}

/// Tidies a result: `·1`, `+ 0`, `0·…`, `x¹`, products of whole numbers, signs in front.
pub(super) fn simplify(e: &Expr) -> Expr {
    let mut cur = e.clone();
    for _ in 0..8 {
        let next = tidy(&cur);
        if next == cur {
            break;
        }
        cur = next;
    }
    cur
}

fn tidy(e: &Expr) -> Expr {
    use Expr::*;
    let zero = |e: &Expr| int(e) == Some(0);
    let one = |e: &Expr| int(e) == Some(1);
    match e {
        Neg(a) => match tidy(a) {
            a if zero(&a) => num(0),
            Neg(x) => *x,
            Num(s) => match s.parse::<i64>() {
                Ok(n) => num(-n),
                Err(_) => Neg(b(Num(s))),
            },
            a => Neg(b(a)),
        },
        Add(x, y) => match (tidy(x), tidy(y)) {
            (x, y) if zero(&y) => x,
            (x, y) if zero(&x) => y,
            (x, Neg(y)) => Sub(b(x), y),
            (x, y) => match (int(&x), int(&y)) {
                (Some(p), Some(q)) => num(p + q),
                _ => Add(b(x), b(y)),
            },
        },
        Sub(x, y) => match (tidy(x), tidy(y)) {
            (x, y) if zero(&y) => x,
            (x, y) if zero(&x) => Neg(b(y)),
            (x, Neg(y)) => Add(b(x), y),
            (x, y) => match (int(&x), int(&y)) {
                (Some(p), Some(q)) => num(p - q),
                _ => Sub(b(x), b(y)),
            },
        },
        Mul(x, y) => match (tidy(x), tidy(y)) {
            (x, y) if zero(&x) || zero(&y) => num(0),
            (Neg(x), y) => Neg(b(Mul(x, b(y)))),
            (x, Neg(y)) => Neg(b(Mul(b(x), y))),
            // `a · p/q` → `a·p / q`, so `x · 1/x` cancels.
            (x, Div(p, q)) => Div(b(Mul(b(x), p)), q),
            (x, y) => product(x, y),
        },
        Div(x, y) => match (tidy(x), tidy(y)) {
            (x, _) if zero(&x) => num(0),
            (x, y) if one(&y) => x,
            (x, y) if x == y => num(1),
            (Neg(x), y) => Neg(b(Div(x, b(y)))),
            (x, y) => Div(b(x), b(y)),
        },
        PowLit(a, n) => match (tidy(a), *n) {
            (a, 1) => a,
            (_, 0) => num(1),
            (a, n) => PowLit(b(a), n),
        },
        Pow(x, y) => {
            let (x, y) = (tidy(x), tidy(y));
            match int(&y) {
                Some(1) => x,
                Some(n) if (-9..=9).contains(&n) && n != 0 => PowLit(b(x), n),
                _ => Pow(b(x), b(y)),
            }
        }
        Sqrt(a) => Sqrt(b(tidy(a))),
        Call(f, args) => Call(f.clone(), args.iter().map(tidy).collect()),
        _ => e.clone(),
    }
}

/// A product written as a textbook writes it: whole numbers multiplied together in front, then
/// names, then powers, then the rest (`2P·z·(3L − z)`, `2x·cos(x²)`).
fn product(x: Expr, y: Expr) -> Expr {
    fn factors(e: Expr, out: &mut Vec<Expr>) {
        match e {
            Expr::Mul(a, c) => {
                factors(*a, out);
                factors(*c, out);
            }
            e => out.push(e),
        }
    }
    let mut all = Vec::new();
    factors(x, &mut all);
    factors(y, &mut all);
    let mut k: i64 = 1;
    let mut rest = Vec::new();
    for f in all {
        match int(&f).and_then(|n| k.checked_mul(n)) {
            Some(n) => k = n,
            None => rest.push(f),
        }
    }
    rest.sort_by_key(|f| match f {
        Expr::Ident(_) => 0,
        Expr::PowLit(..) | Expr::Pow(..) => 1,
        _ => 2,
    });
    let mut it = rest.into_iter();
    let first = match (k, it.next()) {
        (0, _) => return num(0),
        (k, None) => return num(k),
        (1, Some(f)) => f,
        (k, Some(f)) => Expr::Mul(b(num(k)), b(f)),
    };
    it.fold(first, |acc, f| Expr::Mul(b(acc), b(f)))
}

/// Each step has the value of the engine's numeric derivative at three values of `x` near the
/// current one.
fn verify(
    settings: &Settings,
    var: &str,
    body: &Expr,
    env: &Env,
    steps: &[(String, Expr)],
) -> bool {
    let Some(Binding::Value(Value::Q(x))) = env.vars.get(var) else {
        return false;
    };
    let x0 = x.value.to_f64();
    let points = if x0 == 0.0 {
        [0.31, 0.77, 1.43]
    } else {
        [0.83 * x0, 1.07 * x0, 1.29 * x0]
    };
    let original = Expr::Derivative {
        var: var.to_string(),
        body: b(body.clone()),
    };
    let mut local = env.clone();
    let mut at = |e: &Expr, t: f64| {
        bind(&mut local, var, x, t);
        Ctx {
            settings,
            diags: Vec::new(),
        }
        .quantity(e, &local)
        .ok()
    };
    let Some(want) = points
        .iter()
        .map(|&t| at(&original, t))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    // The numeric derivative is good to about 1e-9 of the values' size; a zero of the
    // derivative between the points must not make the check stricter than that.
    let scale = want
        .iter()
        .fold(0.0f64, |m, q| m.max(q.value.to_f64().abs()));
    if !scale.is_finite() || scale == 0.0 {
        return false;
    }
    points.iter().zip(&want).all(|(&t, want)| {
        let w = want.value.to_f64();
        steps.iter().all(|(_, e)| {
            at(e, t).is_some_and(|got| {
                let g = got.value.to_f64();
                got.dim.compatible(&want.dim) && (g - w).abs() <= 1e-6 * scale
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use crate::pretty::plain;
    use crate::{Settings, SheetLine, evaluate_sheet};

    fn sheet(src: &str, pairs: &[(&str, &str)]) -> Vec<SheetLine> {
        let pairs: Vec<_> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        evaluate_sheet(src, &Settings::from_pairs(&pairs).unwrap())
    }

    fn steps(l: &SheetLine) -> Vec<(String, String)> {
        l.result
            .steps
            .iter()
            .map(|s| (s.why.clone(), plain(&s.pretty)))
            .collect()
    }

    #[test]
    fn a_derivative_by_the_rules() {
        let r = sheet("x = 2\nd/dx(x³ + 2x) ==", &[("mode", "student")]);
        assert_eq!(r[1].result.display.as_deref(), Some("14"));
        assert_eq!(
            steps(&r[1]),
            [
                ("sum rule", "= d/dx(x³) + d/dx(2x)"),
                ("power rule: (xⁿ)′ = n·xⁿ⁻¹", "= 3x² + d/dx(2x)"),
                ("constant factor rule", "= 3x² + 2 · d/dx(x)"),
                ("the derivative of x is 1", "= 3x² + 2 · 1"),
                ("simplify", "= 3x² + 2"),
                ("at x = 2", "= 14"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
        );
    }

    #[test]
    fn chain_product_and_functions_defined_above() {
        let r = sheet(
            "x = 2\nd/dx(sin(x²)) ==\nd/dx(x·ln(x)) ==\nd/dx(e^(3x)) ==",
            &[("mode", "student")],
        );
        let last = |l: &SheetLine| steps(l).into_iter().rev().nth(1).unwrap().1;
        assert_eq!(
            steps(&r[1])[0].0,
            "chain rule: the derivative of sin u is cos u · u′"
        );
        assert_eq!(last(&r[1]), "= 2x · cos(x²)");
        assert!(steps(&r[2])[0].0.starts_with("product rule"));
        assert_eq!(last(&r[2]), "= ln(x) + 1");
        assert_eq!(last(&r[3]), "= 3e^(3x)");
        // A function defined above is put in first; the value is in the line's units.
        let r = sheet(
            "P = 10 kN\nL = 2.5 m\nEI = 1666 kN·m²\nw(z) = P·z²·(3L − z)/(6·EI)\nz = L\nθ = d/dz(w(z))",
            &[("mode", "student")],
        );
        let s = steps(&r[5]);
        assert_eq!(s[0].0, "put in the definition of w", "{s:?}");
        assert!(
            s.iter()
                .any(|(_, m)| m == "= (2P · z · (3L − z) − P · z²)/(6EI)"),
            "{s:?}"
        );
        assert_eq!(s.last().unwrap().0, "at z = 2.5 m");
    }

    #[test]
    fn no_steps_where_the_rules_stop_or_in_exam_mode() {
        // |x| has no rule here: the value, without steps.
        let r = sheet("x = 2\nd/dx(abs(x)) ==", &[("mode", "student")]);
        assert_eq!(r[1].result.display.as_deref(), Some("1"));
        assert!(r[1].result.steps.is_empty());
        let r = sheet(
            "x = 2\nd/dx(x³) ==",
            &[("mode", "student"), ("examMode", "true")],
        );
        assert_eq!(r[1].result.display.as_deref(), Some("12"));
        assert!(r[1].result.steps.is_empty());
    }
}
