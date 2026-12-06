# ADR-0003: A small PDF writer on the Export IR, with STIX Two fonts, instead of embedding Typst (for now)

- **Status:** accepted
- **Date:** 2026-12-05
- **Deciders:** ARCH
- **Related:** BLUEPRINT D15, §1.4; TODO stage 16

## Context

BLUEPRINT D15 planned PDF export through an embedded Typst compiler. The PDF needed now is a calculation report: the print view's look (titles, Markdown text, calculation lines with fractions, powers, roots and results, side-by-side boxes, plots) on paginated A4. The other writers already turn the Export IR into documents, and the plots already have a scene that the SVG writer draws.

Embedding Typst adds a large dependency tree with a 0.x API that changes often. We would also need to turn our display trees and plot scenes into Typst markup and then compile it. That is a second layout engine whose output we would have to keep in step with the screen.

## Decision

- `lemma-export::pdf` lays out the Export IR itself:
  - math boxes for the display trees;
  - greedy word wrap for text;
  - flow onto A4 pages, where a row of boxes stays side by side when it fits on a page;
  - plots drawn from the same shape list as the HTML export's SVG (`plots::draw`).
- It writes the file with `pdf-writer`, and embeds subsets of the fonts with `subsetter`, and reads their character maps and metrics with `skrifa` (`ttf-parser` until 2026-12, see the amendment). All three crates are MIT/Apache-2.0.
- Fonts are STIX Two (Text Regular, Italic and Bold, and Math), SIL OFL 1.1, unmodified from the v2.13 release. They live in `crates/lemma-export/fonts/` with the license. The Math face supplies symbols the text faces lack, and ✗ falls back to ×.
- The output is deterministic: there are no dates, and font subset names come from the glyph sets.

## Consequences

- `lemma export --to pdf` and the MCP `export` tool work without a browser, TeX or Word.
  - A typical report is 30–60 KB.
  - The CLI binary grows by about 2.7 MB of fonts.
- The math layout is simpler than TeX: big operators take their limits at the side, and tall brackets are a stretched glyph. A future `lemma-layout` crate (D14) can replace it for the screen and all exports at once.
- Not covered yet: PDF/A, a table of contents, links, ink and geometry scenes.
  - If long flow documents need real typesetting (TOC, cross-references, hyphenation), embedding Typst behind a backend trait is still an option, and this ADR would then be superseded.

## Amendment (2026-12-06): `skrifa` instead of `ttf-parser`

RustSec marked `ttf-parser` unmaintained (RUSTSEC-2026-0192), which fails the `cargo-deny` advisories check in CI. The PDF writer used it only to map characters to glyphs, read glyph advances, and read the font-wide metrics for the font descriptor (units per em, bounding box, italic angle, ascent, descent, cap height). It now uses `skrifa` (MIT/Apache-2.0, the Google Fonts `fontations` project), the replacement the advisory names. The exported PDFs are byte-for-byte the same as before. `lemma-export` is not part of the browser engine, so the engine size budget is not affected.
