//! A `solve` block of linear equations, as many as unknowns (BLUEPRINT §2.4).
//!
//! Each equation is read as `a·x + b·y + … + c = 0` by evaluating it with the unknowns at 0 and
//! at 1 of their dimensions (inferred from the units), and checked to be linear at two more
//! points. Read this way, equations that are not independent are reported instead of given an
//! arbitrary solution: `x + y = 3` with `2x + 2y = 6` has infinitely many, with `x + y = 4` none.
//!
//! Two equations in two unknowns also get steps, as a textbook does them:
//! 1. write both as `a·x + b·y = c`;
//! 2. eliminate one unknown: multiply one equation, then add it to the other or subtract it
//!    (an equation with only one unknown is used as it is);
//! 3. solve for the unknown left (the steps for one linear equation);
//! 4. put its value into an equation and solve that for the other.
//!
//! Every equation shown is checked at sample values to be the right combination of the
//! equations typed (with the numbers as shown). If one is not, there are no steps.

use super::{Binding, Ctx, Env, Settings, Value, calculus, d, literal, steps};
use crate::DerivStep;
use crate::ast::{Expr, RelOp};
use crate::pretty::{Pretty, equation, plain};
use lemma_units::{Diag, Dim, Number, Quantity};

fn quantity(value: Number, dim: Dim) -> Quantity {
    Quantity {
        value,
        dim,
        point: false,
        kind: None,
    }
}

fn eq(l: Expr, r: Expr) -> Expr {
    Expr::Compare(Box::new(l), vec![(RelOp::Eq, r)])
}

/// Sample values of the unknowns, in SI units of their dimensions.
const SAMPLES: [f64; 6] = [2.0, -3.7, 0.5, 1.9, -0.8, 3.3];

fn sample(k: usize, n: usize) -> Vec<Number> {
    (0..n)
        .map(|j| Number::Float(SAMPLES[(k * n + j) % SAMPLES.len()]))
        .collect()
}

/// `lhs − rhs` of each equation with the unknowns at `at` (SI values in their dimensions).
fn residuals(
    settings: &Settings,
    eqs: &[(Expr, Expr)],
    (names, dims): (&[String], &[Dim]),
    at: &[Number],
    env: &Env,
) -> Option<Vec<Quantity>> {
    let mut e = env.clone();
    for ((n, dim), k) in names.iter().zip(dims).zip(at) {
        e.vars.insert(
            n.clone(),
            Binding::Value(Value::Q(quantity(k.clone(), *dim))),
        );
    }
    let mut cx = Ctx {
        settings,
        diags: Vec::new(),
    };
    eqs.iter()
        .map(|(l, r)| {
            cx.quantity(l, &e)
                .ok()?
                .minus(&cx.quantity(r, &e).ok()?)
                .ok()
        })
        .collect()
}

/// The equations `Σⱼ a[i][j]·xⱼ + c[i] = 0`.
pub(super) struct System<'a> {
    settings: &'a Settings,
    names: &'a [String],
    eqs: &'a [(Expr, Expr)],
    /// Without the unknowns.
    env: &'a Env,
    dims: Vec<Dim>,
    a: Vec<Vec<Quantity>>,
    c: Vec<Quantity>,
}

impl<'a> System<'a> {
    /// `None` unless there are as many equations as unknowns (two or more) and each equation
    /// is linear in them. `env` must not define the unknowns.
    pub(super) fn read(
        settings: &'a Settings,
        names: &'a [String],
        eqs: &'a [(Expr, Expr)],
        env: &'a Env,
    ) -> Option<Self> {
        let n = names.len();
        if n < 2 || eqs.len() != n {
            return None;
        }
        let compares: Vec<Expr> = eqs.iter().map(|(l, r)| eq(l.clone(), r.clone())).collect();
        let refs: Vec<&Expr> = compares.iter().collect();
        let mut cx = Ctx {
            settings,
            diags: Vec::new(),
        };
        let dims = cx.infer_dims(names, &refs, env).ok()?;
        let at = |p: &[Number]| residuals(settings, eqs, (names, &dims), p, env);
        let zero = vec![Number::int(0); n];
        let c = at(&zero)?;
        let mut a = vec![Vec::with_capacity(n); n];
        for (j, dim) in dims.iter().enumerate() {
            let mut p = zero.clone();
            p[j] = Number::int(1);
            let per = quantity(Number::int(1), *dim);
            for (i, r) in at(&p)?.iter().enumerate() {
                a[i].push(
                    r.minus(&c[i])
                        .ok()?
                        .divided_by(&per, &mut Vec::new())
                        .ok()?,
                );
            }
        }
        let f = |q: &Quantity| q.value.to_f64();
        for k in 0..2 {
            let p = sample(k, n);
            for (i, r) in at(&p)?.iter().enumerate() {
                let terms: Vec<f64> = (0..n)
                    .map(|j| f(&a[i][j]) * p[j].to_f64())
                    .chain([f(&c[i])])
                    .collect();
                let scale = terms.iter().map(|t| t.abs()).sum::<f64>().max(f(r).abs());
                if (f(r) - terms.iter().sum::<f64>()).abs() > 1e-9 * scale.max(1e-300) {
                    return None;
                }
            }
        }
        Some(System {
            settings,
            names,
            eqs,
            env,
            dims,
            a,
            c,
        })
    }

    /// An error when the equations are not independent: they have infinitely many solutions,
    /// or none.
    pub(super) fn independent(&self) -> Result<(), Diag> {
        let n = self.names.len();
        // Each row `a… | −c`, scaled so each column and each row's coefficients are at most 1;
        // `size` tracks how large the numbers were that make up each right-hand side.
        let mut m: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                let row = self.a[i].iter().map(|q| q.value.to_f64());
                row.chain([-self.c[i].value.to_f64()]).collect()
            })
            .collect();
        for j in 0..n {
            let s = m.iter().fold(0.0f64, |s, row| s.max(row[j].abs()));
            if s > 0.0 {
                m.iter_mut().for_each(|row| row[j] /= s);
            }
        }
        let mut size = Vec::new();
        for row in m.iter_mut() {
            let s = row[..n].iter().fold(0.0f64, |s, x| s.max(x.abs()));
            if s > 0.0 {
                row.iter_mut().for_each(|x| *x /= s);
            }
            size.push(row[n].abs());
        }
        let mut rank = 0;
        for col in 0..n {
            let p = (rank..n)
                .max_by(|&i, &k| m[i][col].abs().total_cmp(&m[k][col].abs()))
                .expect("rows left");
            if m[p][col].abs() < 1e-9 {
                continue;
            }
            m.swap(rank, p);
            size.swap(rank, p);
            for i in rank + 1..n {
                let f = m[i][col] / m[rank][col];
                for j in col..=n {
                    m[i][j] -= f * m[rank][j];
                }
                size[i] += f.abs() * size[rank];
            }
            rank += 1;
            if rank == n {
                return Ok(());
            }
        }
        let names = self.names.join(", ");
        if (rank..n).any(|i| m[i][n].abs() > 1e-9 * size[i].max(1e-300)) {
            Err(d(
                "E-SOLVE-INCONSISTENT",
                format!(
                    "these equations contradict each other: no values of {names} satisfy them all"
                ),
            ))
        } else {
            Err(d(
                "E-SOLVE-DEPENDENT",
                format!(
                    "the equations are not independent: one follows from the others, so there are infinitely many solutions for {names}"
                ),
            ))
        }
    }

    /// `l = r` is `w₀·(first) + w₁·(second)`, as `lhs − rhs`, at sample values; with `fix`, one
    /// unknown is held at a value in both.
    fn combines(
        &self,
        (l, r): &(Expr, Expr),
        w: [f64; 2],
        fix: Option<(usize, &Number)>,
        rounded: bool,
    ) -> bool {
        let tol = if rounded { 2e-3 } else { 1e-9 };
        let ctx = (self.names, self.dims.as_slice());
        (1..4).all(|k| {
            let mut p = sample(k, 2);
            if let Some((j, v)) = fix {
                p[j] = v.clone();
            }
            let step = residuals(self.settings, &[(l.clone(), r.clone())], ctx, &p, self.env);
            let base = residuals(self.settings, self.eqs, ctx, &p, self.env);
            let (Some(step), Some(base)) = (step, base) else {
                return false;
            };
            let s = step[0].value.to_f64();
            let parts = [w[0] * base[0].value.to_f64(), w[1] * base[1].value.to_f64()];
            let scale = (parts[0].abs() + parts[1].abs()).max(s.abs()).max(1e-300);
            (s - parts[0] - parts[1]).abs() <= tol * scale
        })
    }

    /// `a·x + b·y = k` with these coefficients, checked to be `w₀·(first) + w₁·(second)`.
    fn checked(&self, row: &[Quantity], k: &Quantity, w: [f64; 2]) -> Option<(Expr, Expr)> {
        let mut lhs: Option<Expr> = None;
        let mut rounded = false;
        for (a, var) in row.iter().zip(self.names) {
            if a.value.is_zero() {
                continue;
            }
            let minus = a.value.is_negative() && lhs.is_some();
            let t = steps::term(
                self.settings,
                var,
                &if minus { a.negated() } else { a.clone() },
            )?;
            rounded |= t.rounded;
            lhs = Some(match lhs {
                None => t.expr,
                Some(e) if minus => Expr::Sub(Box::new(e), Box::new(t.expr)),
                Some(e) => Expr::Add(Box::new(e), Box::new(t.expr)),
            });
        }
        let k = steps::lit(self.settings, k)?;
        let f = (lhs?, k.expr);
        self.combines(&f, w, None, rounded || k.rounded)
            .then_some(f)
    }

    /// Adds the steps that solve linear `f` for unknown `j`, which must end at its value as
    /// shown; the first reason starts with `from`.
    fn solve_one(
        &self,
        out: &mut Vec<DerivStep>,
        (l, r): &(Expr, Expr),
        j: usize,
        shown: &[String],
        from: &str,
    ) -> Option<()> {
        let steps::Outcome::Solved {
            sentence,
            mut steps,
            ..
        } = steps::solve_linear(self.settings, l, r, None, self.env)
        else {
            return None;
        };
        (sentence == steps::sentence(&self.names[j], &shown[j])).then_some(())?;
        if let Some(s) = steps.first_mut() {
            s.why.insert_str(0, from);
        }
        out.extend(steps);
        Some(())
    }

    /// The steps for two equations in two unknowns, ending at the values as the block shows
    /// them (`shown`, one per unknown); `None` if any step fails its check.
    pub(super) fn steps(&self, shown: &[String]) -> Option<Vec<DerivStep>> {
        let [x, y] = self.names else {
            return None;
        };
        const ORD: [&str; 2] = ["first", "second"];
        let pair = |e: &[(Expr, Expr)]| {
            let one = |i: usize| equation(&eq(e[i].0.clone(), e[i].1.clone()));
            Pretty::Row(vec![one(0), Pretty::Text("word", "and".into()), one(1)])
        };
        let k: Vec<Quantity> = self.c.iter().map(Quantity::negated).collect();
        let forms = [
            self.checked(&self.a[0], &k[0], [1.0, 0.0])?,
            self.checked(&self.a[1], &k[1], [0.0, 1.0])?,
        ];
        let mut out = Vec::new();
        let standard = pair(&forms);
        if plain(&pair(self.eqs)) != plain(&standard) {
            let knowns = self.env.vars.keys().any(|n| {
                !self.names.contains(n)
                    && self.eqs.iter().any(|(l, r)| l.mentions(n) || r.mentions(n))
            });
            let put = if knowns {
                "put in the known values and "
            } else {
                ""
            };
            out.push(DerivStep {
                why: format!("{put}write each equation as a·{x} + b·{y} = c"),
                pretty: standard,
            });
        }
        let zero = |i: usize, j: usize| self.a[i][j].value.is_zero();
        let from = |i: usize| format!("from the {} equation: ", ORD[i]);
        // `s`: the unknown found first.
        let s = match [(0, 0), (0, 1), (1, 0), (1, 1)]
            .into_iter()
            .find(|&(i, j)| zero(i, j))
        {
            // An equation with one unknown: solve it as it is.
            Some((i, j)) => {
                self.solve_one(&mut out, &forms[i], 1 - j, shown, &from(i))?;
                1 - j
            }
            // Eliminate unknown `j`: equation `o` minus λ times equation `m`, λ = a[o][j]/a[m][j];
            // the simplest λ (1, then a whole number, then a fraction), the first unknown first.
            None => {
                let score = |t: &str| match t {
                    "1" => 0,
                    t if t.chars().all(|c| c.is_ascii_digit()) => 1,
                    t if t.contains('/') => 2,
                    _ => 3,
                };
                let mut best: Option<(usize, usize, Quantity, String)> = None;
                for j in 0..2 {
                    for m in [1, 0] {
                        let l = self.a[1 - m][j]
                            .divided_by(&self.a[m][j], &mut Vec::new())
                            .ok()?;
                        let abs = Quantity {
                            value: l.value.abs(),
                            ..l.clone()
                        };
                        let t = steps::lit(self.settings, &abs)?.text;
                        if best.as_ref().is_none_or(|b| score(&t) < score(&b.3)) {
                            best = Some((j, m, l, t));
                        }
                    }
                }
                let (j, m, lambda, text) = best?;
                let o = 1 - m;
                // Unknown `j` is gone.
                let less = |p: &Quantity, q: &Quantity| {
                    p.minus(&lambda.times(q, &mut Vec::new()).ok()?).ok()
                };
                let mut row = vec![
                    less(&self.a[o][0], &self.a[m][0])?,
                    less(&self.a[o][1], &self.a[m][1])?,
                ];
                row[j] = quantity(Number::int(0), row[j].dim);
                let mut w = [0.0; 2];
                w[o] = 1.0;
                w[m] = -lambda.value.to_f64();
                let f = self.checked(&row, &less(&k[o], &k[m])?, w)?;
                let times = if text == "1" {
                    String::new()
                } else {
                    format!("multiply the {} equation by {text} and ", ORD[m])
                };
                let (verb, to) = if lambda.value.is_negative() {
                    ("add", "to")
                } else {
                    ("subtract", "from")
                };
                let it = if times.is_empty() {
                    format!("the {} equation", ORD[m])
                } else {
                    "it".into()
                };
                out.push(DerivStep {
                    why: format!("{times}{verb} {it} {to} the {} equation", ORD[o]),
                    pretty: equation(&eq(f.0.clone(), f.1.clone())),
                });
                self.solve_one(&mut out, &f, 1 - j, shown, "")?;
                1 - j
            }
        };
        // The other unknown, from the equation where it is simplest.
        let t = 1 - s;
        let p = (0..2).filter(|&p| !zero(p, t)).min_by(|&p, &q| {
            let (a, b) = (self.a[p][t].value.abs(), self.a[q][t].value.abs());
            a.compare(&b).unwrap_or(std::cmp::Ordering::Equal)
        })?;
        if zero(p, s) {
            self.solve_one(&mut out, &forms[p], t, shown, &from(p))?;
            return Some(out);
        }
        let (name, value) = (&self.names[s], literal(&shown[s])?);
        let put = (
            calculus::replace(&forms[p].0, name, &value)?,
            calculus::replace(&forms[p].1, name, &value)?,
        );
        let mut cx = Ctx {
            settings: self.settings,
            diags: Vec::new(),
        };
        let v = cx.quantity(&value, self.env).ok()?;
        let rounded = shown[s].starts_with('≈') || !v.value.is_exact();
        let mut w = [0.0; 2];
        w[p] = 1.0;
        self.combines(&put, w, Some((s, &v.value)), rounded)
            .then_some(())?;
        out.push(DerivStep {
            why: format!(
                "put {} into the {} equation",
                steps::sentence(name, &shown[s]),
                ORD[p]
            ),
            pretty: equation(&eq(put.0.clone(), put.1.clone())),
        });
        self.solve_one(&mut out, &put, t, shown, "")?;
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Settings, SheetLine, evaluate_sheet};

    fn sheet_in(src: &str, mode: &str) -> Vec<SheetLine> {
        let pairs = [("mode".to_string(), mode.to_string())];
        evaluate_sheet(src, &Settings::from_pairs(&pairs).unwrap())
    }

    fn sheet(src: &str) -> Vec<SheetLine> {
        sheet_in(src, "student")
    }

    fn steps(l: &SheetLine) -> Vec<(String, String)> {
        l.result
            .steps
            .iter()
            .map(|s| (s.why.clone(), crate::pretty::plain(&s.pretty)))
            .collect()
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn two_equations_by_elimination() {
        let r = sheet("solve x, y:\n  2x + 3y = 12\n  x − y = 1");
        assert_eq!(r[0].result.display.as_deref(), Some("x = 3, y = 2"));
        assert!(r[0].result.diagnostics.is_empty(), "{:?}", r[0].result);
        assert_eq!(
            steps(&r[0]),
            pairs(&[
                (
                    "multiply the second equation by 2 and subtract it from the first equation",
                    "5y = 10",
                ),
                ("divide both sides by 5", "y = 10/5"),
                ("work out the value", "y = 2"),
                ("put y = 2 into the second equation", "x − 2 = 1"),
                ("add 2 to both sides", "x = 3"),
            ])
        );
        // A negative multiple is added; the simplest multiple wins (2, not 5/3).
        let r = sheet("solve p, q:\n  3p + 2q = 7\n  5p − 4q = 8");
        let s = steps(&r[0]);
        assert_eq!(
            s[0],
            pairs(&[(
                "multiply the first equation by 2 and add it to the second equation",
                "11p = 22"
            )])[0]
        );
        assert_eq!(s.last().unwrap().1, "q = 1/2");
        // A multiple of 1: the equations are subtracted as they are.
        let r = sheet("solve a, b:\n  a + b = 5\n  a − b = 1");
        assert_eq!(
            steps(&r[0])[0],
            pairs(&[(
                "subtract the second equation from the first equation",
                "2b = 4"
            )])[0]
        );
    }

    #[test]
    fn an_equation_with_one_unknown_is_solved_first() {
        let r = sheet("F = 10 kN\nsolve R_A, R_B:\n  R_A + R_B = F\n  R_B·4 m = F·1 m");
        assert_eq!(
            r[1].result.display.as_deref(),
            Some("R_A = 7.5 kN, R_B = 2.5 kN")
        );
        let s = steps(&r[1]);
        assert_eq!(
            s[0].0,
            "put in the known values and write each equation as a·R_A + b·R_B = c"
        );
        assert_eq!(s[1].0, "from the second equation: divide both sides by 4 m");
        assert_eq!(
            s[3],
            pairs(&[(
                "put R_B = 2.5 kN into the first equation",
                "R_A + 2.5 kN = 10 kN"
            )])[0]
        );
        assert_eq!(s.last().unwrap().1, "R_A = 7.5 kN");
        // No guesses needed: a linear system has one solution, so Engineer mode shows it.
        let r = sheet_in(
            "F = 10 kN\nsolve R_A, R_B:\n  R_A + R_B = F\n  R_B·4 m = F·1 m",
            "engineer",
        );
        assert!(r[1].result.diagnostics.is_empty(), "{:?}", r[1].result);
    }

    #[test]
    fn equations_that_are_not_independent() {
        let r = sheet("solve x, y:\n  x + y = 3\n  2x + 2y = 6\nz = x");
        assert_eq!(r[0].result.diagnostics, ["E-SOLVE-DEPENDENT"]);
        assert_eq!(r[0].result.display, None);
        assert_eq!(r.last().unwrap().result.diagnostics, ["E-UPSTREAM"]);
        let r = sheet("solve x, y:\n  x + y = 3\n  x + y = 4");
        assert_eq!(r[0].result.diagnostics, ["E-SOLVE-INCONSISTENT"]);
        let r = sheet("solve x, y, z:\n  x + y + z = 6\n  x − y = 0\n  2x + 2y + 2z = 12");
        assert_eq!(r[0].result.diagnostics, ["E-SOLVE-DEPENDENT"]);
        // With units, and three that are independent.
        let r = sheet("solve x, y, z:\n  x + y + z = 6 m\n  x − y = 0 m\n  x + 2z = 5 m");
        assert!(r[0].result.diagnostics.is_empty(), "{:?}", r[0].result);
        // Not linear: the numeric solver as before.
        let r = sheet("solve x ≈ 1, y ≈ 4:\n  x·y = 6\n  x + y = 5");
        assert_eq!(r[0].result.display.as_deref(), Some("x = 2, y = 3"));
        assert!(r[0].result.steps.is_empty());
    }

    #[test]
    fn a_quadratic_in_a_solve_block() {
        let r = sheet("solve x:\n  x² − 5x + 6 = 0");
        assert_eq!(r[0].result.display.as_deref(), Some("x = 2"));
        assert_eq!(
            r[0].result.diagnostics,
            ["W-SOLVE-DEFAULT-GUESS", "I-SOLVE-OTHER-ROOT"]
        );
        assert!(r[0].result.messages[1].contains("`solve x ≈ 3:`"));
        let s = steps(&r[0]);
        assert_eq!(s[0], pairs(&[("factor", "(x − 2)(x − 3) = 0")])[0]);
        assert_eq!(
            s.last().unwrap(),
            &pairs(&[(
                "the solve block takes the solution its guess leads to",
                "x = 2"
            )])[0]
        );
        let r = sheet("v_0 = 20 m/s\ng = 9.81 m/s²\nsolve t ≈ 3 s:\n  15 m = v_0·t − g·t²/2");
        assert_eq!(r[2].result.display.as_deref(), Some("t = 3.087 s"));
        assert!(r[2].result.messages[0].contains("t = 0.9907 s also solves"));
        // Exam mode: no working, and the other root is not given away.
        let exam = Settings::from_pairs(&[
            ("mode".to_string(), "student".to_string()),
            ("examMode".to_string(), "true".to_string()),
        ])
        .unwrap();
        let r = evaluate_sheet("solve x:\n  x² − 5x + 6 = 0", &exam);
        assert!(r[0].result.steps.is_empty());
        let r = evaluate_sheet("solve x, y:\n  2x + 3y = 12\n  x − y = 1", &exam);
        assert!(r[0].result.steps.is_empty());
    }
}
