//! Engineering reference worksheets (BLUEPRINT §3.2 item 4): worked problems whose answers were
//! computed independently of MathForge. Each sheet is ordinary calculation text; each check names a
//! result and the value and unit it must show.

use std::path::Path;

use lemma_core::{LineKind, Settings, SheetLine, evaluate_sheet};
use serde::Deserialize;

/// The worksheet file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Worksheets {
    /// Suite name.
    pub suite: String,
    /// The worksheets.
    pub sheet: Vec<Sheet>,
}

/// One worked problem.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    /// `ST-01`, …
    pub id: String,
    /// Statics, fluids, …
    pub domain: String,
    /// What the problem is.
    pub title: String,
    /// Where the answer comes from.
    pub reference: String,
    /// The calculation, one statement per line.
    pub text: String,
    /// Settings (`unitSystem`, `mode`, …); SI and Student mode by default.
    #[serde(default)]
    pub settings: Vec<(String, String)>,
    /// What must be shown.
    pub expect: Vec<Expect>,
}

/// One result to check.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    /// The result defined by this name (its last definition).
    pub name: Option<String>,
    /// Or the 1-based line.
    pub line: Option<usize>,
    /// Reference value, in `unit`.
    pub value: f64,
    /// The unit it must be shown in (empty for a plain number).
    pub unit: String,
    /// Relative tolerance (default 1e-3: the 4 significant digits shown).
    pub tol: Option<f64>,
}

impl Worksheets {
    /// Reads a worksheet file.
    pub fn load(path: &Path) -> Result<Worksheets, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// `≈ 8.33×10⁶ mm⁴` → (8.33e6, `mm⁴`).
pub fn parse_display(d: &str) -> Option<(f64, String)> {
    let d = d.trim_start_matches("≈ ").trim();
    let (num, unit) = d.split_once(' ').unwrap_or((d, ""));
    let num = match num.split_once("×10") {
        Some((m, e)) => {
            let exp: String = e
                .chars()
                .map(|c| match c {
                    '⁻' => '-',
                    c => "⁰¹²³⁴⁵⁶⁷⁸⁹"
                        .chars()
                        .position(|s| s == c)
                        .map_or(c, |p| char::from(b'0' + p as u8)),
                })
                .collect();
            format!("{m}e{exp}")
        }
        None => num.to_string(),
    };
    Some((num.replace('−', "-").parse().ok()?, unit.to_string()))
}

/// Runs one sheet; returns the problems found (none: it passes).
pub fn check(sheet: &Sheet) -> Vec<String> {
    let mut pairs = vec![("mode".to_string(), "student".to_string())];
    pairs.extend(sheet.settings.iter().cloned());
    let settings = match Settings::from_pairs(&pairs) {
        Ok(s) => s,
        Err(e) => return vec![e],
    };
    let text = sheet.text.trim_matches('\n');
    let lines: Vec<SheetLine> = evaluate_sheet(text, &settings);
    let sources: Vec<&str> = text.lines().collect();
    let mut problems = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if l.result.diagnostics.iter().any(|c| c.starts_with("E-")) {
            problems.push(format!(
                "line {} `{}`: {}",
                i + 1,
                sources.get(i).unwrap_or(&""),
                l.result.messages.join("; ")
            ));
        }
    }
    for e in &sheet.expect {
        let found = match (&e.name, e.line) {
            (Some(name), _) => lines
                .iter()
                .rposition(|l| l.kind != LineKind::Comment && l.defines.iter().any(|d| d == name)),
            (None, Some(n)) => n.checked_sub(1).filter(|k| *k < lines.len()),
            (None, None) => None,
        };
        let what = e
            .name
            .clone()
            .unwrap_or_else(|| format!("line {}", e.line.unwrap_or(0)));
        let Some(k) = found else {
            problems.push(format!("{what}: not found"));
            continue;
        };
        let Some(display) = &lines[k].result.display else {
            problems.push(format!("{what}: no value shown"));
            continue;
        };
        match parse_display(display) {
            Some((v, unit)) => {
                let tol = e.tol.unwrap_or(1e-3);
                let err = (v - e.value).abs() / e.value.abs().max(f64::MIN_POSITIVE);
                if unit != e.unit {
                    problems.push(format!(
                        "{what}: shown in `{unit}`, expected `{}` ({display})",
                        e.unit
                    ));
                } else if err > tol {
                    problems.push(format!(
                        "{what}: {display}, reference {} {} (off by {err:.1e})",
                        e.value, e.unit
                    ));
                }
            }
            None => problems.push(format!("{what}: cannot read `{display}`")),
        }
    }
    problems
}
