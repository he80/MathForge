//! **Temporary** parser for the conformance suite's linear test notation
//! (`F:=12.5[kN]`, `sin 2x=`). It exists so the evaluator can be exercised before the real
//! pipeline lands: linear text → math tree (`lemma-text`, SPEC-008) → tree parser (SPEC-001 §5).
//!
//! It follows the SPEC-001 §5.3 precedence table: postfix > power > unary minus > implicit
//! product > explicit `·` `/` > `+ −` > relations.

use crate::ast::{Expr, Region, RelOp, StepMark};

/// A parse diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// `E-PARSE` or a sub-code such as `E-PARSE-TRAILING-OP`.
    pub code: &'static str,
    /// Message.
    pub message: String,
}

fn perr(code: &'static str, message: impl Into<String>) -> ParseError {
    ParseError {
        code,
        message: message.into(),
    }
}

/// Built-in prefix function names (SPEC-001 §5.1 rule 3).
pub const BUILTIN_FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "asin", "acos", "atan", "sinh", "cosh", "tanh", "ln", "log", "exp",
    "sqrt", "abs", "root", "integral",
];

/// True if `name` is a reserved built-in function name.
pub fn is_builtin_fn(name: &str) -> bool {
    BUILTIN_FUNCTIONS.contains(&name)
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(String),
    Ident(String),
    Unit(String),
    Plus,
    Minus,
    Times,
    Slash,
    Caret,
    PowLit(i64),
    LParen,
    RParen,
    Comma,
    Bang,
    Percent,
    Degree,
    Sqrt,
    Hole,
    Rel(RelOp),
    Eval,
    Define,
    Global,
    /// `∫`
    Integral,
    /// `Σ` / `∑` followed by `_`
    Sum,
    /// `_` (limits of `∫` and `Σ`)
    Under,
    LBrace,
    RBrace,
    /// `⟦` (solve block)
    LSolve,
    RSolve,
    Semi,
    /// `←` (a guess in a solve block)
    Arrow,
}

fn sup_digit(c: char) -> Option<i64> {
    "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|d| d == c).map(|p| p as i64)
}

/// `∠` is a letter in names, so a figure's angle measure `m∠ABC` is one name (SPEC-011 §4.2).
fn is_ident_char(c: char) -> bool {
    (c.is_alphabetic() && c != 'π')
        || c.is_ascii_digit()
        || matches!(c, '′' | '∠')
        || ('₀'..='₉').contains(&c)
}

fn lex(s: &str) -> Result<Vec<Tok>, ParseError> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    // Inside parentheses or a solve block, `=` is an equation (`root(w(x) = L/250, x)`).
    let mut depth = 0i32;
    let collect = |a: usize, b: usize| cs[a..b].iter().collect::<String>();
    while i < cs.len() {
        let c = cs[i];
        let next = cs.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || (c == '.' && next.is_some_and(|n| n.is_ascii_digit())) {
            let start = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
                i += 1;
            }
            if i < cs.len() && (cs[i] == 'e' || cs[i] == 'E') {
                let mut j = i + 1;
                if j < cs.len() && matches!(cs[j], '+' | '-' | '−') {
                    j += 1;
                }
                if j < cs.len() && cs[j].is_ascii_digit() {
                    while j < cs.len() && cs[j].is_ascii_digit() {
                        j += 1;
                    }
                    i = j;
                }
            }
            out.push(Tok::Num(collect(start, i).replace('−', "-")));
        } else if matches!(c, 'Σ' | '∑') && next == Some('_') {
            out.push(Tok::Sum);
            i += 1;
        } else if c == 'π' {
            out.push(Tok::Ident("π".into()));
            i += 1;
        } else if c.is_alphabetic() || c == '∠' {
            let start = i;
            while i < cs.len() && is_ident_char(cs[i]) {
                i += 1;
            }
            let mut name = collect(start, i);
            // `σ_□`: the subscript template with its box still empty is an empty slot.
            if cs.get(i) == Some(&'_') && cs.get(i + 1) == Some(&'□') {
                out.push(Tok::Hole);
                i += 2;
                continue;
            }
            if cs.get(i) == Some(&'_') {
                let sub_start = i + 1;
                let mut j = sub_start;
                // `F_1²`: the power is not part of the subscript. `T_h_in`: a subscript of two
                // parts (shown T_h,in).
                let part = |c: char| c.is_alphanumeric() && sup_digit(c).is_none();
                while j < cs.len()
                    && (part(cs[j])
                        || (cs[j] == '_'
                            && j > sub_start
                            && cs.get(j + 1).is_some_and(|c| part(*c))))
                {
                    j += 1;
                }
                if j == sub_start {
                    return Err(perr("E-PARSE", "empty subscript"));
                }
                name = format!("{name}_{}", collect(sub_start, j));
                i = j;
            }
            out.push(Tok::Ident(name));
        } else if c == '[' {
            let mut depth = 0;
            let mut j = i;
            loop {
                match cs.get(j) {
                    Some('[') => depth += 1,
                    Some(']') => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    None => return Err(perr("E-PARSE", "unclosed `[`")),
                    _ => {}
                }
                j += 1;
            }
            out.push(Tok::Unit(collect(i + 1, j)));
            i = j + 1;
        } else if c == '⁻' || sup_digit(c).is_some() {
            let negative = c == '⁻';
            if negative {
                i += 1;
            }
            let start = i;
            let mut v: i64 = 0;
            while let Some(d) = cs.get(i).copied().and_then(sup_digit) {
                v = v
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(d))
                    .ok_or_else(|| perr("E-PARSE", "exponent too large"))?;
                i += 1;
            }
            if i == start {
                return Err(perr("E-PARSE", "superscript minus without digits"));
            }
            out.push(Tok::PowLit(if negative { -v } else { v }));
        } else {
            let (tok, width) = match (c, next) {
                (':', Some('=')) => (Tok::Define, 2),
                ('<', Some('=')) => (Tok::Rel(RelOp::Le), 2),
                ('>', Some('=')) => (Tok::Rel(RelOp::Ge), 2),
                ('≔', _) => (Tok::Define, 1),
                ('≡', _) => (Tok::Global, 1),
                ('<', _) => (Tok::Rel(RelOp::Lt), 1),
                ('>', _) => (Tok::Rel(RelOp::Gt), 1),
                ('≤', _) => (Tok::Rel(RelOp::Le), 1),
                ('≥', _) => (Tok::Rel(RelOp::Ge), 1),
                ('≠', _) => (Tok::Rel(RelOp::Ne), 1),
                ('⩵', _) => (Tok::Rel(RelOp::Eq), 1),
                ('=', _) if depth > 0 => (Tok::Rel(RelOp::Eq), 1),
                ('=', _) => (Tok::Eval, 1),
                ('∫', _) => (Tok::Integral, 1),
                ('_', _) => (Tok::Under, 1),
                ('{', _) => (Tok::LBrace, 1),
                ('}', _) => (Tok::RBrace, 1),
                ('⟦', _) => (Tok::LSolve, 1),
                ('⟧', _) => (Tok::RSolve, 1),
                (';', _) => (Tok::Semi, 1),
                ('←', _) => (Tok::Arrow, 1),
                ('+', _) => (Tok::Plus, 1),
                ('-' | '−', _) => (Tok::Minus, 1),
                ('·' | '×' | '*' | '⋅', _) => (Tok::Times, 1),
                ('/' | '÷', _) => (Tok::Slash, 1),
                ('^', _) => (Tok::Caret, 1),
                ('(', _) => (Tok::LParen, 1),
                (')', _) => (Tok::RParen, 1),
                (',', _) => (Tok::Comma, 1),
                ('!', _) => (Tok::Bang, 1),
                ('%', _) => (Tok::Percent, 1),
                ('°', _) => (Tok::Degree, 1),
                ('√', _) => (Tok::Sqrt, 1),
                // `□_□`, `□_y`: a name still to be filled in, with its subscript.
                ('□', Some('_')) => {
                    let n = cs[i + 2..]
                        .iter()
                        .take_while(|c| **c == '□' || c.is_alphanumeric())
                        .count();
                    (Tok::Hole, 2 + n)
                }
                ('□', _) => (Tok::Hole, 1),
                _ => return Err(perr("E-PARSE", format!("unsupported character `{c}`"))),
            };
            match tok {
                Tok::LParen | Tok::LSolve => depth += 1,
                Tok::RParen | Tok::RSolve => depth -= 1,
                _ => {}
            }
            out.push(tok);
            i += width;
        }
    }
    Ok(out)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

const BP_REL: u8 = 10;
const BP_ADD: u8 = 20;
const BP_MUL: u8 = 30;
const BP_IMPLICIT: u8 = 40;
const BP_UNARY: u8 = 45;
const BP_POW: u8 = 60;
const BP_POSTFIX: u8 = 70;

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn starts_operand(t: &Tok) -> bool {
        matches!(
            t,
            Tok::Num(_) | Tok::Ident(_) | Tok::LParen | Tok::Sqrt | Tok::Hole
        )
    }

    fn expr(&mut self, min_bp: u8) -> Result<Expr, ParseError> {
        let mut lhs = self.nud()?;
        while let Some(t) = self.peek().cloned() {
            let b = Box::new;
            lhs = match t {
                Tok::Bang | Tok::Percent | Tok::Degree | Tok::Unit(_) if BP_POSTFIX >= min_bp => {
                    self.pos += 1;
                    match t {
                        Tok::Bang => Expr::Factorial(b(lhs)),
                        Tok::Percent => Expr::Percent(b(lhs)),
                        Tok::Degree => Expr::Degree(b(lhs)),
                        Tok::Unit(u) => Expr::WithUnit(b(lhs), u),
                        _ => unreachable!(),
                    }
                }
                Tok::PowLit(n) if BP_POW + 1 >= min_bp => {
                    self.pos += 1;
                    Expr::PowLit(b(lhs), n)
                }
                Tok::Caret if BP_POW + 1 >= min_bp => {
                    self.pos += 1;
                    Expr::Pow(b(lhs), b(self.expr(BP_POW)?))
                }
                Tok::Plus | Tok::Minus if BP_ADD >= min_bp => {
                    self.pos += 1;
                    let rhs = b(self.expr(BP_ADD + 1)?);
                    if t == Tok::Plus {
                        Expr::Add(b(lhs), rhs)
                    } else {
                        Expr::Sub(b(lhs), rhs)
                    }
                }
                Tok::Times | Tok::Slash if BP_MUL >= min_bp => {
                    self.pos += 1;
                    let rhs = b(self.expr(BP_MUL + 1)?);
                    if t == Tok::Times {
                        Expr::Mul(b(lhs), rhs)
                    } else {
                        Expr::Div(b(lhs), rhs)
                    }
                }
                Tok::Rel(_) if BP_REL >= min_bp => {
                    let mut chain = Vec::new();
                    while let Some(Tok::Rel(op)) = self.peek().cloned() {
                        self.pos += 1;
                        chain.push((op, self.expr(BP_REL + 1)?));
                    }
                    Expr::Compare(b(lhs), chain)
                }
                ref t if Self::starts_operand(t) && BP_IMPLICIT >= min_bp => {
                    Expr::Mul(b(lhs), b(self.expr(BP_IMPLICIT + 1)?))
                }
                _ => break,
            };
        }
        Ok(lhs)
    }

    fn nud(&mut self) -> Result<Expr, ParseError> {
        let Some(t) = self.toks.get(self.pos).cloned() else {
            return Err(if self.pos > 0 {
                perr("E-PARSE-TRAILING-OP", "expression ends with an operator")
            } else {
                perr("E-PARSE", "empty expression")
            });
        };
        self.pos += 1;
        match t {
            Tok::Num(s) => Ok(Expr::Num(s)),
            Tok::Hole => Ok(Expr::Hole),
            Tok::Integral => self.integral(),
            Tok::Sum => self.sum(),
            Tok::Ident(name) if name == "d" && self.derivative_ahead() => {
                let Some(Tok::Ident(dv)) = self.toks.get(self.pos + 1).cloned() else {
                    unreachable!("checked by derivative_ahead")
                };
                self.pos += 2;
                let mut args = self.args()?;
                if args.len() != 1 {
                    return Err(perr("E-PARSE-ARGS", "`d/dx(…)` takes one expression"));
                }
                Ok(Expr::Derivative {
                    var: dv[1..].to_string(),
                    body: Box::new(args.remove(0)),
                })
            }
            Tok::Ident(name)
                if matches!(name.as_str(), "root" | "integral")
                    && self.peek() == Some(&Tok::LParen) =>
            {
                let args = self.args()?;
                bound_call(&name, args)
            }
            Tok::Ident(name) => {
                let call = self.peek() == Some(&Tok::LParen);
                if is_builtin_fn(&name) {
                    let args = if call {
                        self.args()?
                    } else {
                        vec![self.fn_arg()?]
                    };
                    Ok(Expr::Call(name, args))
                } else if call {
                    Ok(Expr::ApplyOrMul(name, self.args()?))
                } else {
                    Ok(Expr::Ident(name))
                }
            }
            Tok::LParen => {
                let e = self.expr(0)?;
                if !self.eat(&Tok::RParen) {
                    return Err(perr("E-PARSE", "expected `)`"));
                }
                Ok(e)
            }
            Tok::Minus => Ok(Expr::Neg(Box::new(self.expr(BP_UNARY)?))),
            Tok::Plus => self.expr(BP_UNARY),
            Tok::Sqrt => Ok(Expr::Sqrt(Box::new(self.expr(BP_POW)?))),
            other => Err(perr("E-PARSE", format!("unexpected {other:?}"))),
        }
    }

    fn args(&mut self) -> Result<Vec<Expr>, ParseError> {
        self.eat(&Tok::LParen);
        let mut args = Vec::new();
        if self.eat(&Tok::RParen) {
            return Ok(args);
        }
        loop {
            args.push(self.expr(0)?);
            if self.eat(&Tok::RParen) {
                return Ok(args);
            }
            if !self.eat(&Tok::Comma) {
                return Err(perr("E-PARSE", "expected `,` or `)` in argument list"));
            }
        }
    }

    /// `d` `/` `dx` `(`: a derivative.
    fn derivative_ahead(&self) -> bool {
        matches!(
            (self.toks.get(self.pos), self.toks.get(self.pos + 1), self.toks.get(self.pos + 2)),
            (Some(Tok::Slash), Some(Tok::Ident(dv)), Some(Tok::LParen))
                if dv.len() > 1 && dv.starts_with('d')
        )
    }

    /// A limit of `∫` or `Σ`: `{expr}` or one operand (`0`, `L`, `2π`'s `2`).
    fn limit(&mut self) -> Result<Expr, ParseError> {
        if self.eat(&Tok::LBrace) {
            let e = self.expr(0)?;
            if !self.eat(&Tok::RBrace) {
                return Err(perr("E-PARSE", "expected `}`"));
            }
            return Ok(e);
        }
        self.expr(BP_POSTFIX)
    }

    /// `∫_lo^hi body dx` (after the `∫`).
    fn integral(&mut self) -> Result<Expr, ParseError> {
        if !self.eat(&Tok::Under) {
            return Err(perr(
                "E-PARSE-UNSUPPORTED",
                "an integral without limits needs the symbolic engine; write ∫_a^b … dx",
            ));
        }
        let lo = self.limit()?;
        if !self.eat(&Tok::Caret) {
            return Err(perr(
                "E-PARSE",
                "expected `^` and the upper limit after `∫_…`",
            ));
        }
        let hi = self.limit()?;
        // The integrand runs up to the differential `dx` at the same nesting level.
        let mut depth = 0i32;
        let mut end = None;
        for (j, t) in self.toks.iter().enumerate().skip(self.pos) {
            match t {
                Tok::LParen | Tok::LBrace => depth += 1,
                Tok::RParen | Tok::RBrace => depth -= 1,
                Tok::Ident(dv)
                    if depth == 0
                        && dv.len() > 1
                        && dv.starts_with('d')
                        && self.toks.get(j + 1) != Some(&Tok::LParen) =>
                {
                    end = Some((j, dv[1..].to_string()));
                    break;
                }
                _ => {}
            }
            if depth < 0 {
                break;
            }
        }
        let Some((j, var)) = end else {
            return Err(perr(
                "E-PARSE",
                "expected the differential (`dx`) after the integrand",
            ));
        };
        let body = parse_expr_tokens(self.toks[self.pos..j].to_vec())?;
        self.pos = j + 1;
        Ok(Expr::Integral {
            var,
            lo: Box::new(lo),
            hi: Box::new(hi),
            body: Box::new(body),
        })
    }

    /// `Σ_{k=lo}^{hi} body` (after the `Σ`).
    fn sum(&mut self) -> Result<Expr, ParseError> {
        let bad = || perr("E-PARSE", "a sum is written Σ_{k=1}^{n} …");
        if !(self.eat(&Tok::Under) && self.eat(&Tok::LBrace)) {
            return Err(bad());
        }
        let Some(Tok::Ident(var)) = self.peek().cloned() else {
            return Err(bad());
        };
        self.pos += 1;
        if !(self.eat(&Tok::Eval) || self.eat(&Tok::Rel(RelOp::Eq))) {
            return Err(bad());
        }
        let lo = self.expr(0)?;
        if !(self.eat(&Tok::RBrace) && self.eat(&Tok::Caret)) {
            return Err(bad());
        }
        let hi = self.limit()?;
        let body = self.expr(BP_ADD + 1)?;
        Ok(Expr::Sum {
            var,
            lo: Box::new(lo),
            hi: Box::new(hi),
            body: Box::new(body),
        })
    }

    /// Argument of a prefix function without parentheses (§5.5 rule 4): the following
    /// implicit-product chain, stopping at another function name.
    fn fn_arg(&mut self) -> Result<Expr, ParseError> {
        let mut arg = self.expr(BP_UNARY)?;
        while let Some(t) = self.peek() {
            let more = matches!(t, Tok::Num(_) | Tok::LParen | Tok::Sqrt | Tok::Hole)
                || matches!(t, Tok::Ident(n) if !is_builtin_fn(n));
            if !more {
                break;
            }
            arg = Expr::Mul(Box::new(arg), Box::new(self.expr(BP_UNARY)?));
        }
        Ok(arg)
    }
}

/// `root(f, x)`, `root(f, x, a, b)`, `integral(f, x, a, b)`: functions with a bound variable.
fn bound_call(name: &str, mut args: Vec<Expr>) -> Result<Expr, ParseError> {
    let var = match args.get(1) {
        Some(Expr::Ident(v)) => v.clone(),
        _ => {
            return Err(perr(
                "E-PARSE-ARGS",
                format!("the second argument of `{name}` is the variable, e.g. {name}(f(x), x, …)"),
            ));
        }
    };
    match (name, args.len()) {
        ("root", 2) => Ok(Expr::Root {
            var,
            body: Box::new(args.remove(0)),
            range: None,
        }),
        ("root", 4) => {
            let hi = args.remove(3);
            let lo = args.remove(2);
            Ok(Expr::Root {
                var,
                body: Box::new(args.remove(0)),
                range: Some((Box::new(lo), Box::new(hi))),
            })
        }
        ("integral", 4) => {
            let hi = args.remove(3);
            let lo = args.remove(2);
            Ok(Expr::Integral {
                var,
                lo: Box::new(lo),
                hi: Box::new(hi),
                body: Box::new(args.remove(0)),
            })
        }
        ("root", _) => Err(perr(
            "E-PARSE-ARGS",
            "root takes (f, x) or (f, x, from, to)",
        )),
        _ => Err(perr("E-PARSE-ARGS", "integral takes (f, x, from, to)")),
    }
}

/// `⟦x ← 1, y; x + y ⩵ 3; x − y ⩵ 1⟧`: unknowns (with optional guesses), then constraints.
fn parse_solve(toks: &[Tok]) -> Result<Region, ParseError> {
    let bad = || perr("E-PARSE", "a solve block is ⟦unknowns; equations⟧");
    let inner = match toks {
        [Tok::LSolve, inner @ .., Tok::RSolve] => inner,
        _ => return Err(bad()),
    };
    let mut parts = inner.split(|t| *t == Tok::Semi);
    let head = parts.next().ok_or_else(bad)?;
    let mut unknowns = Vec::new();
    for item in head.split(|t| *t == Tok::Comma) {
        match item {
            [Tok::Ident(n)] => unknowns.push((n.clone(), None)),
            [Tok::Ident(n), Tok::Arrow, guess @ ..] => {
                unknowns.push((n.clone(), Some(parse_expr_tokens(guess.to_vec())?)));
            }
            _ => {
                return Err(perr(
                    "E-PARSE",
                    "unknowns are names, optionally `x ← guess`",
                ));
            }
        }
    }
    let constraints = parts
        .filter(|p| !p.is_empty())
        .map(|p| parse_expr_tokens(p.to_vec()))
        .collect::<Result<Vec<_>, _>>()?;
    if unknowns.is_empty() || constraints.is_empty() {
        return Err(bad());
    }
    Ok(Region::Solve {
        unknowns,
        constraints,
    })
}

fn parse_expr_tokens(toks: Vec<Tok>) -> Result<Expr, ParseError> {
    if toks.is_empty() {
        return Err(perr("E-PARSE-EMPTY-SLOT", "missing expression"));
    }
    let mut p = Parser { toks, pos: 0 };
    let e = p.expr(0)?;
    match p.peek() {
        None => Ok(e),
        Some(Tok::Eval | Tok::Define | Tok::Global) => Err(perr(
            "E-PARSE-NESTED-ASSIGN",
            "`=`, `:=` and `≡` are only allowed at the top level",
        )),
        Some(t) => Err(perr("E-PARSE", format!("unexpected {t:?}"))),
    }
}

fn parse_lhs(toks: &[Tok]) -> Result<(String, Option<Vec<String>>), ParseError> {
    let bad = || perr("E-PARSE", "left-hand side must be a name or `f(x, …)`");
    match toks {
        [Tok::Ident(n)] => Ok((n.clone(), None)),
        [Tok::Ident(n), Tok::LParen, rest @ .., Tok::RParen] => {
            let mut params = Vec::new();
            for (i, t) in rest.iter().enumerate() {
                match (i % 2, t) {
                    (0, Tok::Ident(p)) => params.push(p.clone()),
                    (1, Tok::Comma) => {}
                    _ => return Err(bad()),
                }
            }
            if params.is_empty() || rest.len() % 2 == 0 {
                return Err(bad());
            }
            Ok((n.clone(), Some(params)))
        }
        _ => Err(bad()),
    }
}

/// Parses one region in linear test notation.
pub fn parse_region(s: &str) -> Result<Region, ParseError> {
    // `= expr` / `≈ expr` / `⇔ a = b`: a step of working that continues the line above.
    let t = s.trim_start();
    if let Some(rest) = t.strip_prefix('⇔') {
        // `=` inside parentheses is an equation.
        let expr = parse_expr_tokens(lex(&format!("({rest})"))?)?;
        return match expr {
            Expr::Compare(_, ref chain) if chain.len() == 1 && chain[0].0 == RelOp::Eq => {
                Ok(Region::Step {
                    expr,
                    mark: StepMark::Equivalent,
                })
            }
            _ => Err(perr(
                "E-PARSE-EQUATION",
                "a step starting with ⇔ is an equation with one `=`, such as `⇔ 2x = 4`",
            )),
        };
    }
    let step = match t.strip_prefix('≈') {
        Some(rest) => Some((rest, StepMark::Approx)),
        None => t
            .strip_prefix('=')
            .filter(|r| !r.starts_with('='))
            .map(|r| (r, StepMark::Equal)),
    };
    if let Some((rest, mark)) = step {
        let expr = parse_expr_tokens(lex(rest)?)?;
        return Ok(Region::Step { expr, mark });
    }
    let toks = lex(s)?;
    if toks.first() == Some(&Tok::LSolve) {
        return parse_solve(&toks);
    }
    if let Some(i) = toks
        .iter()
        .position(|t| matches!(t, Tok::Define | Tok::Global))
    {
        let global = toks[i] == Tok::Global;
        let (name, params) = parse_lhs(&toks[..i])?;
        let mut rhs = toks[i + 1..].to_vec();
        let show = rhs.last() == Some(&Tok::Eval);
        if show {
            rhs.pop();
        }
        let expr = parse_expr_tokens(rhs)?;
        return if global {
            if params.is_some() {
                return Err(perr(
                    "E-PARSE",
                    "global function definitions are not supported",
                ));
            }
            Ok(Region::Global { name, expr, show })
        } else {
            Ok(Region::Define {
                name,
                params,
                expr,
                show,
            })
        };
    }
    let mut toks = toks;
    let eval = toks.last() == Some(&Tok::Eval);
    if eval {
        toks.pop();
    }
    let expr = parse_expr_tokens(toks)?;
    Ok(if eval {
        Region::Evaluate(expr)
    } else {
        Region::Display(expr)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Expr::*;

    fn e(s: &str) -> Expr {
        match parse_region(s).unwrap() {
            Region::Evaluate(e) | Region::Display(e) => e,
            r => panic!("unexpected {r:?}"),
        }
    }

    fn num(s: &str) -> Box<Expr> {
        Box::new(Num(s.into()))
    }

    fn id(s: &str) -> Box<Expr> {
        Box::new(Ident(s.into()))
    }

    #[test]
    fn precedence() {
        assert_eq!(e("−2²"), Neg(Box::new(PowLit(num("2"), 2))));
        assert_eq!(e("2^3^2"), Pow(num("2"), Box::new(Pow(num("3"), num("2")))));
        assert_eq!(e("2x"), Mul(num("2"), id("x")));
        assert_eq!(e("1+2·3"), Add(num("1"), Box::new(Mul(num("2"), num("3")))));
        assert_eq!(
            e("2·20[°C]"),
            Mul(num("2"), Box::new(WithUnit(num("20"), "°C".into())))
        );
    }

    #[test]
    fn prefix_functions() {
        assert_eq!(
            e("sin 2x"),
            Call("sin".into(), vec![Mul(num("2"), id("x"))])
        );
        assert_eq!(
            e("sin x cos x"),
            Mul(
                Box::new(Call("sin".into(), vec![Ident("x".into())])),
                Box::new(Call("cos".into(), vec![Ident("x".into())]))
            )
        );
        assert_eq!(e("sin x²"), Call("sin".into(), vec![PowLit(id("x"), 2)]));
    }

    #[test]
    fn regions() {
        assert!(matches!(
            parse_region("x:=5[m]=").unwrap(),
            Region::Define { show: true, .. }
        ));
        assert!(matches!(
            parse_region("f(x, y):=x+y").unwrap(),
            Region::Define { params: Some(p), .. } if p == ["x", "y"]
        ));
        assert!(matches!(
            parse_region("g_n≡9.80665[m/s²]").unwrap(),
            Region::Global { .. }
        ));
        assert_eq!(
            parse_region("p:=3+").unwrap_err().code,
            "E-PARSE-TRAILING-OP"
        );
        assert_eq!(
            parse_region("a=b=").unwrap_err().code,
            "E-PARSE-NESTED-ASSIGN"
        );
        assert!(matches!(
            parse_region("⟦x ← 1; x²⩵2⟧"),
            Ok(Region::Solve { unknowns, constraints })
                if unknowns.len() == 1 && unknowns[0].1.is_some() && constraints.len() == 1
        ));
        assert!(parse_region("⟦x⟧").is_err(), "a block needs equations");
        assert!(matches!(
            parse_region("= 12.5[kN]/250[mm²]"),
            Ok(Region::Step {
                mark: StepMark::Equal,
                ..
            })
        ));
        assert!(matches!(
            parse_region("≈ 33.3[MPa]"),
            Ok(Region::Step {
                mark: StepMark::Approx,
                ..
            })
        ));
        assert!(matches!(
            parse_region("⇔ 2·x = 4"),
            Ok(Region::Step {
                mark: StepMark::Equivalent,
                ..
            })
        ));
        assert_eq!(parse_region("⇔ 2·x").unwrap_err().code, "E-PARSE-EQUATION");
        // `=` inside parentheses is an equation, at the top level it shows the value.
        assert!(matches!(e("root(x = 2, x)"), Root { range: None, .. }));
        assert!(matches!(
            e("integral(x², x, 0, 1)"),
            Integral { ref var, .. } if var == "x"
        ));
        assert!(matches!(e("∫_0^{2[s]} 3·t dt"), Integral { ref var, .. } if var == "t"));
        assert!(matches!(e("Σ_{k=1}^{10} k²"), Sum { .. }));
        assert!(matches!(e("d/dx(x³)"), Derivative { .. }));
        assert_eq!(
            parse_region("∫ x dx=").unwrap_err().code,
            "E-PARSE-UNSUPPORTED"
        );
    }
}
