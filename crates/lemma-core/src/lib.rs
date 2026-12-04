//! MathForge core: document model, reading order (SPEC-001 §3), and the evaluation pipeline
//! `tree → AST → resolve → typecheck → evaluate → format` (SPEC-001 §7).
//!
//! Current state (spike S3): a working evaluator over the semantic AST ([`ast`], [`eval`]) with
//! the full units engine, fed by a **temporary** linear-notation parser ([`linear`]) until the
//! math-tree parser lands.

pub mod ast;
pub mod eval;
pub mod linear;
pub mod numeric;
pub mod pretty;
pub mod sheet;

pub use eval::{
    Binder, Mode, Scope, Settings, evaluate_regions, evaluate_regions_with_units, scope_after,
};
pub use lemma_tree as tree;
pub use lemma_units as units;
pub use sheet::{LineKind, SheetLine, SheetScope, evaluate_sheet, sheet_scope};

/// Engine version, recorded in evaluation keys and `cache/results.json`.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The evaluated state of one region.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegionResult {
    /// Formatted result as displayed (e.g. `"50 MPa"`, `"≈ 0.3333"`), if the region has one.
    pub display: Option<String>,
    /// Diagnostic codes raised on this region (e.g. `"E-DIM-ADD"`), each once.
    pub diagnostics: Vec<String>,
    /// Human-readable messages, parallel to `diagnostics` (`"E-DIM-ADD: cannot add …"`).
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
                    messages: vec![format!("E-SETTINGS: {message}")],
                    dim: None,
                    secondary: None,
                    working: None,
                    check: None,
                })
                .collect(),
        ),
    }
}
