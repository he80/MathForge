//! Evaluating a saved `.lemma` notebook: calculation (`sheet`) regions in reading order,
//! exactly as the playground evaluates the page on screen.

use lemma_core::{LineKind, SheetLine};
pub use lemma_export::{BoxResult, evaluate};
use serde_json::{Value, json};

fn is_error(l: &SheetLine) -> bool {
    l.result.has_error()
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
        if b.figure {
            out.push_str("  Figure measures\n");
        } else {
            out.push_str(&format!("  Calculation {}\n", b.number));
        }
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
                        let v = if l.result.solved_for.is_some() {
                            format!("⇒ {d}")
                        } else if d.starts_with('≈') {
                            d.clone()
                        } else {
                            format!("= {d}")
                        };
                        match &l.result.secondary {
                            Some(s) => format!("{v} ({s})"),
                            None => v,
                        }
                    });
                    // "Check my work": the verdict on a step of working.
                    let value = value.or_else(|| {
                        l.result.check.as_ref().and_then(|c| match c.follows? {
                            true => Some("✓".to_string()),
                            false => Some(match &c.hint {
                                Some(h) => format!("✗ {h}"),
                                None => "✗ does not follow from the line above".to_string(),
                            }),
                        })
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
            // The working of an equation solved on its line (when `showSteps` is on).
            for s in r.iter().flat_map(|l| &l.result.steps) {
                out.push_str(&format!(
                    "        {}   ({})\n",
                    lemma_core::pretty::plain(&s.pretty),
                    s.why
                ));
            }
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
                "secondary": r.as_ref().and_then(|l| l.result.secondary.clone()),
                "diagnostics": r.as_ref().map(|l| l.result.diagnostics.clone()).unwrap_or_default(),
                "severities": r.as_ref().map(|l| l.result.severities.iter().map(|s| s.as_str()).collect::<Vec<_>>()).unwrap_or_default(),
                "messages": r.as_ref().map(|l| l.result.messages.clone()).unwrap_or_default(),
                "solvedFor": r.as_ref().and_then(|l| l.result.solved_for.clone()),
                "steps": r.as_ref().map(|l| l.result.steps.iter().map(|s| json!({
                    "why": s.why,
                    "math": lemma_core::pretty::plain(&s.pretty),
                })).collect::<Vec<_>>()).unwrap_or_default(),
                "check": r.as_ref().and_then(|l| l.result.check.as_ref()).map(|c| json!({
                    "follows": c.follows,
                    "hint": c.hint,
                })),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}
