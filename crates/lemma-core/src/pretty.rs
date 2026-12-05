//! Display trees for textbook-style rendering of a parsed line: fractions, powers, roots,
//! subscripts, units upright, variables italic (ISO 80000-2). Parentheses are inserted from
//! operator precedence, so the display matches what the engine actually computes.

use crate::ast::{Expr, Region, RelOp, StepMark};

/// A display node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pretty {
    /// Text with a style class: `num`, `id`, `unit`, `op`, `rel`, `fn`, `const`, `eq`.
    Text(&'static str, String),
    /// A horizontal sequence.
    Row(Vec<Pretty>),
    /// Numerator over denominator.
    Frac(Box<Pretty>, Box<Pretty>),
    /// Base with a superscript.
    Sup(Box<Pretty>, Box<Pretty>),
    /// Base with a subscript (part of a name, e.g. σ_y).
    Sub(Box<Pretty>, Box<Pretty>),
    /// Square root.
    Sqrt(Box<Pretty>),
    /// Parenthesized group.
    Paren(Box<Pretty>),
    /// Absolute value bars.
    Abs(Box<Pretty>),
}

fn text(kind: &'static str, s: impl Into<String>) -> Pretty {
    Pretty::Text(kind, s.into())
}

fn row(items: Vec<Pretty>) -> Pretty {
    Pretty::Row(items)
}

/// Unit text in canonical form (`m/s^2` → `m/s²`, `kg/m s` → `kg/(m·s)`).
fn unit(u: &str) -> Pretty {
    // `[?N/m]`: a unit or a name (sheet.rs), shown as typed.
    let u = u.trim_start_matches('?');
    let shown = lemma_units::parse_unit_expr(u)
        .map(|p| p.expr.to_string())
        .unwrap_or_else(|_| u.to_string());
    text("unit", shown)
}

fn minus(s: &str) -> String {
    s.replace('-', "−")
}

fn ident(name: &str) -> Pretty {
    if name == "pi" || name == "π" {
        return text("const", "π");
    }
    match name.split_once('_') {
        Some((base, sub)) if !base.is_empty() && !sub.is_empty() => {
            // `T_h_in` is T with the subscript `h,in`.
            Pretty::Sub(
                Box::new(text("id", base)),
                Box::new(text("id", sub.replace('_', ","))),
            )
        }
        _ => text("id", name),
    }
}

fn number(s: &str) -> Pretty {
    match s.find(['e', 'E']) {
        Some(i) => {
            let (mant, exp) = (&s[..i], s[i + 1..].trim_start_matches('+'));
            row(vec![
                text("num", mant),
                text("op", "×"),
                Pretty::Sup(
                    Box::new(text("num", "10")),
                    Box::new(text("num", minus(exp))),
                ),
            ])
        }
        None => text("num", s),
    }
}

/// Binding strength used to decide parentheses (higher binds tighter).
fn prec(e: &Expr, depth: u8) -> u8 {
    match e {
        Expr::Compare(..) => 0,
        Expr::Add(..) | Expr::Sub(..) => 1,
        Expr::Mul(..) => 2,
        Expr::Div(..) if depth > 0 => 2,
        Expr::Neg(..) => 3,
        Expr::Pow(..) | Expr::PowLit(..) => 4,
        _ => 5,
    }
}

fn wrap(e: &Expr, min: u8, depth: u8) -> Pretty {
    let p = expr(e, depth);
    if prec(e, depth) < min {
        Pretty::Paren(Box::new(p))
    } else {
        p
    }
}

/// A right operand: a negative one is bracketed (`a · (−b)`, `a − (−b)`), never `a · −b`.
fn right(e: &Expr, min: u8, depth: u8) -> Pretty {
    if matches!(e, Expr::Neg(_)) {
        Pretty::Paren(Box::new(expr(e, depth)))
    } else {
        wrap(e, min, depth)
    }
}

fn starts_with_name(e: &Expr) -> bool {
    match e {
        Expr::Ident(_) | Expr::ApplyOrMul(..) | Expr::Call(..) | Expr::Sqrt(_) => true,
        Expr::Pow(b, _) | Expr::PowLit(b, _) => starts_with_name(b),
        _ => false,
    }
}

/// A factor that a bracketed sum is written against: `2(x − 1)`, `3x(x − 4)`,
/// `(x − 2)(x − 3)`. Not a lone name: `w(x − 1)` reads as a call.
fn tight_left(e: &Expr) -> bool {
    match e {
        Expr::Num(n) => n != "1",
        Expr::Add(..) | Expr::Sub(..) => true,
        Expr::Mul(x, y) => matches!((&**x, &**y), (Expr::Num(n), Expr::Ident(_)) if n != "1"),
        _ => false,
    }
}

fn args(list: &[Expr]) -> Pretty {
    let mut items = Vec::new();
    for (i, a) in list.iter().enumerate() {
        if i > 0 {
            items.push(text("op", ","));
        }
        items.push(expr(a, 0));
    }
    Pretty::Paren(Box::new(row(items)))
}

/// Display tree for an expression. `depth` counts enclosing fractions: nested divisions are
/// written inline (`a/b`) so they stay readable at small sizes.
pub fn expr(e: &Expr, depth: u8) -> Pretty {
    use Expr::*;
    match e {
        Num(s) => number(s),
        Hole => text("hole", "□"),
        Ident(name) => ident(name),
        WithUnit(x, u) => row(vec![wrap(x, 5, depth), unit(u)]),
        Degree(x) => row(vec![wrap(x, 5, depth), text("unit", "°")]),
        // `−2b`, `−a·b`: a negated product needs no bracket, a negated sum does.
        Neg(x) => row(vec![text("op", "−"), wrap(x, 2, depth)]),
        Add(a, b) => row(vec![wrap(a, 1, depth), text("op", "+"), right(b, 2, depth)]),
        Sub(a, b) => row(vec![wrap(a, 1, depth), text("op", "−"), right(b, 2, depth)]),
        Mul(a, b) => {
            let (l, r) = (wrap(a, 2, depth), right(b, 3, depth));
            // `2x`, but `1 · ln(x)`: a lone 1 written against a name reads as part of it.
            // A bracketed sum is written against a number or another bracket: `2(x − 1)`,
            // `(x − 2)(x − 3)`.
            if matches!(&**a, Num(n) if n != "1") && starts_with_name(b)
                || (matches!(**b, Add(..) | Sub(..)) && tight_left(a))
            {
                row(vec![l, r])
            } else {
                row(vec![l, text("op", "·"), r])
            }
        }
        Div(a, b) if depth == 0 => Pretty::Frac(Box::new(expr(a, 1)), Box::new(expr(b, 1))),
        Div(a, b) => row(vec![wrap(a, 2, depth), text("op", "/"), right(b, 3, depth)]),
        Pow(a, x) => {
            let base = if matches!(**a, Div(..) | WithUnit(..) | Neg(..) | Degree(..)) {
                Pretty::Paren(Box::new(expr(a, depth)))
            } else {
                wrap(a, 5, depth)
            };
            Pretty::Sup(Box::new(base), Box::new(expr(x, depth.max(1))))
        }
        PowLit(a, n) => {
            let base = if matches!(**a, Div(..) | WithUnit(..) | Neg(..) | Degree(..)) {
                Pretty::Paren(Box::new(expr(a, depth)))
            } else {
                wrap(a, 5, depth)
            };
            Pretty::Sup(Box::new(base), Box::new(text("num", minus(&n.to_string()))))
        }
        Sqrt(x) => Pretty::Sqrt(Box::new(expr(x, depth))),
        Factorial(x) => row(vec![wrap(x, 5, depth), text("op", "!")]),
        Percent(x) => row(vec![wrap(x, 5, depth), text("unit", "%")]),
        Call(name, list) if name == "sqrt" && list.len() == 1 => {
            Pretty::Sqrt(Box::new(expr(&list[0], depth)))
        }
        Call(name, list) if name == "abs" && list.len() == 1 => {
            Pretty::Abs(Box::new(expr(&list[0], depth)))
        }
        Call(name, list) => row(vec![text("fn", name.clone()), args(list)]),
        ApplyOrMul(name, list) => row(vec![ident(name), args(list)]),
        Integral { var, lo, hi, body } => row(vec![
            limits("∫", expr(lo, 1), expr(hi, 1)),
            wrap(body, 2, depth),
            text("fn", "d"),
            ident(var),
        ]),
        Sum { var, lo, hi, body } => row(vec![
            limits(
                "Σ",
                row(vec![ident(var), text("eq", "="), expr(lo, 1)]),
                expr(hi, 1),
            ),
            wrap(body, 2, depth),
        ]),
        Derivative { var, body } => row(vec![
            Pretty::Frac(
                Box::new(text("fn", "d")),
                Box::new(row(vec![text("fn", "d"), ident(var)])),
            ),
            Pretty::Paren(Box::new(expr(body, depth))),
        ]),
        Root { var, body, range } => {
            // The equation reads `w(x) = L/250`, not the `≟` of a check.
            let mut items = vec![equation_or_expr(body), text("op", ","), ident(var)];
            if let Some((a, b)) = range {
                items.extend([text("op", ","), expr(a, 0), text("op", ","), expr(b, 0)]);
            }
            row(vec![
                text("fn", "root"),
                Pretty::Paren(Box::new(row(items))),
            ])
        }
        Compare(first, chain) => {
            let mut items = vec![expr(first, depth)];
            for (op, x) in chain {
                let sym = match op {
                    RelOp::Lt => "<",
                    RelOp::Gt => ">",
                    RelOp::Le => "≤",
                    RelOp::Ge => "≥",
                    RelOp::Ne => "≠",
                    RelOp::Eq => "≟",
                };
                items.push(text("rel", sym));
                items.push(expr(x, depth));
            }
            row(items)
        }
    }
}

/// `∫` or `Σ` with its limits below and above.
fn limits(sym: &str, lo: Pretty, hi: Pretty) -> Pretty {
    Pretty::Sup(
        Box::new(Pretty::Sub(Box::new(text("big", sym)), Box::new(lo))),
        Box::new(hi),
    )
}

/// An equation shown with `=`; any other expression as it is.
fn equation_or_expr(e: &Expr) -> Pretty {
    match e {
        Expr::Compare(_, chain) if chain.len() == 1 && chain[0].0 == RelOp::Eq => equation(e),
        e => expr(e, 0),
    }
}

/// An equation to solve shown with `=` (a check `a ⩵ b` elsewhere shows `≟`).
pub fn equation(e: &Expr) -> Pretty {
    match e {
        Expr::Compare(a, chain) if chain.len() == 1 && chain[0].0 == RelOp::Eq => {
            row(vec![expr(a, 0), text("eq", "="), expr(&chain[0].1, 0)])
        }
        e => row(vec![expr(e, 0), text("eq", "="), text("num", "0")]),
    }
}

/// Display tree for a whole region (the line as the engine understood it).
pub fn region(r: &Region) -> Pretty {
    match r {
        Region::Define {
            name,
            params,
            expr: e,
            ..
        } => {
            let mut lhs = vec![ident(name)];
            if let Some(ps) = params {
                let list: Vec<Expr> = ps.iter().map(|p| Expr::Ident(p.clone())).collect();
                lhs.push(args(&list));
            }
            lhs.push(text("eq", "="));
            lhs.push(expr(e, 0));
            row(lhs)
        }
        Region::Global { name, expr: e, .. } => row(vec![ident(name), text("eq", "≡"), expr(e, 0)]),
        Region::Solve {
            unknowns,
            constraints,
        } => {
            let mut items = vec![text("fn", "solve")];
            for (i, (name, guess)) in unknowns.iter().enumerate() {
                if i > 0 {
                    items.push(text("op", ","));
                }
                items.push(ident(name));
                if let Some(g) = guess {
                    items.push(text("op", "≈"));
                    items.push(expr(g, 0));
                }
            }
            items.push(text("op", ":"));
            for (i, c) in constraints.iter().enumerate() {
                if i > 0 {
                    items.push(text("op", ";"));
                }
                items.push(equation(c));
            }
            row(items)
        }
        Region::Evaluate(e) | Region::Display(e) => expr(e, 0),
        Region::Step { expr: e, mark } => match mark {
            StepMark::Equivalent => row(vec![text("eq", "⇔"), equation(e)]),
            StepMark::Approx => row(vec![text("eq", "≈"), expr(e, 0)]),
            StepMark::Equal => row(vec![text("eq", "="), expr(e, 0)]),
        },
    }
}

/// `d/dx` for the display of a derivative's `d over dx`.
fn derivative(p: &Pretty) -> Option<String> {
    let Pretty::Frac(top, bottom) = p else {
        return None;
    };
    let (Pretty::Text("fn", d), Pretty::Row(v)) = (top.as_ref(), bottom.as_ref()) else {
        return None;
    };
    match v.as_slice() {
        [Pretty::Text("fn", d2), x] if d == "d" && d2 == "d" => Some(format!("d/d{}", plain(x))),
        _ => None,
    }
}

/// One line of plain text for a display tree (`2x + 3 = 7`, `x = (7 − 3)/2`, `A = F/σ`), for
/// terminal output and plain-text reports.
pub fn plain(p: &Pretty) -> String {
    fn sup(s: &str) -> Option<String> {
        s.chars()
            .map(|c| {
                Some(match c {
                    '0' => '⁰',
                    '1' => '¹',
                    '2' => '²',
                    '3' => '³',
                    '4' => '⁴',
                    '5' => '⁵',
                    '6' => '⁶',
                    '7' => '⁷',
                    '8' => '⁸',
                    '9' => '⁹',
                    '−' | '-' => '⁻',
                    _ => return None,
                })
            })
            .collect()
    }
    fn atom(p: &Pretty) -> String {
        match p {
            Pretty::Row(v) if v.len() > 1 => {
                let t = plain(p);
                if t.contains(' ') { format!("({t})") } else { t }
            }
            Pretty::Frac(..) => format!("({})", plain(p)),
            _ => plain(p),
        }
    }
    match p {
        Pretty::Text(_, s) => s.clone(),
        Pretty::Row(items) => {
            let mut out = String::new();
            for (i, item) in items.iter().enumerate() {
                let part = plain(item);
                // `2x`, not `2 x`: a number written against a name; `−6`, not `− 6`;
                // `ln(x)` and `d/dx(x³)`, not `ln (x)`.
                let tight = i > 0
                    && ((matches!(items[i - 1], Pretty::Text("num", _))
                        && matches!(
                            item,
                            Pretty::Text("id" | "const", _)
                                | Pretty::Sub(..)
                                | Pretty::Sup(..)
                                | Pretty::Paren(_)
                        ))
                        || (matches!(item, Pretty::Paren(_))
                            && (!matches!(
                                items[i - 1],
                                Pretty::Text("op" | "eq" | "rel" | "word", _)
                            ) || derivative(&items[i - 1]).is_some()))
                        || (i == 1 && matches!(&items[0], Pretty::Text("op", s) if s == "−" || s == "±"))
                        // `1/R_1`, not `1 / R_1`.
                        || [item, &items[i - 1]]
                            .iter()
                            .any(|p| matches!(p, Pretty::Text("op", s) if s == "/")));
                if i > 0 && !tight {
                    out.push(' ');
                }
                out.push_str(&part);
            }
            out
        }
        Pretty::Frac(..) if derivative(p).is_some() => derivative(p).unwrap_or_default(),
        // A denominator of more than one factor is bracketed: `F/(6EI)`, not `F/6EI`.
        Pretty::Frac(a, b) => match b.as_ref() {
            // `ln(2)` is one factor.
            Pretty::Row(v) if v.len() == 2 && matches!(&v[0], Pretty::Text("fn", _)) => {
                format!("{}/{}", atom(a), plain(b))
            }
            Pretty::Row(v) if v.len() > 1 => format!("{}/({})", atom(a), plain(b)),
            _ => format!("{}/{}", atom(a), atom(b)),
        },
        Pretty::Sup(a, b) => match sup(&plain(b)) {
            Some(e) => format!("{}{e}", atom(a)),
            None => {
                let e = plain(b);
                if e.chars().count() == 1 {
                    format!("{}^{e}", atom(a))
                } else {
                    format!("{}^({e})", atom(a))
                }
            }
        },
        Pretty::Sub(a, b) => format!("{}_{}", plain(a), plain(b)),
        Pretty::Sqrt(a) => format!("√{}", atom(a)),
        Pretty::Paren(a) => format!("({})", plain(a)),
        Pretty::Abs(a) => format!("|{}|", plain(a)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linear::parse_region;
    use Pretty::*;

    fn show(p: &Pretty) -> String {
        match p {
            Text(_, s) => s.clone(),
            Row(v) => v.iter().map(show).collect::<Vec<_>>().join(" "),
            Frac(a, b) => format!("frac({}|{})", show(a), show(b)),
            Sup(a, b) => format!("{}^({})", show(a), show(b)),
            Sub(a, b) => format!("{}_({})", show(a), show(b)),
            Sqrt(a) => format!("sqrt({})", show(a)),
            Paren(a) => format!("({})", show(a)),
            Abs(a) => format!("|{}|", show(a)),
        }
    }

    fn line(s: &str) -> String {
        show(&region(&parse_region(s).unwrap()))
    }

    #[test]
    fn fractions_powers_and_units() {
        assert_eq!(line("σ := F/A="), "σ = frac(F|A)");
        assert_eq!(line("δ := P·L³/(3·E·I)="), "δ = frac(P · L^(3)|3 E · I)");
        assert_eq!(line("F := 12.5[kN]"), "F = 12.5 kN");
        assert_eq!(line("g := 9.81[m/s^2]="), "g = 9.81 m/s²");
        assert_eq!(line("I := 8.33e6[mm^4]"), "I = 8.33 × 10^(6) mm⁴");
    }

    #[test]
    fn parentheses_follow_precedence() {
        assert_eq!(line("(a+b)·c="), "(a + b) · c");
        assert_eq!(line("a−(b+c)="), "a − (b + c)");
        assert_eq!(line("(a/b)^2="), "(frac(a|b))^(2)");
        assert_eq!(line("2x="), "2 x");
        assert_eq!(line("a/(b/c)="), "frac(a|b / c)");
    }

    #[test]
    fn negative_operands_are_bracketed_and_plain_text_reads_well() {
        assert_eq!(line("a·−b="), "a · (− b)");
        assert_eq!(line("a−−b="), "a − (− b)");
        let p = |s: &str| plain(&region(&parse_region(s).unwrap()));
        assert_eq!(p("2x + 3="), "2x + 3");
        assert_eq!(p("−6="), "−6");
        assert_eq!(p("(2·x)/3="), "2x/3");
        assert_eq!(p("F/(σ+1)="), "F/(σ + 1)");
        assert_eq!(p("A := 8.33e6[mm^4]"), "A = 8.33 × 10⁶ mm⁴");
    }

    #[test]
    fn names_functions_and_checks() {
        assert_eq!(line("σ_y := 250[MPa]"), "σ_(y) = 250 MPa");
        assert_eq!(line("sqrt(16[m²])="), "sqrt(16 m²)");
        assert_eq!(line("sin(30°)="), "sin (30 °)");
        assert_eq!(line("f(x) := x²+1"), "f (x) = x^(2) + 1");
        assert_eq!(line("F/A ⩵ 50[MPa]="), "frac(F|A) ≟ 50 MPa");
        assert_eq!(line("2·pi="), "2 π");
    }

    #[test]
    fn template_holes() {
        assert_eq!(line("(□)/(□)="), "frac(□|□)");
        assert_eq!(line("√(□)="), "sqrt(□)");
        assert_eq!(line("(F)^(□)="), "F^(□)");
        assert_eq!(line("2□="), "2 · □");
    }
}
