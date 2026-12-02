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
//!
//! In the real editor these decisions are made while typing and recorded explicitly in the math
//! tree (SPEC-001 §1.1); this module is the stand-in until then.

use std::collections::HashSet;

use lemma_units::db;

use crate::RegionResult;
use crate::ast::{Expr, Region};
use crate::eval::{Settings, evaluate_regions_with_units};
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
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() && c != 'π'
}

fn is_ident_char(c: char) -> bool {
    is_ident_start(c) || c.is_ascii_digit() || c == '_' || c == '′' || ('₀'..='₉').contains(&c)
}

fn is_identifier(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next().is_some_and(is_ident_start) && cs.all(is_ident_char) && !is_builtin_fn(s)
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

/// Whether `cand` should be read as a unit: it resolves in the unit database (or is an
/// ambiguous variant like `gal`, so the user gets the helpful error), and none of its symbols
/// is a name defined earlier in the sheet.
fn accept_unit(cand: &str, defined: &HashSet<String>, settings: &Settings) -> bool {
    let symbols_defined = cand
        .split(['/', '·', '*', '^'])
        .map(|p| p.trim_end_matches(|c: char| is_superscript(c) || c.is_ascii_digit() || c == '-'))
        .any(|p| defined.contains(p) || is_builtin_fn(p));
    if cand.is_empty() || symbols_defined {
        return false;
    }
    match db().parse(cand, &settings.units, &mut Vec::new()) {
        Ok(_) => true,
        Err(d) => d.code == "E-UNIT-AMBIG",
    }
}

/// Puts brackets around units that directly follow a number: `9.81 m/s²` → `9.81[m/s²]`.
fn bracket_quantities(body: &str, defined: &HashSet<String>, settings: &Settings) -> String {
    scan_quantities(body, defined, settings).0
}

/// [`bracket_quantities`], also returning the character ranges of `body` read as units.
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
        if j < cs.len() && is_unit_start(cs[j]) {
            let ustart = j;
            while j < cs.len() {
                let u = cs[j];
                let after_caret = j > ustart && cs[j - 1] == '^';
                let ok = is_ident_char(u)
                    || is_superscript(u)
                    || matches!(u, '°' | 'Δ' | '·' | '/' | '^')
                    || (after_caret && u == '-')
                    || (u.is_ascii_digit()
                        && j > ustart
                        && matches!(cs[j - 1], '^' | '-' | '0'..='9'));
                if !ok {
                    break;
                }
                j += 1;
            }
            let mut cand: String = cs[ustart..j].iter().collect();
            while cand.ends_with(['/', '·', '^']) {
                cand.pop();
            }
            if accept_unit(&cand, defined, settings) {
                out.push('[');
                out.push_str(&cand);
                out.push(']');
                i = ustart + cand.chars().count();
                spans.push((ustart, i));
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
    let Prepared {
        mut lines,
        regions,
        units,
        region_line,
        ..
    } = prepare(text, settings);
    for (k, r) in evaluate_regions_with_units(&regions, &units, settings)
        .into_iter()
        .enumerate()
    {
        lines[region_line[k]].result = r;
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

fn prepare(text: &str, settings: &Settings) -> Prepared {
    let mut defined: HashSet<String> = HashSet::new();
    let mut lines: Vec<SheetLine> = Vec::new();
    let mut regions: Vec<String> = Vec::new();
    let mut units: Vec<Option<String>> = Vec::new();
    let mut region_line: Vec<usize> = Vec::new();

    for raw in text.lines() {
        let line = raw.trim();
        let mut entry = SheetLine {
            kind: LineKind::Empty,
            rewritten: line.to_string(),
            result: RegionResult::default(),
            unit_spans: Vec::new(),
            pretty: None,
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
        entry.unit_spans = scan_quantities(raw, &defined, settings).1;
        let (body, mut unit) = split_result_unit(line, settings);
        let body = bracket_quantities(&to_definition(&body), &defined, settings);
        let parsed = parse_region(&body);
        entry.pretty = parsed.as_ref().ok().map(crate::pretty::region);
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
            Ok(Region::Evaluate(_)) => (LineKind::Evaluate, body),
            Ok(Region::Display(_)) => (LineKind::Evaluate, format!("{body}=")),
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
        // `m` is defined as a mass, so `2 m` is 2·m, not two metres.
        let out = shown("m = 3 kg\nw = 2 m\nd = 2 m/s");
        assert_eq!(out[1].as_deref(), Some("6 kg"));
        // A compound containing a defined symbol is not taken as a unit either.
        assert_eq!(run("m = 3 kg\nd = 2 m/s")[1].rewritten, "d := 2 m/s=");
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
        let out = run("g = 9.81 m/s²\nm = 3 kg\nw = 2 m");
        assert_eq!(out[0].unit_spans, vec![(9, 13)]);
        assert_eq!(out[2].unit_spans, Vec::<(usize, usize)>::new()); // `m` is a name here
        let force = lemma_units::Dim::from_ints([1, 1, -2, 0, 0, 0, 0, 0]);
        assert_eq!(run("12 kN ==")[0].result.dim, Some(force));
    }

    #[test]
    fn subscript_digits_in_names() {
        let out = shown("x₁ = 3 m\nx₂ = 4 m\nx₁ + x₂ ==");
        assert_eq!(out[2].as_deref(), Some("7 m"));
    }

    #[test]
    fn ambiguous_units_get_the_helpful_error() {
        let out = run("v = 1 gal");
        assert_eq!(out[0].result.diagnostics, ["E-UNIT-AMBIG"]);
    }
}
