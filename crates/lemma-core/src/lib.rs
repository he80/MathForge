//! MathForge core: document model, reading order (SPEC-001 §3), and the evaluation pipeline
//! `tree → AST → resolve → typecheck → evaluate → format` (SPEC-001 §7).
//!
//! Current state (spike S3): a working evaluator over the semantic AST ([`ast`], [`eval`]) with
//! the full units engine, fed by a **temporary** linear-notation parser ([`linear`]) until the
//! math-tree parser lands.

pub mod answer;
pub mod ast;
pub mod diag;
pub mod eval;
pub mod linear;
pub mod numeric;
pub mod pretty;
pub mod sheet;

pub use diag::Severity;
pub use eval::{
    Binder, Compiled, Memo, Mode, Scope, Settings, evaluate_regions, evaluate_regions_memo,
    evaluate_regions_with_units, record, scope_after,
};
pub use lemma_tree as tree;
pub use lemma_units as units;
pub use sheet::{
    LineKind, SYMBOLIC_OPS, SheetLine, SheetScope, SymbolicAsk, SymbolicRequest, evaluate_sheet,
    evaluate_sheet_memo, sheet_scope, symbolic_requests,
};

/// Engine version, recorded in evaluation keys and `cache/results.json`.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The evaluated state of one region.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegionResult {
    /// Formatted result as displayed (e.g. `"50 MPa"`, `"≈ 0.3333"`), if the region has one.
    pub display: Option<String>,
    /// Diagnostic codes raised on this region (e.g. `"E-DIM-ADD"`), each once.
    pub diagnostics: Vec<String>,
    /// The severity of each diagnostic in the notebook's mode, parallel to `diagnostics`
    /// (Engineer mode is stricter, SPEC-001 §7.8).
    pub severities: Vec<Severity>,
    /// Human-readable messages, parallel to `diagnostics` (`"E-DIM-ADD: cannot add …"`). Short
    /// in Engineer mode; with an explanation of what to do in Student mode.
    pub messages: Vec<String>,
    /// Dimension of the displayed quantity (used to offer compatible result units).
    pub dim: Option<units::Dim>,
    /// The result in the secondary unit system (`7.252 ksi` beside `50 MPa`), when dual units
    /// are on (BLUEPRINT §2.4, Engineer mode) and it reads differently.
    pub secondary: Option<String>,
    /// The substitution line (BLUEPRINT §2.4): the formula with each name replaced by its shown
    /// value (`12.5 kN / 250 mm²`), present only when it gives the shown result.
    pub working: Option<pretty::Pretty>,
    /// For a step of working (`= …`), whether it follows from the line above ("check my work").
    pub check: Option<StepCheck>,
    /// For an equation solved for its one unknown (`2x + 3 = 7` → `x = 2`): the unknown. The
    /// display is then the sentence `x = 2`.
    pub solved_for: Option<String>,
    /// The verified steps from the equation to its solution (empty when there are none to show).
    pub steps: Vec<DerivStep>,
}

/// One step of a derivation (BLUEPRINT §2.4): what was done, and the equation it gives. Every
/// step shown has been checked by the engine to have the same solution as the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DerivStep {
    /// What was done, e.g. `subtract 3 from both sides`.
    pub why: String,
    /// The resulting equation.
    pub pretty: pretty::Pretty,
}

impl RegionResult {
    /// The worst severity among the diagnostics, if any.
    pub fn severity(&self) -> Option<Severity> {
        self.severities.iter().copied().max()
    }

    /// Whether a diagnostic is an error (in the notebook's mode): there is no value.
    pub fn has_error(&self) -> bool {
        self.severities.contains(&Severity::Error)
    }
}

/// The verdict on a step of working (BLUEPRINT §2.4 "check my work"). It never contains the
/// answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepCheck {
    /// `Some(true)`: the step follows from the line above; `Some(false)`: it does not; `None`:
    /// it could not be checked (an error, or a value that is not a number).
    pub follows: Option<bool>,
    /// A hint for a step that does not follow ("check the sign"), never the answer.
    pub hint: Option<String>,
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
/// * `settings`: notebook setting overrides (see [`Settings::from_pairs`]).
pub fn evaluate_case(
    regions: &[String],
    result_unit: Option<&str>,
    settings: &[(String, String)],
) -> CaseOutcome {
    match Settings::from_pairs(settings) {
        Ok(s) => CaseOutcome::Evaluated(evaluate_regions(regions, result_unit, &s)),
        Err(message) => CaseOutcome::Evaluated(
            regions
                .iter()
                .map(|_| RegionResult {
                    display: None,
                    diagnostics: vec!["E-SETTINGS".to_string()],
                    severities: vec![Severity::Error],
                    messages: vec![format!("E-SETTINGS: {message}")],
                    dim: None,
                    secondary: None,
                    working: None,
                    check: None,
                    solved_for: None,
                    steps: Vec::new(),
                })
                .collect(),
        ),
    }
}
