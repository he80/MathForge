//! `lemma eval` / `lemma check` on `.lemma` files, including one written by the browser
//! playground (tests/fixtures/playground-cantilever.lemma, produced by app/scripts/smoke-test.mjs).

use std::path::PathBuf;
use std::process::Command;

use lemma_format::{Anchor, AppInfo, Manifest, Notebook, NotebookInfo, Page, PageRef, Region};
use serde_json::{Map, Value, json};

fn lemma(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_lemma"))
        .args(args)
        .output()
        .expect("run lemma");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

fn fixture() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/playground-cantilever.lemma")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn reads_a_file_written_by_the_browser() {
    let (code, out) = lemma(&["eval", "--json", &fixture()]);
    assert_eq!(code, 0, "{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    let displays: Vec<&str> = report["calculations"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["lines"].as_array().unwrap())
        .filter_map(|l| l["display"].as_str())
        .collect();
    assert_eq!(
        displays,
        [
            "2.5 m",
            "10 kN",
            "200 GPa",
            "8.33×10⁶ mm⁴",
            "≈ 31.26 mm",
            "25 kN·m",
            "≈ 0.01251"
        ]
    );
    assert_eq!(report["errors"], 0);
    let (code, out) = lemma(&["check", &fixture()]);
    assert_eq!(code, 0, "{out}");
}

fn sheet(id: &str, x: i64, y: i64, text: &str) -> Region {
    Region {
        id: id.into(),
        kind: "sheet".into(),
        anchor: Anchor::Canvas { x, y, z: 0 },
        props: Map::new(),
        text: Some(text.into()),
        markdown: None,
        extra: Map::new(),
    }
}

#[test]
fn check_reports_errors_with_exit_code_1() {
    let mut settings = Map::new();
    settings.insert("unitSystem".into(), json!("SI"));
    let nb = Notebook {
        manifest: Manifest {
            format: "lemma".into(),
            format_version: lemma_format::FORMAT_VERSION.into(),
            parser_version: lemma_format::PARSER_VERSION,
            unit_db_version: None,
            app: AppInfo {
                name: "test".into(),
                version: "0".into(),
            },
            notebook: NotebookInfo {
                id: "N".into(),
                title: "Errors".into(),
                settings,
                extra: Map::new(),
            },
            pages: vec![PageRef {
                id: "P".into(),
                order: "a0".into(),
            }],
            requires: vec![],
            extra: Map::new(),
        },
        pages: vec![Page {
            id: "P".into(),
            kind: "canvas".into(),
            template: json!({"type": "grid"}),
            scope: "continue".into(),
            // The right box is read after the left one (same row), so `F` is defined.
            regions: vec![
                sheet("R2", 12000, 1000, "F + 3[s] ==\nF =="),
                sheet("R1", 1000, 1000, "F = 12[kN]"),
            ],
            extra: Map::new(),
        }],
        other_parts: vec![],
    };
    let path = std::env::temp_dir().join(format!("lemma-check-{}.lemma", std::process::id()));
    std::fs::write(&path, lemma_format::write(&nb).unwrap()).unwrap();
    let path_str = path.to_string_lossy().into_owned();

    let (code, out) = lemma(&["check", &path_str]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("Calculation 2"), "{out}");
    assert!(out.contains("line 1: F + 3[s] =="), "{out}");
    assert!(out.contains("cannot add a force and a time"), "{out}");
    assert!(out.contains("1 line(s) with errors"), "{out}");

    let (code, out) = lemma(&["eval", &path_str]);
    assert_eq!(code, 0);
    assert!(out.contains("= 12 kN"), "{out}");
    let _ = std::fs::remove_file(path);
}

#[test]
fn rejects_files_that_are_not_lemma() {
    let path = std::env::temp_dir().join(format!("not-lemma-{}.lemma", std::process::id()));
    std::fs::write(&path, b"hello").unwrap();
    let (code, _) = lemma(&["eval", &path.to_string_lossy()]);
    assert_eq!(code, 2);
    let _ = std::fs::remove_file(path);
}
