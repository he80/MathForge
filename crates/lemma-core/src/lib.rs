//! Lemma core: document model, reading order (SPEC-001 §3), and the evaluation pipeline
//! `tree → AST → resolve → typecheck → evaluate → format` (SPEC-001 §7).
//!
//! The evaluator does not exist yet. [`evaluate_case`] is the entry point the conformance
//! suite calls; it reports [`CaseOutcome::NotImplemented`] until M3 replaces it.

pub use lemma_tree as tree;
pub use lemma_units as units;

/// Engine version, recorded in evaluation keys and `cache/results.json`.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The evaluated state of one region.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegionResult {
    /// Formatted result as displayed (e.g. `"50 MPa"`, `"≈ 0.3333"`), if the region has one.
    pub display: Option<String>,
    /// Diagnostic codes raised on this region (e.g. `"E-DIM-ADD"`).
    pub diagnostics: Vec<String>,
}

/// Outcome of evaluating a conformance case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaseOutcome {
    /// The engine cannot evaluate this yet.
    NotImplemented,
    /// One result per input region, in order.
    Evaluated(Vec<RegionResult>),
}

/// Evaluates a sequence of regions written in the conformance linear notation.
///
/// * `regions`: one string per region, in reading order.
/// * `result_unit`: requested result unit for the last region, if any.
/// * `settings`: notebook setting overrides (e.g. `unitSystem = "US"`).
pub fn evaluate_case(
    regions: &[String],
    result_unit: Option<&str>,
    settings: &[(String, String)],
) -> CaseOutcome {
    let _ = (regions, result_unit, settings);
    CaseOutcome::NotImplemented
}
