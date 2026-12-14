//! Word (DOCX, Office Open XML) export (BLUEPRINT §1.4): calculations as **editable Word
//! equations** (OMML) built from the same display trees as the screen, plots as **native Word
//! charts** (DrawingML scatter charts with cached values, so they need no spreadsheet and stay
//! sharp), Markdown text as styled paragraphs. Regions side by side become a borderless table.

use std::io::{Cursor, Write};

use lemma_core::pretty::Pretty;
use lemma_plot::{Axis, Plot, Spec};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::ir::{Block, Document, Line};
use crate::md_parse::{Inline, MdBlock, parse};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Okabe–Ito (colorblind-safe), the app's order, and dash patterns for black-and-white print.
const COLORS: [&str; 6] = ["0072B2", "D55E00", "009E73", "CC79A7", "E69F00", "56B4E9"];
const DASHES: [&str; 6] = ["solid", "dash", "sysDot", "dashDot", "lgDash", "sysDash"];
const REF_COLOR: &str = "B3202C";

/// Text-area width in EMU (A4 or Letter with 2 cm margins ≈ 6.5 in).
const TEXT_EMU: i64 = 5_943_600;

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Control characters are not allowed in XML 1.0.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// What the document body collects besides XML: charts and hyperlinks (relationships).
#[derive(Default)]
struct Parts {
    charts: Vec<String>,
    links: Vec<String>,
    drawings: usize,
}

impl Parts {
    fn link(&mut self, href: &str) -> String {
        self.links.push(href.to_string());
        format!("rIdLink{}", self.links.len())
    }
}

// ---- text ----

fn run(text: &str, props: &str) -> String {
    let rpr = if props.is_empty() {
        String::new()
    } else {
        format!("<w:rPr>{props}</w:rPr>")
    };
    format!(
        "<w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
        esc(text)
    )
}

fn inline(items: &[Inline], props: &str, parts: &mut Parts) -> String {
    items
        .iter()
        .map(|i| match i {
            Inline::Text(s) => run(s, props),
            Inline::Code(s) => run(
                s,
                &format!("{props}<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\"/>"),
            ),
            Inline::Bold(v) => inline(v, &format!("<w:b/>{props}"), parts),
            Inline::Italic(v) => inline(v, &format!("<w:i/>{props}"), parts),
            Inline::Link(label, href) => format!(
                "<w:hyperlink r:id=\"{}\">{}</w:hyperlink>",
                parts.link(href),
                run(label, &format!("<w:rStyle w:val=\"Hyperlink\"/>{props}"))
            ),
        })
        .collect()
}

fn para(style: Option<&str>, body: &str) -> String {
    match style {
        Some(s) => format!("<w:p><w:pPr><w:pStyle w:val=\"{s}\"/></w:pPr>{body}</w:p>"),
        None => format!("<w:p>{body}</w:p>"),
    }
}

fn lines(ls: &[Vec<Inline>], parts: &mut Parts) -> String {
    ls.iter()
        .map(|l| inline(l, "", parts))
        .collect::<Vec<_>>()
        .join("<w:r><w:br/></w:r>")
}

fn markdown(source: &str, parts: &mut Parts) -> String {
    let mut out = String::new();
    for b in parse(source) {
        match b {
            MdBlock::Heading(level, t) => {
                let style = format!("Heading{}", level.clamp(1, 3));
                out.push_str(&para(Some(&style), &inline(&t, "", parts)));
            }
            MdBlock::Para(ls) => out.push_str(&para(None, &lines(&ls, parts))),
            MdBlock::List(ordered, items) => {
                for (k, item) in items.iter().enumerate() {
                    let mark = if ordered {
                        format!("{}.\t", k + 1)
                    } else {
                        "•\t".to_string()
                    };
                    out.push_str(&para(Some("ListLine"), &format!("{}{}", run(&mark, ""), inline(item, "", parts))));
                }
            }
            MdBlock::Quote(ls) => out.push_str(&para(Some("Quote"), &lines(&ls, parts))),
            MdBlock::Rule => out.push_str(
                "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"BFBFBF\"/></w:pBdr></w:pPr></w:p>",
            ),
        }
    }
    out
}

// ---- math (OMML) ----

fn mrun(text: &str, plain: bool) -> String {
    let rpr = if plain {
        "<m:rPr><m:sty m:val=\"p\"/></m:rPr>"
    } else {
        ""
    };
    format!(
        "<m:r>{rpr}<m:t xml:space=\"preserve\">{}</m:t></m:r>",
        esc(text)
    )
}

/// `∫`/`Σ` with limits, as the display tree writes them: `Sup(Sub(big, lo), hi)`.
fn nary_parts(p: &Pretty) -> Option<(&str, &Pretty, &Pretty)> {
    let Pretty::Sup(base, hi) = p else {
        return None;
    };
    let Pretty::Sub(sym, lo) = base.as_ref() else {
        return None;
    };
    match sym.as_ref() {
        Pretty::Text("big", s) => Some((s.as_str(), lo, hi)),
        _ => None,
    }
}

/// A display tree as OMML.
fn omml(p: &Pretty) -> String {
    match p {
        Pretty::Text(kind, s) => match *kind {
            // Units, function names and constants are upright; a thin space sets units apart.
            "unit" if s != "°" => mrun(&format!("\u{2009}{s}"), true),
            "unit" | "fn" | "const" => mrun(s, true),
            "word" => mrun(&format!("\u{2003}{s}\u{2003}"), true),
            _ => mrun(s, false),
        },
        Pretty::Row(items) => {
            // `∫_a^b body dx`: everything after the limits is the n-ary operand.
            if let Some((first, rest)) = items.split_first() {
                if let Some((sym, lo, hi)) = nary_parts(first) {
                    return format!(
                        "<m:nary><m:naryPr><m:chr m:val=\"{}\"/><m:limLoc m:val=\"subSup\"/></m:naryPr>\
                         <m:sub>{}</m:sub><m:sup>{}</m:sup><m:e>{}</m:e></m:nary>",
                        esc(sym),
                        omml(lo),
                        omml(hi),
                        rest.iter().map(omml).collect::<String>()
                    );
                }
            }
            items.iter().map(omml).collect()
        }
        Pretty::Frac(a, b) => format!(
            "<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>",
            omml(a),
            omml(b)
        ),
        Pretty::Sup(a, b) => match nary_parts(p) {
            Some((sym, lo, hi)) => format!(
                "<m:nary><m:naryPr><m:chr m:val=\"{}\"/><m:limLoc m:val=\"subSup\"/></m:naryPr>\
                 <m:sub>{}</m:sub><m:sup>{}</m:sup><m:e/></m:nary>",
                esc(sym),
                omml(lo),
                omml(hi)
            ),
            None => format!(
                "<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup>",
                omml(a),
                omml(b)
            ),
        },
        Pretty::Sub(a, b) => format!(
            "<m:sSub><m:e>{}</m:e><m:sub>{}</m:sub></m:sSub>",
            omml(a),
            omml(b)
        ),
        Pretty::Sqrt(a) => format!(
            "<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e>{}</m:e></m:rad>",
            omml(a)
        ),
        Pretty::Paren(a) => format!("<m:d><m:e>{}</m:e></m:d>", omml(a)),
        Pretty::Abs(a) => format!(
            "<m:d><m:dPr><m:begChr m:val=\"|\"/><m:endChr m:val=\"|\"/></m:dPr><m:e>{}</m:e></m:d>",
            omml(a)
        ),
    }
}

fn calc(ls: &[Line]) -> String {
    let mut out = String::new();
    for l in ls {
        match l {
            Line::Blank => {}
            Line::Note(t) => out.push_str(&para(Some("Note"), &run(t, ""))),
            Line::Math {
                source,
                pretty,
                result,
                error,
                check,
                steps,
            } => {
                let mut body = match pretty {
                    Some(p) => {
                        let mut m = omml(p);
                        if let Some((sign, value)) = result {
                            // A solve block's result is a sentence (`x = 1.414`), not a value.
                            if value.contains(" = ") {
                                m.push_str(&mrun(&format!("  ⇒  {value}"), true));
                            } else {
                                m.push_str(&mrun(&format!(" {sign} "), false));
                                m.push_str(&mrun(value, true));
                            }
                        }
                        format!("<m:oMath>{m}</m:oMath>")
                    }
                    None => run(
                        source,
                        "<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\"/>",
                    ),
                };
                match check {
                    Some((true, _)) => body.push_str(&run("   ✓", "<w:color w:val=\"1A7F37\"/>")),
                    Some((false, hint)) => body.push_str(&run(
                        &format!(
                            "   ✗ {}",
                            hint.as_deref()
                                .unwrap_or("does not follow from the line above")
                        ),
                        "<w:color w:val=\"C00000\"/><w:sz w:val=\"18\"/>",
                    )),
                    None => {}
                }
                if let Some(e) = error {
                    body.push_str(&run(
                        &format!("   {e}"),
                        "<w:color w:val=\"C00000\"/><w:sz w:val=\"18\"/>",
                    ));
                }
                out.push_str(&para(Some("Calc"), &body));
                for (why, p) in steps {
                    let body = format!(
                        "{}<m:oMath>{}</m:oMath>{}",
                        run("      ", ""),
                        omml(p),
                        run(
                            &format!("   {why}"),
                            "<w:i/><w:color w:val=\"57606A\"/><w:sz w:val=\"18\"/>"
                        )
                    );
                    out.push_str(&para(Some("Calc"), &body));
                }
            }
        }
    }
    out
}

// ---- charts ----

/// `n` evenly spaced points of a polyline (keeping the ends).
fn thin(seg: &[[f64; 2]], max: usize) -> Vec<[f64; 2]> {
    if seg.len() <= max {
        return seg.to_vec();
    }
    let step = seg.len().div_ceil(max);
    let mut out: Vec<[f64; 2]> = seg.iter().step_by(step).copied().collect();
    if out.last() != seg.last() {
        out.extend(seg.last());
    }
    out
}

/// Cached numbers of a series; `None` points are blanks (gaps in the line).
fn num_cache(values: &[Option<f64>], col: char) -> String {
    let mut pts = String::new();
    for (i, v) in values.iter().enumerate() {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            pts.push_str(&format!("<c:pt idx=\"{i}\"><c:v>{v}</c:v></c:pt>"));
        }
    }
    format!(
        "<c:numRef><c:f>Sheet1!${col}$2:${col}${}</c:f><c:numCache><c:formatCode>General</c:formatCode>\
         <c:ptCount val=\"{}\"/>{pts}</c:numCache></c:numRef>",
        values.len() + 1,
        values.len()
    )
}

struct Series {
    name: String,
    xs: Vec<Option<f64>>,
    ys: Vec<Option<f64>>,
    line: Option<(&'static str, &'static str, i64)>,
    marker: Option<&'static str>,
}

fn series_xml(idx: usize, s: &Series) -> String {
    let line = match s.line {
        Some((color, dash, width)) => format!(
            "<a:ln w=\"{width}\" cap=\"rnd\"><a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill><a:prstDash val=\"{dash}\"/><a:round/></a:ln>"
        ),
        None => "<a:ln><a:noFill/></a:ln>".into(),
    };
    let marker = match s.marker {
        Some(color) => format!(
            "<c:marker><c:symbol val=\"circle\"/><c:size val=\"7\"/><c:spPr><a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill><a:ln><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></a:ln></c:spPr></c:marker>"
        ),
        None => "<c:marker><c:symbol val=\"none\"/></c:marker>".into(),
    };
    format!(
        "<c:ser><c:idx val=\"{idx}\"/><c:order val=\"{idx}\"/><c:tx><c:v>{}</c:v></c:tx>\
         <c:spPr>{line}</c:spPr>{marker}<c:xVal>{}</c:xVal><c:yVal>{}</c:yVal><c:smooth val=\"0\"/></c:ser>",
        esc(&s.name),
        num_cache(&s.xs, 'A'),
        num_cache(&s.ys, 'B'),
    )
}

/// A value axis. `pos`: `b`, `l` or `r`; `cross`: the other axis's id.
fn axis_xml(
    id: u32,
    cross: u32,
    pos: &str,
    a: &Axis,
    title: &str,
    hidden: bool,
    crosses: &str,
) -> String {
    let scaling = if a.log {
        format!(
            "<c:scaling><c:logBase val=\"10\"/><c:orientation val=\"minMax\"/><c:max val=\"{}\"/><c:min val=\"{}\"/></c:scaling>",
            a.max, a.min
        )
    } else {
        format!(
            "<c:scaling><c:orientation val=\"minMax\"/><c:max val=\"{}\"/><c:min val=\"{}\"/></c:scaling>",
            a.max, a.min
        )
    };
    let grid = if pos == "r" || hidden {
        String::new()
    } else {
        "<c:majorGridlines><c:spPr><a:ln w=\"6350\"><a:solidFill><a:srgbClr val=\"E4E8EE\"/></a:solidFill></a:ln></c:spPr></c:majorGridlines>".into()
    };
    let title_xml = if title.is_empty() || hidden {
        String::new()
    } else {
        format!(
            "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"900\" b=\"0\"/></a:pPr><a:r><a:rPr lang=\"en-US\" sz=\"900\" b=\"0\"/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title>",
            esc(title)
        )
    };
    let unit = match (a.log, a.ticks.as_slice()) {
        (false, [t0, t1, ..]) => format!("<c:majorUnit val=\"{}\"/>", t1 - t0),
        _ => String::new(),
    };
    format!(
        "<c:valAx><c:axId val=\"{id}\"/>{scaling}<c:delete val=\"{}\"/><c:axPos val=\"{pos}\"/>{grid}{title_xml}\
         <c:numFmt formatCode=\"General\" sourceLinked=\"0\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/>\
         <c:tickLblPos val=\"nextTo\"/><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"800\"/></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>\
         <c:crossAx val=\"{cross}\"/><c:crosses val=\"{crosses}\"/><c:crossBetween val=\"midCat\"/>{unit}</c:valAx>",
        u8::from(hidden)
    )
}

fn with_unit(name: &str, unit: &str) -> String {
    if unit.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({unit})")
    }
}

/// A plot as a DrawingML chart part.
fn chart_xml(plot: &Plot, spec: &Spec) -> String {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for (i, t) in plot.traces.iter().enumerate() {
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        for (k, seg) in t.segments.iter().enumerate() {
            if k > 0 {
                // A blank point breaks the line (jumps and gaps; `dispBlanksAs gap`).
                xs.push(None);
                ys.push(None);
            }
            for [x, y] in thin(seg, 400) {
                xs.push(Some(x));
                ys.push(Some(y));
            }
        }
        let s = Series {
            name: t.label.clone(),
            xs,
            ys,
            line: Some((COLORS[i % 6], DASHES[i % 6], 28575)),
            marker: None,
        };
        if t.right && plot.y2.is_some() {
            right.push(s);
        } else {
            left.push(s);
        }
    }
    let label = |l: &str, v: f64, unit: &str| {
        let value = crate::plots::num(v);
        let value = if unit.is_empty() {
            value
        } else {
            format!("{value} {unit}")
        };
        if l.trim().is_empty() {
            value
        } else {
            format!("{} = {value}", l.trim())
        }
    };
    for r in &plot.ref_lines {
        let (axis, list) = match r.axis {
            'r' if plot.y2.is_some() => (plot.y2.as_ref().expect("checked"), &mut right),
            _ => (&plot.y, &mut left),
        };
        let (xs, ys) = if r.axis == 'x' {
            (
                vec![Some(r.value); 2],
                vec![Some(plot.y.min), Some(plot.y.max)],
            )
        } else {
            (
                vec![Some(plot.x.min), Some(plot.x.max)],
                vec![Some(r.value); 2],
            )
        };
        let unit = if r.axis == 'x' {
            &plot.x.unit
        } else {
            &axis.unit
        };
        list.push(Series {
            name: label(&r.label, r.value, unit),
            xs,
            ys,
            line: Some((REF_COLOR, "dash", 15875)),
            marker: None,
        });
    }
    for m in &plot.markers {
        for (i, (y, t)) in m.ys.iter().zip(&plot.traces).enumerate() {
            let Some(y) = y else { continue };
            let on_right = t.right && plot.y2.is_some();
            let unit = if on_right {
                &plot.y2.as_ref().expect("checked").unit
            } else {
                &plot.y.unit
            };
            let s = Series {
                name: label(&m.label, *y, unit),
                xs: vec![Some(m.x)],
                ys: vec![Some(*y)],
                line: None,
                marker: Some(COLORS[i % 6]),
            };
            if on_right {
                right.push(s);
            } else {
                left.push(s);
            }
        }
    }
    let names = |right: bool| {
        let v: Vec<&str> = plot
            .traces
            .iter()
            .filter(|t| t.right == right)
            .map(|t| t.label.as_str())
            .collect();
        if v.is_empty() && !right {
            spec.traces.join(", ")
        } else {
            v.join(", ")
        }
    };
    let mut idx = 0;
    let mut chart = |list: &[Series], ids: (u32, u32)| {
        let mut out = String::from(
            "<c:scatterChart><c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>",
        );
        for s in list {
            out.push_str(&series_xml(idx, s));
            idx += 1;
        }
        out.push_str(&format!(
            "<c:axId val=\"{}\"/><c:axId val=\"{}\"/></c:scatterChart>",
            ids.0, ids.1
        ));
        out
    };
    let mut plot_area = chart(&left, (1, 2));
    if !right.is_empty() {
        plot_area.push_str(&chart(&right, (3, 4)));
    }
    plot_area.push_str(&axis_xml(
        1,
        2,
        "b",
        &plot.x,
        &with_unit(&spec.var, &plot.x.unit),
        false,
        "min",
    ));
    plot_area.push_str(&axis_xml(
        2,
        1,
        "l",
        &plot.y,
        &with_unit(&names(false), &plot.y.unit),
        false,
        "min",
    ));
    if let (Some(y2), false) = (&plot.y2, right.is_empty()) {
        plot_area.push_str(&axis_xml(3, 4, "b", &plot.x, "", true, "min"));
        plot_area.push_str(&axis_xml(
            4,
            3,
            "r",
            y2,
            &with_unit(&names(true), &y2.unit),
            false,
            "max",
        ));
    }
    let legend = if plot.traces.len() + plot.ref_lines.len() + plot.markers.len() > 1 {
        "<c:legend><c:legendPos val=\"b\"/><c:overlay val=\"0\"/><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"800\"/></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr></c:legend>"
    } else {
        ""
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <c:chartSpace xmlns:c=\"{C}\" xmlns:a=\"{A}\" xmlns:r=\"{R}\"><c:roundedCorners val=\"0\"/>\
         <c:chart><c:autoTitleDeleted val=\"1\"/><c:plotArea><c:layout/>{plot_area}</c:plotArea>{legend}\
         <c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart>\
         <c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr></c:chartSpace>"
    )
}

fn drawing(parts: &mut Parts, chart: String, width_share: f64, name: &str) -> String {
    parts.charts.push(chart);
    parts.drawings += 1;
    let n = parts.charts.len();
    let cx = ((TEXT_EMU as f64) * width_share.clamp(0.2, 1.0)) as i64;
    let cy = cx * 9 / 20;
    format!(
        "<w:p><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
         <wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>\
         <wp:docPr id=\"{}\" name=\"{}\"/><wp:cNvGraphicFramePr/>\
         <a:graphic xmlns:a=\"{A}\"><a:graphicData uri=\"{C}\">\
         <c:chart xmlns:c=\"{C}\" r:id=\"rIdChart{n}\"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>",
        parts.drawings,
        esc(name)
    )
}

// ---- figures and proofs (SPEC-011 §9) ----

const WPG: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";
const WPS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";

/// A figure as a group of DrawingML shapes: one for the lines and curves, one for the points,
/// a text box per label. Vector and editable in Word; the description is its alt text.
fn figure(f: &crate::figures::FigureBlock, share: f64, parts: &mut Parts) -> String {
    use crate::figures::{Mark, circle_points};
    parts.drawings += 1;
    let id = parts.drawings;
    let px = 9525.0; // EMU per CSS px
    let k = ((TEXT_EMU as f64) * share.clamp(0.2, 1.0) / (f.w * px)).min(1.0) * px;
    let (cx, cy) = ((f.w * k) as i64, (f.h * k) as i64);
    let e = |v: f64| (v * k).round() as i64;
    let pt = |p: [f64; 2]| {
        format!(
            "<a:pt x=\"{}\" y=\"{}\"/>",
            e(p[0]).clamp(0, cx),
            e(p[1]).clamp(0, cy)
        )
    };
    let poly = |pts: &[[f64; 2]], close: bool| {
        let mut s = String::new();
        for (i, p) in pts.iter().enumerate() {
            s.push_str(&if i == 0 {
                format!("<a:moveTo>{}</a:moveTo>", pt(*p))
            } else {
                format!("<a:lnTo>{}</a:lnTo>", pt(*p))
            });
        }
        if close {
            s.push_str("<a:close/>");
        }
        s
    };
    let (mut lines, mut dots, mut labels) = (String::new(), String::new(), String::new());
    // Handwriting: one shape per pen (colour, width, highlighter); a band has nothing else.
    let mut inks: Vec<(String, f64, bool, String)> = Vec::new();
    let mut n = 1;
    for m in &f.marks {
        match m {
            Mark::Seg { a, b, .. } => lines.push_str(&poly(&[*a, *b], false)),
            Mark::Path { fill: true, .. } => {}
            Mark::Path { pts, closed, .. } => lines.push_str(&poly(pts, *closed)),
            Mark::Circle { c, r } => lines.push_str(&poly(&circle_points(*c, *r), true)),
            Mark::Dot { p } => dots.push_str(&poly(&circle_points(*p, 3.5), true)),
            Mark::Ink {
                pts,
                width,
                color,
                highlighter,
            } => {
                let path = if pts.len() == 1 {
                    poly(&[pts[0], [pts[0][0] + 0.5, pts[0][1]]], false)
                } else {
                    poly(pts, false)
                };
                match inks
                    .iter_mut()
                    .find(|x| x.0 == *color && x.1 == *width && x.2 == *highlighter)
                {
                    Some(x) => x.3.push_str(&path),
                    None => inks.push((color.clone(), *width, *highlighter, path)),
                }
            }
            Mark::Label { p, text } => {
                n += 1;
                let (w, h) = (e(10.0 * text.chars().count() as f64 + 6.0), e(20.0));
                labels.push_str(&format!(
                    "<wps:wsp><wps:cNvPr id=\"{}\" name=\"Label {n}\"/><wps:cNvSpPr txBox=\"1\"/>\
                     <wps:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></wps:spPr>\
                     <wps:txbx><w:txbxContent><w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/></w:pPr>{}</w:p></w:txbxContent></wps:txbx>\
                     <wps:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\"/></wps:wsp>",
                    id * 100 + n,
                    e(p[0]).clamp(0, (cx - w).max(0)),
                    e(p[1] - 15.0).clamp(0, (cy - h).max(0)),
                    run(text, "<w:i/><w:sz w:val=\"20\"/>")
                ));
            }
        }
    }
    let shape = |name: &str, nid: i64, paths: &str, fill: &str, line: &str| {
        format!(
            "<wps:wsp><wps:cNvPr id=\"{nid}\" name=\"{name}\"/><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
             <a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/>\
             <a:pathLst><a:path w=\"{cx}\" h=\"{cy}\"{}>{paths}</a:path></a:pathLst></a:custGeom>{fill}{line}</wps:spPr><wps:bodyPr/></wps:wsp>",
            if fill == "<a:noFill/>" {
                " fill=\"none\""
            } else {
                ""
            }
        )
    };
    let ink = "<a:solidFill><a:srgbClr val=\"1B2330\"/></a:solidFill>";
    let mut group = String::new();
    if !lines.is_empty() {
        group.push_str(&shape(
            "Lines",
            (id * 100) as i64,
            &lines,
            "<a:noFill/>",
            &format!(
                "<a:ln w=\"{}\">{ink}<a:round/></a:ln>",
                (1.2 * 12700.0) as i64
            ),
        ));
    }
    if !dots.is_empty() {
        group.push_str(&shape(
            "Points",
            (id * 100 + 1) as i64,
            &dots,
            ink,
            "<a:ln><a:noFill/></a:ln>",
        ));
    }
    for (i, (color, width, highlighter, paths)) in inks.iter().enumerate() {
        let hex: String = color.trim_start_matches('#').to_uppercase();
        let alpha = if *highlighter {
            "<a:alpha val=\"35000\"/>"
        } else {
            ""
        };
        group.push_str(&shape(
            "Handwriting",
            (id * 100 + 2 + i) as i64,
            paths,
            "<a:noFill/>",
            &format!(
                "<a:ln w=\"{}\" cap=\"{}\"><a:solidFill><a:srgbClr val=\"{hex}\">{alpha}</a:srgbClr></a:solidFill><a:round/></a:ln>",
                (width * k) as i64,
                if *highlighter { "flat" } else { "rnd" }
            ),
        ));
    }
    group.push_str(&labels);
    format!(
        "<w:p><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
         <wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>\
         <wp:docPr id=\"{id}\" name=\"Figure {id}\" descr=\"{}\"/><wp:cNvGraphicFramePr/>\
         <a:graphic xmlns:a=\"{A}\"><a:graphicData uri=\"{WPG}\"><wpg:wgp><wpg:cNvGrpSpPr/>\
         <wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm></wpg:grpSpPr>\
         {group}</wpg:wgp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>",
        esc(&f.description)
    )
}

/// A proof: Given and Prove, then a numbered table with a header row (or the paragraph).
fn proof(p: &crate::figures::ProofBlock) -> String {
    let mut out = String::new();
    if !p.given.is_empty() {
        out.push_str(&para(
            None,
            &format!(
                "{}{}",
                run("Given: ", "<w:b/>"),
                run(&p.given.join("; "), "")
            ),
        ));
    }
    if !p.prove.is_empty() {
        out.push_str(&para(
            None,
            &format!("{}{}", run("Prove: ", "<w:b/>"), run(&p.prove, "")),
        ));
    }
    if let Some(t) = &p.paragraph {
        out.push_str(&para(None, &run(t, "")));
        return out;
    }
    let cell = |w: i64, body: &str| {
        format!(
            "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr><w:p>{body}</w:p></w:tc>"
        )
    };
    let widths = [500, 4800, 3600];
    let border = "w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"B8C0CC\"";
    let mut rows = format!(
        "<w:tr><w:trPr><w:tblHeader/></w:trPr>{}{}{}</w:tr>",
        cell(widths[0], &run("#", "<w:b/>")),
        cell(widths[1], &run("Statement", "<w:b/>")),
        cell(widths[2], &run("Reason", "<w:b/>"))
    );
    for (n, s, r) in crate::figures::rows(p) {
        rows.push_str(&format!(
            "<w:tr>{}{}{}</w:tr>",
            cell(widths[0], &run(&n.to_string(), "")),
            cell(widths[1], &run(s, "")),
            cell(widths[2], &run(r, ""))
        ));
    }
    out.push_str(&format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblBorders><w:top {border}/><w:left {border}/><w:bottom {border}/><w:right {border}/>\
         <w:insideH {border}/><w:insideV {border}/></w:tblBorders></w:tblPr><w:tblGrid>{}</w:tblGrid>{rows}</w:tbl><w:p/>",
        widths.iter().map(|w| format!("<w:gridCol w:w=\"{w}\"/>")).collect::<String>()
    ));
    out
}

// ---- document ----

fn block(b: &Block, share: f64, parts: &mut Parts) -> String {
    match b {
        Block::Text(md) => markdown(md, parts),
        Block::Calc(ls) => calc(ls),
        Block::Figure(f) => figure(f, share, parts),
        Block::Proof(p) => proof(p),
        Block::Plot(p) => match &p.result {
            Ok(plot) => drawing(
                parts,
                chart_xml(plot, &p.spec),
                share,
                &format!("Plot of {}", p.spec.traces.join(", ")),
            ),
            Err(e) => para(
                Some("Note"),
                &run(
                    &format!("Plot of {}: {e}", p.spec.traces.join(", ")),
                    "<w:color w:val=\"C00000\"/>",
                ),
            ),
        },
    }
}

fn body(doc: &Document, parts: &mut Parts) -> String {
    let mut out = para(
        Some("Title"),
        &run(
            if doc.title.is_empty() {
                "Untitled"
            } else {
                &doc.title
            },
            "",
        ),
    );
    out.push_str(&para(Some("Subtitle"), &run(&doc.settings_line(), "")));
    for (p, page) in doc.pages.iter().enumerate() {
        if p > 0 {
            out.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
        }
        for row in page {
            if let [item] = row.items.as_slice() {
                out.push_str(&block(&item.block, 1.0, parts));
                continue;
            }
            // Side by side: a borderless one-row table, column widths from the canvas.
            let total: f64 = row.items.iter().map(|i| i.width).sum::<f64>().max(1e-9);
            let twips = 9354.0; // text width in twentieths of a point
            let mut cells = String::new();
            let mut grid = String::new();
            for item in &row.items {
                let share = item.width / total;
                let w = (twips * share) as i64;
                grid.push_str(&format!("<w:gridCol w:w=\"{w}\"/>"));
                let mut content = block(&item.block, share, parts);
                if content.is_empty() {
                    content = "<w:p/>".into();
                }
                cells.push_str(&format!(
                    "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr>{content}</w:tc>"
                ));
            }
            out.push_str(&format!(
                "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblLayout w:type=\"fixed\"/>\
                 <w:tblCellMar><w:left w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"227\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr>\
                 <w:tblGrid>{grid}</w:tblGrid><w:tr>{cells}</w:tr></w:tbl>"
            ));
        }
    }
    out
}

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="en-US"/></w:rPr></w:rPrDefault>
<w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="264" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/></w:pPr><w:rPr><w:b/><w:sz w:val="40"/><w:szCs w:val="40"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Subtitle"><w:name w:val="Subtitle"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="4" w:color="BFBFBF"/></w:pBdr><w:spacing w:after="240"/></w:pPr><w:rPr><w:color w:val="595959"/><w:sz w:val="18"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="100"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="28"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="160" w:after="80"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="24"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Calc"><w:name w:val="Calculation"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Note"><w:name w:val="Calculation note"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:before="120" w:after="60"/></w:pPr><w:rPr><w:i/><w:color w:val="595959"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="ListLine"><w:name w:val="List line"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="40"/><w:ind w:left="360" w:hanging="360"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="12" w:space="8" w:color="BFBFBF"/></w:pBdr><w:ind w:left="284"/></w:pPr><w:rPr><w:color w:val="404040"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style>
</w:styles>"#;

/// The notebook as a `.docx` file. `source` names the file it came from (document properties).
pub fn write(doc: &Document, source: &str, engine: &str) -> Vec<u8> {
    let mut parts = Parts::default();
    let content = body(doc, &mut parts);
    let (paper_w, paper_h) = if doc.unit_system == "US" {
        (12240, 15840)
    } else {
        (11906, 16838)
    };
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <w:document xmlns:w=\"{W}\" xmlns:m=\"{M}\" xmlns:r=\"{R}\" xmlns:wp=\"{WP}\" xmlns:a=\"{A}\" xmlns:c=\"{C}\" xmlns:wpg=\"{WPG}\" xmlns:wps=\"{WPS}\">\
         <w:body>{content}<w:sectPr><w:pgSz w:w=\"{paper_w}\" w:h=\"{paper_h}\"/>\
         <w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/>\
         </w:sectPr></w:body></w:document>"
    );
    let mut rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rIdStyles\" Type=\"{REL}/styles\" Target=\"styles.xml\"/>"
    );
    for n in 1..=parts.charts.len() {
        rels.push_str(&format!(
            "<Relationship Id=\"rIdChart{n}\" Type=\"{REL}/chart\" Target=\"charts/chart{n}.xml\"/>"
        ));
    }
    for (n, href) in parts.links.iter().enumerate() {
        rels.push_str(&format!(
            "<Relationship Id=\"rIdLink{}\" Type=\"{REL}/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
            n + 1,
            esc(href)
        ));
    }
    rels.push_str("</Relationships>");
    let mut types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
         <Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
         <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         <Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>",
    );
    for n in 1..=parts.charts.len() {
        types.push_str(&format!(
            "<Override PartName=\"/word/charts/chart{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>"
        ));
    }
    types.push_str("</Types>");
    let package_rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
         <Relationship Id=\"rId3\" Type=\"{REL}/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"
    );
    let core = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties \
         xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title><dc:creator>MathForge</dc:creator>\
         <dc:description>Generated by MathForge (engine {}) from {}</dc:description></cp:coreProperties>",
        esc(&doc.title),
        esc(engine),
        esc(source)
    );
    let app = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties \
               xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>MathForge</Application></Properties>";
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut add = |name: &str, data: &str| {
        zip.start_file(name, opts).expect("in-memory zip");
        zip.write_all(data.as_bytes()).expect("in-memory zip");
    };
    add("[Content_Types].xml", &types);
    add("_rels/.rels", &package_rels);
    add("word/document.xml", &document);
    add("word/_rels/document.xml.rels", &rels);
    add("word/styles.xml", STYLES);
    for (n, chart) in parts.charts.iter().enumerate() {
        add(&format!("word/charts/chart{}.xml", n + 1), chart);
    }
    add("docProps/core.xml", &core);
    add("docProps/app.xml", app);
    zip.finish().expect("in-memory zip").into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lemma_core::pretty::Pretty;

    fn t(kind: &'static str, s: &str) -> Pretty {
        Pretty::Text(kind, s.into())
    }

    #[test]
    fn equations_become_omml() {
        let frac = Pretty::Row(vec![
            t("id", "σ"),
            t("eq", "="),
            Pretty::Frac(Box::new(t("id", "F")), Box::new(t("id", "A"))),
        ]);
        assert_eq!(
            omml(&frac),
            "<m:r><m:t xml:space=\"preserve\">σ</m:t></m:r><m:r><m:t xml:space=\"preserve\">=</m:t></m:r>\
             <m:f><m:num><m:r><m:t xml:space=\"preserve\">F</m:t></m:r></m:num><m:den><m:r><m:t xml:space=\"preserve\">A</m:t></m:r></m:den></m:f>"
        );
        // ∫_0^L q dx → an n-ary operator whose operand is the rest of the row.
        let int = Pretty::Row(vec![
            Pretty::Sup(
                Box::new(Pretty::Sub(
                    Box::new(t("big", "∫")),
                    Box::new(t("num", "0")),
                )),
                Box::new(t("id", "L")),
            ),
            t("id", "q"),
            t("fn", "d"),
            t("id", "x"),
        ]);
        let x = omml(&int);
        assert!(
            x.starts_with("<m:nary><m:naryPr><m:chr m:val=\"∫\"/>"),
            "{x}"
        );
        assert!(x.contains("<m:sub><m:r><m:t xml:space=\"preserve\">0</m:t></m:r></m:sub>"));
        assert!(x.ends_with("</m:e></m:nary>"));
        // Units upright, set apart by a thin space; text escaped.
        assert!(omml(&t("unit", "kN")).contains("<m:sty m:val=\"p\"/>"));
        assert_eq!(esc("a<b & \"c\""), "a&lt;b &amp; &quot;c&quot;");
    }
}
