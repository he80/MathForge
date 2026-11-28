//! Dimensions, units and quantities for Lemma.
//!
//! Implements the dimension vector of SPEC-001 §6.1: the seven SI base dimensions plus the
//! plane-angle quasi-dimension `A`, each with a reduced rational exponent. Units, affine
//! (point) semantics and the unit database arrive with spike S3 (`docs/plans/M0-spike-plan.md`).

mod dim;

pub use dim::{BaseDim, Dim, DimError, Exp};
