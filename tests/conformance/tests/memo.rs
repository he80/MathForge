//! Recomputation by memo (SPEC-001 §7.3): evaluating a sheet with the memo of earlier
//! evaluations gives exactly what evaluating it afresh gives, after any edit.

use std::path::PathBuf;

use lemma_conformance::reference::Worksheets;
use lemma_core::{Memo, Settings, evaluate_sheet, evaluate_sheet_memo};

/// Sheets with what a memo could get wrong: redefinitions, functions and what they capture,
/// solve blocks, equations solved on their line, steps of working, globals, units read as
/// names.
const TRICKY: &[&str] = &[
    "a = 2\nf(x) = a·x\na = 3\nf(4) =\ng(x) = f(x) + a\ng(1) =",
    "x = 1\nx = x + 1\nx = x·3\nx =",
    "E = 100 J\nm = 2 kg\nsolve v:\n  E = m·v²/2\nv ==",
    "solve x, y:\n  2x + 3y = 12\n  x − y = 1\nx + y =",
    "2x + 3 = 7\nx = 5\n2x + 3 = 7",
    "3·(2 + 4) =\n= 3·6\n= 18",
    "2x + 4 = 10\n⇔ 2x = 6\n⇔ x = 3",
    "y = g·2\ng ≡ 9.81 m/s²\ny ==",
    "m = 3 kg\nk = 800 N/m\nω = sqrt(k/m) ==",
    "r = 2 m\nA = π·r² == m²\nr = 3 m\nA2 = π·r² == m²",
    "σ = F/A",
    "solve A:\n  σ = F/A",
    "v = 3 m/s\nd/dv(v²) =\n∫_0^2 v² dv =",
    "n = 5\nΣ_{i=1}^{n} i =\nn! =",
];

fn edits(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for k in 0..lines.len() {
        // A digit changed.
        if let Some(p) = lines[k].find(|c: char| c.is_ascii_digit()) {
            let mut l = lines[k].to_string();
            let d = l.as_bytes()[p];
            let to = if d == b'7' { "3" } else { "7" };
            l.replace_range(p..=p, to);
            let mut v = lines.clone();
            v[k] = &l;
            out.push(v.join("\n"));
        }
        // The line removed.
        let mut v = lines.clone();
        v.remove(k);
        out.push(v.join("\n"));
        // Moved to the end.
        let mut v = lines.clone();
        let l = v.remove(k);
        v.push(l);
        out.push(v.join("\n"));
    }
    out
}

#[test]
fn memo_gives_what_a_fresh_evaluation_gives() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cases/reference-worksheets.toml");
    let suite = Worksheets::load(&path).unwrap_or_else(|e| panic!("{e}"));
    let mut sheets: Vec<(String, Vec<(String, String)>)> =
        TRICKY.iter().map(|t| (t.to_string(), Vec::new())).collect();
    for s in &suite.sheet {
        sheets.push((s.text.trim_matches('\n').to_string(), s.settings.clone()));
    }
    // One memo for everything, as in the app, across settings that alternate.
    let mut memo = Memo::default();
    let (mut runs, mut reused) = (0, 0);
    for (text, extra) in &sheets {
        for (mode, working, check) in [
            ("student", "true", "false"),
            ("student", "false", "false"),
            ("engineer", "false", "false"),
            ("student", "false", "true"),
        ] {
            let mut pairs = vec![
                ("mode".to_string(), mode.to_string()),
                ("showWorking".to_string(), working.to_string()),
                ("checkWork".to_string(), check.to_string()),
            ];
            pairs.extend(extra.iter().cloned());
            let settings = Settings::from_pairs(&pairs).unwrap_or_else(|e| panic!("{e}"));
            for t in std::iter::once(text.clone())
                .chain(edits(text))
                .chain([text.clone()])
            {
                let fresh = evaluate_sheet(&t, &settings);
                let kept = evaluate_sheet_memo(&t, &settings, &mut memo);
                runs += 1;
                reused += memo.reused();
                assert_eq!(kept, fresh, "{mode} working {working} check {check}:\n{t}");
            }
        }
    }
    eprintln!("memo: {runs} evaluations, {reused} lines reused");
    assert!(reused > runs, "the memo is used");
}

#[test]
fn an_edit_reevaluates_only_what_it_affects() {
    let settings = Settings::from_pairs(&[("mode".into(), "student".into())]).unwrap();
    let text = "a = 2 m\nb = 3 m\nc = a·2 ==\nd = b·2 ==\ne = c + d ==";
    let mut memo = Memo::default();
    evaluate_sheet_memo(text, &settings, &mut memo);
    assert_eq!(memo.reused(), 0);
    // Unchanged: every line is taken from the memo.
    evaluate_sheet_memo(text, &settings, &mut memo);
    assert_eq!(memo.reused(), 5);
    // `b` changed: `b`, `d` and `e` are evaluated again; `a` and `c` are not.
    let edited = text.replace("b = 3 m", "b = 4 m");
    let lines = evaluate_sheet_memo(&edited, &settings, &mut memo);
    assert_eq!(memo.reused(), 2);
    assert_eq!(lines[4].result.display.as_deref(), Some("12 m"));
    // `b` back to 3 m: again only `a` and `c` (the memo keeps the last evaluation).
    evaluate_sheet_memo(text, &settings, &mut memo);
    assert_eq!(memo.reused(), 2);
}
