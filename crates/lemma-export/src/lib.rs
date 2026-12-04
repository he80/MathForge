//! Export pipeline (BLUEPRINT §1.4): one Export IR built from a notebook, with writers for
//! LaTeX, Markdown, HTML and Word. All headless, offline and deterministic. A PDF writer
//! (embedded Typst) is planned on the same IR.
//!
//! ```text
//! .lemma ─► evaluate ─► Document (pages → rows → Text | Calc lines with display trees)
//!                              ├─► latex::write    (.tex, amsmath; pdflatex/xelatex/lualatex)
//!                              ├─► markdown::write (.md, math as $$…$$)
//!                              ├─► html::write     (.html, MathML, print-ready)
//!                              └─► docx::write     (.docx, Word equations and charts)
//! ```

pub mod docx;
pub mod html;
pub mod inputs;
pub mod ir;
pub mod latex;
pub mod markdown;
mod md_parse;
mod plots;

pub use ir::{
    Block, BoxResult, Document, Item, Line, Row, document, document_with, evaluate, evaluate_with,
};
