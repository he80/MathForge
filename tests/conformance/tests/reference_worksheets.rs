//! Runs the engineering reference worksheets (BLUEPRINT §3.2 item 4).

use std::path::PathBuf;

use lemma_conformance::reference::{Worksheets, check};

#[test]
fn reference_worksheets() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cases/reference-worksheets.toml");
    let suite = Worksheets::load(&path).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(suite.suite, "reference-worksheets");
    let mut failures = Vec::new();
    let mut checks = 0;
    for sheet in &suite.sheet {
        checks += sheet.expect.len();
        for p in check(sheet) {
            failures.push(format!(
                "{} {} ({}): {p}",
                sheet.id, sheet.title, sheet.domain
            ));
        }
    }
    eprintln!(
        "reference worksheets: {} sheets, {checks} results, {} problems",
        suite.sheet.len(),
        failures.len()
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
