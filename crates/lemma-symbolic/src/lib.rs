//! Symbolic operations (BLUEPRINT §2.3 "Symbolic path"): simplify, expand, factor, diff,
//! integrate and solve, through SymPy in a sidecar process (`sidecar/sympy/lemma_sympy.py`,
//! JSON lines on stdio, a timeout per call).
//!
//! Expressions travel as trees (`["Add", a, b]`), never as text to be evaluated. Every result is
//! checked by the engine's own evaluator before it is returned: at sample values of the names,
//! a simplified form must have the same value, a derivative the value of the engine's numeric
//! derivative, an antiderivative a numeric derivative equal to the integrand, and a solution
//! must satisfy the equation. A result that fails is an error, not an answer.
//!
//! Units are not handled yet: an expression with units is refused (the design strips them after
//! a dimension check and puts the result's dimension back).

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lemma_core::Settings;
use lemma_core::ast::{Expr, RelOp};
use lemma_core::units::{Number, Quantity};
use serde_json::{Value, json};

/// The sidecar's source, sent to Python with `-c` (nothing to install but Python and SymPy).
const SCRIPT: &str = include_str!("../../../sidecar/sympy/lemma_sympy.py");

/// A symbolic operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// The simplest equivalent form.
    Simplify,
    /// Products and powers multiplied out.
    Expand,
    /// Factored.
    Factor,
    /// The derivative by a variable.
    Diff,
    /// An antiderivative (indefinite integral) by a variable.
    Integrate,
    /// The real solutions of an equation (`a = b`, or `a` for `a = 0`) for a variable.
    Solve,
}

impl Op {
    /// The operation's name, as the sidecar and the command line write it.
    pub fn name(self) -> &'static str {
        match self {
            Op::Simplify => "simplify",
            Op::Expand => "expand",
            Op::Factor => "factor",
            Op::Diff => "diff",
            Op::Integrate => "integrate",
            Op::Solve => "solve",
        }
    }

    /// Whether the operation needs a variable.
    pub fn needs_var(self) -> bool {
        matches!(self, Op::Diff | Op::Integrate | Op::Solve)
    }
}

/// An expression as a tree for the sidecar.
pub fn to_tree(e: &Expr) -> Result<Value, String> {
    let t = |a: &Expr| to_tree(a);
    Ok(match e {
        Expr::Num(s) => json!(["Num", s]),
        Expr::Ident(n) => json!(["Sym", n]),
        Expr::Neg(a) => json!(["Neg", t(a)?]),
        Expr::Add(a, b) => json!(["Add", t(a)?, t(b)?]),
        Expr::Sub(a, b) => json!(["Sub", t(a)?, t(b)?]),
        Expr::Mul(a, b) => json!(["Mul", t(a)?, t(b)?]),
        Expr::Div(a, b) => json!(["Div", t(a)?, t(b)?]),
        Expr::Pow(a, b) => json!(["Pow", t(a)?, t(b)?]),
        Expr::PowLit(a, n) => {
            let n = if *n < 0 {
                json!(["Neg", ["Num", (-n).to_string()]])
            } else {
                json!(["Num", n.to_string()])
            };
            json!(["Pow", t(a)?, n])
        }
        Expr::Sqrt(a) => json!(["Fn", "sqrt", t(a)?]),
        Expr::Percent(a) => json!(["Div", t(a)?, ["Num", "100"]]),
        Expr::Call(name, args) => match args.as_slice() {
            [a] => json!(["Fn", name, t(a)?]),
            _ => return Err(format!("`{name}` takes one argument")),
        },
        // Nothing is defined here, so `a(b + c)` is a product (§5.5).
        Expr::ApplyOrMul(name, args) => match args.as_slice() {
            [a] => json!(["Mul", ["Sym", name], t(a)?]),
            _ => return Err(format!("`{name}` is not a function here")),
        },
        Expr::Compare(a, chain) => match chain.as_slice() {
            [(RelOp::Eq, b)] => json!(["Eq", t(a)?, t(b)?]),
            _ => return Err("only an equation (`a = b`) can be solved".into()),
        },
        Expr::WithUnit(..) | Expr::Degree(_) => {
            return Err(
                "symbolic operations work on formulas without units for now; write the formula with names (F = m·a), not values with units"
                    .into(),
            );
        }
        Expr::Factorial(_) => return Err("`!` is not supported in symbolic operations".into()),
        Expr::Hole => return Err("fill in the empty box □".into()),
        Expr::Integral { .. } | Expr::Sum { .. } | Expr::Derivative { .. } | Expr::Root { .. } => {
            return Err(
                "integrals, sums, derivatives and roots inside a symbolic operation are not supported yet"
                    .into(),
            );
        }
    })
}

/// An expression from a sidecar tree.
pub fn from_tree(v: &Value) -> Result<Expr, String> {
    let bad = || format!("unexpected answer from the sidecar: {v}");
    let a = v.as_array().ok_or_else(bad)?;
    let head = a.first().and_then(Value::as_str).ok_or_else(bad)?;
    let s = |i: usize| a.get(i).and_then(Value::as_str).ok_or_else(bad);
    let sub = |i: usize| from_tree(a.get(i).ok_or_else(bad)?).map(Box::new);
    Ok(match head {
        "Num" => Expr::Num(s(1)?.to_string()),
        "Sym" => Expr::Ident(s(1)?.to_string()),
        "Neg" => Expr::Neg(sub(1)?),
        "Add" => Expr::Add(sub(1)?, sub(2)?),
        "Sub" => Expr::Sub(sub(1)?, sub(2)?),
        "Mul" => Expr::Mul(sub(1)?, sub(2)?),
        "Div" => Expr::Div(sub(1)?, sub(2)?),
        "Pow" => {
            let b = sub(1)?;
            match a.get(2).map(from_tree).transpose()? {
                // A small whole power is written as a superscript: `x²`.
                Some(Expr::Num(n)) if n.parse::<i64>().is_ok_and(|k| (2..=9).contains(&k)) => {
                    Expr::PowLit(b, n.parse().expect("checked"))
                }
                Some(x) => Expr::Pow(b, Box::new(x)),
                None => return Err(bad()),
            }
        }
        "Fn" if s(1)? == "sqrt" => Expr::Sqrt(sub(2)?),
        "Fn" => Expr::Call(s(1)?.to_string(), vec![*sub(2)?]),
        "Eq" => Expr::Compare(sub(1)?, vec![(RelOp::Eq, *sub(2)?)]),
        _ => return Err(bad()),
    })
}

/// Reads a formula as a sheet line is read (`x²`, `F/A`, `sin(x)`); `a = b` is an equation,
/// each side read on its own.
pub fn parse(text: &str) -> Result<Expr, String> {
    let scope = lemma_core::sheet_scope("", &Settings::default());
    let side = |t: &str| scope.parse(t).map_err(|d| d.to_string());
    match text.split_once('=') {
        Some((l, r)) if !r.starts_with('=') && !l.ends_with(['<', '>', '!', ':']) => Ok(
            Expr::Compare(Box::new(side(l)?), vec![(RelOp::Eq, side(r)?)]),
        ),
        _ => side(text),
    }
}

/// The variable when none is given: the only name in the expression (`π` and `e` aside).
pub fn default_var(e: &Expr) -> Option<String> {
    let names: Vec<String> = e
        .free_names()
        .into_iter()
        .filter(|n| !["π", "pi", "e"].contains(&n.as_str()))
        .collect();
    match names.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// The operation named `name` (`simplify`, `diff` …).
pub fn op(name: &str) -> Option<Op> {
    [
        Op::Simplify,
        Op::Expand,
        Op::Factor,
        Op::Diff,
        Op::Integrate,
        Op::Solve,
    ]
    .into_iter()
    .find(|o| o.name() == name)
}

/// An expression in the linear notation, as the engine shows it.
pub fn text(e: &Expr) -> String {
    lemma_core::pretty::plain(&lemma_core::pretty::expr(e, 0))
}

/// The SymPy sidecar: a Python process, started on first use and kept.
pub struct Sympy {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    errors: Arc<Mutex<String>>,
    next: u64,
    /// The first call also waits for Python to import SymPy.
    warm: bool,
}

/// How long one call may take (BLUEPRINT §2.3: a per-call timeout).
pub const TIMEOUT: Duration = Duration::from_secs(5);
const START_TIMEOUT: Duration = Duration::from_secs(30);

impl Sympy {
    /// Starts the sidecar with the Python in `LEMMA_PYTHON`, else `python3`, else `python`.
    pub fn start() -> Result<Sympy, String> {
        let candidates: Vec<String> = match std::env::var("LEMMA_PYTHON") {
            Ok(p) if !p.trim().is_empty() => vec![p],
            _ => vec!["python3".into(), "python".into()],
        };
        let mut last = String::new();
        for python in candidates {
            match Command::new(&python)
                .args(["-u", "-c", SCRIPT])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(mut child) => {
                    let stdin = child.stdin.take().ok_or("no stdin")?;
                    let stdout = child.stdout.take().ok_or("no stdout")?;
                    let stderr = child.stderr.take().ok_or("no stderr")?;
                    let (tx, lines) = channel();
                    std::thread::spawn(move || {
                        for line in BufReader::new(stdout).lines() {
                            let Ok(line) = line else { break };
                            if tx.send(line).is_err() {
                                break;
                            }
                        }
                    });
                    let errors = Arc::new(Mutex::new(String::new()));
                    let sink = Arc::clone(&errors);
                    std::thread::spawn(move || {
                        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                            if let Ok(mut e) = sink.lock() {
                                e.push_str(&line);
                                e.push('\n');
                            }
                        }
                    });
                    return Ok(Sympy {
                        child,
                        stdin,
                        lines,
                        errors,
                        next: 1,
                        warm: false,
                    });
                }
                Err(e) => last = format!("{python}: {e}"),
            }
        }
        Err(format!(
            "the symbolic backend needs Python with SymPy (pip install sympy); set LEMMA_PYTHON to its python ({last})"
        ))
    }

    /// One request; the sidecar's answer, or why there is none.
    fn call(&mut self, op: Op, e: &Expr, var: Option<&str>) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        let mut req = json!({"id": id, "op": op.name(), "expr": to_tree(e)?});
        if let Some(v) = var {
            req["var"] = json!(v);
        }
        let dead = |s: &Sympy| {
            let why = s.errors.lock().map(|e| e.clone()).unwrap_or_default();
            let last = why
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            format!(
                "the symbolic backend stopped: {}",
                if last.contains("No module named 'sympy'") {
                    "SymPy is not installed for this Python (pip install sympy, or set LEMMA_PYTHON)"
                } else if last.is_empty() {
                    "Python did not start (set LEMMA_PYTHON to a Python with SymPy)"
                } else {
                    last
                }
            )
        };
        if writeln!(self.stdin, "{req}")
            .and_then(|()| self.stdin.flush())
            .is_err()
        {
            return Err(dead(self));
        }
        let wait = if self.warm { TIMEOUT } else { START_TIMEOUT };
        loop {
            match self.lines.recv_timeout(wait) {
                Ok(line) => {
                    let v: Value = serde_json::from_str(&line)
                        .map_err(|_| format!("unexpected answer from the sidecar: {line}"))?;
                    if v["id"].as_u64() != Some(id) {
                        continue; // the late answer to a call that timed out
                    }
                    self.warm = true;
                    if let Some(err) = v["error"].as_str() {
                        return Err(err.to_string());
                    }
                    return Ok(v);
                }
                Err(RecvTimeoutError::Timeout) => {
                    let _ = self.child.kill();
                    return Err(format!(
                        "the symbolic backend took longer than {} s and was stopped",
                        wait.as_secs()
                    ));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    let _ = self.child.wait();
                    return Err(dead(self));
                }
            }
        }
    }

    /// Whether the process has ended (after a timeout, say): start a new one.
    pub fn stopped(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Sympy {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A checked answer.
#[derive(Clone, Debug)]
pub struct Answer {
    /// The result (for solve: each real solution).
    pub results: Vec<Expr>,
    /// At how many sample points the results were checked.
    pub checked: usize,
}

/// Runs `op` on `e` (by `var`) and checks the result numerically (see the crate docs).
pub fn run(sympy: &mut Sympy, op: Op, e: &Expr, var: Option<&str>) -> Result<Answer, String> {
    if op.needs_var() && var.is_none() {
        return Err(format!("`{}` needs a variable", op.name()));
    }
    if op != Op::Solve && matches!(e, Expr::Compare(..)) {
        return Err(format!(
            "`{}` works on an expression, not an equation",
            op.name()
        ));
    }
    let v = sympy.call(op, e, var)?;
    let results: Vec<Expr> = match op {
        Op::Solve => v["results"]
            .as_array()
            .ok_or("unexpected answer from the sidecar")?
            .iter()
            .map(from_tree)
            .collect::<Result<_, _>>()?,
        _ => vec![from_tree(&v["result"])?],
    };
    let checked = check(op, e, var, &results)?;
    Ok(Answer { results, checked })
}

/// Sample values of the names, for checking: plain numbers between 0.3 and 2.9.
fn samples(names: &[String], k: usize) -> Vec<(String, f64)> {
    names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let h = (k * 7919 + i * 104_729 + 17) % 27;
            (n.clone(), 0.3 + h as f64 / 10.0 + 0.013 * i as f64)
        })
        .collect()
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * (1.0 + a.abs().max(b.abs()))
}

/// Checks results at sample points; how many points agreed.
fn check(op: Op, e: &Expr, var: Option<&str>, results: &[Expr]) -> Result<usize, String> {
    let settings = Settings::default();
    let mut names: Vec<String> = Vec::new();
    for x in std::iter::once(e).chain(results) {
        for n in x.free_names() {
            if !names.contains(&n) && !["π", "pi", "e"].contains(&n.as_str()) {
                names.push(n);
            }
        }
    }
    if let Some(v) = var {
        if !names.iter().any(|n| n == v) {
            names.push(v.to_string());
        }
    }
    let num = |q: Result<Quantity, _>| q.ok().map(|q| q.value.to_f64()).filter(|v| v.is_finite());
    let mut agreed = 0;
    for k in 0..12 {
        let values = samples(&names, k);
        let regions: Vec<String> = values
            .iter()
            .filter(|(n, _)| Some(n.as_str()) != var || op != Op::Solve)
            .map(|(n, x)| format!("{n} := {x}"))
            .collect();
        let scope = lemma_core::scope_after(&regions, &settings);
        let ok = match op {
            Op::Simplify | Op::Expand | Op::Factor => {
                match (num(scope.eval(e)), num(scope.eval(&results[0]))) {
                    (Some(a), Some(b)) => Some(close(a, b, 1e-9)),
                    _ => None,
                }
            }
            Op::Diff | Op::Integrate => {
                let var = var.expect("checked").to_string();
                let (exact, numeric) = if op == Op::Diff {
                    (&results[0], e)
                } else {
                    (e, &results[0])
                };
                let d = Expr::Derivative {
                    var,
                    body: Box::new(numeric.clone()),
                };
                match (num(scope.eval(exact)), num(scope.eval(&d))) {
                    (Some(a), Some(b)) => Some(close(a, b, 1e-6)),
                    _ => None,
                }
            }
            Op::Solve => {
                let var = var.expect("checked");
                let (lhs, rhs) = match e {
                    Expr::Compare(a, chain) => ((**a).clone(), chain[0].1.clone()),
                    _ => (e.clone(), Expr::Num("0".into())),
                };
                let mut all = Some(true);
                for s in results {
                    let Some(x) = num(scope.eval(s)) else {
                        all = None;
                        break;
                    };
                    let mut b = scope.binder(var);
                    let at = Quantity::number(Number::Float(x));
                    match (num(b.eval(&lhs, at.clone())), num(b.eval(&rhs, at))) {
                        (Some(l), Some(r)) => {
                            if !close(l, r, 1e-9) {
                                all = Some(false);
                            }
                        }
                        _ => all = None,
                    }
                }
                all
            }
        };
        match ok {
            Some(true) => agreed += 1,
            Some(false) => {
                let at: Vec<String> = values.iter().map(|(n, x)| format!("{n} = {x}")).collect();
                return Err(format!(
                    "the symbolic result failed the numeric check at {}; it is not shown",
                    at.join(", ")
                ));
            }
            None => {}
        }
        if agreed >= 5 {
            break;
        }
    }
    if agreed < 3 && !(op == Op::Solve && results.is_empty()) {
        return Err(
            "the symbolic result could not be checked numerically (undefined at the sample values); it is not shown"
                .into(),
        );
    }
    Ok(agreed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Expr {
        lemma_core::sheet_scope("", &Settings::default())
            .parse(s)
            .unwrap()
    }

    #[test]
    fn trees_both_ways() {
        let e = parse("2x² + sin(x)/(1 − x) − √(x)");
        let back = from_tree(&to_tree(&e).unwrap()).unwrap();
        assert_eq!(text(&back), text(&e));
        assert!(to_tree(&parse("2 m + x")).is_err(), "units are refused");
        assert_eq!(
            to_tree(&parse("x(1 + x)")).unwrap(),
            json!(["Mul", ["Sym", "x"], ["Add", ["Num", "1"], ["Sym", "x"]]])
        );
    }

    /// The numeric check accepts right results and refuses wrong ones, whatever the backend says.
    #[test]
    fn wrong_results_are_refused() {
        let ok = |op, e: &str, var, r: &[&str]| {
            let results: Vec<Expr> = r.iter().map(|x| parse(x)).collect();
            check(op, &parse(e), var, &results)
        };
        assert!(ok(Op::Expand, "(x + 1)²", None, &["x² + 2x + 1"]).is_ok());
        assert!(ok(Op::Expand, "(x + 1)²", None, &["x² + 1"]).is_err());
        assert!(ok(Op::Simplify, "a·b/a", None, &["b"]).is_ok());
        assert!(ok(Op::Diff, "x³", Some("x"), &["3x²"]).is_ok());
        assert!(ok(Op::Diff, "x³", Some("x"), &["3x"]).is_err());
        assert!(ok(Op::Integrate, "cos(x)", Some("x"), &["sin(x)"]).is_ok());
        assert!(ok(Op::Integrate, "cos(x)", Some("x"), &["−sin(x)"]).is_err());
        assert!(ok(Op::Solve, "x² − 4", Some("x"), &["−2", "2"]).is_ok());
        assert!(ok(Op::Solve, "x² − 4", Some("x"), &["2", "3"]).is_err());
        assert!(ok(Op::Solve, "a·x − b", Some("x"), &["b/a"]).is_ok());
    }

    /// The whole path, when Python with SymPy is there (`LEMMA_PYTHON`); `LEMMA_REQUIRE_SYMPY=1`
    /// (in CI) makes a missing SymPy a failure.
    #[test]
    fn with_sympy() {
        let mut s = match Sympy::start() {
            Ok(s) => s,
            Err(e) => {
                assert!(std::env::var("LEMMA_REQUIRE_SYMPY").is_err(), "{e}");
                eprintln!("skipped: {e}");
                return;
            }
        };
        let probe = run(&mut s, Op::Expand, &parse("(x + 1)²"), None);
        if let Err(e) = &probe {
            if e.contains("SymPy is not installed") || e.contains("did not start") {
                assert!(std::env::var("LEMMA_REQUIRE_SYMPY").is_err(), "{e}");
                eprintln!("skipped: {e}");
                return;
            }
        }
        let one = |r: Result<Answer, String>| {
            let a = r.unwrap();
            assert!(a.checked >= 3);
            a.results.iter().map(text).collect::<Vec<_>>().join("; ")
        };
        assert_eq!(one(probe), "x² + 2x + 1");
        assert_eq!(
            one(run(&mut s, Op::Factor, &parse("x² − 5x + 6"), None)),
            "(x − 3)(x − 2)"
        );
        assert_eq!(
            one(run(&mut s, Op::Simplify, &parse("(x² − 1)/(x − 1)"), None)),
            "x + 1"
        );
        assert_eq!(
            one(run(&mut s, Op::Diff, &parse("x²·sin(x)"), Some("x"))),
            "x · (x · cos(x) + 2 sin(x))"
        );
        let int = one(run(&mut s, Op::Integrate, &parse("x·e^x"), Some("x")));
        assert!(int.contains("exp(x)") || int.contains("e^x"), "{int}");
        let sol = one(run(&mut s, Op::Solve, &parse("x² − 5x + 6"), Some("x")));
        assert_eq!(sol, "2; 3");
        // A formula for a name, with other names in it.
        let e = lemma_core::sheet_scope("", &Settings::default());
        let (l, r) = (e.parse("σ").unwrap(), e.parse("F/A").unwrap());
        let eq = Expr::Compare(Box::new(l), vec![(RelOp::Eq, r)]);
        assert_eq!(one(run(&mut s, Op::Solve, &eq, Some("A"))), "F/σ");
        // No real solution.
        let none = run(&mut s, Op::Solve, &parse("x² + 1"), Some("x")).unwrap();
        assert!(none.results.is_empty());
        // Errors are answers, and the process goes on.
        assert!(run(&mut s, Op::Integrate, &parse("x^x"), Some("x")).is_err());
        assert!(run(&mut s, Op::Expand, &parse("2·x"), None).is_ok());
    }
}
