//! Figures and proofs through the pipeline (SPEC-011 §2.2, §9): a figure's measures join the
//! sheet where the figure is, and every writer draws the figure and writes the proof.

use lemma_export::{Block, document, evaluate, inputs};
use lemma_format::{Manifest, Notebook, Page};
use serde_json::json;

fn notebook() -> Notebook {
    let manifest: Manifest = serde_json::from_value(json!({
        "format": "lemma", "formatVersion": "0.1.0", "parserVersion": 1,
        "app": {"name": "test", "version": "0"},
        "notebook": {"id": "N", "title": "Triangles", "settings": {"unitSystem": "SI", "mode": "student"}},
        "pages": [{"id": "P", "order": "a0"}], "requires": []
    }))
    .unwrap();
    let page: Page = serde_json::from_value(json!({
        "id": "P", "kind": "canvas", "template": {"type": "grid"}, "scope": "continue",
        "regions": [
            {"id": "G", "kind": "geometry", "anchor": {"x": 1000, "y": 1000, "z": 0}, "props": {"width": 10583},
             "size": {"w": 10583, "h": 5292}, "view": {"center": [0, 0], "scale": 1000}, "units": {"length": ["cm"]},
             "objects": [{"id": "a", "type": "point", "label": "A", "def": {"free": [0, 0]}}],
             "measures": [{"id": "q1", "of": "s1", "name": "AB", "value": "4[cm]"},
                          {"id": "q2", "of": "g1", "name": "m∠BAC", "value": "56.3099324740°"}],
             "drawing": {"w": 400, "h": 200, "shapes": [
                 {"t": "seg", "a": [100, 150], "b": [250, 150], "ref": "s1"},
                 {"t": "circle", "c": [200, 100], "r": 40},
                 {"t": "dot", "p": [100, 150], "free": true},
                 {"t": "label", "p": [106, 143], "text": "A"}]},
             "description": "Triangle ABC."},
            {"id": "C", "kind": "sheet", "anchor": {"x": 1000, "y": 9000, "z": 1}, "text": "p = 3 AB\nm∠BAC + 10° ="},
            {"id": "Q", "kind": "proof", "anchor": {"x": 1000, "y": 14000, "z": 2},
             "given": [{"id": "g", "text": "AC ≅ BC"}], "prove": {"text": "△AMC ≅ △BMC"},
             "steps": [{"id": "s", "statement": "AC ≅ BC", "reason": {"given": "g"}, "reasonText": "Given"},
                       {"id": "t", "statement": "△AMC ≅ △BMC", "reason": {"theorem": "sss"}, "reasonText": "SSS Congruence"}],
             "layout": "two-column", "paragraph": null}
        ]
    }))
    .unwrap();
    Notebook {
        manifest,
        pages: vec![page],
        other_parts: vec![],
    }
}

#[test]
fn measures_join_the_sheet() {
    let nb = notebook();
    let boxes = evaluate(&nb);
    assert!(boxes[0].figure);
    assert_eq!(boxes[0].lines[0].0, "AB = 4[cm]");
    let calc = &boxes[1];
    assert!(!calc.figure);
    assert_eq!(calc.number, 1);
    let shown = |i: usize| calc.lines[i].1.as_ref().unwrap().result.display.clone();
    assert_eq!(shown(0).as_deref(), Some("120 mm"));
    assert!(
        shown(1).is_some_and(|d| d.contains("rad")),
        "{:?}",
        shown(1)
    );
    // What-if on a measure is refused: the figure sets it.
    let mut nb = nb;
    let err = inputs::set_input(&mut nb, "AB", "5 cm")
        .map(|_| ())
        .unwrap_err();
    assert!(err.contains("measured from a figure"), "{err}");
}

#[test]
fn every_writer_draws_figures_and_writes_proofs() {
    let nb = notebook();
    let doc = document(&nb);
    let kinds: Vec<&str> = doc.pages[0]
        .iter()
        .flat_map(|r| &r.items)
        .map(|i| match i.block {
            Block::Figure(_) => "figure",
            Block::Proof(_) => "proof",
            Block::Calc(_) => "calc",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["figure", "calc", "proof"]);

    let html = lemma_export::html::write(&doc, "test");
    assert!(
        html.contains("<svg class=\"figure\"") && html.contains("aria-label=\"Triangle ABC.\"")
    );
    assert!(html.contains("<td>2</td><td>△AMC ≅ △BMC</td><td>SSS Congruence</td>"));

    let tex = lemma_export::latex::write(&doc, "t.lemma", "test");
    assert!(tex.contains("\\usepackage{tikz}") && tex.contains("\\begin{tikzpicture}"));
    assert!(tex.contains("2 & \\ensuremath{\\triangle}AMC \\ensuremath{\\cong} \\ensuremath{\\triangle}BMC & SSS Congruence"), "{tex}");

    let md = lemma_export::markdown::write(&doc, "test");
    assert!(
        md.contains("*Figure: Triangle ABC.*")
            && md.contains("| 2 | △AMC ≅ △BMC | SSS Congruence |")
    );

    let pdf = lemma_export::pdf::write(&doc, "test");
    assert!(pdf.starts_with(b"%PDF"));

    let docx = lemma_export::docx::write(&doc, "t.lemma", "test");
    assert!(docx.starts_with(b"PK"));
}
