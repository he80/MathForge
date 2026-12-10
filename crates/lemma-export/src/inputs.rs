//! What-if on a saved notebook (BLUEPRINT §1.6 `lemma set`, `lemma sweep`, MCP
//! `set_variable`): change an input's definition and see which results changed.

use lemma_format::Notebook;

use crate::ir::{BoxResult, evaluate};

/// A result that changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Calculation region.
    pub region_id: String,
    /// 1-based line in the region.
    pub line: usize,
    /// The line as written.
    pub source: String,
    /// Shown value before.
    pub before: Option<String>,
    /// Shown value after.
    pub after: Option<String>,
}

/// What [`set_input`] did.
#[derive(Clone, Debug)]
pub struct SetOutcome {
    /// The region whose line was changed.
    pub region_id: String,
    /// 1-based line.
    pub line: usize,
    /// The line before (trimmed).
    pub was: String,
    /// The line after.
    pub now: String,
    /// Every result that changed, in reading order.
    pub changes: Vec<Change>,
    /// Lines with errors afterwards.
    pub errors: usize,
}

/// Whether `line` defines `name` (`name = …`, `name := …`, `name ≔ …`).
fn defines(line: &str, name: &str) -> bool {
    let t = line.trim_start();
    t.strip_prefix(name).is_some_and(|rest| {
        let rest = rest.trim_start();
        (rest.starts_with('=') && !rest.starts_with("=="))
            || rest.starts_with(":=")
            || rest.starts_with('≔')
    })
}

fn errors(boxes: &[BoxResult]) -> usize {
    boxes
        .iter()
        .flat_map(|b| &b.lines)
        .filter(|(_, l)| l.as_ref().is_some_and(|l| l.result.has_error()))
        .count()
}

/// Replaces the first definition of `name` (in reading order) with `name = value`.
pub fn set_input(nb: &mut Notebook, name: &str, value: &str) -> Result<SetOutcome, String> {
    let (name, value) = (name.trim(), value.trim());
    if value.is_empty() || value.contains('\n') {
        return Err("the value is one expression, e.g. `3 m`".into());
    }
    let before = evaluate(nb);
    let mut found = None;
    'outer: for b in &before {
        for (k, (src, _)) in b.lines.iter().enumerate() {
            if defines(src, name) && b.figure {
                return Err(format!(
                    "`{name}` is measured from a figure: change the figure to change it"
                ));
            }
            if defines(src, name) {
                found = Some((b.id.clone(), k, src.clone()));
                break 'outer;
            }
        }
    }
    let Some((region_id, k, old)) = found else {
        return Err(format!(
            "`{name}` is not defined in a calculation of this notebook"
        ));
    };
    let now = format!("{name} = {value}");
    let region = nb
        .pages
        .iter_mut()
        .flat_map(|p| p.regions.iter_mut())
        .find(|r| r.id == region_id)
        .expect("evaluated regions exist");
    let text = region.text.clone().unwrap_or_default();
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let indent: String = lines[k].chars().take_while(|c| c.is_whitespace()).collect();
    lines[k] = format!("{indent}{now}");
    region.text = Some(lines.join("\n"));
    let after = evaluate(nb);
    let display = |b: &BoxResult, k: usize| {
        b.lines
            .get(k)
            .and_then(|(_, l)| l.as_ref())
            .and_then(|l| l.result.display.clone())
    };
    let mut changes = Vec::new();
    for (a, b) in before.iter().zip(&after) {
        for k in 0..b.lines.len() {
            let (was, is) = (display(a, k), display(b, k));
            if was != is {
                changes.push(Change {
                    region_id: b.id.clone(),
                    line: k + 1,
                    source: b.lines[k].0.clone(),
                    before: was,
                    after: is,
                });
            }
        }
    }
    Ok(SetOutcome {
        region_id,
        line: k + 1,
        was: old.trim().to_string(),
        now,
        changes,
        errors: errors(&after),
    })
}

/// The shown value of `name`: its last definition in reading order (`δ = … == mm`), or a line
/// that shows it (`δ ==`).
pub fn value_of(boxes: &[BoxResult], name: &str) -> Option<String> {
    let mut found = None;
    for b in boxes {
        for (src, l) in &b.lines {
            let Some(l) = l else { continue };
            let shows = src.trim_start().strip_prefix(name).is_some_and(|rest| {
                let rest = rest.trim_start();
                rest.starts_with("==") || rest.starts_with(" to ")
            });
            if (l.defines.iter().any(|d| d == name) || shows) && l.result.display.is_some() {
                found = l.result.display.clone();
            }
        }
    }
    found
}
