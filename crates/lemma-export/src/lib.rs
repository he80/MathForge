//! Export pipeline (BLUEPRINT §1.4): one Export IR built from a notebook, with writers for
//! LaTeX, Markdown, HTML, Word and PDF. All headless, offline and deterministic.
//!
//! ```text
//! .lemma ─► evaluate ─► Document (pages → rows → Text | Calc | Plot | Figure | Proof)
//!                              ├─► latex::write    (.tex, amsmath; pdflatex/xelatex/lualatex)
//!                              ├─► markdown::write (.md, math as $$…$$)
//!                              ├─► html::write     (.html, MathML, print-ready)
//!                              ├─► docx::write     (.docx, Word equations, charts, shapes)
//!                              └─► pdf::write      (.pdf, A4, fonts embedded; no browser or TeX)
//! ```

pub mod docx;
pub mod figures;
pub mod html;
pub mod inputs;
pub mod ir;
pub mod latex;
pub mod markdown;
mod md_parse;
pub mod pdf;
mod plots;

pub use ir::{
    Block, BoxResult, Document, Item, Line, Row, SymbolicHook, document, document_with, evaluate,
    evaluate_with, set_symbolic,
};
