//! Data-driven conformance suite (SPEC-001 §11).
//!
//! Cases live in `cases/*.toml`. Each case is `required` or `expected-fail`:
//!
//! * a **required** case must pass;
//! * an **expected-fail** case may fail, but if it starts passing the suite fails with
//!   "unexpected pass". Promote it to `required` in the same change that makes it pass.
//!
//! So the suite tracks engine progress without ever silently regressing.

pub mod reference;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use lemma_core::{CaseOutcome, RegionResult, evaluate_case};
use serde::Deserialize;

/// Whether a case must pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Must pass.
    Required,
    /// Known not to pass yet; must not pass unexpectedly.
    ExpectedFail,
}

/// An expected diagnostic code on a region.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedDiagnostic {
    /// Diagnostic code, e.g. `E-DIM-ADD`.
    pub code: String,
    /// Region index (default: the last region).
    pub at: Option<usize>,
    /// Expected severity in the case's mode: `error` (the value is then withheld), `warning` or
    /// `info` (SPEC-001 §7.8).
    pub severity: Option<String>,
}

/// One conformance case.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// Stable id (matches the SPEC table number).
    pub id: String,
    /// Short description.
    pub title: String,
    /// Regions in reading order, in the linear test notation described in the case file header.
    pub regions: Vec<String>,
    /// Requested result unit for the checked region.
    pub result_unit: Option<String>,
    /// Index of the region whose displayed result is checked (default: last).
    pub at: Option<usize>,
    /// Expected displayed result.
    pub expect: Option<String>,
    /// Expected diagnostics (each must be present; others are allowed).
    #[serde(default)]
    pub diagnostics: Vec<ExpectedDiagnostic>,
    /// Notebook setting overrides.
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
    /// Overrides the suite's `default_status`.
    pub status: Option<Status>,
    /// Free-form note.
    pub note: Option<String>,
}

/// A case file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suite {
    /// Spec this suite checks, e.g. `SPEC-001`.
    pub spec: String,
    /// Status of cases that don't set one.
    pub default_status: Status,
    /// Settings applied to every case (a case's own `settings` override them).
    #[serde(default)]
    pub default_settings: BTreeMap<String, String>,
    /// The cases.
    #[serde(rename = "case")]
    pub cases: Vec<Case>,
}

impl Suite {
    /// Loads and structurally validates a case file.
    pub fn load(path: &Path) -> Result<Suite, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let suite: Suite = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut ids = BTreeSet::new();
        for c in &suite.cases {
            if !ids.insert(c.id.as_str()) {
                return Err(format!("duplicate case id {}", c.id));
            }
            if c.regions.is_empty() {
                return Err(format!("case {} has no regions", c.id));
            }
            if c.expect.is_none() && c.diagnostics.is_empty() {
                return Err(format!("case {} expects nothing", c.id));
            }
            let n = c.regions.len();
            let in_range = |i: Option<usize>| i.is_none_or(|i| i < n);
            if !in_range(c.at) || !c.diagnostics.iter().all(|d| in_range(d.at)) {
                return Err(format!(
                    "case {} refers to a region index out of range",
                    c.id
                ));
            }
        }
        Ok(suite)
    }
}

/// Result of running one case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Engine produced the expected result.
    Pass,
    /// Engine produced something else.
    Fail(String),
    /// Engine cannot evaluate this yet.
    NotImplemented,
}

/// Runs one case against the engine, with the suite's default settings under the case's own.
pub fn run_case(suite: &Suite, case: &Case) -> Outcome {
    let mut merged = suite.default_settings.clone();
    merged.extend(case.settings.clone());
    let settings: Vec<(String, String)> = merged.into_iter().collect();
    match evaluate_case(&case.regions, case.result_unit.as_deref(), &settings) {
        CaseOutcome::NotImplemented => Outcome::NotImplemented,
        CaseOutcome::Evaluated(results) => compare(case, &results),
    }
}

fn compare(case: &Case, results: &[RegionResult]) -> Outcome {
    if results.len() != case.regions.len() {
        return Outcome::Fail(format!(
            "expected {} region results, got {}",
            case.regions.len(),
            results.len()
        ));
    }
    let last = results.len() - 1;
    if let Some(want) = &case.expect {
        let got = &results[case.at.unwrap_or(last)].display;
        if got.as_deref() != Some(want.as_str()) {
            return Outcome::Fail(format!("expected `{want}`, got {got:?}"));
        }
    }
    for d in &case.diagnostics {
        let r = &results[d.at.unwrap_or(last)];
        let Some(k) = r.diagnostics.iter().position(|c| *c == d.code) else {
            return Outcome::Fail(format!(
                "missing diagnostic {} (got {:?})",
                d.code, r.diagnostics
            ));
        };
        if let Some(want) = &d.severity {
            let got = r.severities[k].as_str();
            if got != want {
                return Outcome::Fail(format!("{} is {got}, expected {want}", d.code));
            }
            if want == "error" && r.display.is_some() {
                return Outcome::Fail(format!(
                    "{} is an error, but the value {:?} is shown",
                    d.code, r.display
                ));
            }
        }
    }
    Outcome::Pass
}

/// Summary of a suite run.
#[derive(Debug, Default)]
pub struct Report {
    /// Cases that passed.
    pub passed: usize,
    /// Expected-fail cases that did not pass.
    pub expected_failures: usize,
    /// Problems that fail the suite: required failures and unexpected passes.
    pub problems: Vec<String>,
}

/// Runs every case and applies the required / expected-fail rules.
pub fn run_suite(suite: &Suite) -> Report {
    let mut report = Report::default();
    for case in &suite.cases {
        let status = case.status.unwrap_or(suite.default_status);
        match (status, run_case(suite, case)) {
            (Status::Required, Outcome::Pass) => report.passed += 1,
            (Status::Required, Outcome::Fail(why)) => {
                report
                    .problems
                    .push(format!("{} {}: {why}", case.id, case.title));
            }
            (Status::Required, Outcome::NotImplemented) => {
                report.problems.push(format!(
                    "{} {}: required but not implemented",
                    case.id, case.title
                ));
            }
            (Status::ExpectedFail, Outcome::Pass) => {
                report.passed += 1;
                report.problems.push(format!(
                    "{} {}: unexpected pass — mark it `status = \"required\"`",
                    case.id, case.title
                ));
            }
            (Status::ExpectedFail, _) => report.expected_failures += 1,
        }
    }
    report
}
