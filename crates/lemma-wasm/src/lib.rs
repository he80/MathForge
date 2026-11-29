//! WebAssembly bindings for the Lemma core. The UI loads this in the browser (BLUEPRINT §1.2).
//! Keep this crate to binding code only; logic belongs in `lemma-core`.

use lemma_core::pretty::Pretty;
use lemma_core::units::suggest_units;
use lemma_core::{LineKind, Settings, evaluate_sheet as core_sheet};
use wasm_bindgen::prelude::*;

/// Engine version string, shown in the app's About box.
#[wasm_bindgen]
pub fn engine_version() -> String {
    lemma_core::ENGINE_VERSION.to_string()
}

fn settings(unit_system: &str, mode: &str) -> Settings {
    Settings::from_pairs(&[
        ("unitSystem".to_string(), unit_system.to_string()),
        ("mode".to_string(), mode.to_string()),
    ])
    .unwrap_or_default()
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

fn json_list(out: &mut String, items: &[String]) {
    out.push('[');
    for (i, s) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json_str(out, s);
    }
    out.push(']');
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

/// Evaluates a whole calc sheet (one region per line).
///
/// `unit_system` is `SI`, `SI-mm` or `US`; `mode` is `student` or `engineer`. Returns a JSON
/// array with one object per input line:
/// `{"kind": "define"|"evaluate"|"comment"|"empty"|"error", "display": string|null,
///   "diagnostics": [code…], "messages": [text…], "units": [unit choices for the result],
///   "unitSpans": [[start, end]…]}` (character ranges of units typed without brackets).
#[wasm_bindgen]
pub fn evaluate_sheet(source: &str, unit_system: &str, mode: &str) -> String {
    let lines = core_sheet(source, &settings(unit_system, mode));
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
        };
        out.push_str("{\"kind\":\"");
        out.push_str(kind);
        out.push_str("\",\"display\":");
        match &l.result.display {
            Some(d) => json_str(&mut out, d),
            None => out.push_str("null"),
        }
        out.push_str(",\"diagnostics\":");
        json_list(&mut out, &l.result.diagnostics);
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
        out.push('}');
    }
    out.push(']');
    out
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
