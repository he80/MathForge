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
//! Units (BLUEPRINT §2.3): the formula is dimension-checked by the engine first, with each name
//! of known dimension standing for a quantity of it; units typed in the formula are replaced by
//! their factors to coherent SI; SymPy works on numbers; and the result gets back the dimension
//! it must have (the formula's, divided by the variable's for a derivative …) as a coherent SI
//! unit. The numeric check then runs with the units.
//!
//! [`answer_sheet`] answers a sheet's symbolic lines (`expand((x + 1)²) ->`).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lemma_core::Settings;
use lemma_core::ast::{Expr, RelOp};
use lemma_core::units::{Dim, Quantity};
use lemma_core::{RegionResult, SheetLine};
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
    fn call(&mut self, op: Op, e: &Expr, var: Option<&str>, scale: Value) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        let mut req = json!({"id": id, "op": op.name(), "expr": to_tree(e)?, "scale": scale});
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

/// Runs `op` on `e` (by `var`) and checks the result numerically (see the crate docs). Names are
/// plain numbers.
pub fn run(sympy: &mut Sympy, op: Op, e: &Expr, var: Option<&str>) -> Result<Answer, String> {
    run_with(sympy, op, e, var, &HashMap::new())
}

/// [`run`] where the names in `dims` stand for quantities of those dimensions.
pub fn run_with(
    sympy: &mut Sympy,
    op: Op,
    e: &Expr,
    var: Option<&str>,
    dims: &HashMap<String, Dim>,
) -> Result<Answer, String> {
    if op.needs_var() && var.is_none() {
        return Err(format!("`{}` needs a variable", op.name()));
    }
    if op != Op::Solve && matches!(e, Expr::Compare(..)) {
        return Err(format!(
            "`{}` works on an expression, not an equation",
            op.name()
        ));
    }
    // The variable, or else the one name that is not defined, gets a dimension if it needs one.
    let undefined: Vec<String> = e
        .free_names()
        .into_iter()
        .filter(|n| !dims.contains_key(n))
        .collect();
    let guess = match (var, undefined.as_slice()) {
        (Some(v), _) if !dims.contains_key(v) => Some(v),
        (None, [only]) => Some(only.as_str()),
        _ => None,
    };
    let inferred;
    let dims = match guess {
        Some(v) => {
            inferred = infer_var(e, v, dims);
            &inferred
        }
        None => dims,
    };
    // The formula must be consistent (each side of an equation the same kind of quantity).
    if let Expr::Compare(a, chain) = e {
        let (l, r) = (dim_of(a, dims)?, dim_of(&chain[0].1, dims)?);
        if l != r {
            return Err(format!(
                "the two sides are different kinds of quantity ({} and {})",
                l.describe(),
                r.describe()
            ));
        }
    } else {
        dim_of(e, dims)?;
    }
    let mut scale = serde_json::Map::new();
    for (n, d) in dims {
        if let Some(u) = unit_symbols(d) {
            scale.insert(n.clone(), to_tree(&u)?);
        }
    }
    let v = sympy.call(op, &strip(e)?, var, Value::Object(scale))?;
    let results: Vec<Expr> = match op {
        Op::Solve => v["results"]
            .as_array()
            .ok_or("unexpected answer from the sidecar")?
            .iter()
            .map(from_tree)
            .collect::<Result<_, _>>()?,
        _ => vec![from_tree(&v["result"])?],
    };
    let results: Vec<Expr> = results.iter().map(with_units).collect();
    let checked = check(op, e, var, &results, dims)?;
    Ok(Answer { results, checked })
}

const BASE_UNITS: [&str; 8] = ["m", "kg", "s", "A", "K", "mol", "cd", "rad"];

/// A coherent SI unit as a product of base-unit symbols (`⟨kg⟩·⟨m⟩·⟨s⟩^-2`); `None` for a plain
/// number.
fn unit_symbols(dim: &Dim) -> Option<Expr> {
    let mut out: Option<Expr> = None;
    for (e, b) in dim.exps().iter().zip(BASE_UNITS) {
        if e.is_zero() {
            continue;
        }
        let sym = Expr::Ident(format!("⟨{b}⟩"));
        let p = (e.num(), e.den());
        let f = match p {
            (1, 1) => sym,
            (n, 1) => Expr::Pow(Box::new(sym), Box::new(int(i64::from(n)))),
            (n, d) => Expr::Pow(
                Box::new(sym),
                Box::new(Expr::Div(
                    Box::new(int(i64::from(n))),
                    Box::new(int(i64::from(d))),
                )),
            ),
        };
        out = Some(match out {
            Some(o) => Expr::Mul(Box::new(o), Box::new(f)),
            None => f,
        });
    }
    out
}

fn int(n: i64) -> Expr {
    if n < 0 {
        Expr::Neg(Box::new(Expr::Num((-n).to_string())))
    } else {
        Expr::Num(n.to_string())
    }
}

fn dimensionless() -> Dim {
    Dim::from_ints([0; 8])
}

/// The dimension of a base-unit symbol (`⟨m⟩`).
fn base_dim(e: &Expr) -> Option<Dim> {
    let Expr::Ident(n) = e else { return None };
    let i = BASE_UNITS
        .iter()
        .position(|b| n.strip_prefix('⟨').and_then(|r| r.strip_suffix('⟩')) == Some(b))?;
    let mut exps = [0i8; 8];
    exps[i] = 1;
    Some(Dim::from_ints(exps))
}

/// A whole power of a base-unit symbol: its dimension.
fn unit_power(e: &Expr) -> Option<Dim> {
    let (base, n) = match e {
        Expr::PowLit(a, n) => (a, *n),
        Expr::Pow(a, k) => match &**k {
            Expr::Num(n) => (a, n.parse().ok()?),
            _ => return None,
        },
        _ => return base_dim(e),
    };
    base_dim(base)?
        .pow(lemma_core::units::Exp::int(n).ok()?)
        .ok()
}

/// A product split into what is not a unit (`None`: nothing) and the dimension of its units.
fn split_units(e: &Expr) -> (Option<Expr>, Dim) {
    use Expr::*;
    if let Some(d) = unit_power(e) {
        return (None, d);
    }
    match e {
        Mul(a, b) => {
            let ((x, dx), (y, dy)) = (split_units(a), split_units(b));
            let rest = match (x, y) {
                (Some(x), Some(y)) => Some(Mul(Box::new(x), Box::new(y))),
                (x, y) => x.or(y),
            };
            (rest, dx.mul(&dy).unwrap_or_else(|_| dimensionless()))
        }
        Div(a, b) => {
            let ((x, dx), (y, dy)) = (split_units(a), split_units(b));
            let rest = match (x, y) {
                (x, Some(y)) => Some(Div(
                    Box::new(x.unwrap_or_else(|| Num("1".into()))),
                    Box::new(y),
                )),
                (x, None) => x,
            };
            (rest, dx.div(&dy).unwrap_or_else(|_| dimensionless()))
        }
        _ => (Some(with_units(e)), dimensionless()),
    }
}

/// A product with its units, as a person writes it: the unit after the number (`2 m · x`).
fn attach(rest: Option<Expr>, d: &Dim) -> Expr {
    use Expr::*;
    if d.is_dimensionless() {
        return rest.unwrap_or_else(|| Num("1".into()));
    }
    let Ok(u) = si_unit(d) else {
        return rest.unwrap_or_else(|| Num("1".into()));
    };
    let unit = |n: Expr| WithUnit(Box::new(n), u.clone());
    match rest {
        None => unit(Num("1".into())),
        Some(n @ Num(_)) => unit(n),
        Some(Mul(a, r)) if matches!(*a, Num(_)) => Mul(Box::new(unit(*a)), r),
        Some(Div(n, den)) if matches!(*n, Num(_)) => Div(Box::new(unit(*n)), den),
        Some(Div(n, den)) => match *n {
            Mul(a, r) if matches!(*a, Num(_)) => Div(Box::new(Mul(Box::new(unit(*a)), r)), den),
            n => Mul(
                Box::new(Div(Box::new(n), den)),
                Box::new(unit(Num("1".into()))),
            ),
        },
        Some(r) => Mul(Box::new(r), Box::new(unit(Num("1".into())))),
    }
}

/// A result with its base-unit symbols written as units again: each product's units gathered
/// into one coherent unit after its number (`2·x·⟨m⟩` → `2 m · x`).
fn with_units(e: &Expr) -> Expr {
    use Expr::*;
    let s = |x: &Expr| Box::new(with_units(x));
    match e {
        Mul(..) | Div(..) => {
            let (rest, d) = split_units(e);
            attach(rest, &d)
        }
        _ if unit_power(e).is_some() => attach(None, &unit_power(e).expect("checked")),
        Neg(a) => Neg(s(a)),
        Sqrt(a) => Sqrt(s(a)),
        PowLit(a, n) => PowLit(s(a), *n),
        Add(a, b) => Add(s(a), s(b)),
        Sub(a, b) => Sub(s(a), s(b)),
        Pow(a, b) => Pow(s(a), s(b)),
        Call(n, args) => Call(n.clone(), args.iter().map(with_units).collect()),
        Compare(a, chain) => Compare(
            s(a),
            chain.iter().map(|(o, x)| (*o, with_units(x))).collect(),
        ),
        other => other.clone(),
    }
}

/// Whether `e` is consistent: each side of an equation of the same kind, a formula one kind.
fn consistent(e: &Expr, dims: &HashMap<String, Dim>) -> bool {
    match e {
        Expr::Compare(a, chain) => {
            matches!((dim_of(a, dims), dim_of(&chain[0].1, dims)), (Ok(l), Ok(r)) if l == r)
        }
        _ => dim_of(e, dims).is_ok(),
    }
}

/// `dims` with a dimension for the variable `v`, which is not defined: a plain number if that is
/// consistent, else the first dimension that makes the formula consistent, among those of the
/// other names, of the units typed in it (`(x + 1 m)²`: x is a length) and (for an equation) the
/// ratio of its sides (`P·s = 20 kN·m`: s is a length).
fn infer_var(e: &Expr, v: &str, dims: &HashMap<String, Dim>) -> HashMap<String, Dim> {
    let mut out = dims.clone();
    if consistent(e, dims) {
        return out;
    }
    let mut candidates: Vec<Dim> = dims.values().copied().collect();
    let mut units = Vec::new();
    typed_units(e, &mut units);
    candidates.extend(units.iter().filter_map(|u| unit_one(u).ok()).map(|q| q.dim));
    if let Expr::Compare(a, chain) = e
        && let (Ok(l), Ok(r)) = (dim_of(a, dims), dim_of(&chain[0].1, dims))
    {
        candidates.extend(r.div(&l).ok());
        candidates.extend(l.div(&r).ok());
    }
    for d in candidates {
        out.insert(v.to_string(), d);
        if consistent(e, &out) {
            return out;
        }
    }
    dims.clone()
}

/// The units typed in `e` (`2 kN`, `1 m`), in order.
fn typed_units<'a>(e: &'a Expr, out: &mut Vec<&'a str>) {
    match e {
        Expr::WithUnit(a, u) => {
            out.push(u);
            typed_units(a, out);
        }
        Expr::Neg(a)
        | Expr::PowLit(a, _)
        | Expr::Sqrt(a)
        | Expr::Percent(a)
        | Expr::Factorial(a) => typed_units(a, out),
        Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | Expr::Div(a, b) | Expr::Pow(a, b) => {
            typed_units(a, out);
            typed_units(b, out);
        }
        Expr::Call(_, args) | Expr::ApplyOrMul(_, args) => {
            args.iter().for_each(|a| typed_units(a, out))
        }
        Expr::Compare(a, chain) => {
            typed_units(a, out);
            chain.iter().for_each(|(_, x)| typed_units(x, out));
        }
        _ => {}
    }
}

/// `1[u]` as a quantity.
fn unit_one(u: &str) -> Result<Quantity, String> {
    lemma_core::scope_after(&[], &Settings::default())
        .eval(&Expr::WithUnit(Box::new(Expr::Num("1".into())), u.into()))
        .map_err(|d| d.to_string())
}

/// The coherent SI unit of a dimension, as the engine reads it: a named unit when one fits
/// (`N`, `Pa`), else base units (`kg·m·s^-2`).
pub fn si_unit(dim: &Dim) -> Result<String, String> {
    for u in lemma_core::units::suggest_units(dim) {
        if unit_one(u).is_ok_and(|q| q.value.to_f64() == 1.0 && !q.point && q.dim == *dim) {
            return Ok((*u).to_string());
        }
    }
    const BASE: [&str; 8] = ["m", "kg", "s", "A", "K", "mol", "cd", "rad"];
    let mut parts = Vec::new();
    for (e, b) in dim.exps().iter().zip(BASE) {
        if e.is_zero() {
            continue;
        }
        if e.den() != 1 {
            return Err("a result with a fractional power of a unit can't be shown yet".into());
        }
        parts.push(if e.num() == 1 {
            b.to_string()
        } else {
            format!("{b}^{}", e.num())
        });
    }
    Ok(parts.join("·"))
}

/// What the sample names stand for: `L := 1.37[m]`, or a plain number.
fn bind(n: &str, x: f64, dims: &HashMap<String, Dim>) -> Result<String, String> {
    Ok(match dims.get(n).filter(|d| !d.is_dimensionless()) {
        Some(d) => format!("{n} := {x}[{}]", si_unit(d)?),
        None => format!("{n} := {x}"),
    })
}

fn sample_names(e: &Expr) -> Vec<String> {
    e.free_names()
        .into_iter()
        .filter(|n| !["π", "pi", "e"].contains(&n.as_str()))
        .collect()
}

/// The dimension of `e` with its names standing for quantities of their dimensions; an error
/// when it mixes kinds of quantity (`2 m + 3 s`).
fn dim_of(e: &Expr, dims: &HashMap<String, Dim>) -> Result<Dim, String> {
    let regions = sample_names(e)
        .iter()
        .map(|n| bind(n, 1.37, dims))
        .collect::<Result<Vec<_>, _>>()?;
    lemma_core::scope_after(&regions, &Settings::default())
        .eval(e)
        .map(|q| q.dim)
        .map_err(|d| d.to_string())
}

/// `e` with typed units replaced by their factors to coherent SI (`2 kN` → `2·1000`).
fn strip(e: &Expr) -> Result<Expr, String> {
    use Expr::*;
    let s = |x: &Expr| strip(x).map(Box::new);
    let all = |xs: &[Expr]| xs.iter().map(strip).collect::<Result<Vec<_>, _>>();
    Ok(match e {
        WithUnit(a, u) => {
            let q = unit_one(u)?;
            if q.point {
                return Err(format!(
                    "`{u}` is on a scale with an offset; write temperatures in K for a symbolic operation"
                ));
            }
            let f = q.value.to_f64();
            let factor = if f == 1.0 {
                strip(a)?
            } else {
                Mul(s(a)?, Box::new(Num(format!("{f}"))))
            };
            match unit_symbols(&q.dim) {
                Some(u) => Mul(Box::new(factor), Box::new(u)),
                None => factor,
            }
        }
        Degree(a) => Mul(
            s(a)?,
            Box::new(Div(
                Box::new(Ident("π".into())),
                Box::new(Num("180".into())),
            )),
        ),
        Neg(a) => Neg(s(a)?),
        Sqrt(a) => Sqrt(s(a)?),
        Percent(a) => Percent(s(a)?),
        Factorial(a) => Factorial(s(a)?),
        PowLit(a, n) => PowLit(s(a)?, *n),
        Add(a, b) => Add(s(a)?, s(b)?),
        Sub(a, b) => Sub(s(a)?, s(b)?),
        Mul(a, b) => Mul(s(a)?, s(b)?),
        Div(a, b) => Div(s(a)?, s(b)?),
        Pow(a, b) => Pow(s(a)?, s(b)?),
        Call(n, args) => Call(n.clone(), all(args)?),
        ApplyOrMul(n, args) => ApplyOrMul(n.clone(), all(args)?),
        Compare(a, chain) => Compare(
            s(a)?,
            chain
                .iter()
                .map(|(op, x)| strip(x).map(|x| (*op, x)))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        other => other.clone(),
    })
}

/// Answers the symbolic lines (`expand((x + 1)²) ->`) of a sheet whose evaluated `lines` came
/// from `text`: each gets its result as `display`, or a `W-SYMBOLIC` warning saying why there is
/// none. The sidecar is started on first need and kept in `sympy`.
pub fn answer_sheet(
    sympy: &mut Option<Sympy>,
    text: &str,
    settings: &Settings,
    lines: &mut [SheetLine],
) {
    for request in lemma_core::symbolic_requests(text, settings) {
        let (i, answer) = match request {
            Ok(q) => (q.line, answer_line(sympy, &q)),
            Err((i, why)) => (i, Err(why)),
        };
        let Some(line) = lines.get_mut(i) else {
            continue;
        };
        line.result = RegionResult::default();
        match answer {
            Ok((shown, tree, solved)) => {
                // `s = 20 kN·m/P` reads as a solved equation does (`⇒ x = 2`).
                if solved {
                    line.kind = lemma_core::LineKind::Solve;
                }
                line.result.display = Some(shown);
                if let Some(a) = line.symbolic.as_mut() {
                    a.answer = Some(tree);
                }
            }
            Err(why) => lemma_core::record(
                &mut line.result,
                &lemma_core::units::Diag::new("W-SYMBOLIC", why),
                settings.mode,
            ),
        }
    }
}

thread_local! {
    static SHARED: std::cell::RefCell<Option<Sympy>> = const { std::cell::RefCell::new(None) };
}

/// [`answer_sheet`] with a sidecar kept for the thread: the hook front ends give
/// `lemma_export::set_symbolic`.
pub fn answer_shared(text: &str, settings: &Settings, lines: &mut [SheetLine]) {
    SHARED.with(|s| answer_sheet(&mut s.borrow_mut(), text, settings, lines));
}

/// The answer's text, its display tree, and whether it is a solve's.
fn answer_line(
    sympy: &mut Option<Sympy>,
    q: &lemma_core::SymbolicRequest,
) -> Result<(String, lemma_core::pretty::Pretty, bool), String> {
    let op = op(&q.op).ok_or("unknown symbolic operation")?;
    let var = q.var.clone().or_else(|| default_var(&q.expr));
    if op.needs_var() && var.is_none() {
        return Err(format!("say which variable: {}(…, x)", op.name()));
    }
    if sympy.as_mut().is_none_or(Sympy::stopped) {
        *sympy = Some(Sympy::start()?);
    }
    let s = sympy.as_mut().expect("started");
    let a = run_with(s, op, &q.expr, var.as_deref(), &q.dims)?;
    use lemma_core::pretty::{self, Pretty};
    Ok(match op {
        Op::Solve if a.results.is_empty() => (
            "no real solution".into(),
            Pretty::Text("op", "no real solution".into()),
            true,
        ),
        Op::Solve => {
            let v = var.as_deref().unwrap_or("x");
            let mut items = Vec::new();
            for (i, r) in a.results.iter().enumerate() {
                if i > 0 {
                    items.push(Pretty::Text("op", "or".into()));
                }
                items.push(pretty::equation(&Expr::Compare(
                    Box::new(Expr::Ident(v.to_string())),
                    vec![(RelOp::Eq, r.clone())],
                )));
            }
            let shown = a
                .results
                .iter()
                .map(|r| format!("{v} = {}", text(r)))
                .collect::<Vec<_>>()
                .join(" or ");
            (shown, Pretty::Row(items), true)
        }
        _ => (text(&a.results[0]), pretty::expr(&a.results[0], 0), false),
    })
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
fn check(
    op: Op,
    e: &Expr,
    var: Option<&str>,
    results: &[Expr],
    dims: &HashMap<String, Dim>,
) -> Result<usize, String> {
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
    let num = |q: Result<Quantity, _>| q.ok().filter(|q| q.value.to_f64().is_finite());
    // Zero is zero of any kind (d/dt of a length that does not depend on t).
    let same = |a: &Quantity, b: &Quantity, tol| {
        let (x, y) = (a.value.to_f64(), b.value.to_f64());
        (a.dim == b.dim || (x == 0.0 && y.abs() < 1e-9) || (y == 0.0 && x.abs() < 1e-9))
            && close(x, y, tol)
    };
    let mut agreed = 0;
    for k in 0..12 {
        let values = samples(&names, k);
        let regions: Vec<String> = values
            .iter()
            .filter(|(n, _)| Some(n.as_str()) != var || op != Op::Solve)
            .map(|(n, x)| bind(n, *x, dims))
            .collect::<Result<_, _>>()?;
        let scope = lemma_core::scope_after(&regions, &settings);
        let ok = match op {
            Op::Simplify | Op::Expand | Op::Factor => {
                match (num(scope.eval(e)), num(scope.eval(&results[0]))) {
                    (Some(a), Some(b)) => Some(same(&a, &b, 1e-9)),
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
                    (Some(a), Some(b)) => Some(same(&a, &b, 1e-6)),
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
                    let Some(at) = num(scope.eval(s)) else {
                        all = None;
                        break;
                    };
                    let mut b = scope.binder(var);
                    match (num(b.eval(&lhs, at.clone())), num(b.eval(&rhs, at))) {
                        (Some(l), Some(r)) => {
                            if !same(&l, &r, 1e-9) {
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
        assert!(
            to_tree(&parse("2 m + x")).is_err(),
            "units are stripped before a tree is made"
        );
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
            check(op, &parse(e), var, &results, &HashMap::new())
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
        // The one name not defined takes its dimension from the units typed with it.
        assert_eq!(
            one(run(&mut s, Op::Expand, &parse("(x + 1 m)²"), None)),
            "x² + 2 m · x + 1 m²"
        );
        assert!(run(&mut s, Op::Simplify, &parse("3 m + 2 s"), None).is_err());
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

        // Units: as base-unit symbols (ADR-0005), gathered into SI units in the answer.
        let mut sympy = Some(s);
        let sheet = "P = 10 kN
L = 2 m
E = 200 GPa
I = 8e6 mm^4
w(x) = P·x²·(3L − x)/(6·E·I)
x = 1 m
diff(w(x), x) ->
expand((x + 1 m)²) ->
2 kN + 3 kN·x/(1 m) ->
solve(P·x = 20 kN·m, x) ->
diff(x², t) ->
3 m + 2 s ->
factor(y² − 5y + 6) ->";
        let settings = Settings::default();
        let mut lines = lemma_core::evaluate_sheet(sheet, &settings);
        answer_sheet(&mut sympy, sheet, &settings, &mut lines);
        let shown: Vec<String> = lines[6..]
            .iter()
            .map(|l| {
                l.result
                    .display
                    .clone()
                    .unwrap_or_else(|| l.result.messages.join(" | "))
            })
            .collect();
        // d/dx of P·x²·(3L − x)/(6EI): in terms of the names, which carry their units.
        assert_eq!(shown[0], "(P · x · (2L − x))/(2E · I)");
        // Units typed in the formula combine with names that have units.
        assert_eq!(shown[1], "x² + 2 m · x + 1 m²");
        assert_eq!(shown[2], "1000 kg·s⁻² · (3x + 2 m)");
        assert_eq!(shown[3], "x = (20000 J)/P");
        // x has a dimension, t none: d(x²)/dt = 0.
        assert_eq!(shown[4], "0");
        assert!(
            lines[11]
                .result
                .diagnostics
                .contains(&"W-SYMBOLIC".to_string())
        );
        assert!(shown[5].contains("E-DIM-ADD"), "{}", shown[5]);
        assert_eq!(shown[6], "(y − 3)(y − 2)");
    }
}
