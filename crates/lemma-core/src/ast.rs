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
    /// `expr =`.
    Evaluate(Expr),
    /// Math shown without evaluation.
    Display(Expr),
}
