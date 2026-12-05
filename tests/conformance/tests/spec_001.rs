//! Runs the SPEC-001 §11 conformance cases.

use std::path::PathBuf;

use lemma_conformance::{Suite, run_suite};

fn suite() -> Suite {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cases/spec-001.toml");
    Suite::load(&path).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn case_file_matches_spec_table() {
    let s = suite();
    assert_eq!(s.spec, "SPEC-001");
    // SPEC-001 §11 lists cases 1–69 plus 54b.
    assert_eq!(s.cases.len(), 70);
}

#[test]
fn conformance() {
    let report = run_suite(&suite());
    eprintln!(
        "SPEC-001 conformance: {} passed, {} expected failures",
        report.passed, report.expected_failures
    );
    assert!(
        report.problems.is_empty(),
        "conformance problems:\n{}",
        report.problems.join("\n")
    );
}
