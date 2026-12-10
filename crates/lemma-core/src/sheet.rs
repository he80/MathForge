//! Calc-sheet adapter (playground and `lemma calc`): one line = one region.
//!
//! It applies the editor conveniences of SPEC-001 §5.6 *as text rewrites*, so people can type
//! naturally:
//!
//! * `F = 12.5 kN` → `F := 12.5[kN]` (`=` after a name defines it)
//! * `12.5 kN` → `12.5[kN]` when `kN` is a unit **and not a name defined above**
//! * `σ = [MPa]` or `σ to MPa` → show the result in MPa
//! * `expr ==` shows the result; `expr == kPa` / `expr == [kPa]` shows it in kPa;
//!   `expr == 50 MPa` checks the result (true / false)
//! * definitions and bare expressions show their value
//! * lines starting with `#` or `//` are comments
//! * a line starting with `=` or `≈` is a step of working: it continues the line above and is
//!   checked against it ("check my work", Student mode)
//! * `solve x, y:` followed by indented equations is a solve block (SPEC-001 §8); guesses are
//!   written `x ≈ 1 m`, and one equation can follow the colon: `solve x: x² = 2`
//!
//! In the real editor these decisions are made while typing and recorded explicitly in the math
//! tree (SPEC-001 §1.1); this module is the stand-in until then.

use std::collections::HashSet;

use lemma_units::db;

use crate::RegionResult;
use crate::ast::{Expr, Region};
use crate::eval::{Memo, Settings, evaluate_regions_memo, evaluate_regions_with_units};
use crate::linear::{is_builtin_fn, parse_region};

/// What a sheet line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    /// Blank line.
    Empty,
    /// `#` or `//` comment.
    Comment,
    /// Definition (`x := …`, `f(x) := …`, `x ≡ …`).
    Define,
    /// Evaluation (`expr =`).
    Evaluate,
    /// The line could not be parsed.
    Error,
    /// `solve x, y:` — the header of a solve block; its result lists the solution.
    Solve,
    /// An equation of the solve block above.
    Constraint,
    /// `= …` or `≈ …`: a step of working that continues the line above ("check my work").
    Step,
}

/// One evaluated sheet line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetLine {
    /// Kind of line.
    pub kind: LineKind,
    /// The line after the convenience rewrites (what the engine evaluated).
    pub rewritten: String,
    /// Result and diagnostics.
    pub result: RegionResult,
    /// Character ranges `[start, end)` of the original line that were read as units without
    /// brackets (`9.81 m/s²`), so a UI can color them.
    pub unit_spans: Vec<(usize, usize)>,
    /// Textbook-style display of the line as the engine understood it (None for comments,
    /// blank lines and lines that don't parse).
    pub pretty: Option<crate::pretty::Pretty>,
    /// Names this line defines (a definition, or a solve block's unknowns).
    pub defines: Vec<String>,
    /// Names this line uses (for dependency highlighting and "why this value?").
    pub uses: Vec<String>,
    /// A plain input: a name defined as a typed number (`L = 2.5 m`), for the Inputs panel.
    pub input: bool,
    /// A symbolic line (`expand((x + 1)²) ->`): what to ask a symbolic backend, which the engine
    /// does not have (see [`symbolic_requests`]).
    pub symbolic: Option<SymbolicAsk>,
}

/// The operations a symbolic line can name.
pub const SYMBOLIC_OPS: [&str; 6] = ["simplify", "expand", "factor", "diff", "integrate", "solve"];

/// What a symbolic line asks: `op` of the expression `body` (by `var`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolicAsk {
    /// One of [`SYMBOLIC_OPS`]; a line without one is `simplify`.
    pub op: String,
    /// The expression, as the engine reads it (units bracketed).
    pub body: String,
    /// The variable, if the line names one (`diff(…, x)`).
    pub var: Option<String>,
    /// How many statements of the sheet come before the line (its scope).
    before: usize,
    /// The backend's answer as a display tree, once a front end has one (`result.display` has
    /// its text).
    pub answer: Option<crate::pretty::Pretty>,
}

/// A symbolic line ready for a backend: functions defined above put in, and the dimension of
/// each name that has a value above (names without one are plain numbers).
#[derive(Clone, Debug)]
pub struct SymbolicRequest {
    /// The line's index in the sheet.
    pub line: usize,
    /// One of [`SYMBOLIC_OPS`].
    pub op: String,
    /// The expression, with user functions put in.
    pub expr: Expr,
    /// The variable, if the line names one.
    pub var: Option<String>,
    /// Dimensions of the names defined above.
    pub dims: std::collections::HashMap<String, lemma_units::Dim>,
}

/// The symbolic lines of a sheet, each with its scope's functions put in.
pub fn symbolic_requests(
    text: &str,
    settings: &Settings,
) -> Vec<Result<SymbolicRequest, (usize, String)>> {
    let p = prepare(text, settings);
    let mut out = Vec::new();
    for (i, l) in p.lines.iter().enumerate() {
        let Some(a) = &l.symbolic else { continue };
        if settings.exam {
            out.push(Err((i, "Exam mode: no symbolic results".to_string())));
            continue;
        }
        let scope = crate::eval::scope_after(&p.regions[..a.before], settings);
        let expr = match parse_region(&a.body) {
            Ok(Region::Evaluate(e) | Region::Display(e)) => e,
            _ => {
                out.push(Err((i, "the line could not be read".to_string())));
                continue;
            }
        };
        let (_, inner, _) = symbolic_parts(&expr);
        let Some(expr) = scope.inline(&inner) else {
            out.push(Err((
                i,
                "a function used here can't be put in (it calls itself, or holds a sum or an integral)"
                    .to_string(),
            )));
            continue;
        };
        let dims = expr
            .free_names()
            .into_iter()
            .chain(a.var.clone())
            .filter_map(|n| scope.quantity(&n).map(|q| (n, q.dim)))
            .collect();
        out.push(Ok(SymbolicRequest {
            line: i,
            op: a.op.clone(),
            expr,
            var: a.var.clone(),
            dims,
        }));
    }
    out
}

/// `expand(e)` → (`expand`, e, None); `diff(e, x)` → (`diff`, e, Some(x)); anything else is
/// simplified.
fn symbolic_parts(e: &Expr) -> (String, Expr, Option<String>) {
    if let Expr::ApplyOrMul(name, args) | Expr::Call(name, args) = e
        && SYMBOLIC_OPS.contains(&name.as_str())
    {
        match args.as_slice() {
            [a] => return (name.clone(), a.clone(), None),
            [a, Expr::Ident(v)] => return (name.clone(), a.clone(), Some(v.clone())),
            _ => {}
        }
    }
    ("simplify".into(), e.clone(), None)
}

/// `2.5`, `−3`, `2.5[m]`: a typed value, not a calculation.
fn is_literal(e: &Expr) -> bool {
    match e {
        Expr::Num(_) => true,
        Expr::Neg(a) | Expr::WithUnit(a, _) => is_literal(a),
        _ => false,
    }
}

/// What a parsed line defines and uses, and whether it is a plain input.
fn dependencies(r: &Region) -> (Vec<String>, Vec<String>, bool) {
    match r {
        Region::Define {
            name, params, expr, ..
        } => {
            let params = params.clone().unwrap_or_default();
            let uses = expr
                .free_names()
                .into_iter()
                .filter(|n| !params.contains(n))
                .collect();
            (
                vec![name.clone()],
                uses,
                params.is_empty() && is_literal(expr),
            )
        }
        Region::Global { name, expr, .. } => {
            (vec![name.clone()], expr.free_names(), is_literal(expr))
        }
        Region::Solve {
            unknowns,
            constraints,
        } => {
            let names: Vec<String> = unknowns.iter().map(|u| u.0.clone()).collect();
            let mut uses = Vec::new();
            for e in constraints
                .iter()
                .chain(unknowns.iter().filter_map(|u| u.1.as_ref()))
            {
                for n in e.free_names() {
                    if !names.contains(&n) && !uses.contains(&n) {
                        uses.push(n);
                    }
                }
            }
            (names, uses, false)
        }
        Region::Evaluate(e) | Region::Display(e) | Region::Step { expr: e, .. } => {
            (Vec::new(), e.free_names(), false)
        }
    }
}

fn is_ident_start(c: char) -> bool {
    (c.is_alphabetic() && c != 'π') || c == '∠'
}

fn is_ident_char(c: char) -> bool {
    is_ident_start(c) || c.is_ascii_digit() || c == '_' || c == '′' || ('₀'..='₉').contains(&c)
}

fn is_identifier(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next().is_some_and(is_ident_start) && cs.all(is_ident_char) && !is_builtin_fn(s)
}

/// SMath Studio writes a subscript with a dot: `σ.y` is `σ_y`, `F.max` is `F_max`. A dot
/// inside a name (one that starts with a letter, before a letter or digit) becomes `_`; decimal
/// points (`2.5`, `1.5e3`) stay. One character for one, so positions in the line do not move.
fn dot_subscripts(line: &str) -> String {
    let cs: Vec<char> = line.chars().collect();
    let mut name = false;
    let mut out = String::with_capacity(line.len());
    for (i, &c) in cs.iter().enumerate() {
        if c == '.' && name && cs.get(i + 1).is_some_and(|n| is_ident_char(*n)) {
            out.push('_');
            continue;
        }
        let after_number = i > 0 && (cs[i - 1].is_ascii_digit() || cs[i - 1] == '.');
        name = if name {
            is_ident_char(c)
        } else {
            is_ident_start(c) && !after_number
        };
        out.push(c);
    }
    out
}

/// `name` or `name(a, b)`.
fn is_lhs(s: &str) -> bool {
    match s.split_once('(') {
        None => is_identifier(s),
        Some((name, rest)) => {
            is_identifier(name.trim())
                && rest.ends_with(')')
                && rest[..rest.len() - 1]
                    .split(',')
                    .all(|p| is_identifier(p.trim()))
        }
    }
}

/// The parameters of a function definition line (`f(t, L) = …` → `t`, `L`), which are names in
/// its formula even where they are also units (`2t` is 2·t, not two tonnes).
fn line_params(line: &str) -> Vec<String> {
    let lhs = line
        .split([':', '≔', '≡', '='])
        .next()
        .unwrap_or_default()
        .trim();
    match lhs.split_once('(') {
        Some((_, rest)) if is_lhs(lhs) => rest[..rest.len() - 1]
            .split(',')
            .map(|p| p.trim().to_string())
            .collect(),
        _ => Vec::new(),
    }
}

/// Splits a trailing result unit: `σ == kPa`, `σ == [kPa]`, `σ = [MPa]` or `σ to MPa`.
/// `expr == <quantity>` becomes a check (`expr ⩵ quantity`).
fn split_result_unit(line: &str, settings: &Settings) -> (String, Option<String>) {
    if let Some(i) = line.rfind("==") {
        let (before, after) = (line[..i].trim_end(), line[i + 2..].trim());
        if after.is_empty() {
            return (before.to_string(), None);
        }
        let unit = after
            .strip_prefix('[')
            .and_then(|r| r.strip_suffix(']'))
            .unwrap_or(after)
            .trim();
        // `50 MPa` is a quantity to check against, not a unit (unit expressions may contain
        // numeric factors, so require that a result unit doesn't start with one, except `1/…`).
        let starts_numeric =
            unit.starts_with(|c: char| c.is_ascii_digit() || c == '.') && !unit.starts_with("1/");
        let is_unit = !starts_numeric && db().parse(unit, &settings.units, &mut Vec::new()).is_ok();
        if is_unit {
            return (before.to_string(), Some(unit.to_string()));
        }
        let defines = before.contains(['=', '≔', '≡']);
        if !defines {
            return (format!("{before} ⩵ {after}"), None);
        }
    }
    if line.ends_with(']') {
        if let Some(eq) = line.rfind('=') {
            let (before, rest) = (&line[..eq], line[eq + 1..].trim());
            let inner = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']'));
            if let Some(inner) = inner {
                if !inner.contains(['[', ']']) && !before.ends_with(':') {
                    return (
                        before.trim_end().to_string(),
                        Some(inner.trim().to_string()),
                    );
                }
            }
        }
    }
    if let Some(i) = line.rfind(" to ") {
        let unit = line[i + 4..].trim();
        let known = db().parse(unit, &settings.units, &mut Vec::new()).is_ok();
        if !unit.is_empty() && !unit.contains(['=', ':']) && known {
            return (line[..i].trim_end().to_string(), Some(unit.to_string()));
        }
    }
    (line.to_string(), None)
}

/// `F = 12.5 kN` → `F := 12.5 kN` (SPEC-001 §5.6: `=` after a name defines it).
fn to_definition(body: &str) -> String {
    if body.contains(":=") || body.contains(['≔', '≡']) {
        return body.to_string();
    }
    let Some(eq) = body.find('=') else {
        return body.to_string();
    };
    let (lhs, rhs) = (body[..eq].trim(), body[eq + 1..].trim());
    let after_relation = body[..eq].ends_with(['<', '>', '!']);
    if rhs.is_empty() || after_relation || !is_lhs(lhs) {
        return body.to_string();
    }
    format!("{lhs} := {rhs}")
}

fn is_unit_start(c: char) -> bool {
    is_ident_start(c) || matches!(c, '°' | 'Δ')
}

fn is_superscript(c: char) -> bool {
    "⁰¹²³⁴⁵⁶⁷⁸⁹⁻".contains(c)
}

/// Whether `cand` after a number is read as its unit: it resolves in the unit database (or is an
/// ambiguous variant like `gal`, so the user gets the helpful error), and no name defined earlier
/// in the sheet makes it ambiguous. `spaced`: a space separates it from the number.
/// - A lone symbol with a space is the unit even if a name `m` is defined (`r = 50 m` after
///   `m = 1500 kg`): that is how quantities are written (SI, NIST SP 811 §7.2). Written against
///   the number (`3L`), a defined name is a factor: `3·L`.
/// - In a compound the unit wins (`9.81 m/s²` with a mass `m`), unless its last symbol is a name:
///   `5 m/s²` with a distance `s`, or `30 K/R` with a resistance `R`, could mean either, so it is
///   an explicit error, not a guess. A name multiplied on at the end (`25 m/s·t`) is a factor.
fn accept_unit(cand: &str, defined: &HashSet<String>, settings: &Settings, spaced: bool) -> bool {
    let symbols: Vec<&str> = cand
        .split(['/', '·', '*', '^'])
        .map(|p| p.trim_matches(['(', ')']))
        .map(|p| p.trim_end_matches(|c: char| is_superscript(c) || c.is_ascii_digit() || c == '-'))
        .filter(|p| !p.is_empty())
        .collect();
    let lone = symbols.len() == 1;
    // A defined name is in doubt only where it is also a unit (`R`, rankine); `R_tot` is not.
    let ambiguous = ((!spaced || !lone)
        && symbols
            .last()
            .is_some_and(|p| defined.contains(*p) && is_unit_symbol(p, settings)))
        || symbols.iter().any(|p| is_builtin_fn(p));
    if cand.is_empty() || ambiguous {
        return false;
    }
    match db().parse(cand, &settings.units, &mut Vec::new()) {
        Ok(_) => true,
        Err(d) => d.code == "E-UNIT-AMBIG",
    }
}

/// `sym` on its own is a unit (`R` is rankine, `R_tot` is not).
fn is_unit_symbol(sym: &str, settings: &Settings) -> bool {
    db().parse(sym, &settings.units, &mut Vec::new()).is_ok()
}

/// Puts brackets around units that directly follow a number: `9.81 m/s²` → `9.81[m/s²]`.
fn bracket_quantities(body: &str, defined: &HashSet<String>, settings: &Settings) -> String {
    scan_quantities(body, defined, settings).0
}

/// [`bracket_quantities`], also returning the character ranges of `body` read as units.
///
/// A unit whose last symbol is also a name defined above (`800 N/m` after a mass `m`) has two
/// readings; it is written `800[?N/m]`, which the evaluator reports as `E-UNIT-OR-NAME` (even
/// where every symbol is a defined name and the product would evaluate).
fn scan_quantities(
    body: &str,
    defined: &HashSet<String>,
    settings: &Settings,
) -> (String, Vec<(usize, usize)>) {
    let cs: Vec<char> = body.chars().collect();
    let mut spans = Vec::new();
    let mut out = String::new();
    let mut depth = 0i32;
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        let number_start = depth == 0
            && c.is_ascii_digit()
            && (i == 0 || !(is_ident_char(cs[i - 1]) || cs[i - 1] == '.'));
        if !number_start {
            out.push(c);
            i += 1;
            continue;
        }
        let start = i;
        while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
            i += 1;
        }
        if i < cs.len() && matches!(cs[i], 'e' | 'E') {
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
        out.extend(&cs[start..i]);
        let mut j = i;
        while j < cs.len() && cs[j] == ' ' {
            j += 1;
        }
        let spaced = j > i;
        if j < cs.len() && is_unit_start(cs[j]) {
            let ustart = j;
            while j < cs.len() {
                let u = cs[j];
                // `J/(kg·K)`: a bracketed denominator of unit symbols is part of the unit.
                if u == '(' && j > ustart && cs[j - 1] == '/' {
                    let close = cs[j..].iter().position(|&c| c == ')').map(|k| j + k);
                    let inner_ok = close.is_some_and(|k| {
                        k > j + 1
                            && cs[j + 1..k].iter().all(|&c| {
                                is_ident_char(c)
                                    || is_superscript(c)
                                    || c.is_ascii_digit()
                                    || matches!(c, '°' | '·' | '^' | '-')
                            })
                    });
                    match close {
                        Some(k) if inner_ok => {
                            j = k + 1;
                            continue;
                        }
                        _ => break,
                    }
                }
                let after_caret = j > ustart && cs[j - 1] == '^';
                let ok = is_ident_char(u)
                    || is_superscript(u)
                    || matches!(u, '°' | 'Δ' | '·' | '/' | '^')
                    || (after_caret && u == '-')
                    || (u.is_ascii_digit()
                        && j > ustart
                        && matches!(cs[j - 1], '^' | '-' | '0'..='9'));
                // A number never starts a unit symbol: `100 mm·10 mm`, `50 N·m·0.95` are
                // products with numbers, not the "units" `mm·10` and `N·m·0`.
                let ok = ok
                    && !(u.is_ascii_digit()
                        && j > ustart
                        && matches!(cs[j - 1], '·' | '/' | '*' | '('));
                if !ok {
                    break;
                }
                j += 1;
            }
            let mut cand: String = cs[ustart..j].iter().collect();
            while cand.ends_with(['/', '·', '^']) {
                cand.pop();
            }
            // `25 m/s·t` with `t` defined: the unit is `m/s`, times t. Only a trailing product
            // is dropped; `5 m/s²` with a name `s` stays unread (an explicit error, not a guess).
            let mut doubtful = false;
            while !accept_unit(&cand, defined, settings, spaced) {
                // Only the last symbol after the last bracket is dropped, never part of
                // `/(kg·K)`. A quotient by a name that is not a unit is a division
                // (`25 K/R_tot`, `325 V/sqrt(2)`); by a name that is also a unit (`30 K/R`
                // with a resistance `R`) it stays an explicit error.
                let from = cand.rfind(')').map_or(0, |k| k + 1);
                let Some(k) = cand[from..].rfind(['·', '/']).map(|k| from + k) else {
                    break;
                };
                let last = cand[k..]
                    .trim_start_matches(['·', '/'])
                    .trim_end_matches(|c: char| is_superscript(c) || c.is_ascii_digit());
                if cand[k..].starts_with('/')
                    && defined.contains(last)
                    && is_unit_symbol(last, settings)
                {
                    doubtful = true;
                    break;
                }
                cand.truncate(k);
            }
            if accept_unit(&cand, defined, settings, spaced) {
                out.push('[');
                out.push_str(&cand);
                out.push(']');
                i = ustart + cand.chars().count();
                spans.push((ustart, i));
            } else if doubtful {
                out.push_str("[?");
                out.push_str(&cand);
                out.push(']');
                i = ustart + cand.chars().count();
            }
        }
    }
    (out, spans)
}

/// A sheet turned into regions, before evaluation.
struct Prepared {
    lines: Vec<SheetLine>,
    regions: Vec<String>,
    units: Vec<Option<String>>,
    region_line: Vec<usize>,
    defined: HashSet<String>,
}

/// Evaluates a calc sheet. Returns one entry per input line (blank lines included), so a UI
/// can align results with the text.
pub fn evaluate_sheet(text: &str, settings: &Settings) -> Vec<SheetLine> {
    sheet_lines(text, settings, None)
}

/// [`evaluate_sheet`], reusing the results kept in `memo` by earlier evaluations for lines whose
/// text, result unit and inputs are unchanged (SPEC-001 §7.3). An app keeps one memo per sheet.
pub fn evaluate_sheet_memo(text: &str, settings: &Settings, memo: &mut Memo) -> Vec<SheetLine> {
    sheet_lines(text, settings, Some(memo))
}

fn sheet_lines(text: &str, settings: &Settings, memo: Option<&mut Memo>) -> Vec<SheetLine> {
    let Prepared {
        mut lines,
        regions,
        units,
        region_line,
        ..
    } = prepare(text, settings);
    let results = match memo {
        Some(m) => evaluate_regions_memo(&regions, &units, settings, m),
        None => evaluate_regions_with_units(&regions, &units, settings),
    };
    for (k, r) in results.into_iter().enumerate() {
        let line = &mut lines[region_line[k]];
        // An equation solved on its line reads like a solve block: `x = 2`.
        if r.solved_for.is_some() {
            line.kind = LineKind::Solve;
        }
        line.result = r;
    }
    lines
}

/// The scope after a whole sheet, with the sheet's conveniences (`2 m`, `F = …`) for parsing
/// further expressions in it (plots).
pub struct SheetScope {
    /// Definitions after the sheet.
    pub scope: crate::eval::Scope,
    defined: HashSet<String>,
    settings: Settings,
}

/// See [`SheetScope`].
pub fn sheet_scope(text: &str, settings: &Settings) -> SheetScope {
    let p = prepare(text, settings);
    SheetScope {
        scope: crate::eval::scope_after(&p.regions, settings),
        defined: p.defined,
        settings: settings.clone(),
    }
}

impl SheetScope {
    /// Parses an expression the way a sheet line is read (units after numbers, `pi`, …).
    pub fn parse(&self, text: &str) -> Result<Expr, lemma_units::Diag> {
        let body = bracket_quantities(text.trim(), &self.defined, &self.settings);
        match parse_region(&body) {
            Ok(Region::Evaluate(e) | Region::Display(e)) => Ok(e),
            Ok(_) => Err(lemma_units::Diag::new(
                "E-PLOT-EXPR",
                format!("`{}` is a definition; expected an expression", text.trim()),
            )),
            Err(e) => Err(lemma_units::Diag::new(e.code, e.message)),
        }
    }
}

/// `solve x ≈ 1 m, y:` → the unknowns (with guesses in linear notation) and what follows the
/// colon. `None` if the line is not a solve header.
fn solve_header<'a>(
    line: &'a str,
    defined: &HashSet<String>,
    settings: &Settings,
) -> Option<(Vec<String>, &'a str)> {
    let rest = line.strip_prefix("solve")?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let (head, after) = rest.split_once(':')?;
    let mut unknowns = Vec::new();
    for item in head.split(',') {
        let item = item.trim();
        let split = item
            .split_once('≈')
            .or_else(|| item.split_once('~'))
            .or_else(|| item.split_once('←'));
        let (name, guess) = match split {
            Some((n, g)) => (n.trim(), Some(g.trim())),
            None => (item, None),
        };
        if !is_identifier(name) {
            return None;
        }
        unknowns.push(match guess {
            Some(g) if !g.is_empty() => {
                format!("{name} ← {}", bracket_quantities(g, defined, settings))
            }
            _ => name.to_string(),
        });
    }
    Some((unknowns, after.trim()))
}

/// An equation of a solve block as an expression (`=` inside the parentheses is an equation).
fn constraint_expr(text: &str) -> Result<Expr, crate::linear::ParseError> {
    match parse_region(&format!("({text})"))? {
        Region::Evaluate(e) | Region::Display(e) => Ok(e),
        _ => unreachable!("a parenthesized expression is not a definition"),
    }
}

fn prepare(text: &str, settings: &Settings) -> Prepared {
    let mut defined: HashSet<String> = HashSet::new();
    let mut lines: Vec<SheetLine> = Vec::new();
    let mut regions: Vec<String> = Vec::new();
    let mut units: Vec<Option<String>> = Vec::new();
    let mut region_line: Vec<usize> = Vec::new();

    let dotted: Vec<String> = text
        .lines()
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with('#') || t.starts_with("//") {
                l.to_string()
            } else {
                dot_subscripts(l)
            }
        })
        .collect();
    let raw_lines: Vec<&str> = dotted.iter().map(String::as_str).collect();
    let mut idx = 0;
    while idx < raw_lines.len() {
        let raw = raw_lines[idx];
        idx += 1;
        let line = raw.trim();
        let mut entry = SheetLine {
            kind: LineKind::Empty,
            rewritten: line.to_string(),
            result: RegionResult::default(),
            unit_spans: Vec::new(),
            pretty: None,
            defines: Vec::new(),
            uses: Vec::new(),
            input: false,
            symbolic: None,
        };
        if line.is_empty() {
            lines.push(entry);
            continue;
        }
        if line.starts_with('#') || line.starts_with("//") {
            entry.kind = LineKind::Comment;
            lines.push(entry);
            continue;
        }
        // A function's parameters are names in its own line.
        let params = line_params(line);
        let with_params;
        let known = if params.is_empty() {
            &defined
        } else {
            with_params = defined.iter().cloned().chain(params).collect();
            &with_params
        };
        entry.unit_spans = scan_quantities(raw, known, settings).1;
        if let Some((unknowns, first)) = solve_header(line, &defined, settings) {
            // The block: an equation after the colon, then the indented lines below.
            let mut equations: Vec<(Option<usize>, String)> = Vec::new();
            if !first.is_empty() {
                equations.push((None, first.to_string()));
            }
            let mut members = Vec::new();
            while idx < raw_lines.len()
                && raw_lines[idx].starts_with([' ', '\t'])
                && !raw_lines[idx].trim().is_empty()
            {
                let member = raw_lines[idx].trim();
                idx += 1;
                if member.starts_with('#') || member.starts_with("//") {
                    members.push((member.to_string(), LineKind::Comment));
                    continue;
                }
                equations.push((Some(members.len()), member.to_string()));
                members.push((member.to_string(), LineKind::Constraint));
            }
            let names: Vec<String> = unknowns
                .iter()
                .map(|u| u.split('←').next().unwrap_or(u).trim().to_string())
                .collect();
            let mut scope_names = defined.clone();
            scope_names.extend(names.iter().cloned());
            let bodies: Vec<String> = equations
                .iter()
                .map(|(_, e)| bracket_quantities(e, &scope_names, settings))
                .collect();
            let body = format!("⟦{}; {}⟧", unknowns.join(", "), bodies.join("; "));
            let parsed = parse_region(&body);
            entry.pretty = parsed.as_ref().ok().map(|r| match r {
                Region::Solve { unknowns, .. } => crate::pretty::region(&Region::Solve {
                    unknowns: unknowns.clone(),
                    constraints: Vec::new(),
                }),
                other => crate::pretty::region(other),
            });
            if let Ok(r) = &parsed {
                (entry.defines, entry.uses, entry.input) = dependencies(r);
            }
            entry.kind = LineKind::Solve;
            entry.rewritten = body.clone();
            defined.extend(names);
            region_line.push(lines.len());
            regions.push(body);
            units.push(None);
            lines.push(entry);
            // Each equation line shows itself as math and its own parse error.
            let mut k = usize::from(!first.is_empty());
            for (text, kind) in members {
                let mut m = SheetLine {
                    kind,
                    rewritten: text.clone(),
                    result: RegionResult::default(),
                    unit_spans: Vec::new(),
                    pretty: None,
                    defines: Vec::new(),
                    uses: Vec::new(),
                    input: false,
                    symbolic: None,
                };
                if kind == LineKind::Constraint {
                    match constraint_expr(&bodies[k]) {
                        Ok(e) => m.pretty = Some(crate::pretty::equation(&e)),
                        Err(e) => crate::eval::record(
                            &mut m.result,
                            &lemma_units::Diag::new(e.code, e.message),
                            settings.mode,
                        ),
                    }
                    k += 1;
                }
                lines.push(m);
            }
            continue;
        }
        // A symbolic line: `expand((x + 1)²) ->`, `diff(w(x), x) →` (BLUEPRINT §2.3). The
        // engine shows the formula; a symbolic backend outside it gives the result.
        if let Some(rest) = line.strip_suffix("->").or_else(|| line.strip_suffix('→')) {
            let body = bracket_quantities(rest.trim(), &defined, settings);
            match parse_region(&body) {
                Ok(r @ (Region::Evaluate(_) | Region::Display(_))) => {
                    let (Region::Evaluate(e) | Region::Display(e)) = &r else {
                        unreachable!()
                    };
                    let (op, _, var) = symbolic_parts(e);
                    entry.pretty = Some(crate::pretty::region(&Region::Evaluate(e.clone())));
                    entry.uses = e
                        .free_names()
                        .into_iter()
                        .filter(|n| defined.contains(n))
                        .collect();
                    entry.kind = LineKind::Evaluate;
                    entry.symbolic = Some(SymbolicAsk {
                        op,
                        body,
                        var,
                        before: regions.len(),
                        answer: None,
                    });
                    crate::eval::record(
                        &mut entry.result,
                        &lemma_units::Diag::new(
                            "I-SYMBOLIC",
                            "a symbolic result: the lemma command line, the MCP server and exports show it (they run SymPy)",
                        ),
                        settings.mode,
                    );
                }
                Ok(_) => {
                    entry.kind = LineKind::Error;
                    crate::eval::record(
                        &mut entry.result,
                        &lemma_units::Diag::new(
                            "E-PARSE",
                            "`->` follows a formula, such as expand((x + 1)²) ->",
                        ),
                        settings.mode,
                    );
                }
                Err(e) => {
                    entry.kind = LineKind::Error;
                    crate::eval::record(
                        &mut entry.result,
                        &lemma_units::Diag::new(e.code, e.message),
                        settings.mode,
                    );
                }
            }
            lines.push(entry);
            continue;
        }
        // A step of working: `= 12.5 kN / 250 mm²`, `≈ 33.3 MPa`, `⇔ 2x = 4` (or `<=>`).
        let step = if let Some(rest) = line.strip_prefix('⇔').or_else(|| line.strip_prefix("<=>"))
        {
            Some(("⇔", rest))
        } else {
            match line.strip_prefix('≈') {
                Some(rest) => Some(("≈", rest)),
                None => line
                    .strip_prefix('=')
                    .filter(|r| !r.starts_with('='))
                    .map(|r| ("=", r)),
            }
        };
        if let Some((mark, rest)) = step {
            let body = format!(
                "{mark} {}",
                bracket_quantities(rest.trim(), &defined, settings)
            );
            let parsed = parse_region(&body);
            entry.pretty = parsed.as_ref().ok().map(crate::pretty::region);
            if let Ok(r) = &parsed {
                (entry.defines, entry.uses, entry.input) = dependencies(r);
            }
            entry.kind = if parsed.is_ok() {
                LineKind::Step
            } else {
                LineKind::Error
            };
            entry.rewritten = body.clone();
            region_line.push(lines.len());
            regions.push(body);
            units.push(None);
            lines.push(entry);
            continue;
        }
        let (body, mut unit) = split_result_unit(line, settings);
        let body = bracket_quantities(&to_definition(&body), known, settings);
        // `2x + 3 = 7`: `=` after something that is not a name is an equation.
        let (body, parsed, equation) = match parse_region(&body) {
            Err(e) if e.code == "E-PARSE-NESTED-ASSIGN" => {
                let eq = format!("({body})");
                match parse_region(&eq) {
                    Ok(r @ Region::Display(Expr::Compare(..))) => (eq, Ok(r), true),
                    _ => (body, Err(e), false),
                }
            }
            r => (body, r, false),
        };
        entry.pretty = parsed.as_ref().ok().map(|r| match r {
            Region::Display(e) if equation => crate::pretty::equation(e),
            r => crate::pretty::region(r),
        });
        if let Ok(r) = &parsed {
            (entry.defines, entry.uses, entry.input) = dependencies(r);
        }
        let (kind, body) = match parsed {
            Ok(Region::Define {
                name,
                params,
                show,
                expr,
            }) => {
                defined.insert(name);
                // `A = 250 mm²` shows `250 mm²`, not `0.00025 m²`: a definition that is just a
                // typed quantity is displayed in the unit the user typed.
                if let (None, Expr::WithUnit(inner, u)) = (&unit, &expr) {
                    if matches!(**inner, Expr::Num(_)) {
                        unit = Some(u.clone());
                    }
                }
                let body = if params.is_none() && !show {
                    format!("{body}=")
                } else {
                    body
                };
                (LineKind::Define, body)
            }
            Ok(Region::Global { name, show, .. }) => {
                defined.insert(name);
                (
                    LineKind::Define,
                    if show { body } else { format!("{body}=") },
                )
            }
            Ok(Region::Solve { unknowns, .. }) => {
                defined.extend(unknowns.into_iter().map(|u| u.0));
                (LineKind::Solve, body)
            }
            Ok(Region::Evaluate(_)) => (LineKind::Evaluate, body),
            Ok(Region::Display(_)) => (LineKind::Evaluate, format!("{body}=")),
            Ok(Region::Step { .. }) => (LineKind::Step, body),
            Err(_) => (LineKind::Error, body),
        };
        entry.kind = kind;
        entry.rewritten = body.clone();
        region_line.push(lines.len());
        regions.push(body);
        units.push(unit);
        lines.push(entry);
    }

    Prepared {
        lines,
        regions,
        units,
        region_line,
        defined,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings::from_pairs(&[("mode".into(), "student".into())]).unwrap()
    }

    fn run(text: &str) -> Vec<SheetLine> {
        evaluate_sheet(text, &settings())
    }

    /// A figure's measures come in as lines like these (SPEC-011 §2.2): `m∠ABC` is one name.
    #[test]
    fn figure_measures() {
        let lines = run("AB = 5.25[cm]\nm∠ABC = 37.5°\n∠1 = 30°\nd = 2 AB\nm∠ABC + ∠1 =");
        assert_eq!(lines[1].defines, ["m∠ABC"]);
        assert_eq!(lines[3].result.display.as_deref(), Some("105 mm"));
        assert_eq!(lines[4].uses, ["m∠ABC", "∠1"]);
        assert!(
            lines[4].result.diagnostics.is_empty(),
            "{:?}",
            lines[4].result
        );
    }

    /// `… ->` lines ask a symbolic backend: the engine marks them and gives each request with
    /// the functions above put in and the dimensions of the names.
    #[test]
    fn symbolic_lines() {
        let text = "L = 2 m\nw(x) = x²·(3L − x)\ndiff(w(x), x) ->\nexpand((a + 1)²) →\nsolve(L·s = 4 m², s) ->\n2 + ->";
        let lines = run(text);
        assert_eq!(lines[2].kind, LineKind::Evaluate);
        assert_eq!(lines[2].result.diagnostics, ["I-SYMBOLIC"]);
        assert_eq!(lines[2].result.display, None);
        assert_eq!(lines[2].uses, ["w"]);
        assert_eq!(lines[3].symbolic.as_ref().unwrap().op, "expand");
        assert_eq!(lines[5].kind, LineKind::Error);
        // The lines around are evaluated as usual.
        assert_eq!(lines[0].result.display.as_deref(), Some("2 m"));
        let asks = symbolic_requests(text, &settings());
        assert_eq!(asks.len(), 3);
        let d = asks[0].as_ref().unwrap();
        assert_eq!(
            (d.line, d.op.as_str(), d.var.as_deref()),
            (2, "diff", Some("x"))
        );
        assert_eq!(
            crate::pretty::plain(&crate::pretty::expr(&d.expr, 0)),
            "x² · (3L − x)"
        );
        assert!(d.dims.contains_key("L") && !d.dims.contains_key("x"));
        let s = asks[2].as_ref().unwrap();
        assert!(matches!(s.expr, Expr::Compare(..)));
        assert_eq!(s.var.as_deref(), Some("s"));
        // Exam mode answers none of them.
        let exam = Settings::from_pairs(&[("examMode".into(), "true".into())]).unwrap();
        assert!(symbolic_requests(text, &exam).iter().all(|r| r.is_err()));
    }

    fn shown(text: &str) -> Vec<Option<String>> {
        run(text).into_iter().map(|l| l.result.display).collect()
    }

    #[test]
    fn natural_typing() {
        let out = run("F = 12.5 kN\nA = 250 mm²\nσ = F/A\nσ = [MPa]\nσ to kPa");
        let kinds: Vec<_> = out.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            [
                LineKind::Define,
                LineKind::Define,
                LineKind::Define,
                LineKind::Evaluate,
                LineKind::Evaluate
            ]
        );
        assert_eq!(out[0].rewritten, "F := 12.5[kN]=");
        let d: Vec<_> = out
            .iter()
            .map(|l| l.result.display.clone().unwrap())
            .collect();
        assert_eq!(d, ["12.5 kN", "250 mm²", "50 MPa", "50 MPa", "50000 kPa"]);
    }

    #[test]
    fn defined_names_are_not_units() {
        // `m` is defined as a mass. With a space, `2 m` is still two metres (how quantities are
        // written); against the number, `2m` is 2·m.
        let out = shown("m = 3 kg\nw = 2 m\nw2 = 2m\nd = 2 m/s");
        assert_eq!(out[1].as_deref(), Some("2 m"));
        assert_eq!(out[2].as_deref(), Some("6 kg"));
        // The reference-worksheet case: a radius after a mass.
        let out = shown("m = 1500 kg\nr = 50 m\nv = 20 m/s\nF = m·v²/r ==");
        assert_eq!(out[3].as_deref(), Some("12 kN"));
        assert_eq!(shown("L = 4 m\nA = 3L ==")[1].as_deref(), Some("12 m"));
        // A function's parameters are names in its formula: `2t` is 2·t, `3L` is 3·L.
        let out = shown("f(t) = t² + 2t + 1\nf(3) ==\ng(L) = 3L\ng(2 m) ==");
        assert_eq!(
            (out[1].as_deref(), out[3].as_deref()),
            (Some("16"), Some("6 m"))
        );
        // With a space it is still the unit: two tonnes.
        assert_eq!(shown("h(x) = 2 t\nh(1) ==")[1].as_deref(), Some("2000 kg"));
        // In a compound the unit wins: a mass `m` and `9.81 m/s²` in one sheet.
        assert_eq!(run("m = 3 kg\nd = 2 m/s")[1].rewritten, "d := 2[m/s]=");
        assert_eq!(
            shown("m = 50 kg\ng = 9.81 m/s²\nm·g ==")[2].as_deref(),
            Some("490.5 N")
        );
        // …unless its last symbol is a name that is also a unit: `30 kN/g` with a gravity `g`
        // could be (30 kN)/g or kilonewtons per gram.
        let out = run("g = 9.81 m/s²\nm = 30 kN/g");
        assert_eq!(out[1].result.diagnostics, ["E-UNIT-OR-NAME"]);
        assert!(
            out[1].result.messages[0].contains("30[kN/g]")
                && out[1].result.messages[0].contains("(30 kN)/g"),
            "the message says how to write either reading: {:?}",
            out[1].result.messages
        );
        // Even when every symbol is a defined name, so the product would evaluate: `5 m/s²`
        // after a mass `m` and a distance `s` was silently 5·m/s² in kg/m².
        let out = run("m = 2 kg\ns = 3 m\na = 5 m/s²\nb = 2·a");
        assert_eq!(out[2].result.diagnostics, ["E-UNIT-OR-NAME"]);
        assert_eq!(out[2].result.display, None);
        assert_eq!(out[3].result.diagnostics, ["E-UPSTREAM"]);
        assert_eq!(
            shown("m = 2 kg\nk = 800[N/m]\nsqrt(k/m) == rad/s")[2].as_deref(),
            Some("20 rad/s")
        );
        // A name that is not a unit, or a function, divides (`R` is not a unit; rankine is °R).
        let out = shown(
            "R = 2 m\nq = 30 K/R ==\nR_tot = 0.5[K/W]\nP = 25 K/R_tot ==\nτ = 5 ms\nk = 10 ms/τ ==\nV_r = 325 V/sqrt(2) ==",
        );
        assert_eq!(out[1].as_deref(), Some("15 K/m"));
        assert_eq!(out[3].as_deref(), Some("50 W"));
        assert_eq!(out[5].as_deref(), Some("2"));
        assert_eq!(out[6].as_deref(), Some("229.8 V"));
    }

    #[test]
    fn a_number_after_a_unit_is_a_factor() {
        // Not the "units" `mm·10` or `N·m·0`, which made 50 N·m·0.95 equal to 0.
        let out = shown("A = 100 mm·10 mm ==\nT = 50 N·m·0.95 ==\nx_1 = 3 m\ny = x_1² ==");
        assert_eq!(out[0].as_deref(), Some("0.001 m²"));
        assert_eq!(out[1].as_deref(), Some("47.5 N·m"));
        // A power after a subscript is a power, not part of the name.
        assert_eq!(out[3].as_deref(), Some("9 m²"));
    }

    #[test]
    fn the_micro_sign_is_micro() {
        // U+00B5 (what keyboards type) and U+03BC (Greek) both mean micro.
        let out = shown("C = 47 µF\nC == nF\nC₂ = 47 μF\nC₂ == nF");
        assert_eq!(out[1].as_deref(), Some("47000 nF"));
        assert_eq!(out[3].as_deref(), Some("47000 nF"));
    }

    #[test]
    fn empty_boxes_ask_to_be_filled() {
        let out = run("F = 12 kN
σ = (F)/(□)
(F)/(□)");
        assert_eq!(out[1].kind, LineKind::Define);
        assert_eq!(out[1].result.diagnostics, ["E-PARSE-EMPTY-SLOT"]);
        assert!(out[1].pretty.is_some(), "a line with boxes still renders");
        assert_eq!(out[2].result.diagnostics, ["E-PARSE-EMPTY-SLOT"]);
    }

    #[test]
    fn units_follow_numbers() {
        let out = shown("g = 9.81 m/s²\nT = 20 °C\nT to K\nx = 2e3 mm\nx =");
        assert_eq!(out[0].as_deref(), Some("9.81 m/s²"));
        assert_eq!(out[2].as_deref(), Some("293.15 K"));
        assert_eq!(out[4].as_deref(), Some("2 m"));
    }

    #[test]
    fn comments_blank_lines_and_errors_keep_alignment() {
        let out = run("# heading\n\nx = 5 m + 3 s\ny =\np = 3 +");
        assert_eq!(out.len(), 5);
        assert_eq!(out[0].kind, LineKind::Comment);
        assert_eq!(out[1].kind, LineKind::Empty);
        assert_eq!(out[2].result.diagnostics, ["E-DIM-ADD"]);
        assert_eq!(out[3].result.diagnostics, ["E-UNDEFINED"]);
        assert_eq!(out[4].kind, LineKind::Error);
        assert_eq!(out[4].result.diagnostics, ["E-PARSE-TRAILING-OP"]);
    }

    #[test]
    fn functions_and_relations() {
        let out = run("f(x) = x² + 1\nf(3)\n2 <= 3");
        assert_eq!(out[0].kind, LineKind::Define);
        assert_eq!(out[1].result.display.as_deref(), Some("10"));
        assert_eq!(out[2].result.display.as_deref(), Some("true"));
    }

    #[test]
    fn double_equals_shows_converts_and_checks() {
        let out = shown(
            "3 N / 1 mm² ==\n3 N / 1 mm² == kPa\n3 N / 1 mm² == [MPa]\nF = 12.5 kN\nF / 250 mm² == 50 MPa\nF / 250 mm² == 49 MPa\nσ = F / 250 mm² == kPa",
        );
        assert_eq!(out[0].as_deref(), Some("3 MPa"));
        assert_eq!(out[1].as_deref(), Some("3000 kPa"));
        assert_eq!(out[2].as_deref(), Some("3 MPa"));
        assert_eq!(out[4].as_deref(), Some("true"));
        assert_eq!(out[5].as_deref(), Some("false"));
        assert_eq!(out[6].as_deref(), Some("50000 kPa"));
    }

    #[test]
    fn unit_spans_and_dimensions() {
        let out = run("g = 9.81 m/s²\nm = 3 kg\nw = 2 m\nw = 2m");
        assert_eq!(out[0].unit_spans, vec![(9, 13)]);
        assert_eq!(out[2].unit_spans, vec![(6, 7)]); // spaced: the unit
        assert_eq!(out[3].unit_spans, Vec::<(usize, usize)>::new()); // `m` is a name here
        let force = lemma_units::Dim::from_ints([1, 1, -2, 0, 0, 0, 0, 0]);
        assert_eq!(run("12 kN ==")[0].result.dim, Some(force));
    }

    #[test]
    fn subscript_digits_in_names() {
        let out = shown("x₁ = 3 m\nx₂ = 4 m\nx₁ + x₂ ==");
        assert_eq!(out[2].as_deref(), Some("7 m"));
    }

    const BEAM: &str =
        "L = 2.5 m\nP = 10 kN\nE = 200 GPa\nI = 8.33e6 mm^4\nw(x) = P·x²·(3L − x)/(6·E·I)";

    #[test]
    fn root_finds_where_a_limit_is_reached() {
        // The cantilever question the plot asks: where does w reach L/250?
        let out = run(&format!(
            "{BEAM}\nx_lim = root(w(x) = L/250, x, 0, L)\nx_lim == m"
        ));
        assert_eq!(
            out[6].result.display.as_deref(),
            Some("1.266 m"),
            "{:?}",
            out[5]
        );
        // Near a guess (the value defined above), and with the dimension inferred and a default
        // guess (a warning).
        let out = shown(&format!("{BEAM}\nx = 1 m\nroot(w(x) = L/250, x) == m"));
        assert_eq!(out[6].as_deref(), Some("1.266 m"));
        let out = run(&format!("{BEAM}\nroot(w(x) = L/250, x) == m"));
        assert_eq!(out[5].result.display.as_deref(), Some("1.266 m"));
        assert_eq!(out[5].result.diagnostics, ["W-SOLVE-DEFAULT-GUESS"]);
        // No crossing in the range.
        let out = run(&format!("{BEAM}\nroot(w(x) = 1 m, x, 0, L) =="));
        assert_eq!(out[5].result.diagnostics, ["E-SOLVE-NO-CONVERGE"]);
        // A pole is not a root: tan changes sign at π/2 without being zero.
        let out = run("root(tan(x), x, 1.5, 1.7) ==");
        assert_eq!(out[0].result.diagnostics, ["E-SOLVE-NO-CONVERGE"]);
        // A root that touches zero without crossing.
        assert_eq!(
            shown("x = 0.8\nroot((x − 1)², x) ==")[1].as_deref(),
            Some("1")
        );
    }

    #[test]
    fn solve_blocks() {
        // Two equations, two unknowns; dimensions inferred, guesses from the line above.
        let text = "v = 10 m/s\ns = 25 m\nsolve a, t:\n  v = a·t\n  s = a·t²/2\na ==\nt ==";
        let out = run(text);
        let kinds: Vec<_> = out.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds[2..5],
            [LineKind::Solve, LineKind::Constraint, LineKind::Constraint]
        );
        assert_eq!(
            out[2].result.display.as_deref(),
            Some("a = 2 m/s², t = 5 s")
        );
        assert_eq!(out[2].result.diagnostics, ["W-SOLVE-DEFAULT-GUESS"]);
        assert_eq!(out[5].result.display.as_deref(), Some("2 m/s²"));
        assert!(out[3].pretty.is_some(), "an equation line renders as math");
        // One line, a guess with a unit, and a nonlinear system.
        let out = shown("solve x ≈ 1: x² = 2\nsolve p ≈ 1 m, q ≈ 1 m:\n  p² + q² = 4 m²\n  p = q");
        assert_eq!(out[0].as_deref(), Some("x = 1.414"));
        assert_eq!(out[1].as_deref(), Some("p = 1.414 m, q = 1.414 m"));
        // Mistakes are explained.
        let out = run("solve x, y:\n  x + y = 3");
        assert_eq!(out[0].result.diagnostics, ["E-SOLVE-COUNT"]);
        let out = run("m = 2 kg\nsolve a:\n  a + m = 3 s");
        assert_eq!(out[1].result.diagnostics, ["E-DIM-SOLVE-INCONSISTENT"]);
        let out = run("solve x ≈ 1:\n  x² = −1");
        assert_eq!(out[0].result.diagnostics, ["E-SOLVE-NO-CONVERGE"]);
        let out = run("solve x ≈ 1:\n  x² = (2");
        assert_eq!(out[1].kind, LineKind::Constraint);
        assert!(out[1].result.diagnostics[0].starts_with("E-PARSE"));
        // In Engineer mode a default guess withholds the value (SPEC-001 §7.8)…
        let eng = Settings::from_pairs(&[("mode".into(), "engineer".into())]).unwrap();
        let out = evaluate_sheet("E = 100 J\nm = 2 kg\nsolve v:\n  E = m·v²/2\nv ==", &eng);
        assert_eq!(out[2].result.display, None);
        assert_eq!(out[4].result.diagnostics, ["E-UPSTREAM"]);
        // …unless the equation has one solution, whatever the guess.
        let out = evaluate_sheet("F = 10 N\nm = 2 kg\nsolve a:\n  F = m·a\na ==", &eng);
        assert_eq!(out[4].result.display.as_deref(), Some("5 m/s²"));
    }

    #[test]
    fn integrals_sums_and_derivatives_in_a_sheet() {
        let out = shown(&format!(
            "{BEAM}\nA_w = integral(w(x), x, 0, L) == mm·m\nq = 2 kN/m\nM = ∫_0^L q·x dx == kN·m\nn = 4\nΣ_{{k=1}}^{{n}} k² ==\nx = 2 m\nd/dx(w(x)) =="
        ));
        // ∫₀ᴸ w dx = P·L⁴/(8·E·I) = 29.31 mm·m; ∫₀ᴸ q·x dx = q·L²/2 = 6.25 kN·m.
        assert_eq!(out[5].as_deref(), Some("29.31 mm·m"));
        assert_eq!(out[7].as_deref(), Some("6.25 kN·m"));
        assert_eq!(out[9].as_deref(), Some("30"));
        // w′(x) = P·x·(2L − x)/(2·E·I): a slope, dimensionless.
        let slope = out[11].as_deref().unwrap();
        assert!(slope.starts_with("0.018"), "{slope}");
    }

    #[test]
    fn solve_and_integrate_example() {
        // The playground's "Solve & integrate" example, worked by hand.
        let text = "v₀ = 25 m/s\ns = 40 m\nsolve a, t:\n  v₀ = a·t\n  s = v₀·t − a·t²/2\na == m/s²\n\
                    L = 2.5 m\nP = 10 kN\nEI = 1666 kN·m²\nw(x) = P·x²·(3L − x)/(6·EI)\n\
                    x_lim = root(w(x) = L/250, x, 0, L) == m\n\
                    q(x) = 4 kN/m · (1 − x/L)\nR = ∫_0^L q(x) dx == kN\nM = integral(q(x)·x, x, 0, L) == kN·m\n\
                    x = L\nd/dx(w(x)) ==\nΣ_{k=1}^{10} k² ==";
        let out = shown(text);
        // s = v₀·t/2 → t = 3.2 s, a = v₀/t = 7.8125 m/s² (found numerically: 7.81249999…, so
        // the 4th digit may round either way).
        let a = out[2].as_deref().unwrap();
        assert!(
            a.starts_with("a = 7.81") && a.ends_with(" m/s², t = 3.2 s"),
            "{a}"
        );
        assert!(out[5].as_deref().unwrap().starts_with("7.81"));
        assert_eq!(out[10].as_deref(), Some("1.266 m"));
        // R = q₀·L/2, M = q₀·L²/6.
        assert_eq!(out[12].as_deref(), Some("5 kN"));
        assert_eq!(out[13].as_deref(), Some("4.167 kN·m"));
        // w′(L) = P·L²/(2·EI).
        assert_eq!(out[15].as_deref(), Some("0.01876"));
        assert_eq!(out[16].as_deref(), Some("385"));
    }

    /// A display tree's text, for comparing.
    fn flat(p: &crate::pretty::Pretty) -> String {
        use crate::pretty::Pretty::*;
        match p {
            Text(_, s) => s.clone(),
            Row(v) => v.iter().map(flat).collect::<Vec<_>>().join(" "),
            Frac(a, b) => format!("({})/({})", flat(a), flat(b)),
            Sup(a, b) => format!("{}^{}", flat(a), flat(b)),
            Sub(a, b) => format!("{}_{}", flat(a), flat(b)),
            Sqrt(a) => format!("√({})", flat(a)),
            Paren(a) => format!("({})", flat(a)),
            Abs(a) => format!("|{}|", flat(a)),
        }
    }

    #[test]
    fn substitution_lines_in_student_mode() {
        let working = |text: &str| -> Vec<Option<String>> {
            run(text)
                .iter()
                .map(|l| l.result.working.as_ref().map(flat))
                .collect()
        };
        let w = working("F = 12.5 kN\nA = 250 mm²\nσ = F/A == MPa\nσ ==");
        assert_eq!(w[0], None, "an input has nothing to substitute");
        assert_eq!(w[2].as_deref(), Some("(12.5 kN)/(250 mm²)"));
        assert_eq!(w[3], None, "a lone name is not a formula");
        // Shown values are substituted as shown (the typed unit, powers of ten), and the
        // working must give the shown result.
        let w = working(&format!("{BEAM}\nδ = P·L³/(3·E·I) == mm"));
        let line = w[5].as_deref().unwrap();
        assert!(
            line.contains("10 kN") && line.contains("2.5 m") && line.contains("8.33 × 10^6 mm⁴"),
            "{line}"
        );
        // 1/3 shows as 0.3333, and 3 × 0.3333 is not the 1 shown: no working.
        assert_eq!(working("a = 1/3\nb = 3·a ==")[1], None);
        // Temperatures stay points: 80 °C − 20 °C is 60 K.
        let w = working("T₁ = 20 °C\nT₂ = 80 °C\nΔT = T₂ − T₁ == K");
        assert_eq!(w[2].as_deref(), Some("80 °C − 20 °C"));
        // Functions keep their name, arguments are substituted; bound variables are not.
        let w = working(&format!("{BEAM}\nw(L) == mm\nA = ∫_0^L w(x) dx"));
        assert!(w[5].as_deref().unwrap().starts_with("w ("), "{:?}", w[5]);
        assert_eq!(w[6], None);
        // Engineer mode: off unless asked for.
        let eng = Settings::from_pairs(&[("mode".into(), "engineer".into())]).unwrap();
        assert!(
            evaluate_sheet("F = 12.5 kN\nσ = F/(250 mm²) == MPa", &eng)[1]
                .result
                .working
                .is_none()
        );
        let report = Settings::from_pairs(&[
            ("mode".into(), "engineer".into()),
            ("showWorking".into(), "true".into()),
        ])
        .unwrap();
        assert!(
            evaluate_sheet("F = 12.5 kN\nσ = F/(250 mm²) == MPa", &report)[1]
                .result
                .working
                .is_some()
        );
    }

    #[test]
    fn dual_units_in_engineer_mode() {
        let with = |pairs: &[(&str, &str)], text: &str| {
            let pairs: Vec<(String, String)> = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            evaluate_sheet(text, &Settings::from_pairs(&pairs).unwrap())
                .into_iter()
                .map(|l| (l.result.display, l.result.secondary))
                .collect::<Vec<_>>()
        };
        let lines = "σ = 12.5 kN / 250 mm² ==\nx = 2 ft ==\nn = 3 ==\nT = 20 °C ==";
        let si = with(&[("mode", "engineer")], lines);
        assert_eq!(si[0], (Some("50 MPa".into()), Some("7.252 ksi".into())));
        assert_eq!(
            si[1].1.as_deref(),
            Some("609.6 mm"),
            "typed in US units: the SI reading"
        );
        assert_eq!(si[2].1, None, "a plain number has no second reading");
        assert_eq!(si[3].1.as_deref(), Some("68 °F"));
        let us = with(&[("mode", "engineer"), ("unitSystem", "US")], lines);
        assert_eq!(us[0].1.as_deref(), Some("50 MPa"));
        // Student mode: off unless asked for; Engineer mode: can be turned off.
        assert_eq!(with(&[("mode", "student")], lines)[0].1, None);
        let asked = with(&[("mode", "student"), ("secondaryUnitSystem", "US")], lines);
        assert_eq!(asked[0].1.as_deref(), Some("7.252 ksi"));
        let off = with(
            &[("mode", "engineer"), ("secondaryUnitSystem", "none")],
            lines,
        );
        assert!(off.iter().all(|(_, s)| s.is_none()));
        assert!(Settings::from_pairs(&[("secondaryUnitSystem".into(), "metric".into())]).is_err());
    }

    #[test]
    fn dependencies_and_inputs() {
        let out = run(&format!(
            "{BEAM}\nδ = w(L) == mm\nA = ∫_0^L w(x) dx\nsolve x ≈ 1 m:\n  w(x) = L/250"
        ));
        assert!(out[0].input && out[0].defines == ["L"] && out[0].uses.is_empty());
        assert!(out[3].input, "8.33e6 mm^4 is a typed value");
        assert!(!out[4].input);
        assert_eq!(out[4].defines, ["w"]);
        assert_eq!(
            out[4].uses,
            ["P", "L", "E", "I"],
            "the parameter x is not a use"
        );
        assert_eq!(out[5].uses, ["w", "L"]);
        assert_eq!(out[6].uses, ["L", "w"], "the integration variable is bound");
        assert_eq!(out[7].defines, ["x"]);
        assert_eq!(out[7].uses, ["w", "L"]);
    }

    #[test]
    fn a_unit_followed_by_a_name() {
        // `m/s·t`: the unit stops before the defined name.
        assert_eq!(
            shown("t = 2 s\nd = 25 m/s·t ==")[1].as_deref(),
            Some("50 m")
        );
        // But a name inside a quotient is not guessed around.
        let out = run("s = 40 m\n5 m/s² ==");
        assert_eq!(out[1].result.diagnostics, ["E-UNIT-OR-NAME"]);
    }

    #[test]
    fn a_subscript_of_two_parts() {
        // `T_h_in` (hot inlet) is one name, shown T with the subscript h,in.
        let out = run("T_h_in = 150 °C\nT_c_out = 70 °C\nΔT_1 = T_h_in − T_c_out == K");
        assert_eq!(out[0].defines, ["T_h_in"]);
        assert_eq!(out[2].result.display.as_deref(), Some("80 K"));
        let p = crate::pretty::plain(out[0].pretty.as_ref().unwrap());
        assert!(p.starts_with("T_h,in") || p.starts_with("Th,in"), "{p}");
        // Kinematic viscosity in centistokes.
        assert_eq!(
            shown("ν = 1.002 cP/(998 kg/m³) == cSt")[0].as_deref(),
            Some("≈ 1.004 cSt")
        );
    }

    #[test]
    fn a_dot_writes_a_subscript_as_in_smath() {
        let out = shown(
            "σ.y = 250 MPa
A = 2 cm²
F.max = σ_y·A ==
x = 2.5
y = 1.5e3·F.max ==",
        );
        assert_eq!(out[0].as_deref(), Some("250 MPa"));
        assert_eq!(out[2].as_deref(), Some("50 kN"));
        assert_eq!(out[3].as_deref(), Some("2.5"));
        assert_eq!(out[4].as_deref(), Some("75 MN"));
        assert_eq!(dot_subscripts("v.0 = 3.5 m/s. # ok"), "v_0 = 3.5 m/s. # ok");
        // The subscript templates with empty boxes ask for them to be filled in.
        for (i, l) in run("a = □_□
b = σ_□
c = □_□^(□)")
        .iter()
        .enumerate()
        {
            assert_eq!(l.result.diagnostics, ["E-PARSE-EMPTY-SLOT"], "line {i}");
        }
    }

    #[test]
    fn a_bracketed_unit_denominator() {
        // `J/(kg·K)` is one unit, not J divided by an undefined `kg`.
        let out = shown("R = 287 J/(kg·K)\nT = 300 K\np = 100 kPa\nρ = p/(R·T) ==");
        assert_eq!(out[0].as_deref(), Some("287 J/(kg·K)"));
        assert_eq!(out[3].as_deref(), Some("≈ 1.161 kg/m³"));
    }

    #[test]
    fn ambiguous_units_get_the_helpful_error() {
        let out = run("v = 1 gal");
        assert_eq!(out[0].result.diagnostics, ["E-UNIT-AMBIG"]);
    }

    /// The verdicts of a sheet's step lines: `Some(true)` ✓, `Some(false)` ✗, `None` unchecked.
    fn verdicts(text: &str) -> Vec<(Option<bool>, Option<String>)> {
        evaluate_sheet(text, &settings())
            .into_iter()
            .filter(|l| l.kind == LineKind::Step)
            .map(|l| {
                let c = l.result.check.expect("a step is checked in Student mode");
                (c.follows, c.hint)
            })
            .collect()
    }

    #[test]
    fn check_my_work_with_numbers() {
        let sheet = "F = 12.5 kN
A = 250 mm²
σ = F/A
  = 12.5 kN / 250 mm²
  = 0.05 kN/mm²
  = 50 MPa";
        let lines = evaluate_sheet(sheet, &settings());
        assert_eq!(lines[2].result.display, None, "the answer stays hidden");
        assert!(lines[2].result.diagnostics.is_empty());
        let v = verdicts(sheet);
        assert!(v.iter().all(|(f, _)| *f == Some(true)), "{v:?}");
        // Rounded to the digits written.
        let v = verdicts(
            "x = 100 kN / 3 m²
= 33.3 kPa
≈ 33 kPa
= 30 kPa",
        );
        assert_eq!(v[0].0, Some(true));
        assert_eq!(v[1].0, Some(true));
        assert_eq!(
            v[2].0,
            Some(false),
            "30 has 1 significant digit, too far from 33"
        );
        // Exact numbers stay exact: 251 mm² is not 250 mm².
        assert_eq!(
            verdicts(
                "12.5 kN / 250 mm²
= 12.5 kN / 251 mm²"
            )[0]
            .0,
            Some(false)
        );
    }

    #[test]
    fn check_my_work_hints() {
        let v = verdicts(
            "σ = 12.5 kN / 250 mm²
= 5 MPa
= 5 kN",
        );
        assert_eq!(v[0].0, Some(false));
        assert!(v[0].1.as_deref().unwrap().contains("10⁻¹ times"), "{v:?}");
        assert!(
            v[1].1.as_deref().unwrap().contains("units do not fit"),
            "{v:?}"
        );
        let v = verdicts(
            "a = 3 − 5
= 2",
        );
        assert_eq!(v[0].1.as_deref(), Some("Check the sign."));
        // The hints never contain the answer.
        assert!(
            v.iter()
                .all(|(_, h)| !h.as_deref().unwrap_or("").contains("−2"))
        );
    }

    #[test]
    fn check_my_work_with_algebra() {
        let v = verdicts(
            "(x + 1)²
= x² + 2x + 1
= x² + x + 1
= (a + b)·(a − b)",
        );
        assert_eq!(v[0].0, Some(true));
        assert_eq!(v[1].0, Some(false));
        assert_eq!(v[2].0, Some(false));
        let lines = evaluate_sheet(
            "(x + 1)²
= x² + 2x + 1",
            &settings(),
        );
        assert!(
            lines[0].result.diagnostics.is_empty(),
            "x is a variable here"
        );
        // Where a side cannot be evaluated (√ of a negative), other points are used.
        assert_eq!(
            verdicts(
                "√(x²)
= x"
            )[0]
            .0,
            Some(false)
        );
        assert_eq!(
            verdicts(
                "√(4x)
= 2√x"
            )[0]
            .0,
            Some(true)
        );
        // Steps continue only a calculation.
        let alone = evaluate_sheet(
            "# notes
= 5",
            &settings(),
        );
        assert_eq!(alone[1].result.diagnostics, ["E-STEP-ALONE"]);
    }

    #[test]
    fn engineer_mode_shows_the_value_of_each_step() {
        let s = Settings::from_pairs(&[("mode".into(), "engineer".into())]).unwrap();
        let lines = evaluate_sheet(
            "σ = 12.5 kN / 250 mm²
= 0.05 kN/mm²",
            &s,
        );
        assert_eq!(lines[0].result.display.as_deref(), Some("50 MPa"));
        assert_eq!(lines[1].result.display.as_deref(), Some("50 MPa"));
        assert_eq!(lines[1].result.check, None);
    }

    #[test]
    fn equation_steps() {
        // Adding to and dividing both sides: the same solutions.
        let v = verdicts(
            "2x + 3 = 7
⇔ 2x = 4
⇔ x = 2
⇔ x = 3",
        );
        assert_eq!(v[0].0, Some(true));
        assert_eq!(v[1].0, Some(true));
        assert_eq!(v[2].0, Some(false));
        // The equation line itself is not an error, and shows no result.
        let lines = evaluate_sheet(
            "2x + 3 = 7
<=> 2x = 4",
            &settings(),
        );
        assert!(
            lines[0].result.diagnostics.is_empty(),
            "{:?}",
            lines[0].result
        );
        assert_eq!(lines[0].result.display, None);
        assert_eq!(lines[1].kind, LineKind::Step);
        // Rounded solutions, to the digits written.
        assert_eq!(
            verdicts(
                "3x = 2
⇔ x = 0.667"
            )[0]
            .0,
            Some(true)
        );
        assert_eq!(
            verdicts(
                "3x = 2
⇔ x = 0.6"
            )[0]
            .0,
            Some(false)
        );
        // Dividing by x loses the solution x = 0; squaring adds one.
        let v = verdicts(
            "x² = 3x
⇔ x = 3",
        );
        assert_eq!(v[0].0, Some(false));
        assert!(
            v[0].1.as_deref().unwrap().contains("loses a solution"),
            "{v:?}"
        );
        let v = verdicts(
            "√(x + 2) = x
⇔ x + 2 = x²",
        );
        assert_eq!(v[0].0, Some(false));
        assert!(
            v[0].1.as_deref().unwrap().contains("adds a solution"),
            "{v:?}"
        );
        // Quadratics: factored and solved forms.
        let v = verdicts(
            "x² − 5x + 6 = 0
⇔ (x − 2)·(x − 3) = 0
⇔ x = 2",
        );
        assert_eq!(v[0].0, Some(true));
        assert_eq!(v[1].0, Some(false), "x = 2 loses x = 3");
        // A formula rearranged: `y = …` above is an equation too.
        assert_eq!(
            verdicts(
                "y = 2x + 3
⇔ y − 3 = 2x"
            )[0]
            .0,
            Some(true)
        );
        // Two unknowns and not just a multiple: not checked rather than guessed.
        assert_eq!(
            verdicts(
                "x·y = 6
⇔ x = 6/y"
            )[0]
            .0,
            None
        );
        // An equation step needs an equation above it.
        let alone = evaluate_sheet(
            "a = 3
= 3
⇔ a = 3",
            &settings(),
        );
        assert_eq!(
            alone[2].result.diagnostics,
            ["E-STEP-ALONE"],
            "a value is not an equation"
        );
        let none = evaluate_sheet(
            "# start
⇔ x = 2",
            &settings(),
        );
        assert_eq!(none[1].result.diagnostics, ["E-STEP-ALONE"]);
    }

    #[test]
    fn unit_conversion_chains() {
        let working = |text: &str| -> Vec<Option<String>> {
            run(text)
                .iter()
                .map(|l| l.result.working.as_ref().map(flat))
                .collect()
        };
        // A typed value shown in another unit: one factor per unit that changes.
        let w = working(
            "L = 12 in
L == mm
12 in == mm",
        );
        assert_eq!(w[0], None, "shown as typed: nothing to convert");
        let chain = w[1].as_deref().unwrap();
        assert!(
            chain.contains("12 in") && chain.contains("25.4 mm") && chain.contains("1 in"),
            "{chain}"
        );
        assert_eq!(w[2], w[1]);
        // Compound units, a factor below 1 turned over, prefixes, powers.
        let chain = working(
            "v = 90 km/h
v == m/s",
        )[1]
        .clone()
        .unwrap();
        assert!(
            chain.contains("1000 m") && chain.contains("1 h") && chain.contains("3600 s"),
            "{chain}"
        );
        let chain = working(
            "d = 300 mm
d == ft",
        )[1]
        .clone()
        .unwrap();
        assert!(
            chain.contains("1 ft") && chain.contains("304.8 mm"),
            "{chain}"
        );
        let chain = working(
            "F = 5 kN
F == N",
        )[1]
        .clone()
        .unwrap();
        assert!(
            chain.contains("1000 N") && chain.contains("1 kN"),
            "{chain}"
        );
        let chain = working(
            "A = 250 mm²
A == cm²",
        )[1]
        .clone()
        .unwrap();
        assert!(chain.contains("cm") && chain.contains("10 mm"), "{chain}");
        // No chain where the units do not pair up, or for temperatures with an offset.
        assert_eq!(
            working(
                "E = 5 N·m
E == J"
            )[1],
            None
        );
        assert_eq!(
            working(
                "T = 20 °C
T == °F"
            )[1],
            None
        );
    }

    #[test]
    fn exam_mode_turns_the_helps_off() {
        let exam = |mode: &str, extra: &[(&str, &str)]| {
            let mut pairs = vec![
                ("mode".to_string(), mode.to_string()),
                ("examMode".to_string(), "true".to_string()),
            ];
            pairs.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
            Settings::from_pairs(&pairs).unwrap()
        };
        let sheet = "F = 12.5 kN
A = 250 mm²
σ = F/A == MPa
= 12.5 kN / 250 mm²
L = 12 in
L == mm
2x + 3 = 7
⇔ 2x = 4";
        for s in [
            exam("student", &[]),
            exam("engineer", &[("showWorking", "true")]),
        ] {
            assert!(!s.working && !s.check_work, "the exam setting wins");
            let lines = evaluate_sheet(sheet, &s);
            assert!(
                lines
                    .iter()
                    .all(|l| l.result.working.is_none() && l.result.check.is_none())
            );
            assert_eq!(
                lines[2].result.display, None,
                "the formula a step continues stays hidden"
            );
            assert_eq!(lines[3].result.display, None, "a step shows nothing");
            assert_eq!(
                lines[5].result.display.as_deref(),
                Some("304.8 mm"),
                "plain results stay"
            );
        }
        assert!(Settings::from_pairs(&[("examMode".into(), "maybe".into())]).is_err());
    }

    /// A trace compiled for sampling gives the evaluator's value at every point, bit for bit,
    /// and is undefined where the evaluator gives an error.
    #[test]
    fn compiled_traces_give_the_evaluators_values() {
        let sheet = "P = 10 kN
L = 2.5 m
E = 200 GPa
I = 8.33e6 mm^4
k = 3
θ_0 = 30°
            w(x) = P·x²·(3L − x)/(6·E·I)
M(x) = P·(L − x)
g(t, a) = a·t^k + sqrt(t)
            h(u) = w(u)/L + 1";
        let scope = sheet_scope(sheet, &settings());
        // (expression, variable, its unit, from, to in SI, compiled?)
        let cases: &[(&str, &str, &str, f64, f64, bool)] = &[
            ("w(x)", "x", "1 m", 0.0, 2.5, true),
            ("w(x); M(x)", "x", "1 m", 0.0, 2.5, true),
            ("M(x)·x/(E·I)", "x", "1 m", -1.0, 3.0, true),
            ("h(x)", "x", "1 m", 0.0, 2.5, true),
            ("g(t, 2)", "t", "1", -1.0, 4.0, true),
            ("g(2, t)", "t", "1", -3.0, 3.0, true),
            ("1/(x − 1)", "x", "1", 0.0, 2.0, true),
            ("x^k − 2x^(1/3) + x^1.5", "x", "1", -2.0, 2.0, true),
            ("2^x + e^(−x)·10%", "x", "1", -5.0, 5.0, true),
            ("sin(x) + cos(2x)·tan(x/3)", "x", "1", -6.0, 6.0, true),
            ("sin(θ_0 + x)", "x", "1", -1.0, 1.0, true),
            (
                "ln(x) + log(x) + exp(x/10) + abs(x)",
                "x",
                "1",
                -1.0,
                9.0,
                true,
            ),
            (
                "asin(x) + acos(x) + atan(x) + sinh(x) + cosh(x) + tanh(x)",
                "x",
                "1",
                -2.0,
                2.0,
                true,
            ),
            ("√(x) + sqrt(4 − x²)", "x", "1", -3.0, 3.0, true),
            ("x(1 + x)", "x", "1", -2.0, 2.0, true),
            ("−x³ + 7", "x", "1", -2.0, 2.0, true),
            ("P·L", "x", "1", 0.0, 1.0, true),
            ("x[m]·2", "x", "1 m", 0.0, 1.0, false),
            ("x!", "x", "1", 0.0, 5.0, false),
            ("∫_0^x t² dt", "x", "1", 0.0, 2.0, false),
        ];
        for (text, var, unit, a, b, compiles) in cases {
            for part in text.split(';') {
                let e = scope.parse(part).unwrap();
                let c = scope.scope.compile(&e, var);
                assert_eq!(c.is_some(), *compiles, "{part}: compiled");
                let Some(c) = c else { continue };
                let mut binder = scope.scope.binder(var);
                // The variable's kind: the evaluator's, from the range.
                let like = |x: f64| {
                    let mut q = scope.scope.eval(&scope.parse(unit).unwrap()).unwrap();
                    q.value = lemma_units::Number::Float(x);
                    q
                };
                for i in 0..=400 {
                    let x = a + (b - a) * f64::from(i) / 400.0;
                    let slow = binder
                        .eval(&e, like(x))
                        .ok()
                        .map(|q| q.value.to_f64())
                        .filter(|v| v.is_finite());
                    let fast = c.eval(x).filter(|v| v.is_finite());
                    assert_eq!(
                        fast.map(f64::to_bits),
                        slow.map(f64::to_bits),
                        "{part} at {var} = {x}"
                    );
                }
            }
        }
    }
}
