//! WebAssembly bindings for the MathForge core. The UI loads this in the browser (BLUEPRINT §1.2).
//! Keep this crate to binding code only; logic belongs in `lemma-core`.

use lemma_core::pretty::Pretty;
use lemma_core::units::suggest_units;
use lemma_core::{LineKind, Memo, Settings, evaluate_sheet as core_sheet, evaluate_sheet_memo};
use wasm_bindgen::prelude::*;

/// Engine version string, shown in the app's About box.
#[wasm_bindgen]
pub fn engine_version() -> String {
    lemma_core::ENGINE_VERSION.to_string()
}

/// `unit_system` is `SI`, `SI-mm` or `US`, optionally with the dual-units system after a `+`
/// (`SI+US`, `US+none`); without one, Engineer mode shows the other system.
fn settings(unit_system: &str, mode: &str) -> Settings {
    let (primary, secondary) = unit_system.split_once('+').unwrap_or((unit_system, ""));
    // `student+exam`: exam mode on top of a mode.
    let (mode, exam) = match mode.split_once('+') {
        Some((m, "exam")) => (m, true),
        _ => (mode, false),
    };
    let mut pairs = vec![
        ("unitSystem".to_string(), primary.to_string()),
        ("mode".to_string(), mode.to_string()),
    ];
    if exam {
        pairs.push(("examMode".to_string(), "true".to_string()));
    }
    if unit_system.contains('+') {
        pairs.push(("secondaryUnitSystem".to_string(), secondary.to_string()));
    }
    Settings::from_pairs(&pairs).unwrap_or_default()
}

/// Evaluates one expression in linear notation (e.g. `12.5 kN / 250 mm² to MPa`).
/// Returns the displayed result, or the diagnostics if there is none.
#[wasm_bindgen]
pub fn evaluate(expression: &str, result_unit: Option<String>) -> String {
    let line = match result_unit {
        Some(u) => format!("{expression} to {u}"),
        None => expression.to_string(),
    };
    let lines = core_sheet(&line, &Settings::default());
    let r = &lines[0].result;
    r.display.clone().unwrap_or_else(|| r.messages.join("\n"))
}

/// An expression answer's canonical form (SPEC-011 §8.2): the function `name` defined at the end
/// of `source`, at fixed sample points with its parameters in `units` (comma-separated, empty for
/// a plain number): `{"form": "1|…", "quantity": "a length", "params": ["x"]}`, or
/// `{"error": "…"}`.
#[wasm_bindgen]
pub fn answer_function_probe(source: &str, unit_system: &str, name: &str, units: &str) -> String {
    let units: Vec<String> = units.split(',').map(|u| u.trim().to_string()).collect();
    let mut out = String::from("{");
    match lemma_core::answer::function_probe(
        source,
        &settings(unit_system, "student"),
        name,
        &units,
    ) {
        Ok(p) => {
            json_str(&mut out, "form");
            out.push(':');
            json_str(&mut out, &p.form);
            out.push(',');
            json_str(&mut out, "quantity");
            out.push(':');
            json_str(&mut out, &p.quantity);
            out.push_str(",\"params\":[");
            for (i, x) in p.params.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_str(&mut out, x);
            }
            out.push(']');
        }
        Err(e) => {
            json_str(&mut out, "error");
            out.push(':');
            json_str(&mut out, &e);
        }
    }
    out.push('}');
    out
}

/// An answer box's canonical forms (SPEC-011 §8.4): `name` as defined at the end of `source`,
/// in coherent SI rounded to `sig` significant figures, with its dimension:
/// `{"nearest": "125e2|1,1,-2,0,0,0,0,0", "down": …, "up": …, "quantity": "a force"}`, or
/// `{"error": "…"}`.
#[wasm_bindgen]
pub fn answer_probe(source: &str, unit_system: &str, name: &str, sig: u32) -> String {
    let mut out = String::from("{");
    match lemma_core::answer::probe(source, &settings(unit_system, "student"), name, sig) {
        Ok(p) => {
            for (i, (k, v)) in [
                ("nearest", &p.nearest),
                ("down", &p.down),
                ("up", &p.up),
                ("quantity", &p.quantity),
            ]
            .into_iter()
            .enumerate()
            {
                if i > 0 {
                    out.push(',');
                }
                json_str(&mut out, k);
                out.push(':');
                json_str(&mut out, v);
            }
        }
        Err(e) => {
            json_str(&mut out, "error");
            out.push(':');
            json_str(&mut out, &e);
        }
    }
    out.push('}');
    out
}

fn json_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn json_list(out: &mut String, items: &[impl AsRef<str>]) {
    out.push('[');
    for (i, s) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json_str(out, s.as_ref());
    }
    out.push(']');
}

/// Every diagnostic code with its explanation, for the Help panel:
/// `[{"code": "E-DIM-ADD", "severity": "error", "engineer": "error", "text": "…"}, …]`.
#[wasm_bindgen]
pub fn diagnostic_catalog() -> String {
    use lemma_core::{Mode, diag};
    let mut out = String::from("[");
    for (i, (code, text)) in diag::CATALOG.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"code\":");
        json_str(&mut out, code);
        out.push_str(",\"severity\":");
        json_str(&mut out, diag::severity(code, Mode::Student).as_str());
        out.push_str(",\"engineer\":");
        json_str(&mut out, diag::severity(code, Mode::Engineer).as_str());
        out.push_str(",\"text\":");
        json_str(&mut out, text);
        out.push('}');
    }
    out.push(']');
    out
}

/// Display tree as JSON: `{"k": class, "s": text}`, `{"row": […]}`, `{"frac": [n, d]}`,
/// `{"sup": [base, exp]}`, `{"sub": [base, sub]}`, `{"sqrt": x}`, `{"paren": x}`, `{"abs": x}`.
fn json_pretty(out: &mut String, p: &Pretty) {
    let pair = |out: &mut String, key: &str, a: &Pretty, b: &Pretty| {
        out.push_str(&format!("{{\"{key}\":["));
        json_pretty(out, a);
        out.push(',');
        json_pretty(out, b);
        out.push_str("]}");
    };
    let one = |out: &mut String, key: &str, a: &Pretty| {
        out.push_str(&format!("{{\"{key}\":"));
        json_pretty(out, a);
        out.push('}');
    };
    match p {
        Pretty::Text(kind, s) => {
            out.push_str(&format!("{{\"k\":\"{kind}\",\"s\":"));
            json_str(out, s);
            out.push('}');
        }
        Pretty::Row(items) => {
            out.push_str("{\"row\":[");
            for (i, x) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_pretty(out, x);
            }
            out.push_str("]}");
        }
        Pretty::Frac(a, b) => pair(out, "frac", a, b),
        Pretty::Sup(a, b) => pair(out, "sup", a, b),
        Pretty::Sub(a, b) => pair(out, "sub", a, b),
        Pretty::Sqrt(a) => one(out, "sqrt", a),
        Pretty::Paren(a) => one(out, "paren", a),
        Pretty::Abs(a) => one(out, "abs", a),
    }
}

thread_local! {
    static MEMO: std::cell::RefCell<Memo> = std::cell::RefCell::new(Memo::default());
}

/// Evaluates a whole calc sheet (one region per line).
///
/// `unit_system` is `SI`, `SI-mm` or `US`; `mode` is `student` or `engineer`. Returns a JSON
/// array with one object per input line:
/// `{"kind": "define"|"evaluate"|"comment"|"empty"|"error"|"solve"|"constraint", "display": string|null,
///   "diagnostics": [code…], "messages": [text…], "units": [unit choices for the result],
///   "unitSpans": [[start, end]…], "pretty": tree|null, "defines": [name…], "uses": [name…],
///   "solvedFor": name|null, "steps": [{"why": text, "pretty": tree}…], "input": bool}`
///   (`solvedFor`/`steps`: an equation solved on its line and its verified working; unit spans: character ranges of units typed without brackets; `input`: a
///   name defined as a typed value, for the Inputs panel).
#[wasm_bindgen]
pub fn evaluate_sheet(source: &str, unit_system: &str, mode: &str) -> String {
    evaluate_sheet_with(source, unit_system, mode, "auto")
}

/// [`evaluate_sheet`] with the substitution lines (`"working"` in each result) `on`, `off`, or
/// `auto` (on in Student mode). The app evaluates without them first, so results repaint fast,
/// then once more with them.
#[wasm_bindgen]
pub fn evaluate_sheet_with(source: &str, unit_system: &str, mode: &str, working: &str) -> String {
    let mut settings = settings(unit_system, mode);
    match working {
        "on" => settings.working = true,
        "off" => settings.working = false,
        _ => {}
    }
    // The app evaluates one sheet at a time: lines it did not touch, whose inputs are
    // unchanged, are taken from the memo of the evaluations before (SPEC-001 §7.3).
    let lines = MEMO.with(|m| evaluate_sheet_memo(source, &settings, &mut m.borrow_mut()));
    let mut out = String::from("[");
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let kind = match l.kind {
            LineKind::Empty => "empty",
            LineKind::Comment => "comment",
            LineKind::Define => "define",
            LineKind::Evaluate => "evaluate",
            LineKind::Error => "error",
            LineKind::Solve => "solve",
            LineKind::Constraint => "constraint",
            LineKind::Step => "step",
        };
        out.push_str("{\"kind\":\"");
        out.push_str(kind);
        out.push_str("\",\"display\":");
        match &l.result.display {
            Some(d) => json_str(&mut out, d),
            None => out.push_str("null"),
        }
        out.push_str(",\"secondary\":");
        match &l.result.secondary {
            Some(d) => json_str(&mut out, d),
            None => out.push_str("null"),
        }
        out.push_str(",\"diagnostics\":");
        json_list(&mut out, &l.result.diagnostics);
        out.push_str(",\"severities\":");
        let severities: Vec<&str> = l.result.severities.iter().map(|s| s.as_str()).collect();
        json_list(&mut out, &severities);
        out.push_str(",\"messages\":");
        json_list(&mut out, &l.result.messages);
        out.push_str(",\"units\":");
        let choices: Vec<String> = l
            .result
            .dim
            .as_ref()
            .map(|d| suggest_units(d).iter().map(|s| s.to_string()).collect())
            .unwrap_or_default();
        json_list(&mut out, &choices);
        out.push_str(",\"unitSpans\":[");
        for (k, (s, e)) in l.unit_spans.iter().enumerate() {
            if k > 0 {
                out.push(',');
            }
            out.push_str(&format!("[{s},{e}]"));
        }
        out.push_str("],\"pretty\":");
        match &l.pretty {
            Some(p) => json_pretty(&mut out, p),
            None => out.push_str("null"),
        }
        out.push_str(",\"working\":");
        match &l.result.working {
            Some(p) => json_pretty(&mut out, p),
            None => out.push_str("null"),
        }
        out.push_str(",\"check\":");
        match &l.result.check {
            Some(c) => {
                out.push_str("{\"follows\":");
                out.push_str(match c.follows {
                    Some(true) => "true",
                    Some(false) => "false",
                    None => "null",
                });
                out.push_str(",\"hint\":");
                match &c.hint {
                    Some(h) => json_str(&mut out, h),
                    None => out.push_str("null"),
                }
                out.push('}');
            }
            None => out.push_str("null"),
        }
        out.push_str(",\"solvedFor\":");
        match &l.result.solved_for {
            Some(v) => json_str(&mut out, v),
            None => out.push_str("null"),
        }
        out.push_str(",\"steps\":[");
        for (k, s) in l.result.steps.iter().enumerate() {
            if k > 0 {
                out.push(',');
            }
            out.push_str("{\"why\":");
            json_str(&mut out, &s.why);
            out.push_str(",\"pretty\":");
            json_pretty(&mut out, &s.pretty);
            out.push('}');
        }
        out.push(']');
        out.push_str(",\"defines\":");
        json_list(&mut out, &l.defines);
        out.push_str(",\"uses\":");
        json_list(&mut out, &l.uses);
        out.push_str(if l.input {
            ",\"input\":true}"
        } else {
            ",\"input\":false}"
        });
    }
    out.push(']');
    out
}

fn json_num(out: &mut String, v: f64) {
    if !v.is_finite() {
        out.push_str("null");
        return;
    }
    // 6 significant digits: plenty for drawing, and keeps the JSON small. Written from a whole
    // number and a power of ten, without Rust's float printer, which would add about 20 KB to
    // the engine: `3.14159`, `0.5`, `1200`, and `6.02214e23`-style only far from 1.
    if v == 0.0 {
        out.push('0');
        return;
    }
    let mut e = 5 - v.abs().log10().floor() as i32;
    // 10^e in two steps, so subnormal and huge values do not overflow it.
    let (a, b) = (e / 2, e - e / 2);
    let mut m = (v * 10f64.powi(a) * 10f64.powi(b)).round() as i64;
    if m == 0 {
        out.push('0');
        return;
    }
    while m % 10 == 0 {
        m /= 10;
        e -= 1;
    }
    // The value is m × 10^(−e).
    if m < 0 {
        out.push('-');
    }
    let s = m.unsigned_abs().to_string();
    let n = s.len() as i32;
    if e <= 0 && -e <= 6 {
        out.push_str(&s);
        out.push_str(&"0".repeat((-e) as usize));
    } else if e > 0 && e < n {
        let (int, frac) = s.split_at((n - e) as usize);
        out.push_str(int);
        out.push('.');
        out.push_str(frac);
    } else if e >= n && e - n <= 6 {
        out.push_str("0.");
        out.push_str(&"0".repeat((e - n) as usize));
        out.push_str(&s);
    } else {
        // d.ddddde±x
        out.push_str(&s[..1]);
        if n > 1 {
            out.push('.');
            out.push_str(&s[1..]);
        }
        out.push('e');
        out.push_str(&(n - 1 - e).to_string());
    }
}

/// Fields `i` and `i + 1` of a tab-separated view, if both are given.
fn view_pair(view: &str, i: usize) -> Option<(String, String)> {
    let mut f = view.split('\t').skip(i).map(str::trim);
    match (f.next(), f.next()) {
        (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() => Some((a.into(), b.into())),
        _ => None,
    }
}

/// Computes a plot (BLUEPRINT §2.5) in the scope after `source` (the calculation lines above
/// the plot). `traces` holds one expression per line. Empty units mean automatic.
/// `y2_unit` is for the right axis, which the curves get when they show a second kind of value.
/// `ref_lines` has one `axis<TAB>value<TAB>label` per line (axis `x` or `y`); `markers` one
/// `at<TAB>label` per line. `x_log` / `y_log` make an axis logarithmic. `view` is a zoomed view,
/// `x_from<TAB>x_to<TAB>y_from<TAB>y_to<TAB>y2_from<TAB>y2_to` (values with units, e.g. `0.5[m]`;
/// an empty pair: not zoomed on that axis).
///
/// Returns `{"x": axis, "y": axis, "y2": axis|null, "traces": [{"label", "right",
/// "segments": [[x, y, x, y, …]…]}], "refLines": [{"axis": "x"|"y"|"y2", "value", "label"}], "markers": [{"x", "ys": [y|null…], "label"}],
/// "warnings": [text…]}` with `axis = {"unit", "min", "max", "ticks": […], "log", "minor": […]}`, or
/// `{"error": {"code", "message"}}`.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn plot(
    source: &str,
    unit_system: &str,
    mode: &str,
    traces: &str,
    var: &str,
    from: &str,
    to: &str,
    x_unit: &str,
    y_unit: &str,
    y2_unit: &str,
    ref_lines: &str,
    markers: &str,
    x_log: bool,
    y_log: bool,
    view: &str,
) -> String {
    let field = |line: &str, i: usize| line.split('\t').nth(i).unwrap_or("").to_string();
    let spec = lemma_plot::Spec {
        traces: traces.lines().map(str::to_string).collect(),
        var: var.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        x_unit: Some(x_unit.to_string()).filter(|u| !u.trim().is_empty()),
        y_unit: Some(y_unit.to_string()).filter(|u| !u.trim().is_empty()),
        y2_unit: Some(y2_unit.to_string()).filter(|u| !u.trim().is_empty()),
        ref_lines: ref_lines
            .lines()
            .map(|l| lemma_plot::RefLineSpec {
                axis: if field(l, 0) == "x" { 'x' } else { 'y' },
                value: field(l, 1),
                label: field(l, 2),
            })
            .collect(),
        markers: markers
            .lines()
            .map(|l| lemma_plot::MarkerSpec {
                at: field(l, 0),
                label: field(l, 1),
            })
            .collect(),
        x_log,
        y_log,
        view_x: view_pair(view, 0),
        view_y: view_pair(view, 2),
        view_y2: view_pair(view, 4),
    };
    let mut out = String::new();
    match lemma_plot::plot(source, &settings(unit_system, mode), &spec) {
        Err(e) => {
            out.push_str("{\"error\":{\"code\":");
            json_str(&mut out, e.code);
            out.push_str(",\"message\":");
            json_str(&mut out, &e.message);
            out.push_str("}}");
        }
        Ok(p) => {
            let axis = |out: &mut String, a: &lemma_plot::Axis| {
                out.push_str("{\"unit\":");
                json_str(out, &a.unit);
                out.push_str(",\"min\":");
                json_num(out, a.min);
                out.push_str(",\"max\":");
                json_num(out, a.max);
                out.push_str(",\"ticks\":[");
                for (i, t) in a.ticks.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    json_num(out, *t);
                }
                out.push_str(if a.log {
                    "],\"log\":true,\"minor\":["
                } else {
                    "],\"log\":false,\"minor\":["
                });
                for (i, t) in a.minor.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    json_num(out, *t);
                }
                out.push_str("]}");
            };
            out.push_str("{\"x\":");
            axis(&mut out, &p.x);
            out.push_str(",\"y\":");
            axis(&mut out, &p.y);
            out.push_str(",\"y2\":");
            match &p.y2 {
                Some(y2) => axis(&mut out, y2),
                None => out.push_str("null"),
            }
            out.push_str(",\"traces\":[");
            for (i, t) in p.traces.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str("{\"label\":");
                json_str(&mut out, &t.label);
                out.push_str(if t.right {
                    ",\"right\":true,\"segments\":["
                } else {
                    ",\"right\":false,\"segments\":["
                });
                for (k, seg) in t.segments.iter().enumerate() {
                    if k > 0 {
                        out.push(',');
                    }
                    out.push('[');
                    for (j, [x, y]) in seg.iter().enumerate() {
                        if j > 0 {
                            out.push(',');
                        }
                        json_num(&mut out, *x);
                        out.push(',');
                        json_num(&mut out, *y);
                    }
                    out.push(']');
                }
                out.push_str("]}");
            }
            out.push_str("],\"refLines\":[");
            for (i, r) in p.ref_lines.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(match r.axis {
                    'x' => "{\"axis\":\"x\",\"value\":",
                    'r' => "{\"axis\":\"y2\",\"value\":",
                    _ => "{\"axis\":\"y\",\"value\":",
                });
                json_num(&mut out, r.value);
                out.push_str(",\"label\":");
                json_str(&mut out, &r.label);
                out.push('}');
            }
            out.push_str("],\"markers\":[");
            for (i, m) in p.markers.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str("{\"x\":");
                json_num(&mut out, m.x);
                out.push_str(",\"ys\":[");
                for (k, y) in m.ys.iter().enumerate() {
                    if k > 0 {
                        out.push(',');
                    }
                    match y {
                        Some(y) => json_num(&mut out, *y),
                        None => out.push_str("null"),
                    }
                }
                out.push_str("],\"label\":");
                json_str(&mut out, &m.label);
                out.push('}');
            }
            out.push_str("],\"warnings\":");
            let w: Vec<String> = p.warnings.iter().map(|w| w.message.clone()).collect();
            json_list(&mut out, &w);
            out.push('}');
        }
    }
    out
}

/// Default plot range for the one-parameter function `name` defined in `source`:
/// `{"var", "from", "to"}`, or `null` if `name` is not such a function.
#[wasm_bindgen]
pub fn plot_range(source: &str, unit_system: &str, mode: &str, name: &str) -> String {
    match lemma_plot::default_range(source, &settings(unit_system, mode), name) {
        Some((var, from, to)) => {
            let mut out = String::from("{\"var\":");
            json_str(&mut out, &var);
            out.push_str(",\"from\":");
            json_str(&mut out, &from);
            out.push_str(",\"to\":");
            json_str(&mut out, &to);
            out.push('}');
            out
        }
        None => "null".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_json() {
        let json = evaluate_sheet(
            "F = 12.5 kN\n# note\nF/(250 mm²) to MPa\n5 m + 3 s",
            "SI",
            "student",
        );
        assert!(
            json.starts_with("[{\"kind\":\"define\",\"display\":\"12.5 kN\""),
            "{json}"
        );
        assert!(json.contains("{\"kind\":\"comment\",\"display\":null"));
        assert!(json.contains("\"display\":\"50 MPa\""));
        assert!(json.contains("\"diagnostics\":[\"E-DIM-ADD\"]"));
    }

    #[test]
    fn escapes_json() {
        let mut s = String::new();
        json_str(&mut s, "a\"b\\c\n");
        assert_eq!(s, "\"a\\\"b\\\\c\\n\"");
    }

    #[test]
    fn single_expression() {
        assert_eq!(evaluate("12 psi", Some("kPa".into())), "≈ 82.74 kPa");
    }
}

#[cfg(test)]
mod more_tests {
    use super::*;

    #[test]
    fn units_and_spans_in_json() {
        let json = evaluate_sheet("p = 3 N / 1 mm² ==", "SI", "student");
        assert!(json.contains("\"display\":\"3 MPa\""), "{json}");
        assert!(json.contains("\"units\":[\"Pa\",\"kPa\",\"MPa\""), "{json}");
        assert!(json.contains("\"unitSpans\":[[6,7],[12,15]]"), "{json}");
    }

    #[test]
    fn solved_equation_with_steps_in_json() {
        // Engineer mode too: the app shows the steps on demand.
        let json = evaluate_sheet("2x + 3 = 7", "SI", "engineer");
        assert!(json.contains("\"kind\":\"solve\""), "{json}");
        assert!(json.contains("\"display\":\"x = 2\""), "{json}");
        assert!(json.contains("\"solvedFor\":\"x\""), "{json}");
        assert!(
            json.contains("\"steps\":[{\"why\":\"subtract 3 from both sides\",\"pretty\":"),
            "{json}"
        );
        let plain = evaluate_sheet("F = 2 kN", "SI", "student");
        assert!(plain.contains("\"solvedFor\":null,\"steps\":[]"), "{plain}");
    }
}

#[cfg(test)]
mod pretty_tests {
    use super::*;

    #[test]
    fn pretty_tree_in_json() {
        let json = evaluate_sheet("σ = F / A", "SI", "student");
        assert!(
            json.contains(r#""pretty":{"row":[{"k":"id","s":"σ"},{"k":"eq","s":"="},{"frac":[{"k":"id","s":"F"},{"k":"id","s":"A"}]}]}"#),
            "{json}"
        );
        let comment = evaluate_sheet("# note", "SI", "student");
        assert!(comment.contains(r#""pretty":null"#), "{comment}");
    }
}

#[cfg(test)]
mod plot_tests {
    use super::*;

    #[test]
    fn plot_json() {
        let src = "L = 2 m\nf(x) = x²/L";
        assert_eq!(
            plot_range(src, "SI", "student", "f"),
            r#"{"var":"x","from":"0","to":"L"}"#
        );
        let json = plot(
            src,
            "SI",
            "student",
            "f(x)",
            "x",
            "0",
            "L",
            "",
            "",
            "",
            "y\tL/4\tquarter",
            "L\tend",
            false,
            false,
            "",
        );
        assert!(
            json.starts_with(r#"{"x":{"unit":"m","min":0,"max":2,"#),
            "{json}"
        );
        assert!(json.contains(r#""y":{"unit":"m""#), "{json}");
        assert!(json.contains(r#""log":false,"minor":[]"#), "{json}");
        assert!(json.contains(r#""label":"f(x)""#), "{json}");
        assert!(
            json.contains(r#""refLines":[{"axis":"y","value":0.5,"label":"quarter"}]"#),
            "{json}"
        );
        assert!(
            json.contains(r#""markers":[{"x":2,"ys":[2],"label":"end"}]"#),
            "{json}"
        );
        let bad = plot(
            src, "SI", "student", "f(x)", "x", "0 s", "L", "", "", "", "", "", false, false, "",
        );
        assert!(
            bad.starts_with(r#"{"error":{"code":"E-PLOT-RANGE""#),
            "{bad}"
        );
        let log = plot(
            "", "SI", "student", "x²", "x", "1", "100", "", "", "", "", "", true, true, "",
        );
        assert!(
            log.starts_with(
                r#"{"x":{"unit":"","min":1,"max":100,"ticks":[1,2,5,10,20,50,100],"log":true,"minor":[3,4,"#
            ),
            "{log}"
        );
        assert!(
            log.contains(
                r#""y":{"unit":"","min":1,"max":10000,"ticks":[1,10,100,1000,10000],"log":true"#
            ),
            "{log}"
        );
        let zoomed = plot(
            src,
            "SI",
            "student",
            "f(x)",
            "x",
            "0",
            "L",
            "",
            "",
            "",
            "",
            "",
            false,
            false,
            "0.5[m]\t1[m]\t\t",
        );
        assert!(
            zoomed.starts_with(r#"{"x":{"unit":"m","min":0.5,"max":1,"#),
            "{zoomed}"
        );
        assert_eq!(view_pair("a\tb\t\t", 2), None);
        assert!(json.contains(r#""y2":null"#), "{json}");
        assert!(json.contains(r#""label":"f(x)","right":false"#), "{json}");
        let two = plot(
            "L = 2 m\nM(x) = 3 N·(L − x)",
            "SI",
            "student",
            "x\nM(x)",
            "x",
            "0",
            "L",
            "",
            "",
            "",
            "y\t4 N·m\tlimit",
            "",
            false,
            false,
            "",
        );
        assert!(two.contains(r#""y2":{"unit":"N·m""#), "{two}");
        assert!(two.contains(r#""label":"M(x)","right":true"#), "{two}");
        assert!(
            two.contains(r#""refLines":[{"axis":"y2","value":4,"#),
            "{two}"
        );
        assert_eq!(view_pair("\t\tc\td", 2), Some(("c".into(), "d".into())));
    }
}

#[cfg(test)]
mod json_tests {
    use super::json_num;

    fn num(v: f64) -> String {
        let mut s = String::new();
        json_num(&mut s, v);
        s
    }

    #[test]
    fn numbers_to_six_digits_without_the_float_printer() {
        assert_eq!(num(0.0), "0");
        assert_eq!(num(-0.0), "0");
        assert_eq!(num(f64::NAN), "null");
        assert_eq!(num(f64::INFINITY), "null");
        assert_eq!(num(std::f64::consts::PI), "3.14159");
        assert_eq!(num(0.1), "0.1");
        assert_eq!(num(-2.5), "-2.5");
        assert_eq!(num(1200.0), "1200");
        assert_eq!(num(7.0), "7");
        assert_eq!(num(999_999.7), "1000000");
        assert_eq!(num(6.02214076e23), "6.02214e23");
        assert_eq!(num(1.6e-19), "1.6e-19");
        assert_eq!(num(f64::MAX), "1.79769e308");
        assert_eq!(num(0.000_123_4), "0.0001234");
        assert_eq!(num(-1_234_500.0), "-1234500");
        assert_eq!(num(12_345_670_000.0), "12345700000");
        assert_eq!(num(1.234_567e15), "1.23457e15");
        // Each reads back (as JSON.parse would) within the 6 digits.
        for v in [123.456789, -0.000_987_654_32, 4.2e-7, 3.3e12, 5e-324] {
            let back: f64 = num(v).parse().unwrap();
            assert!((back - v).abs() <= 5e-6 * v.abs(), "{v} → {}", num(v));
        }
    }
}
