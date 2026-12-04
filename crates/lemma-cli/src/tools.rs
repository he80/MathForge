//! `lemma set`, `lemma sweep`, `lemma convert` and `lemma diff` (BLUEPRINT §1.6).

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use lemma_export::inputs::{set_input, value_of};
use lemma_export::{BoxResult, evaluate};
use lemma_format::Notebook;

/// Whether a path is the text form (`.lemma.md` or `.md`).
pub fn is_text(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("md")
}

/// Reads a notebook in either form.
pub fn read(path: &Path) -> Result<Notebook, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if is_text(path) {
        let text =
            String::from_utf8(bytes).map_err(|_| format!("{}: not UTF-8 text", path.display()))?;
        lemma_text::from_text(&text).map_err(|e| format!("{}: {e}", path.display()))
    } else {
        lemma_format::read(&bytes).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Writes a notebook in the form its extension names.
pub fn write(path: &Path, nb: &Notebook) -> Result<(), String> {
    let bytes = if is_text(path) {
        lemma_text::to_text(nb).into_bytes()
    } else {
        lemma_format::write(nb).map_err(|e| e.to_string())?
    };
    std::fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// A changed line: its text, the value before and the value after.
type Changed = (String, Option<String>, Option<String>);

/// Definitions (`name → source`) and shown results (`name or line → value`).
type Summary = (BTreeMap<String, String>, Vec<(String, Option<String>)>);

fn fail(message: impl std::fmt::Display) -> ExitCode {
    eprintln!("{message}");
    ExitCode::from(2)
}

/// `lemma set file NAME=VALUE… [--eval] [-o out]`: changes inputs, saves, lists what changed.
pub fn set(path: &Path, assignments: &[String], show_all: bool, output: Option<&Path>) -> ExitCode {
    let mut nb = match read(path) {
        Ok(nb) => nb,
        Err(e) => return fail(e),
    };
    let mut changed: BTreeMap<(String, usize), Changed> = BTreeMap::new();
    let mut errors = 0;
    for a in assignments {
        let Some((name, value)) = a.split_once('=') else {
            return fail(format!(
                "lemma set: `{a}` is not NAME=VALUE (e.g. L=\"3 m\")"
            ));
        };
        let value = value.trim().trim_matches('"').trim_matches('\'');
        match set_input(&mut nb, name, value) {
            Ok(out) => {
                println!("{}  →  {}", out.was, out.now);
                for c in out.changes {
                    let entry = changed.entry((c.region_id.clone(), c.line)).or_insert((
                        c.source.clone(),
                        c.before.clone(),
                        None,
                    ));
                    entry.0 = c.source;
                    entry.2 = c.after;
                }
                errors = out.errors;
            }
            Err(e) => return fail(format!("lemma set: {e}")),
        }
    }
    let out = output.unwrap_or(path);
    if let Err(e) = write(out, &nb) {
        return fail(e);
    }
    let results: Vec<_> = changed.values().filter(|(_, b, a)| b != a).collect();
    if !results.is_empty() {
        println!("{} result(s) changed:", results.len());
        let width = results
            .iter()
            .map(|(s, ..)| s.trim().chars().count())
            .max()
            .unwrap_or(0)
            .min(48);
        for (src, before, after) in results {
            let src = src.trim();
            let pad = width.saturating_sub(src.chars().count()) + 2;
            println!(
                "  {src}{}{}  →  {}",
                " ".repeat(pad),
                before.as_deref().unwrap_or("—"),
                after.as_deref().unwrap_or("—")
            );
        }
    }
    if show_all {
        print!("{}", crate::notebook::report(&evaluate(&nb), false));
    }
    println!("wrote {}", out.display());
    if errors > 0 {
        eprintln!("note: {errors} line(s) have errors");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

/// `2.5 m` → (2.5, "m"); `3` → (3, ""): the longest leading number, and the rest as the unit.
fn number_and_unit(s: &str) -> Option<(f64, String)> {
    let s = s.trim().replace('−', "-");
    if !s.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') {
        return None;
    }
    let (end, v) = s
        .char_indices()
        .map(|(i, c)| i + c.len_utf8())
        .rev()
        .find_map(|end| s[..end].parse::<f64>().ok().map(|v| (end, v)))?;
    let unit = s[end..]
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    Some((v, unit.to_string()))
}

/// A shown value split into its number and unit, the number as plain decimal text
/// (`≈ 8.33×10⁶ mm⁴` → `8.33e6`, `mm⁴`).
fn split_display(d: &str) -> (String, String) {
    let d = d.trim_start_matches("≈ ").trim();
    let (num, unit) = d.split_once(' ').unwrap_or((d, ""));
    let num = match num.split_once("×10") {
        Some((m, e)) => {
            let sup = "⁰¹²³⁴⁵⁶⁷⁸⁹";
            let exp: String = e
                .chars()
                .map(|c| match c {
                    '⁻' => '-',
                    c => sup
                        .chars()
                        .position(|s| s == c)
                        .map_or(c, |p| char::from(b'0' + p as u8)),
                })
                .collect();
            format!("{m}e{exp}")
        }
        None => num.to_string(),
    };
    (num.replace('−', "-"), unit.to_string())
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// `lemma sweep file --param L=2m..4m:0.5m --out δ [--out M] [--csv]`: a parameter study.
pub fn sweep(path: &Path, param: &str, outs: &[String], csv: bool) -> ExitCode {
    let nb = match read(path) {
        Ok(nb) => nb,
        Err(e) => return fail(e),
    };
    let usage = "lemma sweep: --param is NAME=FROM..TO:STEP, e.g. L=2m..4m:0.5m";
    let Some((name, range)) = param.split_once('=') else {
        return fail(usage);
    };
    let range = range.replace('‥', "..");
    let Some((span, step)) = range.rsplit_once(':') else {
        return fail(usage);
    };
    let Some((from, to)) = span.split_once("..") else {
        return fail(usage);
    };
    let (Some((a, ua)), Some((b, ub)), Some((s, us))) = (
        number_and_unit(from),
        number_and_unit(to),
        number_and_unit(step),
    ) else {
        return fail(usage);
    };
    let unit = [&ua, &ub, &us]
        .into_iter()
        .find(|u| !u.is_empty())
        .cloned()
        .unwrap_or_default();
    if [&ua, &ub, &us].iter().any(|u| !u.is_empty() && **u != unit) {
        return fail("lemma sweep: give FROM, TO and STEP in the same unit");
    }
    if s == 0.0 || (b - a) / s < 0.0 {
        return fail("lemma sweep: STEP must go from FROM towards TO");
    }
    let n = ((b - a) / s + 1e-9).floor() as usize + 1;
    if n > 10_000 {
        return fail("lemma sweep: more than 10000 steps");
    }
    if outs.is_empty() {
        return fail("lemma sweep: name at least one result with --out, e.g. --out δ");
    }
    let mut rows: Vec<(String, Vec<Option<String>>)> = Vec::new();
    for k in 0..n {
        let v = a + s * k as f64;
        let v = format!("{}", (v * 1e12).round() / 1e12);
        let text = if unit.is_empty() {
            v.clone()
        } else {
            format!("{v}[{unit}]")
        };
        let mut case = nb.clone();
        if let Err(e) = set_input(&mut case, name, &text) {
            return fail(format!("lemma sweep: {e}"));
        }
        let boxes: Vec<BoxResult> = evaluate(&case);
        rows.push((v, outs.iter().map(|o| value_of(&boxes, o)).collect()));
    }
    // Each column: numbers under a unit in the header when every row shares the unit.
    let mut header = vec![if unit.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({unit})")
    }];
    let mut columns: Vec<Vec<String>> = vec![rows.iter().map(|r| r.0.clone()).collect()];
    for (c, out) in outs.iter().enumerate() {
        let cells: Vec<Option<(String, String)>> = rows
            .iter()
            .map(|r| r.1[c].as_deref().map(split_display))
            .collect();
        let units: Vec<&str> = cells.iter().flatten().map(|(_, u)| u.as_str()).collect();
        let shared = units
            .first()
            .filter(|u| units.iter().all(|x| x == *u))
            .copied();
        header.push(match shared {
            Some(u) if !u.is_empty() => format!("{out} ({u})"),
            _ => out.clone(),
        });
        columns.push(
            cells
                .iter()
                .zip(&rows)
                .map(|(cell, row)| match (cell, shared) {
                    (Some((num, _)), Some(_)) => num.clone(),
                    (Some(_), None) => row.1[c].clone().unwrap_or_default(),
                    (None, _) => {
                        if csv {
                            String::new()
                        } else {
                            "—".into()
                        }
                    }
                })
                .collect(),
        );
    }
    if csv {
        println!(
            "{}",
            header
                .iter()
                .map(|h| csv_cell(h))
                .collect::<Vec<_>>()
                .join(",")
        );
        for r in 0..rows.len() {
            println!(
                "{}",
                columns
                    .iter()
                    .map(|c| csv_cell(&c[r]))
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
    } else {
        let widths: Vec<usize> = header
            .iter()
            .zip(&columns)
            .map(|(h, c)| {
                c.iter()
                    .map(|s| s.chars().count())
                    .chain([h.chars().count()])
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let line = |cells: Vec<&str>| {
            cells
                .iter()
                .zip(&widths)
                .map(|(s, w)| format!("{s}{}", " ".repeat(w - s.chars().count())))
                .collect::<Vec<_>>()
                .join("   ")
                .trim_end()
                .to_string()
        };
        println!("{}", line(header.iter().map(String::as_str).collect()));
        for r in 0..rows.len() {
            println!("{}", line(columns.iter().map(|c| c[r].as_str()).collect()));
        }
    }
    let missing: Vec<&String> = outs
        .iter()
        .enumerate()
        .filter(|(c, _)| rows.iter().all(|r| r.1[*c].is_none()))
        .map(|(_, o)| o)
        .collect();
    if !missing.is_empty() {
        eprintln!(
            "note: no value for {} (is it defined, or shown with `==`?)",
            missing
                .iter()
                .map(|m| format!("`{m}`"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

/// `lemma convert in -o out`: between `.lemma` and the `.lemma.md` text form.
pub fn convert(input: &Path, output: &Path) -> ExitCode {
    let nb = match read(input) {
        Ok(nb) => nb,
        Err(e) => return fail(e),
    };
    if is_text(input) == is_text(output) {
        return fail("lemma convert: convert a .lemma file to .lemma.md, or back");
    }
    if is_text(output) && !nb.other_parts.is_empty() {
        eprintln!(
            "note: {} binary part(s) (assets, caches) are not part of the text form",
            nb.other_parts.len()
        );
    }
    match write(output, &nb) {
        Ok(()) => {
            println!("wrote {}", output.display());
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

/// Definitions (`name → source`) and shown results (`name or line → value`) of a notebook.
fn summary(nb: &Notebook) -> Summary {
    let mut defs = BTreeMap::new();
    let mut results = Vec::new();
    for b in evaluate(nb) {
        for (src, l) in &b.lines {
            let Some(l) = l else { continue };
            let src = src.trim().to_string();
            if src.is_empty() || src.starts_with('#') {
                continue;
            }
            match l.defines.first() {
                Some(name) => {
                    defs.insert(name.clone(), src.clone());
                    results.push((name.clone(), l.result.display.clone()));
                }
                None => results.push((
                    src.trim_end_matches('=').trim_end().to_string(),
                    l.result.display.clone(),
                )),
            }
        }
    }
    (defs, results)
}

/// `lemma diff a b`: changed definitions and changed results; exit 1 if they differ.
pub fn diff(a: &Path, b: &Path) -> ExitCode {
    let (na, nb) = match (read(a), read(b)) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(e), _) | (_, Err(e)) => return fail(e),
    };
    let ((da, ra), (db, rb)) = (summary(&na), summary(&nb));
    let mut lines = Vec::new();
    for (name, src) in &da {
        match db.get(name) {
            None => lines.push(format!("  - {src}")),
            Some(other) if other != src => lines.push(format!("  ~ {src}  →  {other}")),
            Some(_) => {}
        }
    }
    for (name, src) in &db {
        if !da.contains_key(name) {
            lines.push(format!("  + {src}"));
        }
    }
    let defs = lines.len();
    if defs > 0 {
        println!("Definitions");
        lines.iter().for_each(|l| println!("{l}"));
    }
    let before: BTreeMap<&String, &Option<String>> = ra.iter().map(|(k, v)| (k, v)).collect();
    let mut results = Vec::new();
    for (key, after) in &rb {
        if let Some(was) = before.get(key) {
            if *was != after {
                results.push(format!(
                    "  {key}: {}  →  {}",
                    was.as_deref().unwrap_or("—"),
                    after.as_deref().unwrap_or("—")
                ));
            }
        }
    }
    if !results.is_empty() {
        println!("Results");
        results.iter().for_each(|l| println!("{l}"));
    }
    if defs == 0 && results.is_empty() {
        println!("no differences in definitions or results");
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
