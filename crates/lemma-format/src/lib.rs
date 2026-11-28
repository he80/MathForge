//! The `.lemma` file format: ZIP container, manifest, pages, caches and stroke streams
//! (SPEC-001 §10). Read/write, JSON Schemas and migrations arrive with spike S6.

/// Media type written to the `mimetype` entry of every `.lemma` file.
pub const MIME_TYPE: &str = "application/vnd.lemma+zip";

/// Current file format version (semver, SPEC-001 §10.5).
pub const FORMAT_VERSION: &str = "0.1.0";

/// Current math-tree parser version (SPEC-001 §10.5).
pub const PARSER_VERSION: u32 = 1;
