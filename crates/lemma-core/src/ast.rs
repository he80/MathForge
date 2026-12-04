//! Semantic AST (SPEC-001 §4.4) — the subset the prototype evaluator understands.

/// Relational operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelOp {
    /// `<`
    Lt,
    /// `>`
    Gt,
    /// `≤`
    Le,
    /// `≥`
    Ge,
    /// `≠`
    Ne,
    /// `⩵` (equation)
    Eq,
}

/// An expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// Decimal literal, exactly as written.
    Num(String),
    /// Name (variable, constant).
    Ident(String),
    /// `expr[unit]` — a value with a unit template.
    WithUnit(Box<Expr>, String),
    /// `expr°`.
    Degree(Box<Expr>),
    /// Unary minus.
    Neg(Box<Expr>),
    /// `a + b`.
    Add(Box<Expr>, Box<Expr>),
    /// `a − b`.
    Sub(Box<Expr>, Box<Expr>),
    /// `a · b` (explicit or implicit).
    Mul(Box<Expr>, Box<Expr>),
    /// `a / b`.
    Div(Box<Expr>, Box<Expr>),
    /// `a ^ b`.
    Pow(Box<Expr>, Box<Expr>),
    /// `a²` (superscript integer).
    PowLit(Box<Expr>, i64),
    /// `√a`.
    Sqrt(Box<Expr>),
    /// `a!`.
    Factorial(Box<Expr>),
    /// `a%`.
    Percent(Box<Expr>),
    /// Built-in function call (`sin`, `ln`, …).
    Call(String, Vec<Expr>),
    /// `name(args)`: function application if `name` is a function, else multiplication (§5.5).
    ApplyOrMul(String, Vec<Expr>),
    /// `□`: an empty slot left by a template, still to be filled in.
    Hole,
    /// Relation chain `a < b < c`.
    Compare(Box<Expr>, Vec<(RelOp, Expr)>),
    /// Definite integral `∫_lo^hi body dvar` (numeric, adaptive Gauss–Kronrod).
    Integral {
        /// Integration variable.
        var: String,
        /// Lower limit.
        lo: Box<Expr>,
        /// Upper limit.
        hi: Box<Expr>,
        /// Integrand.
        body: Box<Expr>,
    },
    /// Finite sum `Σ_{var=lo}^{hi} body` (exact).
    Sum {
        /// Index variable.
        var: String,
        /// First index.
        lo: Box<Expr>,
        /// Last index.
        hi: Box<Expr>,
        /// Summand.
        body: Box<Expr>,
    },
    /// Derivative `d/dvar(body)` at the current value of `var` (numeric).
    Derivative {
        /// Variable, which must be defined.
        var: String,
        /// Expression to differentiate.
        body: Box<Expr>,
    },
    /// `root(body, var, lo, hi)`: the value of `var` where `body` is zero (or, for an equation
    /// `a = b`, where it holds) — near the current value of `var`, or between `lo` and `hi`.
    Root {
        /// Unknown.
        var: String,
        /// Function or equation.
        body: Box<Expr>,
        /// Search range, if given.
        range: Option<(Box<Expr>, Box<Expr>)>,
    },
}

impl Expr {
    /// Names used freely in this expression (variables and called functions), each once, in
    /// order of appearance; bound variables of integrals, sums and roots are left out.
    pub fn free_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.collect_names(&[], &mut out);
        out
    }

    fn collect_names(&self, bound: &[&str], out: &mut Vec<String>) {
        use Expr::*;
        let add = |n: &str, out: &mut Vec<String>| {
            if !bound.contains(&n) && !out.iter().any(|x| x == n) {
                out.push(n.to_string());
            }
        };
        match self {
            Ident(x) => add(x, out),
            Num(_) | Hole => {}
            WithUnit(a, _)
            | Degree(a)
            | Neg(a)
            | PowLit(a, _)
            | Sqrt(a)
            | Factorial(a)
            | Percent(a) => a.collect_names(bound, out),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => {
                a.collect_names(bound, out);
                b.collect_names(bound, out);
            }
            Call(_, args) => args.iter().for_each(|a| a.collect_names(bound, out)),
            ApplyOrMul(f, args) => {
                add(f, out);
                args.iter().for_each(|a| a.collect_names(bound, out));
            }
            Compare(a, chain) => {
                a.collect_names(bound, out);
                chain.iter().for_each(|(_, x)| x.collect_names(bound, out));
            }
            Integral { var, lo, hi, body } | Sum { var, lo, hi, body } => {
                lo.collect_names(bound, out);
                hi.collect_names(bound, out);
                let inner: Vec<&str> = bound.iter().copied().chain([var.as_str()]).collect();
                body.collect_names(&inner, out);
            }
            Derivative { var, body } => {
                add(var, out);
                body.collect_names(bound, out);
            }
            Root { var, body, range } => {
                if let Some((a, b)) = range {
                    a.collect_names(bound, out);
                    b.collect_names(bound, out);
                }
                // Without a range, the current value of `var` is the guess.
                if range.is_none() {
                    add(var, out);
                }
                let inner: Vec<&str> = bound.iter().copied().chain([var.as_str()]).collect();
                body.collect_names(&inner, out);
            }
        }
    }

    /// Whether the name `n` occurs free in this expression (not as the bound variable of an
    /// integral, sum, derivative or root inside it).
    pub fn mentions(&self, n: &str) -> bool {
        use Expr::*;
        match self {
            Ident(x) => x == n,
            Num(_) | Hole => false,
            WithUnit(a, _)
            | Degree(a)
            | Neg(a)
            | PowLit(a, _)
            | Sqrt(a)
            | Factorial(a)
            | Percent(a) => a.mentions(n),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => {
                a.mentions(n) || b.mentions(n)
            }
            Call(_, args) => args.iter().any(|a| a.mentions(n)),
            ApplyOrMul(f, args) => f == n || args.iter().any(|a| a.mentions(n)),
            Compare(a, chain) => a.mentions(n) || chain.iter().any(|(_, x)| x.mentions(n)),
            Integral { var, lo, hi, body } | Sum { var, lo, hi, body } => {
                lo.mentions(n) || hi.mentions(n) || (var != n && body.mentions(n))
            }
            Derivative { var, body } => var == n || body.mentions(n),
            Root { var, body, range } => {
                range
                    .as_ref()
                    .is_some_and(|(a, b)| a.mentions(n) || b.mentions(n))
                    || (var != n && body.mentions(n))
            }
        }
    }
}

/// A region's top-level form (SPEC-001 §5.6).
#[derive(Clone, Debug, PartialEq)]
pub enum Region {
    /// `name := expr` or `f(x, y) := expr`, optionally followed by `=` to show the value.
    Define {
        /// Defined name.
        name: String,
        /// Parameters for a function definition.
        params: Option<Vec<String>>,
        /// Right-hand side.
        expr: Expr,
        /// Trailing `=`.
        show: bool,
    },
    /// `name ≡ expr` (global definition, evaluated before all local regions).
    Global {
        /// Defined name.
        name: String,
        /// Right-hand side.
        expr: Expr,
        /// Trailing `=`.
        show: bool,
    },
    /// Solve block `⟦x ← guess, y; constraint; …⟧` (SPEC-001 §8): defines each unknown.
    Solve {
        /// Unknowns, each with an optional guess.
        unknowns: Vec<(String, Option<Expr>)>,
        /// Equations (`a ⩵ b`) or expressions that must be zero.
        constraints: Vec<Expr>,
    },
    /// `expr =`.
    Evaluate(Expr),
    /// Math shown without evaluation.
    Display(Expr),
    /// A step of the student's own working, `= expr`, `≈ expr` or `⇔ a = b` (BLUEPRINT §2.4
    /// "check my work"): it continues the line above and is checked against it.
    Step {
        /// The step's expression; for `⇔`, the equation (`Compare` with one `Eq`).
        expr: Expr,
        /// How the step relates to the line above.
        mark: StepMark,
    },
}

/// How a step of working relates to the line above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepMark {
    /// `= expr`: the same value.
    Equal,
    /// `≈ expr`: the same value, rounded.
    Approx,
    /// `⇔ a = b`: an equation with the same solutions.
    Equivalent,
}
