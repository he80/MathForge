//! Geometry figures and proofs (SPEC-011 §9). The app saves each figure with its drawing (shapes
//! in px of the box, y down) and each proof step with its reason in words, so the writers draw
//! the same scene as the screen without running the constructions: SVG in HTML, TikZ in LaTeX,
//! vectors in PDF, DrawingML shapes in Word; proofs become numbered tables or a paragraph.

use lemma_format::Region;
use serde_json::Value;

/// One drawn thing of a figure, in px of the figure (y down).
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// A segment (also a clipped line or ray, a tick mark).
    Seg {
        /// One end.
        a: [f64; 2],
        /// The other end.
        b: [f64; 2],
        /// A mark (tick), drawn thinner.
        thin: bool,
    },
    /// A polyline: an angle arc, a right-angle mark, an arrow; or a polygon's tint.
    Path {
        /// Its points.
        pts: Vec<[f64; 2]>,
        /// Back to the first point.
        closed: bool,
        /// A polygon's light fill (no outline).
        fill: bool,
    },
    /// A circle.
    Circle {
        /// Centre.
        c: [f64; 2],
        /// Radius.
        r: f64,
    },
    /// A point.
    Dot {
        /// Where.
        p: [f64; 2],
    },
    /// A label (`A`, `ℓ`, `⊙O`), its baseline starting at `p`.
    Label {
        /// Where.
        p: [f64; 2],
        /// What.
        text: String,
    },
    /// A handwritten stroke (SPEC-001 §2.5): its raw points, width and colour.
    Ink {
        /// Its points.
        pts: Vec<[f64; 2]>,
        /// Width, px.
        width: f64,
        /// Colour, `#rrggbb`.
        color: String,
        /// A highlighter's stroke: drawn see-through.
        highlighter: bool,
    },
}

/// How see-through a highlighter stroke is drawn (as in the app).
const HIGHLIGHTER_OPACITY: f64 = 0.35;

/// The page's handwriting as figures for documents, which flow top to bottom: strokes whose
/// heights overlap (or nearly) form one band, as in the app's print. Each band comes with its
/// top and width on the page (lu), to place it among the regions.
pub fn ink_bands(strokes: &[lemma_format::ink::Stroke]) -> Vec<(i64, i64, FigureBlock)> {
    let px = |lu: i32| f64::from(lu) / lemma_format::LU_PER_PX;
    let (gap, pad) = (16.0, 6.0);
    let mut boxes: Vec<(f64, f64, f64, f64, Mark)> = strokes
        .iter()
        .filter(|s| !s.points.is_empty())
        .map(|s| {
            let highlighter = s.tool.kind == 1;
            let base = f64::from(s.tool.width) / lemma_format::LU_PER_PX;
            let width = if highlighter {
                base * 6.0
            } else if let Some(p) = s.pressure.as_ref().filter(|p| !p.is_empty()) {
                let mean = p.iter().map(|&x| f64::from(x) / 4095.0).sum::<f64>() / p.len() as f64;
                base * (0.6 + 0.8 * mean)
            } else {
                base
            };
            let pts: Vec<[f64; 2]> = s.points.iter().map(|p| [px(p[0]), px(p[1])]).collect();
            let half = width / 2.0;
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for p in &pts {
                x0 = x0.min(p[0] - half);
                y0 = y0.min(p[1] - half);
                x1 = x1.max(p[0] + half);
                y1 = y1.max(p[1] + half);
            }
            let color = format!("#{:06x}", s.tool.rgba >> 8);
            (
                x0,
                y0,
                x1,
                y1,
                Mark::Ink {
                    pts,
                    width,
                    color,
                    highlighter,
                },
            )
        })
        .collect();
    boxes.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut bands: Vec<(f64, f64, f64, f64, Vec<Mark>)> = Vec::new();
    for (x0, y0, x1, y1, m) in boxes {
        match bands.last_mut() {
            Some(b) if y0 <= b.3 + gap => {
                b.0 = b.0.min(x0);
                b.2 = b.2.max(x1);
                b.3 = b.3.max(y1);
                b.4.push(m);
            }
            _ => bands.push((x0, y0, x1, y1, vec![m])),
        }
    }
    bands
        .into_iter()
        .map(|(x0, y0, x1, y1, marks)| {
            let (ox, oy) = (x0 - pad, y0 - pad);
            // Highlighter under the pen, as on paper.
            let (mut marks, pens): (Vec<Mark>, Vec<Mark>) = marks.into_iter().partition(|m| {
                matches!(
                    m,
                    Mark::Ink {
                        highlighter: true,
                        ..
                    }
                )
            });
            marks.extend(pens);
            let marks = marks
                .into_iter()
                .map(|m| match m {
                    Mark::Ink {
                        pts,
                        width,
                        color,
                        highlighter,
                    } => Mark::Ink {
                        pts: pts.iter().map(|p| [p[0] - ox, p[1] - oy]).collect(),
                        width,
                        color,
                        highlighter,
                    },
                    m => m,
                })
                .collect();
            (
                lemma_format::lu(oy),
                lemma_format::lu(x1 - x0 + 2.0 * pad),
                FigureBlock {
                    w: x1 - x0 + 2.0 * pad,
                    h: y1 - y0 + 2.0 * pad,
                    marks,
                    description: "Handwriting".to_string(),
                },
            )
        })
        .collect()
}

/// The nearest of the app's pen colours, for writers that take a fixed set (PDF); a
/// highlighter is its colour on white, as it shows.
pub(crate) fn pen_color(color: &str, highlighter: bool) -> &'static str {
    if highlighter {
        return "#fcf2a9";
    }
    const PENS: [(&str, [i32; 3]); 4] = [
        ("#1b2330", [0x1b, 0x23, 0x30]),
        ("#2f6fdb", [0x2f, 0x6f, 0xdb]),
        ("#d0312d", [0xd0, 0x31, 0x2d]),
        ("#2e8b57", [0x2e, 0x8b, 0x57]),
    ];
    let v = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0);
    let rgb = [
        (v >> 16) as i32 & 255,
        (v >> 8) as i32 & 255,
        v as i32 & 255,
    ];
    PENS.iter()
        .min_by_key(|(_, c)| (0..3).map(|i| (c[i] - rgb[i]).pow(2)).sum::<i32>())
        .map_or(INK, |(name, _)| name)
}

/// A figure ready to draw.
pub struct FigureBlock {
    /// Width in px.
    pub w: f64,
    /// Height in px.
    pub h: f64,
    /// What to draw, in order.
    pub marks: Vec<Mark>,
    /// The spoken description (SPEC-011 §10): alt text.
    pub description: String,
}

/// A proof ready to write.
pub struct ProofBlock {
    /// The Given items.
    pub given: Vec<String>,
    /// What to prove.
    pub prove: String,
    /// Statement and reason of each step.
    pub steps: Vec<(String, String)>,
    /// The paragraph, when the proof is laid out as one.
    pub paragraph: Option<String>,
}

fn vec2(v: Option<&Value>) -> Option<[f64; 2]> {
    let a = v?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
}

fn str_of(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_string()
}

/// Reads a `geometry` region's drawing; a region saved without one draws nothing.
pub fn figure(r: &Region) -> FigureBlock {
    let d = r.extra.get("drawing");
    let num = |k: &str, default: f64| {
        d.and_then(|d| d.get(k))
            .and_then(Value::as_f64)
            .unwrap_or(default)
    };
    let marks = d
        .and_then(|d| d.get("shapes"))
        .and_then(Value::as_array)
        .map(|shapes| {
            shapes
                .iter()
                .filter_map(|s| {
                    Some(match s.get("t")?.as_str()? {
                        "seg" => Mark::Seg {
                            a: vec2(s.get("a"))?,
                            b: vec2(s.get("b"))?,
                            thin: s.get("thin").and_then(Value::as_bool).unwrap_or(false),
                        },
                        "path" => Mark::Path {
                            pts: s
                                .get("pts")?
                                .as_array()?
                                .iter()
                                .filter_map(|p| vec2(Some(p)))
                                .collect(),
                            closed: s.get("closed").and_then(Value::as_bool).unwrap_or(false),
                            fill: s.get("fill").and_then(Value::as_bool).unwrap_or(false),
                        },
                        "circle" => Mark::Circle {
                            c: vec2(s.get("c"))?,
                            r: s.get("r")?.as_f64()?,
                        },
                        "dot" => Mark::Dot {
                            p: vec2(s.get("p"))?,
                        },
                        "label" => Mark::Label {
                            p: vec2(s.get("p"))?,
                            text: s.get("text")?.as_str()?.to_string(),
                        },
                        _ => return None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    FigureBlock {
        w: num("w", 560.0).max(1.0),
        h: num("h", 300.0).max(1.0),
        marks,
        description: str_of(r.extra.get("description")),
    }
}

/// Reads a `proof` region.
pub fn proof(r: &Region) -> ProofBlock {
    let e = &r.extra;
    let text_of = |v: &Value| match v {
        Value::String(s) => s.clone(),
        v => str_of(v.get("text")),
    };
    ProofBlock {
        given: e
            .get("given")
            .and_then(Value::as_array)
            .map(|g| {
                g.iter()
                    .map(text_of)
                    .filter(|t| !t.trim().is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        prove: e.get("prove").map(text_of).unwrap_or_default(),
        steps: e
            .get("steps")
            .and_then(Value::as_array)
            .map(|s| {
                s.iter()
                    .map(|s| (str_of(s.get("statement")), str_of(s.get("reasonText"))))
                    .collect()
            })
            .unwrap_or_default(),
        paragraph: e
            .get("paragraph")
            .and_then(Value::as_str)
            .filter(|p| {
                e.get("layout").and_then(Value::as_str) == Some("paragraph") && !p.trim().is_empty()
            })
            .map(str::to_string),
    }
}

/// The points of a circle as a closed polyline (for writers without circles).
pub(crate) fn circle_points(c: [f64; 2], r: f64) -> Vec<[f64; 2]> {
    (0..=72)
        .map(|i| {
            let t = i as f64 * std::f64::consts::TAU / 72.0;
            [c[0] + r * t.cos(), c[1] + r * t.sin()]
        })
        .collect()
}

const INK: &str = "#1b2330";

/// The figure as SVG (HTML export), with its description as the accessible name.
pub(crate) fn svg(f: &FigureBlock) -> String {
    let esc = crate::html::esc;
    let pts = |p: &[[f64; 2]]| {
        p.iter()
            .map(|q| format!("{:.2},{:.2}", q[0], q[1]))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut out = format!(
        "<svg class=\"figure\" viewBox=\"0 0 {} {}\" style=\"max-width:{}px\" role=\"img\" aria-label=\"{}\" xmlns=\"http://www.w3.org/2000/svg\">\
         <g fill=\"none\" stroke=\"{INK}\" stroke-width=\"1.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\">",
        f.w,
        f.h,
        f.w,
        esc(&f.description)
    );
    for m in &f.marks {
        out.push_str(&match m {
            Mark::Seg { a, b, thin } => format!(
                "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\"{}/>",
                a[0],
                a[1],
                b[0],
                b[1],
                if *thin { " stroke-width=\"1.2\"" } else { "" }
            ),
            Mark::Path { pts: p, fill: true, .. } => format!("<polygon points=\"{}\" fill=\"#2f6fdb\" fill-opacity=\"0.07\" stroke=\"none\"/>", pts(p)),
            Mark::Path { pts: p, closed, .. } => format!("<{} points=\"{}\" stroke-width=\"1.2\"/>", if *closed { "polygon" } else { "polyline" }, pts(p)),
            Mark::Circle { c, r } => format!("<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{r:.2}\"/>", c[0], c[1]),
            Mark::Dot { p } => format!("<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"3.5\" fill=\"{INK}\" stroke=\"none\"/>", p[0], p[1]),
            Mark::Label { p, text } => format!(
                "<text x=\"{:.2}\" y=\"{:.2}\" fill=\"{INK}\" stroke=\"none\" font-style=\"italic\" font-size=\"14\">{}</text>",
                p[0],
                p[1],
                esc(text)
            ),
            Mark::Ink {
                pts: p,
                width,
                color,
                highlighter,
            } => format!(
                "<polyline points=\"{}\" stroke=\"{}\" stroke-width=\"{width:.2}\"{}/>",
                pts(p),
                esc(color),
                if *highlighter {
                    format!(" stroke-opacity=\"{HIGHLIGHTER_OPACITY}\" stroke-linecap=\"butt\"")
                } else {
                    String::new()
                }
            ),
        });
    }
    out.push_str("</g></svg>");
    out
}

/// The figure as TikZ source (LaTeX export): editable, and it scales down to the column.
pub(crate) fn tikz(f: &FigureBlock) -> String {
    let w = f.w * 0.75;
    let p = |q: [f64; 2]| format!("({:.2},{:.2})", q[0], q[1]);
    let mut out = format!(
        "\\begin{{center}}\\resizebox{{\\ifdim\\linewidth<{w:.1}pt \\linewidth\\else {w:.1}pt\\fi}}{{!}}{{%\n\
         \\begin{{tikzpicture}}[x=0.75pt,y=-0.75pt,line cap=round,line join=round]\n\
         \\useasboundingbox (0,0) rectangle ({:.1},{:.1});\n",
        f.w, f.h
    );
    for m in &f.marks {
        out.push_str(&match m {
            Mark::Seg { a, b, thin } => format!(
                "\\draw[line width={}pt] {} -- {};\n",
                if *thin { 0.9 } else { 1.2 },
                p(*a),
                p(*b)
            ),
            Mark::Path {
                pts, fill: true, ..
            } => format!(
                "\\fill[blue!60,opacity=0.07] {} -- cycle;\n",
                pts.iter().map(|q| p(*q)).collect::<Vec<_>>().join(" -- ")
            ),
            Mark::Path { pts, closed, .. } => format!(
                "\\draw[line width=0.9pt] {}{};\n",
                pts.iter().map(|q| p(*q)).collect::<Vec<_>>().join(" -- "),
                if *closed { " -- cycle" } else { "" }
            ),
            Mark::Circle { c, r } => format!(
                "\\draw[line width=1.2pt] {} circle[radius={r:.2}];\n",
                p(*c)
            ),
            Mark::Dot { p: q } => format!("\\fill {} circle[radius=2.6pt];\n", p(*q)),
            Mark::Label { p: q, text } => format!(
                "\\node[anchor=base west,inner sep=0pt] at {} {{\\textit{{{}}}}};\n",
                p(*q),
                crate::latex::text(text)
            ),
            Mark::Ink {
                pts,
                width,
                color,
                highlighter,
            } => format!(
                "\\draw[line width={:.2}pt,color={{rgb,255:red,{};green,{};blue,{}}}{}] {};\n",
                width * 0.75,
                u8::from_str_radix(color.get(1..3).unwrap_or("00"), 16).unwrap_or(0),
                u8::from_str_radix(color.get(3..5).unwrap_or("00"), 16).unwrap_or(0),
                u8::from_str_radix(color.get(5..7).unwrap_or("00"), 16).unwrap_or(0),
                if *highlighter {
                    format!(",opacity={HIGHLIGHTER_OPACITY},line cap=butt")
                } else {
                    String::new()
                },
                if pts.len() == 1 {
                    format!("{} -- {}", p(pts[0]), p([pts[0][0] + 0.01, pts[0][1]]))
                } else {
                    pts.iter().map(|q| p(*q)).collect::<Vec<_>>().join(" -- ")
                }
            ),
        });
    }
    out.push_str("\\end{tikzpicture}}\\end{center}\n");
    out
}

/// The figure as plot-style shapes, for the PDF writer.
pub(crate) fn drawing(f: &FigureBlock) -> crate::plots::Drawing {
    use crate::plots::{Anchor, Shape, TextKind};
    let line = |a, b, width| Shape::Line {
        a,
        b,
        stroke: INK,
        width,
        dash: "",
        opacity: 1.0,
    };
    let shapes = f
        .marks
        .iter()
        .filter_map(|m| {
            Some(match m {
                Mark::Seg { a, b, thin } => line(*a, *b, if *thin { 1.2 } else { 1.6 }),
                Mark::Path { fill: true, .. } => return None,
                Mark::Path { pts, closed, .. } => {
                    let mut pts = pts.clone();
                    if *closed && let Some(first) = pts.first().copied() {
                        pts.push(first);
                    }
                    Shape::Path {
                        segments: vec![pts],
                        stroke: INK,
                        width: 1.2,
                        dash: "",
                    }
                }
                Mark::Circle { c, r } => Shape::Path {
                    segments: vec![circle_points(*c, *r)],
                    stroke: INK,
                    width: 1.6,
                    dash: "",
                },
                Mark::Dot { p } => Shape::Circle {
                    c: *p,
                    r: 3.5,
                    fill: INK,
                },
                Mark::Label { p, text } => Shape::Text {
                    at: *p,
                    anchor: Anchor::Start,
                    kind: TextKind::Axis,
                    color: None,
                    text: text.clone(),
                },
                Mark::Ink {
                    pts,
                    width,
                    color,
                    highlighter,
                } => Shape::Path {
                    segments: vec![if pts.len() == 1 {
                        vec![pts[0], [pts[0][0] + 0.01, pts[0][1]]]
                    } else {
                        pts.clone()
                    }],
                    stroke: pen_color(color, *highlighter),
                    width: *width,
                    dash: "",
                },
            })
        })
        .collect();
    crate::plots::Drawing {
        w: f.w,
        h: f.h,
        label: f.description.clone(),
        shapes,
    }
}

/// Plain-text rows of a proof (Markdown and fallbacks): `(number, statement, reason)`.
pub(crate) fn rows(p: &ProofBlock) -> impl Iterator<Item = (usize, &str, &str)> {
    p.steps
        .iter()
        .enumerate()
        .map(|(i, (s, r))| (i + 1, s.as_str(), r.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn region(kind: &str, extra: Value) -> Region {
        let mut r: Region =
            serde_json::from_value(json!({"id": "R", "kind": kind, "anchor": {"x": 0, "y": 0}}))
                .unwrap();
        r.extra = extra.as_object().unwrap().clone();
        r
    }

    #[test]
    fn reads_figures_and_proofs() {
        let f = figure(&region(
            "geometry",
            json!({"description": "Triangle ABC.", "drawing": {"w": 200, "h": 100, "shapes": [
                {"t": "seg", "a": [0, 0], "b": [10, 0]},
                {"t": "path", "pts": [[0, 0], [5, 5], [10, 0]], "closed": true, "fill": true},
                {"t": "circle", "c": [50, 50], "r": 10},
                {"t": "dot", "p": [1, 2], "free": true},
                {"t": "label", "p": [3, 4], "text": "A₁"},
                {"t": "unknown"}
            ]}}),
        ));
        assert_eq!((f.w, f.h, f.marks.len()), (200.0, 100.0, 5));
        let s = svg(&f);
        assert!(
            s.contains("aria-label=\"Triangle ABC.\"") && s.contains(">A₁</text>"),
            "{s}"
        );
        let t = tikz(&f);
        assert!(
            t.contains("\\draw[line width=1.2pt] (0.00,0.00) -- (10.00,0.00);"),
            "{t}"
        );
        assert!(t.contains("\\textit{A\\textsubscript{1}}"), "{t}");
        assert_eq!(drawing(&f).shapes.len(), 4); // the tint is left out

        let p = proof(&region(
            "proof",
            json!({"given": [{"id": "g", "text": "AC ≅ BC"}, {"id": "h", "text": " "}], "prove": {"text": "△AMC ≅ △BMC"},
                   "steps": [{"id": "s", "statement": "AC ≅ BC", "reason": {"given": "g"}, "reasonText": "Given"}],
                   "layout": "two-column", "paragraph": null}),
        ));
        assert_eq!(p.given, ["AC ≅ BC"]);
        assert_eq!(p.prove, "△AMC ≅ △BMC");
        assert_eq!(rows(&p).collect::<Vec<_>>(), [(1, "AC ≅ BC", "Given")]);
        assert!(p.paragraph.is_none());
    }
}
