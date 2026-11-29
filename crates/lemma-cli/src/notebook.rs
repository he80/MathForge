//! Evaluating a saved `.lemma` notebook: calculation (`sheet`) regions in reading order,
//! exactly as the playground evaluates the page on screen.

use lemma_core::{LineKind, Settings, SheetLine, evaluate_sheet};
use lemma_format::{Notebook, reading_order};
use serde_json::{Value, json};

/// The results of one calculation box.
pub struct BoxResult {
    /// 1-based page number.
    pub page: usize,
    /// 1-based calculation number on its page, in reading order.
    pub number: usize,
    /// Region ID.
    pub id: String,
    /// Source lines with their results.
    pub lines: Vec<(String, Option<SheetLine>)>,
}

/// Settings from the notebook (unit system and mode), defaulting like the app.
pub fn settings(nb: &Notebook) -> Settings {
    let mut pairs = Vec::new();
    for key in ["unitSystem", "mode"] {
        if let Some(v) = nb.setting(key) {
            pairs.push((key.to_string(), v.to_string()));
        }
    }
    Settings::from_pairs(&pairs).unwrap_or_default()
}

/// Evaluates every calculation box. Pages are read in order and share one scope (SPEC-001 §7.2,
/// `scope: continue`); an `isolated` page starts a fresh scope.
pub fn evaluate(nb: &Notebook) -> Vec<BoxResult> {
    let settings = settings(nb);
    let tolerance = nb.row_tolerance();
    let mut out = Vec::new();
    let mut chunk: Vec<(usize, usize, String, String)> = Vec::new();
    let flush = |chunk: &mut Vec<(usize, usize, String, String)>, out: &mut Vec<BoxResult>| {
        let joined = chunk
            .iter()
            .map(|c| c.3.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let mut results = evaluate_sheet(&joined, &settings).into_iter();
        for (page, number, id, text) in chunk.drain(..) {
            let lines = text
                .split('\n')
                .map(|l| (l.to_string(), results.next()))
                .collect();
            out.push(BoxResult {
                page,
                number,
                id,
                lines,
            });
        }
    };
    for (p, page) in nb.pages_in_order().into_iter().enumerate() {
        if page.scope == "isolated" {
            flush(&mut chunk, &mut out);
        }
        let mut number = 0;
        for r in reading_order(&page.regions, tolerance) {
            if r.kind == "sheet" {
                number += 1;
                chunk.push((
                    p + 1,
                    number,
                    r.id.clone(),
                    r.text.clone().unwrap_or_default(),
                ));
            }
        }
    }
    flush(&mut chunk, &mut out);
    out
}

fn is_error(l: &SheetLine) -> bool {
    l.result.diagnostics.iter().any(|c| c.starts_with("E-"))
}

/// Number of lines with errors.
pub fn error_count(boxes: &[BoxResult]) -> usize {
    boxes
        .iter()
        .flat_map(|b| &b.lines)
        .filter(|(_, r)| r.as_ref().is_some_and(is_error))
        .count()
}

/// Human-readable report. With `errors_only`, only lines that have errors are listed.
pub fn report(boxes: &[BoxResult], errors_only: bool) -> String {
    let mut out = String::new();
    let width = boxes
        .iter()
        .flat_map(|b| &b.lines)
        .map(|(s, _)| s.chars().count())
        .max()
        .unwrap_or(0)
        .min(48);
    let mut last_page = 0;
    for b in boxes {
        let shown: Vec<_> = b
            .lines
            .iter()
            .enumerate()
            .filter(|(_, (src, r))| {
                if errors_only {
                    r.as_ref().is_some_and(is_error)
                } else {
                    !src.trim().is_empty()
                }
            })
            .collect();
        if shown.is_empty() {
            continue;
        }
        if b.page != last_page {
            out.push_str(&format!("Page {}\n", b.page));
            last_page = b.page;
        }
        out.push_str(&format!("  Calculation {}\n", b.number));
        for (i, (src, r)) in shown {
            let src_text = if errors_only {
                format!("line {}: {src}", i + 1)
            } else {
                src.clone()
            };
            let pad = width.saturating_sub(src_text.chars().count()) + 2;
            let result = match r {
                Some(l) if l.kind == LineKind::Comment => String::new(),
                Some(l) => {
                    let value = l.result.display.as_ref().map(|d| {
                        if d.starts_with('≈') {
                            d.clone()
                        } else {
                            format!("= {d}")
                        }
                    });
                    let notes: Vec<String> = l.result.messages.clone();
                    match (value, notes.is_empty()) {
                        (Some(v), true) => v,
                        (Some(v), false) => format!("{v}   [{}]", notes.join("; ")),
                        (None, false) => format!("✕ {}", notes.join("; ")),
                        (None, true) => String::new(),
                    }
                }
                None => String::new(),
            };
            out.push_str(&format!("    {src_text}{}{result}\n", " ".repeat(pad)));
        }
    }
    out
}

/// JSON report for scripts and CI.
pub fn report_json(boxes: &[BoxResult]) -> Value {
    json!({
        "errors": error_count(boxes),
        "calculations": boxes.iter().map(|b| json!({
            "page": b.page,
            "number": b.number,
            "id": b.id,
            "lines": b.lines.iter().map(|(src, r)| json!({
                "source": src,
                "display": r.as_ref().and_then(|l| l.result.display.clone()),
                "diagnostics": r.as_ref().map(|l| l.result.diagnostics.clone()).unwrap_or_default(),
                "messages": r.as_ref().map(|l| l.result.messages.clone()).unwrap_or_default(),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}
