//! PDF writer: A4 pages laid out like the app's print view, from the same Export IR as the
//! other writers, with no browser and no TeX. The math is laid out here (fractions, powers,
//! roots, brackets), plots are vector drawings from the same shapes as the HTML export's SVG,
//! and the text is set in STIX Two (SIL Open Font License 1.1, see `fonts/OFL.txt`), embedded
//! as subsets so the file is small and looks the same everywhere. The output is deterministic:
//! the same notebook gives the same bytes.

use std::collections::BTreeMap;
use std::io::Write as _;

use lemma_core::pretty::Pretty;
use pdf_writer::types::{
    CidFontType, FontFlags, LineCapStyle, LineJoinStyle, SystemInfo, UnicodeCmap,
};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use skrifa::charmap::Charmap;
use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::{GlyphMetrics, Metrics};
use skrifa::{FontRef, GlyphId, MetadataProvider};

use crate::ir::{Block, Document, Line};
use crate::md_parse::{Inline, MdBlock, parse};
use crate::plots::{Anchor, Shape, TextKind};

// ---------------------------------------------------------------------------------------------
// Fonts

const FONT_FILES: [(&str, &[u8]); 4] = [
    (
        "STIXTwoText-Regular",
        include_bytes!("../fonts/STIXTwoText-Regular.ttf"),
    ),
    (
        "STIXTwoText-Italic",
        include_bytes!("../fonts/STIXTwoText-Italic.ttf"),
    ),
    (
        "STIXTwoText-Bold",
        include_bytes!("../fonts/STIXTwoText-Bold.ttf"),
    ),
    (
        "STIXTwoMath-Regular",
        include_bytes!("../fonts/STIXTwoMath-Regular.ttf"),
    ),
];

/// A typeface: the text faces, and the math face for big operators and as the fallback for
/// symbols the text faces lack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    Regular = 0,
    Italic = 1,
    Bold = 2,
    Math = 3,
}

/// A bundled font read with skrifa: its character map, glyph advances and font-wide metrics
/// (in font units).
struct Face {
    charmap: Charmap<'static>,
    glyphs: GlyphMetrics<'static>,
    metrics: Metrics,
}

struct Fonts {
    faces: Vec<Face>,
}

impl Fonts {
    fn new() -> Fonts {
        Fonts {
            faces: FONT_FILES
                .iter()
                .map(|(_, data)| {
                    let font = FontRef::new(data).expect("bundled font parses");
                    let at = LocationRef::default();
                    Face {
                        charmap: font.charmap(),
                        glyphs: font.glyph_metrics(Size::unscaled(), at),
                        metrics: font.metrics(Size::unscaled(), at),
                    }
                })
                .collect(),
        }
    }

    /// The face and glyph for a character: the style's own face, then Regular, then Math, then
    /// a look-alike (STIX Two has no ballot ✗; × reads the same).
    fn pick(&self, style: Style, c: char) -> (usize, u16) {
        let s = style as usize;
        let alike = match c {
            '✗' | '✘' => Some('×'),
            '✔' => Some('✓'),
            _ => None,
        };
        for c in std::iter::once(c).chain(alike) {
            for f in [s, Style::Regular as usize, Style::Math as usize] {
                if let Some(g) = self.faces[f].charmap.map(c) {
                    return (f, u16::try_from(g.to_u32()).unwrap_or(0));
                }
            }
        }
        (s, 0)
    }

    /// Advance of a glyph in em.
    fn advance(&self, face: usize, gid: u16) -> f64 {
        let f = &self.faces[face];
        f64::from(
            f.glyphs
                .advance_width(GlyphId::new(u32::from(gid)))
                .unwrap_or(0.0),
        ) / f64::from(f.metrics.units_per_em)
    }

    /// Width of a text in points.
    fn width(&self, style: Style, size: f64, text: &str) -> f64 {
        text.chars()
            .map(|c| {
                let (f, g) = self.pick(style, c);
                self.advance(f, g)
            })
            .sum::<f64>()
            * size
    }
}

// ---------------------------------------------------------------------------------------------
// Drawing operations, in points, y down from the top of whatever they are placed in.

type Rgb = [f32; 3];

const INK: Rgb = rgb(0x1b2330);
const MUTED: Rgb = rgb(0x6b7686);
const UNIT: Rgb = rgb(0x0d7a5e);
const ACCENT: Rgb = rgb(0x1f56b3);
const ERROR: Rgb = rgb(0xc62f3a);
const OK: Rgb = rgb(0x1a7f37);
const NO: Rgb = rgb(0xc00000);
const HOLE: Rgb = rgb(0x2f6fdb);
const RULE: Rgb = rgb(0xd5dbe5);

const fn rgb(hex: u32) -> Rgb {
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
    ]
}

/// `#rrggbb`, blended with white for an opacity below 1.
fn color(hex: &str, opacity: f64) -> Rgb {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let c = rgb(v);
    let o = opacity as f32;
    [c[0] * o + 1.0 - o, c[1] * o + 1.0 - o, c[2] * o + 1.0 - o]
}

#[derive(Clone)]
enum Op {
    /// Text on a baseline at `at`, stretched vertically by `sy` (tall brackets).
    Text {
        at: [f64; 2],
        style: Style,
        size: f64,
        color: Rgb,
        text: String,
        sy: f64,
    },
    /// An open polyline.
    Stroke {
        pts: Vec<[f64; 2]>,
        color: Rgb,
        width: f64,
        dash: Vec<f64>,
    },
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Option<Rgb>,
        stroke: Option<Rgb>,
    },
    Circle {
        c: [f64; 2],
        r: f64,
        fill: Rgb,
    },
    Clip {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
    Unclip,
}

impl Op {
    fn shifted(&self, dx: f64, dy: f64) -> Op {
        let p = |a: [f64; 2]| [a[0] + dx, a[1] + dy];
        match self.clone() {
            Op::Text {
                at,
                style,
                size,
                color,
                text,
                sy,
            } => Op::Text {
                at: p(at),
                style,
                size,
                color,
                text,
                sy,
            },
            Op::Stroke {
                pts,
                color,
                width,
                dash,
            } => Op::Stroke {
                pts: pts.into_iter().map(p).collect(),
                color,
                width,
                dash,
            },
            Op::Rect {
                x,
                y,
                w,
                h,
                fill,
                stroke,
            } => Op::Rect {
                x: x + dx,
                y: y + dy,
                w,
                h,
                fill,
                stroke,
            },
            Op::Circle { c, r, fill } => Op::Circle { c: p(c), r, fill },
            Op::Clip { x, y, w, h } => Op::Clip {
                x: x + dx,
                y: y + dy,
                w,
                h,
            },
            Op::Unclip => Op::Unclip,
        }
    }
}

fn text(at: [f64; 2], style: Style, size: f64, color: Rgb, s: &str) -> Op {
    Op::Text {
        at,
        style,
        size,
        color,
        text: s.to_string(),
        sy: 1.0,
    }
}

// ---------------------------------------------------------------------------------------------
// Math layout: boxes with a width, a height above and a depth below the baseline. Ops are
// relative to the box's origin on the baseline (y down, so above the baseline is negative).

struct MBox {
    w: f64,
    asc: f64,
    desc: f64,
    ops: Vec<Op>,
}

impl MBox {
    fn empty() -> MBox {
        MBox {
            w: 0.0,
            asc: 0.0,
            desc: 0.0,
            ops: Vec::new(),
        }
    }

    /// Appends `b` to the right, its baseline `dy` below this one's.
    fn push(&mut self, b: MBox, dy: f64) {
        let x = self.w;
        self.ops.extend(b.ops.iter().map(|o| o.shifted(x, dy)));
        self.w += b.w;
        self.asc = self.asc.max(b.asc - dy);
        self.desc = self.desc.max(b.desc + dy);
    }
}

/// Smallest size for scripts and fractions.
const MIN_SIZE: f64 = 6.5;

fn glyphs(
    fonts: &Fonts,
    s: &str,
    style: Style,
    size: f64,
    color: Rgb,
    left: f64,
    right: f64,
) -> MBox {
    let w = fonts.width(style, size, s);
    MBox {
        w: left + w + right,
        asc: 0.72 * size,
        desc: 0.22 * size,
        ops: vec![text([left, 0.0], style, size, color, s)],
    }
}

fn math(fonts: &Fonts, p: &Pretty, size: f64) -> MBox {
    match p {
        Pretty::Text(kind, s) => {
            let em = size;
            match *kind {
                "id" => glyphs(fonts, s, Style::Italic, size, INK, 0.0, 0.05 * em),
                "num" => glyphs(fonts, s, Style::Regular, size, INK, 0.0, 0.0),
                "unit" if s == "°" => glyphs(fonts, s, Style::Regular, size, UNIT, 0.0, 0.0),
                "unit" => glyphs(fonts, s, Style::Regular, 0.92 * size, UNIT, 0.25 * em, 0.0),
                "op" => glyphs(fonts, s, Style::Regular, size, INK, 0.22 * em, 0.22 * em),
                "eq" | "rel" => {
                    glyphs(fonts, s, Style::Regular, size, ACCENT, 0.35 * em, 0.35 * em)
                }
                "fn" => glyphs(fonts, s, Style::Regular, size, INK, 0.0, 0.08 * em),
                "word" => glyphs(fonts, s, Style::Regular, size, INK, 0.8 * em, 0.8 * em),
                "const" if s.chars().count() == 1 && s != "e" => {
                    glyphs(fonts, s, Style::Italic, size, INK, 0.0, 0.0)
                }
                "hole" => glyphs(fonts, s, Style::Regular, size, HOLE, 0.0, 0.0),
                "big" => {
                    let big = 1.55 * size;
                    let mut b = glyphs(fonts, s, Style::Math, big, INK, 0.0, 0.06 * em);
                    // Centered on the math axis rather than sitting on the baseline.
                    let drop = 0.12 * size;
                    b.ops = b.ops.iter().map(|o| o.shifted(0.0, drop)).collect();
                    b.asc = 0.8 * big - drop;
                    b.desc = 0.3 * big + drop;
                    b
                }
                _ => glyphs(fonts, s, Style::Regular, size, INK, 0.0, 0.0),
            }
        }
        Pretty::Row(items) => {
            let mut b = MBox::empty();
            for i in items {
                b.push(math(fonts, i, size), 0.0);
            }
            b
        }
        Pretty::Frac(a, d) => {
            let small = (0.85 * size).max(MIN_SIZE);
            let (na, nd) = (math(fonts, a, small), math(fonts, d, small));
            let w = na.w.max(nd.w) + 0.3 * size;
            let axis = 0.27 * size;
            let t = (0.045 * size).max(0.5);
            let gap = 0.12 * size;
            let up = axis + t / 2.0 + gap + na.desc;
            let down = -axis + t / 2.0 + gap + nd.asc;
            let mut ops: Vec<Op> = na
                .ops
                .iter()
                .map(|o| o.shifted((w - na.w) / 2.0, -up))
                .collect();
            ops.extend(nd.ops.iter().map(|o| o.shifted((w - nd.w) / 2.0, down)));
            ops.push(Op::Rect {
                x: 0.08 * size,
                y: -axis - t / 2.0,
                w: w - 0.16 * size,
                h: t,
                fill: Some(INK),
                stroke: None,
            });
            MBox {
                w,
                asc: up + na.asc,
                desc: down + nd.desc,
                ops,
            }
        }
        Pretty::Sup(a, e) => {
            let mut b = math(fonts, a, size);
            let sc = math(fonts, e, (0.7 * size).max(MIN_SIZE));
            let shift = (0.4 * size).max(b.asc - 0.3 * size);
            b.w += 0.03 * size;
            b.push(sc, -shift);
            b
        }
        Pretty::Sub(a, s) => {
            let mut b = math(fonts, a, size);
            let small = (0.7 * size).max(MIN_SIZE);
            // A word as a subscript (σ_max) is a label, upright.
            let sc = match s.as_ref() {
                Pretty::Text(_, t) if t.chars().count() > 1 => {
                    glyphs(fonts, t, Style::Regular, small, INK, 0.0, 0.0)
                }
                other => math(fonts, other, small),
            };
            let shift = (0.2 * size).max(b.desc - 0.1 * size);
            b.push(sc, shift);
            b
        }
        Pretty::Sqrt(a) => {
            let inner = math(fonts, a, size);
            let t = (0.05 * size).max(0.5);
            let clear = 0.12 * size;
            let sign = 0.55 * size;
            let top = -(inner.asc + clear + t / 2.0);
            let bottom = inner.desc + 0.04 * size;
            let mid = bottom - 0.45 * (bottom - top);
            let end = sign + 0.04 * size + inner.w + 0.08 * size;
            let mut ops = vec![Op::Stroke {
                pts: vec![
                    [0.0, mid + 0.04 * size],
                    [0.1 * size, mid - 0.02 * size],
                    [0.26 * size, bottom],
                    [sign, top],
                    [end, top],
                ],
                color: INK,
                width: t,
                dash: Vec::new(),
            }];
            ops.extend(inner.ops.iter().map(|o| o.shifted(sign + 0.04 * size, 0.0)));
            MBox {
                w: end + 0.04 * size,
                asc: -top + t,
                desc: bottom + t,
                ops,
            }
        }
        Pretty::Paren(a) => {
            let inner = math(fonts, a, size);
            let pad = 0.04 * size;
            let h = inner.asc + inner.desc;
            // Glyph extent: about 0.75 em above the baseline and 0.25 em below.
            let sy = if h > 1.15 * size {
                1.05 * h / size
            } else {
                1.0
            };
            let (base, asc, desc) = if sy > 1.0 {
                let centre = (inner.desc - inner.asc) / 2.0;
                let base = centre + 0.25 * size * sy;
                (base, 0.75 * size * sy - base, base + 0.25 * size * sy)
            } else {
                (0.0, 0.75 * size, 0.25 * size)
            };
            let open = fonts.width(Style::Regular, size, "(");
            let close = fonts.width(Style::Regular, size, ")");
            let mut ops = vec![Op::Text {
                at: [pad, base],
                style: Style::Regular,
                size,
                color: INK,
                text: "(".into(),
                sy,
            }];
            let x = pad + open + pad;
            ops.extend(inner.ops.iter().map(|o| o.shifted(x, 0.0)));
            ops.push(Op::Text {
                at: [x + inner.w + pad, base],
                style: Style::Regular,
                size,
                color: INK,
                text: ")".into(),
                sy,
            });
            MBox {
                w: x + inner.w + pad + close + pad,
                asc: inner.asc.max(asc),
                desc: inner.desc.max(desc),
                ops,
            }
        }
        Pretty::Abs(a) => {
            let inner = math(fonts, a, size);
            let pad = 0.12 * size;
            let (top, bottom) = (-inner.asc - 0.05 * size, inner.desc + 0.05 * size);
            let bar = |x: f64| Op::Stroke {
                pts: vec![[x, top], [x, bottom]],
                color: INK,
                width: (0.05 * size).max(0.5),
                dash: Vec::new(),
            };
            let mut ops = vec![bar(pad / 2.0)];
            ops.extend(inner.ops.iter().map(|o| o.shifted(pad, 0.0)));
            ops.push(bar(pad + inner.w + pad / 2.0));
            MBox {
                w: inner.w + 2.0 * pad,
                asc: -top,
                desc: bottom,
                ops,
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Text: spans wrapped into lines.

#[derive(Clone)]
struct Span {
    style: Style,
    size: f64,
    color: Rgb,
    text: String,
}

fn span(style: Style, size: f64, color: Rgb, text: &str) -> Span {
    Span {
        style,
        size,
        color,
        text: text.to_string(),
    }
}

/// Greedy word wrap. Each line is a list of (x, span); a word longer than the width overflows.
fn wrap(fonts: &Fonts, spans: &[Span], width: f64) -> Vec<Vec<(f64, Span)>> {
    let mut lines: Vec<Vec<(f64, Span)>> = vec![Vec::new()];
    let mut x = 0.0;
    for s in spans {
        // Words with their trailing spaces.
        let mut words = Vec::new();
        let mut cur = String::new();
        for c in s.text.chars() {
            if c == ' ' {
                cur.push(c);
            } else {
                if cur.ends_with(' ') {
                    words.push(std::mem::take(&mut cur));
                }
                cur.push(c);
            }
        }
        if !cur.is_empty() {
            words.push(cur);
        }
        for word in words {
            let trimmed = word.trim_end();
            let w = fonts.width(s.style, s.size, trimmed);
            if x > 0.0 && x + w > width {
                lines.push(Vec::new());
                x = 0.0;
                if trimmed.is_empty() {
                    continue;
                }
            }
            let piece = if x == 0.0 { word.trim_start() } else { &word };
            if piece.is_empty() {
                continue;
            }
            let line = lines.last_mut().expect("a line");
            line.push((
                x,
                Span {
                    text: piece.to_string(),
                    ..s.clone()
                },
            ));
            x += fonts.width(s.style, s.size, piece);
        }
    }
    lines.retain(|l| !l.is_empty());
    lines
}

/// A horizontal slice of content that is never split across pages.
struct Chunk {
    h: f64,
    ops: Vec<Op>,
}

/// Wrapped text as chunks, one per line, indented by `x`.
fn paragraph(fonts: &Fonts, spans: &[Span], x: f64, width: f64, leading: f64) -> Vec<Chunk> {
    let size = spans.iter().map(|s| s.size).fold(0.0, f64::max);
    wrap(fonts, spans, width - x)
        .into_iter()
        .map(|line| Chunk {
            h: leading * size,
            ops: line
                .into_iter()
                .map(|(dx, s)| text([x + dx, 0.78 * size], s.style, s.size, s.color, &s.text))
                .collect(),
        })
        .collect()
}

fn gap(h: f64) -> Chunk {
    Chunk { h, ops: Vec::new() }
}

// ---------------------------------------------------------------------------------------------
// Blocks

const MATH_SIZE: f64 = 12.5;
const TEXT_SIZE: f64 = 10.5;

fn inline_spans(items: &[Inline], style: Style, color: Rgb, out: &mut Vec<Span>) {
    for i in items {
        match i {
            Inline::Text(s) => out.push(span(style, TEXT_SIZE, color, s)),
            Inline::Code(s) => out.push(span(Style::Regular, TEXT_SIZE, rgb(0x8a3b12), s)),
            Inline::Bold(v) => inline_spans(v, Style::Bold, color, out),
            Inline::Italic(v) => {
                let st = if style == Style::Bold {
                    Style::Bold
                } else {
                    Style::Italic
                };
                inline_spans(v, st, color, out);
            }
            Inline::Link(label, _) => out.push(span(style, TEXT_SIZE, ACCENT, label)),
        }
    }
}

fn markdown(fonts: &Fonts, source: &str, width: f64) -> Vec<Chunk> {
    let mut out = Vec::new();
    let resize = |spans: &mut Vec<Span>, size: f64| {
        for s in spans {
            s.size = size;
        }
    };
    for b in parse(source) {
        match b {
            MdBlock::Heading(level, t) => {
                let mut spans = Vec::new();
                inline_spans(&t, Style::Bold, INK, &mut spans);
                resize(
                    &mut spans,
                    [15.0, 13.0, 11.5][usize::from(level.clamp(1, 3)) - 1],
                );
                out.push(gap(3.0));
                out.extend(paragraph(fonts, &spans, 0.0, width, 1.3));
                out.push(gap(3.0));
            }
            MdBlock::Para(lines) => {
                for l in lines {
                    let mut spans = Vec::new();
                    inline_spans(&l, Style::Regular, INK, &mut spans);
                    out.extend(paragraph(fonts, &spans, 0.0, width, 1.4));
                }
                out.push(gap(5.0));
            }
            MdBlock::List(ordered, items) => {
                for (k, item) in items.iter().enumerate() {
                    let mut spans = Vec::new();
                    inline_spans(item, Style::Regular, INK, &mut spans);
                    let mut lines = paragraph(fonts, &spans, 16.0, width, 1.4);
                    if let Some(first) = lines.first_mut() {
                        let marker = if ordered {
                            format!("{}.", k + 1)
                        } else {
                            "•".to_string()
                        };
                        first.ops.push(text(
                            [4.0, 0.78 * TEXT_SIZE],
                            Style::Regular,
                            TEXT_SIZE,
                            INK,
                            &marker,
                        ));
                    }
                    out.extend(lines);
                }
                out.push(gap(5.0));
            }
            MdBlock::Quote(lines) => {
                for l in lines {
                    let mut spans = Vec::new();
                    inline_spans(&l, Style::Regular, INK, &mut spans);
                    for mut c in paragraph(fonts, &spans, 12.0, width, 1.4) {
                        c.ops.push(Op::Rect {
                            x: 0.0,
                            y: 0.0,
                            w: 2.5,
                            h: c.h,
                            fill: Some(HOLE),
                            stroke: None,
                        });
                        out.push(c);
                    }
                }
                out.push(gap(5.0));
            }
            MdBlock::Rule => out.push(Chunk {
                h: 12.0,
                ops: vec![Op::Stroke {
                    pts: vec![[0.0, 6.0], [width, 6.0]],
                    color: RULE,
                    width: 0.8,
                    dash: Vec::new(),
                }],
            }),
        }
    }
    out
}

/// A line's math, made smaller if it is too wide for the column.
fn fitted(fonts: &Fonts, p: &Pretty, width: f64) -> MBox {
    let b = math(fonts, p, MATH_SIZE);
    if b.w <= width || b.w == 0.0 {
        return b;
    }
    math(fonts, p, (MATH_SIZE * width / b.w).max(MIN_SIZE + 1.0))
}

/// A line of math at `indent`, followed on the same line by `tail` if it fits, else below.
fn math_line(fonts: &Fonts, m: &MBox, tail: &[Span], indent: f64, width: f64) -> Vec<Chunk> {
    let tail_w: f64 = tail
        .iter()
        .map(|s| fonts.width(s.style, s.size, &s.text))
        .sum();
    let mut chunks = Vec::new();
    let same_line = tail.is_empty() || indent + m.w + 14.0 + tail_w <= width;
    let asc = m.asc.max(if same_line && !tail.is_empty() {
        9.0
    } else {
        0.0
    });
    let h = (asc + m.desc + 7.0).max(20.0);
    let base = 3.5 + asc + (h - 7.0 - asc - m.desc).max(0.0) / 2.0;
    let mut ops: Vec<Op> = m.ops.iter().map(|o| o.shifted(indent, base)).collect();
    if same_line {
        let mut x = indent + m.w + 14.0;
        for s in tail {
            ops.push(text([x, base], s.style, s.size, s.color, &s.text));
            x += fonts.width(s.style, s.size, &s.text);
        }
        chunks.push(Chunk { h, ops });
    } else {
        chunks.push(Chunk { h, ops });
        chunks.extend(paragraph(fonts, tail, indent + 24.0, width, 1.5));
    }
    chunks
}

fn calc(fonts: &Fonts, lines: &[Line], width: f64) -> Vec<Chunk> {
    const INDENT: f64 = 12.0;
    let inner = width - INDENT;
    let mut out = Vec::new();
    for l in lines {
        let chunks = match l {
            Line::Blank => vec![gap(6.0)],
            Line::Note(t) => paragraph(
                fonts,
                &[span(Style::Italic, TEXT_SIZE, MUTED, t)],
                0.0,
                inner,
                1.45,
            ),
            Line::Math {
                source,
                pretty,
                result,
                error,
                check,
                steps,
            } => {
                let m = match pretty {
                    Some(p) => fitted(fonts, p, inner),
                    None => glyphs(
                        fonts,
                        source.trim(),
                        Style::Regular,
                        TEXT_SIZE,
                        MUTED,
                        0.0,
                        0.0,
                    ),
                };
                // What follows the math: the result, then the ✓ / ✗ verdict.
                let mut tail: Vec<Span> = Vec::new();
                if let Some((rel, v)) = result {
                    tail.push(span(Style::Bold, 11.5, ACCENT, &format!("{rel} {v}")));
                }
                match check {
                    Some((true, _)) => tail.push(span(Style::Bold, 10.0, OK, "  ✓")),
                    Some((false, hint)) => tail.push(span(
                        Style::Regular,
                        9.5,
                        NO,
                        &format!(
                            "  ✗ {}",
                            hint.as_deref()
                                .unwrap_or("does not follow from the line above")
                        ),
                    )),
                    None => {}
                }
                let mut chunks = math_line(fonts, &m, &tail, INDENT, width);
                if let Some(e) = error {
                    chunks.extend(paragraph(
                        fonts,
                        &[span(Style::Regular, 8.5, ERROR, e)],
                        INDENT + 8.0,
                        width,
                        1.4,
                    ));
                    chunks.push(gap(2.0));
                }
                // The working of a solved equation, under it.
                for (why, p) in steps {
                    const STEP: f64 = INDENT + 18.0;
                    let b = math(fonts, p, MATH_SIZE * 0.9);
                    let b = if b.w > width - STEP && b.w > 0.0 {
                        math(
                            fonts,
                            p,
                            (MATH_SIZE * 0.9 * (width - STEP) / b.w).max(MIN_SIZE),
                        )
                    } else {
                        b
                    };
                    let why = [span(Style::Italic, 9.0, MUTED, why)];
                    chunks.extend(math_line(fonts, &b, &why, STEP, width));
                }
                chunks
            }
        };
        out.extend(chunks.into_iter().map(|mut c| {
            if !matches!(l, Line::Math { .. }) {
                c.ops = c.ops.iter().map(|o| o.shifted(INDENT, 0.0)).collect();
            }
            c
        }));
    }
    // The bar on the left, as in the app.
    for c in &mut out {
        c.ops.push(Op::Rect {
            x: 0.0,
            y: 0.0,
            w: 2.5,
            h: c.h,
            fill: Some(RULE),
            stroke: None,
        });
    }
    out
}

fn plot(fonts: &Fonts, block: &crate::ir::PlotBlock, width: f64) -> Vec<Chunk> {
    let p = match &block.result {
        Ok(p) => p,
        Err(e) => {
            return paragraph(
                fonts,
                &[span(Style::Regular, 9.0, ERROR, &format!("Plot: {e}"))],
                0.0,
                width,
                1.4,
            );
        }
    };
    drawn(fonts, &crate::plots::draw(p, &block.spec), width)
}

/// A drawing (a plot, a figure) scaled down to the width, never up.
fn drawn(fonts: &Fonts, d: &crate::plots::Drawing, width: f64) -> Vec<Chunk> {
    let k = (width / d.w).min(1.0);
    let pt = |a: [f64; 2]| [a[0] * k, a[1] * k + 4.0];
    let mut ops = Vec::new();
    for s in &d.shapes {
        match s {
            Shape::Rect {
                x,
                y,
                w,
                h,
                fill,
                stroke,
            } => ops.push(Op::Rect {
                x: x * k,
                y: y * k + 4.0,
                w: w * k,
                h: h * k,
                fill: Some(color(fill, 1.0)),
                stroke: Some(color(stroke, 1.0)),
            }),
            Shape::Line {
                a,
                b,
                stroke,
                width,
                dash,
                opacity,
            } => ops.push(Op::Stroke {
                pts: vec![pt(*a), pt(*b)],
                color: color(stroke, *opacity),
                width: width * k,
                dash: dashes(dash, k),
            }),
            Shape::Path {
                segments,
                stroke,
                width,
                dash,
            } => {
                for seg in segments {
                    ops.push(Op::Stroke {
                        pts: seg.iter().map(|q| pt(*q)).collect(),
                        color: color(stroke, 1.0),
                        width: width * k,
                        dash: dashes(dash, k),
                    });
                }
            }
            Shape::Circle { c, r, fill } => ops.push(Op::Circle {
                c: pt(*c),
                r: r * k,
                fill: color(fill, 1.0),
            }),
            Shape::Text {
                at,
                anchor,
                kind,
                color: c,
                text: t,
            } => {
                let (style, size, default) = match kind {
                    TextKind::Tick => (Style::Regular, 11.0 * k, MUTED),
                    TextKind::Axis => (Style::Italic, 13.0 * k, INK),
                };
                let w = fonts.width(style, size, t);
                let [x, y] = pt(*at);
                let x = match anchor {
                    Anchor::Start => x,
                    Anchor::Middle => x - w / 2.0,
                    Anchor::End => x - w,
                };
                ops.push(text(
                    [x, y],
                    style,
                    size,
                    c.map(|c| color(c, 1.0)).unwrap_or(default),
                    t,
                ));
            }
            Shape::Clip { x, y, w, h } => ops.push(Op::Clip {
                x: x * k,
                y: y * k + 4.0,
                w: w * k,
                h: h * k,
            }),
            Shape::Unclip => ops.push(Op::Unclip),
        }
    }
    vec![Chunk {
        h: d.h * k + 10.0,
        ops,
    }]
}

fn dashes(dash: &str, k: f64) -> Vec<f64> {
    dash.split_whitespace()
        .filter_map(|d| d.parse::<f64>().ok())
        .map(|d| d * k)
        .collect()
}

fn block(fonts: &Fonts, b: &Block, width: f64) -> Vec<Chunk> {
    match b {
        Block::Text(md) => markdown(fonts, md, width),
        Block::Calc(lines) => calc(fonts, lines, width),
        Block::Plot(p) => plot(fonts, p, width),
        Block::Figure(f) => drawn(fonts, &crate::figures::drawing(f), width.min(f.w * 0.75)),
        Block::Proof(p) => proof(fonts, p, width),
    }
}

/// A proof: Given and Prove, then numbered rows of statement and reason with rules between them
/// (or the paragraph).
fn proof(fonts: &Fonts, p: &crate::figures::ProofBlock, width: f64) -> Vec<Chunk> {
    let mut out = Vec::new();
    let labelled = |label: &str, body: &str| {
        paragraph(
            fonts,
            &[
                span(Style::Bold, TEXT_SIZE, INK, label),
                span(Style::Regular, TEXT_SIZE, INK, body),
            ],
            0.0,
            width,
            1.45,
        )
    };
    if !p.given.is_empty() {
        out.extend(labelled("Given: ", &p.given.join("; ")));
    }
    if !p.prove.is_empty() {
        out.extend(labelled("Prove: ", &p.prove));
    }
    if let Some(t) = &p.paragraph {
        out.extend(paragraph(
            fonts,
            &[span(Style::Regular, TEXT_SIZE, INK, t)],
            0.0,
            width,
            1.45,
        ));
        return out;
    }
    let (num_w, gap) = (18.0, 8.0);
    let stmt_w = (width - num_w - 2.0 * gap) * 0.56;
    let reason_x = num_w + gap + stmt_w + gap;
    let lead = 1.4 * TEXT_SIZE;
    let rule = |y: f64| Op::Rect {
        x: 0.0,
        y,
        w: width,
        h: 0.6,
        fill: Some(RULE),
        stroke: None,
    };
    let row = |cells: [(&str, Style, Rgb); 3]| {
        let cols = [
            (0.0, num_w),
            (num_w + gap, stmt_w),
            (reason_x, width - reason_x),
        ];
        let mut ops = Vec::new();
        let mut lines = 1;
        for ((t, style, c), (x, w)) in cells.into_iter().zip(cols) {
            let wrapped = wrap(fonts, &[span(style, TEXT_SIZE, c, t)], w);
            lines = lines.max(wrapped.len());
            for (i, line) in wrapped.into_iter().enumerate() {
                for (dx, s) in line {
                    ops.push(text(
                        [x + dx, 4.0 + 0.78 * TEXT_SIZE + i as f64 * lead],
                        s.style,
                        s.size,
                        s.color,
                        &s.text,
                    ));
                }
            }
        }
        let h = lines as f64 * lead + 6.0;
        ops.push(rule(h - 0.6));
        Chunk { h, ops }
    };
    let mut head = row([
        ("#", Style::Bold, MUTED),
        ("Statement", Style::Bold, MUTED),
        ("Reason", Style::Bold, MUTED),
    ]);
    head.ops.push(rule(0.0));
    out.push(head);
    for (n, s, r) in crate::figures::rows(p) {
        out.push(row([
            (&n.to_string(), Style::Regular, MUTED),
            (s, Style::Regular, INK),
            (r, Style::Regular, INK),
        ]));
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Pages

const PAGE_W: f64 = 595.276;
const PAGE_H: f64 = 841.89;
const MARGIN: f64 = 56.7;
const BOTTOM: f64 = PAGE_H - MARGIN - 18.0;
const COLUMN_GAP: f64 = 18.0;

struct Pages {
    pages: Vec<Vec<Op>>,
    y: f64,
}

impl Pages {
    fn new_page(&mut self) {
        self.pages.push(Vec::new());
        self.y = MARGIN;
    }

    fn fresh(&self) -> bool {
        self.y <= MARGIN + 0.1
    }

    fn place(&mut self, ops: &[Op], x: f64, y: f64) {
        let page = self.pages.last_mut().expect("a page");
        page.extend(ops.iter().map(|o| o.shifted(x, y)));
    }

    /// Chunks one under the other, starting a new page when one does not fit.
    fn flow(&mut self, chunks: &[Chunk], x: f64) {
        for c in chunks {
            if self.y + c.h > BOTTOM && !self.fresh() {
                self.new_page();
            }
            self.place(&c.ops, x, self.y);
            self.y += c.h;
        }
    }
}

fn layout(doc: &Document, engine: &str, fonts: &Fonts) -> Vec<Vec<Op>> {
    let width = PAGE_W - 2.0 * MARGIN;
    let mut p = Pages {
        pages: Vec::new(),
        y: MARGIN,
    };
    p.new_page();
    // Header.
    let title = if doc.title.is_empty() {
        "Untitled"
    } else {
        &doc.title
    };
    let mut header = paragraph(
        fonts,
        &[span(Style::Bold, 18.0, INK, title)],
        0.0,
        width,
        1.25,
    );
    header.push(Chunk {
        h: 16.0,
        ops: vec![text(
            [0.0, 10.0],
            Style::Regular,
            9.0,
            MUTED,
            &doc.settings_line(),
        )],
    });
    header.push(Chunk {
        h: 16.0,
        ops: vec![Op::Rect {
            x: 0.0,
            y: 2.0,
            w: width,
            h: 1.1,
            fill: Some(INK),
            stroke: None,
        }],
    });
    p.flow(&header, MARGIN);
    for (k, page) in doc.pages.iter().enumerate() {
        if k > 0 && !p.fresh() {
            p.new_page();
        }
        for row in page {
            let total: f64 = row.items.iter().map(|i| i.width.clamp(0.1, 1.0)).sum();
            let room = width - COLUMN_GAP * (row.items.len().saturating_sub(1)) as f64;
            let scale = if total > 0.0 {
                room / total.max(1.0)
            } else {
                room
            };
            if row.items.len() == 1 {
                p.flow(&block(fonts, &row.items[0].block, width), MARGIN);
            } else {
                // Side by side when the row fits on a page; otherwise one under the other.
                let cols: Vec<(f64, Vec<Chunk>)> = row
                    .items
                    .iter()
                    .map(|i| {
                        let w = i.width.clamp(0.1, 1.0) * scale;
                        (w, block(fonts, &i.block, w))
                    })
                    .collect();
                let height = cols
                    .iter()
                    .map(|(_, cs)| cs.iter().map(|c| c.h).sum::<f64>())
                    .fold(0.0, f64::max);
                if height <= BOTTOM - MARGIN {
                    if p.y + height > BOTTOM && !p.fresh() {
                        p.new_page();
                    }
                    let mut x = MARGIN;
                    for (w, cs) in &cols {
                        let mut y = p.y;
                        for c in cs {
                            p.place(&c.ops, x, y);
                            y += c.h;
                        }
                        x += w + COLUMN_GAP;
                    }
                    p.y += height;
                } else {
                    for i in &row.items {
                        p.flow(&block(fonts, &i.block, width), MARGIN);
                    }
                }
            }
            p.y += 10.0;
        }
    }
    // Footer on every page.
    let n = p.pages.len();
    let foot = format!("Calculated with MathForge (engine {engine}), free and open source.");
    for (i, page) in p.pages.iter_mut().enumerate() {
        let y = PAGE_H - MARGIN + 14.0;
        page.push(Op::Rect {
            x: MARGIN,
            y: y - 11.0,
            w: width,
            h: 0.5,
            fill: Some(RULE),
            stroke: None,
        });
        page.push(text([MARGIN, y], Style::Regular, 8.0, MUTED, &foot));
        let num = format!("{} / {n}", i + 1);
        let w = fonts.width(Style::Regular, 8.0, &num);
        page.push(text(
            [PAGE_W - MARGIN - w, y],
            Style::Regular,
            8.0,
            MUTED,
            &num,
        ));
    }
    p.pages
}

// ---------------------------------------------------------------------------------------------
// Writing the file

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    e.write_all(data).expect("writing to memory");
    e.finish().expect("writing to memory")
}

/// A subset font: old glyph id → new glyph id (= CID), and the character of each.
struct Used {
    remap: subsetter::GlyphRemapper,
    chars: BTreeMap<u16, char>,
}

/// The whole document as PDF bytes.
pub fn write(doc: &Document, engine: &str) -> Vec<u8> {
    let fonts = Fonts::new();
    let pages = layout(doc, engine, &fonts);

    // Which glyphs each face needs, in a stable order.
    let mut glyph_sets: Vec<BTreeMap<u16, char>> = vec![BTreeMap::new(); FONT_FILES.len()];
    for op in pages.iter().flatten() {
        if let Op::Text { style, text, .. } = op {
            for c in text.chars() {
                let (f, g) = fonts.pick(*style, c);
                glyph_sets[f].entry(g).or_insert(c);
            }
        }
    }
    let used: Vec<Option<Used>> = glyph_sets
        .into_iter()
        .map(|set| {
            (!set.is_empty()).then(|| {
                let mut remap = subsetter::GlyphRemapper::new();
                for g in set.keys() {
                    remap.remap(*g);
                }
                Used { remap, chars: set }
            })
        })
        .collect();

    let mut next = 0;
    let mut alloc = || {
        next += 1;
        Ref::new(next)
    };
    let catalog = alloc();
    let tree = alloc();
    let info = alloc();
    let font_refs: Vec<Option<Ref>> = used.iter().map(|u| u.as_ref().map(|_| alloc())).collect();
    let page_refs: Vec<(Ref, Ref)> = pages.iter().map(|_| (alloc(), alloc())).collect();

    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(page_refs.iter().map(|(p, _)| *p))
        .count(page_refs.len() as i32);
    let title = if doc.title.is_empty() {
        "Untitled"
    } else {
        &doc.title
    };
    pdf.document_info(info)
        .title(TextStr(title))
        .producer(TextStr(&format!("MathForge {engine}")))
        .creator(TextStr("MathForge (lemma export --to pdf)"));

    let names: Vec<Vec<u8>> = (0..FONT_FILES.len())
        .map(|i| format!("F{i}").into_bytes())
        .collect();
    for ((page_ref, content_ref), ops) in page_refs.iter().zip(&pages) {
        let mut page = pdf.page(*page_ref);
        page.media_box(Rect::new(0.0, 0.0, PAGE_W as f32, PAGE_H as f32))
            .parent(tree)
            .contents(*content_ref);
        let mut res = page.resources();
        let mut fs = res.fonts();
        for (i, r) in font_refs.iter().enumerate() {
            if let Some(r) = r {
                fs.pair(Name(&names[i]), *r);
            }
        }
        fs.finish();
        res.finish();
        page.finish();
        let content = render(ops, &fonts, &used, &names);
        pdf.stream(*content_ref, &deflate(&content))
            .filter(Filter::FlateDecode);
    }

    for (i, u) in used.iter().enumerate() {
        let (Some(u), Some(type0)) = (u, font_refs[i]) else {
            continue;
        };
        embed(&mut pdf, &mut alloc, type0, i, u, &fonts);
    }
    pdf.finish()
}

fn embed(
    pdf: &mut Pdf,
    alloc: &mut impl FnMut() -> Ref,
    type0: Ref,
    i: usize,
    u: &Used,
    fonts: &Fonts,
) {
    let (name, data) = FONT_FILES[i];
    let face = &fonts.faces[i].metrics;
    let (cid, descriptor, file, cmap) = (alloc(), alloc(), alloc(), alloc());
    // Subset tag: six letters from the glyph set, so the same glyphs give the same name.
    let mut h: u32 = 2166136261;
    for g in u.chars.keys() {
        h = (h ^ u32::from(*g)).wrapping_mul(16777619);
    }
    let tag: String = (0..6)
        .map(|k| (b'A' + ((h >> (k * 5)) % 26) as u8) as char)
        .collect();
    let base = format!("{tag}+{name}");
    pdf.type0_font(type0)
        .base_font(Name(base.as_bytes()))
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(cid)
        .to_unicode(cmap);
    let upm = f64::from(face.units_per_em);
    let scale = |v: f64| (v * 1000.0 / upm) as f32;
    let system = SystemInfo {
        registry: Str(b"Adobe"),
        ordering: Str(b"Identity"),
        supplement: 0,
    };
    // Widths by new glyph id (0 is .notdef, then the used glyphs in order).
    let mut widths = vec![0.0f32; u.remap.num_gids() as usize];
    for g in u.chars.keys() {
        if let Some(n) = u.remap.get(*g) {
            widths[n as usize] = (fonts.advance(i, *g) * 1000.0) as f32;
        }
    }
    let mut font = pdf.cid_font(cid);
    font.subtype(CidFontType::Type2)
        .base_font(Name(base.as_bytes()))
        .system_info(system)
        .font_descriptor(descriptor)
        .default_width(0.0)
        .cid_to_gid_map_predefined(Name(b"Identity"));
    font.widths().consecutive(0, widths);
    font.finish();
    let bbox = face.bounds.unwrap_or_default();
    let mut flags = FontFlags::SERIF | FontFlags::NON_SYMBOLIC;
    if i == Style::Italic as usize {
        flags |= FontFlags::ITALIC;
    }
    pdf.font_descriptor(descriptor)
        .name(Name(base.as_bytes()))
        .flags(flags)
        .bbox(Rect::new(
            scale(f64::from(bbox.x_min)),
            scale(f64::from(bbox.y_min)),
            scale(f64::from(bbox.x_max)),
            scale(f64::from(bbox.y_max)),
        ))
        .italic_angle(face.italic_angle)
        .ascent(scale(f64::from(face.ascent)))
        .descent(scale(f64::from(face.descent)))
        .cap_height(scale(f64::from(face.cap_height.unwrap_or(face.ascent))))
        .stem_v(if i == Style::Bold as usize {
            140.0
        } else {
            80.0
        })
        .font_file2(file);
    let sub = subsetter::subset(data, 0, &u.remap).expect("the bundled font can be subset");
    pdf.stream(file, &deflate(&sub))
        .filter(Filter::FlateDecode)
        .pair(Name(b"Length1"), sub.len() as i32);
    let mut map = UnicodeCmap::new(Name(b"Custom"), system);
    for (g, c) in &u.chars {
        if let Some(n) = u.remap.get(*g) {
            map.pair(n, *c);
        }
    }
    pdf.cmap(cmap, &map.finish());
}

/// A page's content stream.
fn render(ops: &[Op], fonts: &Fonts, used: &[Option<Used>], names: &[Vec<u8>]) -> Vec<u8> {
    let mut c = Content::new();
    let fy = |y: f64| (PAGE_H - y) as f32;
    c.set_line_join(LineJoinStyle::RoundJoin);
    c.set_line_cap(LineCapStyle::ButtCap);
    for op in ops {
        match op {
            Op::Text {
                at,
                style,
                size,
                color,
                text,
                sy,
            } => {
                // Runs of characters from the same face.
                let mut runs: Vec<(usize, Vec<u8>, f64)> = Vec::new();
                for ch in text.chars() {
                    let (f, g) = fonts.pick(*style, ch);
                    let cid = used[f].as_ref().and_then(|u| u.remap.get(g)).unwrap_or(0);
                    let adv = fonts.advance(f, g) * size;
                    match runs.last_mut() {
                        Some((rf, bytes, w)) if *rf == f => {
                            bytes.extend(cid.to_be_bytes());
                            *w += adv;
                        }
                        _ => runs.push((f, cid.to_be_bytes().to_vec(), adv)),
                    }
                }
                c.set_fill_rgb(color[0], color[1], color[2]);
                c.begin_text();
                let mut x = at[0];
                for (f, bytes, w) in &runs {
                    c.set_font(Name(&names[*f]), *size as f32);
                    c.set_text_matrix([1.0, 0.0, 0.0, *sy as f32, x as f32, fy(at[1])]);
                    c.show(Str(bytes));
                    x += w;
                }
                c.end_text();
            }
            Op::Stroke {
                pts,
                color,
                width,
                dash,
            } => {
                if pts.len() < 2 {
                    continue;
                }
                c.set_stroke_rgb(color[0], color[1], color[2]);
                c.set_line_width(*width as f32);
                c.set_dash_pattern(dash.iter().map(|d| *d as f32), 0.0);
                c.move_to(pts[0][0] as f32, fy(pts[0][1]));
                for q in &pts[1..] {
                    c.line_to(q[0] as f32, fy(q[1]));
                }
                c.stroke();
                if !dash.is_empty() {
                    c.set_dash_pattern([], 0.0);
                }
            }
            Op::Rect {
                x,
                y,
                w,
                h,
                fill,
                stroke,
            } => {
                c.rect(*x as f32, fy(y + h), *w as f32, *h as f32);
                if let Some(s) = stroke {
                    c.set_stroke_rgb(s[0], s[1], s[2]);
                    c.set_line_width(0.75);
                }
                match (fill, stroke) {
                    (Some(f), Some(_)) => {
                        c.set_fill_rgb(f[0], f[1], f[2]);
                        c.fill_nonzero_and_stroke();
                    }
                    (Some(f), None) => {
                        c.set_fill_rgb(f[0], f[1], f[2]);
                        c.fill_nonzero();
                    }
                    (None, Some(_)) => {
                        c.stroke();
                    }
                    (None, None) => {
                        c.end_path();
                    }
                }
            }
            Op::Circle {
                c: [cx, cy],
                r,
                fill,
            } => {
                // Four Bézier quarter arcs, with a white ring as in the app.
                let k = 0.5523 * r;
                let (x, y) = (*cx as f32, fy(*cy));
                let (r, k) = (*r as f32, k as f32);
                c.move_to(x + r, y);
                c.cubic_to(x + r, y + k, x + k, y + r, x, y + r);
                c.cubic_to(x - k, y + r, x - r, y + k, x - r, y);
                c.cubic_to(x - r, y - k, x - k, y - r, x, y - r);
                c.cubic_to(x + k, y - r, x + r, y - k, x + r, y);
                c.close_path();
                c.set_fill_rgb(fill[0], fill[1], fill[2]);
                c.set_stroke_rgb(1.0, 1.0, 1.0);
                c.set_line_width(1.1);
                c.fill_nonzero_and_stroke();
            }
            Op::Clip { x, y, w, h } => {
                c.save_state();
                c.rect(*x as f32, fy(y + h), *w as f32, *h as f32);
                c.clip_nonzero();
                c.end_path();
            }
            Op::Unclip => {
                c.restore_state();
                c.set_line_join(LineJoinStyle::RoundJoin);
            }
        }
    }
    c.finish().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_symbol_the_engine_writes_has_a_glyph() {
        let fonts = Fonts::new();
        let symbols = "abcxyzABCXYZ0123456789 .,;:()[]{}+−-·×÷/=≈≠≤≥<>⇔⇒→←√∫∑Σπσδεμµλθφωαβγ°′″\
                       ⁰¹²³⁴⁵⁶⁷⁸⁹⁻₀₁₂₃₄₅₆₇₈₉✓✗□•%Δ∞|‰€≅∠△∥⊥ℓ⊙∼";
        let missing: String = symbols
            .chars()
            .filter(|c| {
                [Style::Regular, Style::Italic, Style::Bold]
                    .iter()
                    .any(|s| fonts.pick(*s, *c).1 == 0)
            })
            .collect();
        assert!(missing.is_empty(), "no glyph for {missing:?}");
    }

    #[test]
    fn wrapping_keeps_words_whole() {
        let fonts = Fonts::new();
        let s = [span(
            Style::Regular,
            10.0,
            INK,
            "one two three four five six seven",
        )];
        let lines = wrap(&fonts, &s, 60.0);
        assert!(lines.len() > 1);
        let joined: Vec<String> = lines
            .iter()
            .map(|l| l.iter().map(|(_, s)| s.text.as_str()).collect::<String>())
            .collect();
        assert_eq!(joined.join(" ").split_whitespace().count(), 7);
    }
}
