//! The MathForge math tree — the stored source of truth for every math region (SPEC-001 §4).
//!
//! * [`Row`] / [`Atom`] / [`Template`]: the in-memory tree (atom-level: one char = one atom).
//! * [`json`]: the compact file encoding (string runs + template objects, SPEC-001 §4.2).
//! * [`validate()`] and [`normalize()`]: the tree invariants of SPEC-001 §4.3.
//! * [`Splice`] / [`RowPath`]: the single primitive edit op and its exact inverse (SPEC-001 §9).

pub mod json;
mod normalize;
mod splice;
mod tree;
mod validate;

pub use normalize::{normalize, normalize_char};
pub use splice::{RowPath, Selector, Splice, row_paths};
pub use tree::{AccentKind, Atom, GeoAs, LimDir, Row, Template};
pub use validate::{Violation, ViolationKind, is_allowed_char, validate};

/// Errors from tree decoding, path resolution and edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeError {
    /// The JSON did not match the SPEC-001 §4.2 encoding.
    Json(String),
    /// A [`RowPath`] did not resolve to a Row.
    BadPath(String),
    /// A [`Splice`] range was outside the target Row.
    OutOfRange {
        /// Row length.
        len: usize,
        /// Requested start.
        start: usize,
        /// Requested delete count.
        delete: usize,
    },
}

impl std::fmt::Display for TreeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TreeError::Json(m) => write!(f, "invalid math tree JSON: {m}"),
            TreeError::BadPath(m) => write!(f, "invalid row path: {m}"),
            TreeError::OutOfRange { len, start, delete } => {
                write!(
                    f,
                    "splice {start}+{delete} out of range for row of length {len}"
                )
            }
        }
    }
}

impl std::error::Error for TreeError {}
