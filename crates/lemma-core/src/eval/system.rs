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
//! Three equations: one unknown is eliminated from two of them with the third (the pivot), the
//! two new equations (4) and (5) are solved as above, and both values go into the pivot.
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

    /// `l = r` is the combination `w` of the typed equations (as `lhs − rhs`) at sample values,
    /// with the unknowns in `fix` held at their values in both.
    fn combines(
        &self,
        (l, r): &(Expr, Expr),
        w: &[f64],
        fix: &[(usize, Number)],
        rounded: bool,
    ) -> bool {
        let tol = if rounded { 2e-3 } else { 1e-9 };
        let ctx = (self.names, self.dims.as_slice());
        (1..4).all(|k| {
            let mut p = sample(k, self.names.len());
            for (j, v) in fix {
                p[*j] = v.clone();
            }
            let step = residuals(self.settings, &[(l.clone(), r.clone())], ctx, &p, self.env);
            let base = residuals(self.settings, self.eqs, ctx, &p, self.env);
            let (Some(step), Some(base)) = (step, base) else {
                return false;
            };
            let s = step[0].value.to_f64();
            let parts: Vec<f64> = w
                .iter()
                .zip(&base)
                .map(|(w, b)| w * b.value.to_f64())
                .collect();
            let scale = parts.iter().map(|p| p.abs()).sum::<f64>();
            (s - parts.iter().sum::<f64>()).abs() <= tol * scale.max(s.abs()).max(1e-300)
        })
    }

    /// `Σ a[j]·xⱼ = k`, checked to be the combination `w` of the typed equations.
    fn row(&self, name: String, a: Vec<Quantity>, k: Quantity, w: Vec<f64>) -> Option<Row> {
        let mut lhs: Option<Expr> = None;
        let mut rounded = false;
        for (q, var) in a.iter().zip(self.names) {
            if q.value.is_zero() {
                continue;
            }
            let minus = q.value.is_negative() && lhs.is_some();
            let t = steps::term(
                self.settings,
                var,
                &if minus { q.negated() } else { q.clone() },
            )?;
            rounded |= t.rounded;
            lhs = Some(match lhs {
                None => t.expr,
                Some(e) if minus => Expr::Sub(Box::new(e), Box::new(t.expr)),
                Some(e) => Expr::Add(Box::new(e), Box::new(t.expr)),
            });
        }
        let kl = steps::lit(self.settings, &k)?;
        let f = (lhs?, kl.expr);
        self.combines(&f, &w, &[], rounded || kl.rounded)
            .then_some(Row { name, a, k, w, f })
    }

    /// Adds the steps that solve linear `f` for unknown `j`, which must end at its value as
    /// shown; the first reason starts with `from`. With rounded numbers put in, the value may
    /// differ from the block's in the last digit (within 2e-3): the last step then shows the
    /// block's value.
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
            value,
            ..
        } = steps::solve_linear(self.settings, l, r, None, self.env)
        else {
            return None;
        };
        if sentence != steps::sentence(&self.names[j], &shown[j]) {
            let block = literal(&shown[j])?;
            let mut cx = Ctx {
                settings: self.settings,
                diags: Vec::new(),
            };
            let (b, v) = (
                cx.quantity(&block, self.env).ok()?.value.to_f64(),
                value.value.to_f64(),
            );
            ((b - v).abs() <= 2e-3 * b.abs().max(v.abs()).max(1e-300)).then_some(())?;
            let name = Expr::Ident(self.names[j].clone());
            steps.last_mut()?.pretty = equation(&eq(name, block));
        }
        if let Some(s) = steps.first_mut() {
            s.why.insert_str(0, from);
        }
        out.extend(steps);
        Some(())
    }

    /// λ = a_o[j]/a_m[j], to take λ times row `m` from row `o`, and how simple it is (0 for 1,
    /// then a whole number, a fraction, anything else).
    fn ratio(&self, o: &Row, m: &Row, j: usize) -> Option<(Quantity, String, u8)> {
        let l = o.a[j].divided_by(&m.a[j], &mut Vec::new()).ok()?;
        let abs = Quantity {
            value: l.value.abs(),
            ..l.clone()
        };
        let t = steps::lit(self.settings, &abs)?.text;
        let score = match t.as_str() {
            "1" => 0,
            t if t.chars().all(|c| c.is_ascii_digit()) => 1,
            t if t.contains('/') => 2,
            _ => 3,
        };
        Some((l, t, score))
    }

    /// Row `o` minus λ times row `m`, without unknown `j`, and the step that says so.
    fn eliminate(
        &self,
        (o, m): (&Row, &Row),
        j: usize,
        name: String,
        out: &mut Vec<DerivStep>,
    ) -> Option<Row> {
        let (lambda, text, _) = self.ratio(o, m, j)?;
        let less =
            |p: &Quantity, q: &Quantity| p.minus(&lambda.times(q, &mut Vec::new()).ok()?).ok();
        let mut a: Vec<Quantity> =
            o.a.iter()
                .zip(&m.a)
                .map(|(p, q)| less(p, q))
                .collect::<Option<_>>()?;
        a[j] = quantity(Number::int(0), a[j].dim);
        let l = lambda.value.to_f64();
        let w = o.w.iter().zip(&m.w).map(|(p, q)| p - l * q).collect();
        let r = self.row(name, a, less(&o.k, &m.k)?, w)?;
        let times = if text == "1" {
            String::new()
        } else if lambda.dim.compatible(&Dim::DIMENSIONLESS) {
            format!("multiply {} by {text} and ", m.name)
        } else {
            // λ = 1/m reads better as dividing by 1 m.
            let one = quantity(Number::int(1), Dim::DIMENSIONLESS);
            let inv = one.divided_by(&lambda, &mut Vec::new()).ok()?;
            let inv = Quantity {
                value: inv.value.abs(),
                ..inv
            };
            let by = steps::lit(self.settings, &inv)?.text;
            format!("divide {} by {by} and ", m.name)
        };
        let it = if times.is_empty() { &m.name } else { "it" };
        let (verb, to) = if lambda.value.is_negative() {
            ("add", "to")
        } else {
            ("subtract", "from")
        };
        out.push(DerivStep {
            why: format!("{times}{verb} {it} {to} {}", o.name),
            pretty: equation(&eq(r.f.0.clone(), r.f.1.clone())),
        });
        Some(r)
    }

    /// Puts the values of the unknowns `known` (as shown) into `row` and solves it for `t`.
    fn put(
        &self,
        out: &mut Vec<DerivStep>,
        row: &Row,
        known: &[usize],
        t: usize,
        shown: &[String],
    ) -> Option<()> {
        let mut f = row.f.clone();
        let (mut fix, mut said, mut rounded) = (Vec::new(), Vec::new(), false);
        let mut cx = Ctx {
            settings: self.settings,
            diags: Vec::new(),
        };
        for &s in known {
            let (name, v) = (&self.names[s], literal(&shown[s])?);
            let q = cx.quantity(&v, self.env).ok()?;
            if !row.a[s].value.is_zero() {
                f = (
                    calculus::replace(&f.0, name, &v)?,
                    calculus::replace(&f.1, name, &v)?,
                );
                said.push(steps::sentence(name, &shown[s]));
                rounded |= shown[s].starts_with('≈') || !q.value.is_exact();
            }
            fix.push((s, q.value));
        }
        self.combines(&f, &row.w, &fix, rounded).then_some(())?;
        if said.is_empty() {
            // The row has only `t`.
            return self.solve_one(out, &f, t, shown, &format!("from {}: ", row.name));
        }
        out.push(DerivStep {
            why: format!("put {} into {}", said.join(" and "), row.name),
            pretty: equation(&eq(f.0.clone(), f.1.clone())),
        });
        self.solve_one(out, &f, t, shown, "")
    }

    /// Two equations in the unknowns `act`: eliminate one (or use an equation that has only
    /// one), solve for the other, and put it back.
    fn solve2(
        &self,
        rows: [&Row; 2],
        act: [usize; 2],
        shown: &[String],
        out: &mut Vec<DerivStep>,
    ) -> Option<()> {
        let zero = |i: usize, j: usize| rows[i].a[act[j]].value.is_zero();
        // `s`: the place in `act` of the unknown found first.
        let s = match [(0, 0), (0, 1), (1, 0), (1, 1)]
            .into_iter()
            .find(|&(i, j)| zero(i, j))
        {
            Some((i, j)) => {
                let from = format!("from {}: ", rows[i].name);
                self.solve_one(out, &rows[i].f, act[1 - j], shown, &from)?;
                1 - j
            }
            // The simplest λ (1, a whole number, a fraction), the first unknown first.
            None => {
                let mut best: Option<(u8, usize, usize)> = None;
                for (j, &x) in act.iter().enumerate() {
                    for m in [1, 0] {
                        let (_, _, score) = self.ratio(rows[1 - m], rows[m], x)?;
                        if best.is_none_or(|b| score < b.0) {
                            best = Some((score, j, m));
                        }
                    }
                }
                let (_, j, m) = best?;
                let r = self.eliminate((rows[1 - m], rows[m]), act[j], String::new(), out)?;
                self.solve_one(out, &r.f, act[1 - j], shown, "")?;
                1 - j
            }
        };
        // The other unknown, from the equation where it is simplest.
        let t = 1 - s;
        let p = (0..2).filter(|&p| !zero(p, t)).min_by(|&p, &q| {
            let (a, b) = (rows[p].a[act[t]].value.abs(), rows[q].a[act[t]].value.abs());
            a.compare(&b).unwrap_or(std::cmp::Ordering::Equal)
        })?;
        self.put(out, rows[p], &[act[s]], act[t], shown)
    }

    /// Three equations: eliminate one unknown from two of them with the third (the pivot),
    /// solve those two, and put both values into the pivot.
    fn solve3(&self, rows: &[Row], shown: &[String], out: &mut Vec<DerivStep>) -> Option<()> {
        let zero = |i: usize, j: usize| rows[i].a[j].value.is_zero();
        // The unknown and pivot with the simplest multiples (an equation without it needs none).
        let mut best: Option<(u8, usize, usize)> = None;
        for j in 0..3 {
            for p in (0..3).filter(|&p| !zero(p, j)) {
                let mut score = 0;
                for o in (0..3).filter(|&o| o != p && !zero(o, j)) {
                    score += self.ratio(&rows[o], &rows[p], j)?.2;
                }
                if best.is_none_or(|b| score < b.0) {
                    best = Some((score, j, p));
                }
            }
        }
        let (_, j, p) = best?;
        let (mut reduced, mut made) = (Vec::new(), 0);
        for o in (0..3).filter(|&o| o != p) {
            if zero(o, j) {
                reduced.push(rows[o].clone());
                continue;
            }
            made += 1;
            let name = format!("equation ({})", 3 + made);
            let r = self.eliminate((&rows[o], &rows[p]), j, name.clone(), out)?;
            out.last_mut()?.why.push_str(&format!(": {name}"));
            reduced.push(r);
        }
        let act: Vec<usize> = (0..3).filter(|&x| x != j).collect();
        self.solve2([&reduced[0], &reduced[1]], [act[0], act[1]], shown, out)?;
        self.put(out, &rows[p], &act, j, shown)
    }

    /// The steps for two or three equations, ending at the values as the block shows them
    /// (`shown`, one per unknown); `None` if any step fails its check.
    pub(super) fn steps(&self, shown: &[String]) -> Option<Vec<DerivStep>> {
        let n = self.names.len();
        if n > 3 {
            return None;
        }
        let ord = ["first", "second", "third"];
        let mut rows = Vec::new();
        for i in 0..n {
            let mut w = vec![0.0; n];
            w[i] = 1.0;
            let name = format!("the {} equation", ord[i]);
            rows.push(self.row(name, self.a[i].clone(), self.c[i].negated(), w)?);
        }
        let all = |fs: Vec<&(Expr, Expr)>| {
            let mut items = Vec::new();
            for (i, f) in fs.into_iter().enumerate() {
                if i > 0 {
                    items.push(Pretty::Text("word", "and".into()));
                }
                items.push(equation(&eq(f.0.clone(), f.1.clone())));
            }
            Pretty::Row(items)
        };
        let mut out = Vec::new();
        let standard = all(rows.iter().map(|r| &r.f).collect());
        if plain(&all(self.eqs.iter().collect())) != plain(&standard) {
            let knowns = self.env.vars.keys().any(|v| {
                !self.names.contains(v)
                    && self.eqs.iter().any(|(l, r)| l.mentions(v) || r.mentions(v))
            });
            let put = if knowns {
                "put in the known values and "
            } else {
                ""
            };
            // `a·x + b·y = c`, `a·x + b·y + c·z = d`.
            let terms: Vec<String> = self
                .names
                .iter()
                .zip(["a", "b", "c"])
                .map(|(x, k)| format!("{k}·{x}"))
                .collect();
            out.push(DerivStep {
                why: format!(
                    "{put}write each equation as {} = {}",
                    terms.join(" + "),
                    ["c", "d"][n - 2]
                ),
                pretty: standard,
            });
        }
        if n == 2 {
            self.solve2([&rows[0], &rows[1]], [0, 1], shown, &mut out)?;
        } else {
            self.solve3(&rows, shown, &mut out)?;
        }
        Some(out)
    }
}

/// An equation of the working, `Σ a[j]·xⱼ = k`: its name in the reasons, its form as shown,
/// and the combination `w` of the typed equations it is.
#[derive(Clone)]
struct Row {
    name: String,
    a: Vec<Quantity>,
    k: Quantity,
    w: Vec<f64>,
    f: (Expr, Expr),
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
    fn three_equations() {
        let r = sheet(
            "solve x, y, z:
  x + y + z = 6
  2x − y + z = 3
  x + 2y − z = 2",
        );
        assert_eq!(r[0].result.display.as_deref(), Some("x = 1, y = 2, z = 3"));
        assert_eq!(
            steps(&r[0]),
            pairs(&[
                (
                    "subtract the first equation from the second equation: equation (4)",
                    "x − 2y = −3"
                ),
                (
                    "add the first equation to the third equation: equation (5)",
                    "2x + 3y = 8"
                ),
                (
                    "multiply equation (4) by 2 and subtract it from equation (5)",
                    "7y = 14"
                ),
                ("divide both sides by 7", "y = 14/7"),
                ("work out the value", "y = 2"),
                ("put y = 2 into equation (4)", "x − 2 · 2 = −3"),
                ("add 4 to both sides", "x = 1"),
                (
                    "put x = 1 and y = 2 into the first equation",
                    "1 + 2 + z = 6"
                ),
                ("subtract 3 from both sides", "z = 3"),
            ])
        );
        // Reactions of a beam: an equation without the pivot's unknown is used as it is, and
        // a multiple with a unit is a division.
        let r = sheet(
            "F = 12 kN
solve R_A, R_B, R_C:
  R_A + R_B + R_C = F
  R_B·2 m + R_C·4 m = F·3 m
  R_A − R_B = 0 kN",
        );
        assert_eq!(
            r[1].result.display.as_deref(),
            Some("R_A = 2 kN, R_B = 2 kN, R_C = 8 kN")
        );
        let s = steps(&r[1]);
        assert_eq!(
            s[1],
            pairs(&[(
                "subtract the first equation from the third equation: equation (4)",
                "−2R_B − R_C = −12 kN"
            )])[0]
        );
        assert_eq!(
            s[2].0,
            "divide the second equation by 1 m and add it to equation (4)"
        );
        assert_eq!(s.last().unwrap().1, "R_A = 2 kN");
        // Rounded values put back in: the last step shows the block's value.
        let r = sheet(
            "solve a, b, c:
  a + b + c = 6 m
  a − b = 0 m
  a + 2c = 5 m",
        );
        assert_eq!(
            r[0].result.display.as_deref(),
            Some("a = 2.333 m, b = 2.333 m, c = 1.333 m")
        );
        let s = steps(&r[0]);
        assert_eq!(s[0].1, "−2b − c = −6 m");
        assert_eq!(s.last().unwrap().1, "a = 2.333 m");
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
