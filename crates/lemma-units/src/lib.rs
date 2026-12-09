//! Dimensions, units and quantities for MathForge (SPEC-001 §6, §7.6–7.7).
//!
//! * [`Dim`] / [`Exp`]: the dimension vector with rational exponents (§6.1).
//! * [`Number`]: exact rationals that fall back to `f64` (§7.6).
//! * [`UnitDb`] / [`db()`]: the built-in unit database (`units.toml`, from NIST SP 811) with
//!   prefix and variant resolution (§5.4).
//! * [`Quantity`]: SI-coherent values with affine (point) semantics (§6.2–6.4).
//! * [`format_quantity`]: result-unit selection and display rounding (§6.7, §7.7).

mod db;
mod dim;
mod format;
mod number;
mod quantity;
mod system;
mod uexpr;

pub use db::{Prefix, Shift, Unit, UnitContext, UnitDb, UnitDef, Variant, db};
pub use dim::{BaseDim, Dim, DimError, Exp};
pub use format::{Decimal, float_text, superscript, to_decimal};
pub use number::Number;
pub use quantity::Quantity;
pub use system::{DisplayOptions, System, composite_label, format_quantity, suggest_units};
pub use uexpr::{ParsedUnit, UExpr, parse_unit_expr};

/// A diagnostic raised by unit or quantity operations. Codes are from SPEC-001 §6.8.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diag {
    /// Diagnostic code, e.g. `E-DIM-ADD`.
    pub code: &'static str,
    /// Human-readable message.
    pub message: String,
}

impl Diag {
    /// Creates a diagnostic.
    pub fn new(code: &'static str, message: impl Into<String>) -> Diag {
        Diag {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Diag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl From<DimError> for Diag {
    fn from(e: DimError) -> Diag {
        Diag::new("E-DIM-EXP-RANGE", e.to_string())
    }
}
