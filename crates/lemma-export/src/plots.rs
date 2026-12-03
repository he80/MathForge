//! Plots in exports: SVG (HTML), pgfplots (LaTeX) and a value table (Markdown), all from the
//! same computed plot, so they show what the app shows.

use crate::html::esc;
use crate::latex;
use lemma_plot::{Axis, Plot, Spec};

/// Okabe–Ito colors (colorblind-safe), the app's order.
const COLORS: [(&str, [u8; 3]); 6] = [
    ("#0072B2", [0, 114, 178]),
    ("#D55E00", [213, 94, 0]),
    ("#009E73", [0, 158, 115]),
    ("#CC79A7", [204, 121, 167]),
    ("#E69F00", [230, 159, 0]),
    ("#56B4E9", [86, 180, 233]),
];
const DASHES: [&str; 6] = ["", "7 4", "2 3", "9 3 2 3", "4 4", "1 2"];

/// Short number for ticks (6 significant digits, real minus sign).
pub(crate) fn num(v: f64) -> String {
    num_sig(v, 6)
}

/// `v` with `sig` significant digits, trailing zeros removed, real minus sign.
fn num_sig(v: f64, sig: i32) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".into();
    }
    let a = v.abs();
    let s = if !(1e-3..1e6).contains(&a) {
        format!("{v:.2e}")
    } else {
        let digits = (sig - 1 - a.log10().floor() as i32).clamp(0, 12) as usize;
        let t = format!("{v:.digits$}");
        if t.contains('.') {
            t.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            t
        }
    };
    s.replace('-', "−")
}

/// `10 mm`: a value as results are shown (4 significant digits).
fn value(v: f64, unit: &str) -> String {
    if unit.is_empty() {
        num_sig(v, 4)
    } else {
        format!("{} {unit}", num_sig(v, 4))
    }
}

/// `limit = 10 mm` (or just the value when the label is empty).
fn labelled(label: &str, v: f64, unit: &str) -> String {
    if label.trim().is_empty() {
        value(v, unit)
    } else {
        format!("{} = {}", label.trim(), value(v, unit))
    }
}

const REF_COLOR: &str = "#b3202c";

fn with_unit(label: &str, unit: &str) -> String {
    if unit.is_empty() {
        label.to_string()
    } else {
        format!("{label} ({unit})")
    }
}

/// At most `max` points of a polyline (every k-th, keeping the last).
fn thin(seg: &[[f64; 2]], max: usize) -> Vec<[f64; 2]> {
    if seg.len() <= max {
        return seg.to_vec();
    }
    let step = seg.len().div_ceil(max);
    let mut out: Vec<[f64; 2]> = seg.iter().step_by(step).copied().collect();
    if let Some(last) = seg.last() {
        if out.last() != Some(last) {
            out.push(*last);
        }
    }
    out
}

/// Where `v` lies along `axis`, from 0 (min) to 1 (max): linear, or by log₁₀ on a log axis.
fn frac(axis: &Axis, v: f64) -> f64 {
    if axis.log {
        (v.max(f64::MIN_POSITIVE) / axis.min).log10() / (axis.max / axis.min).log10()
    } else {
        (v - axis.min) / (axis.max - axis.min).max(f64::MIN_POSITIVE)
    }
}

/// Values far outside the axis are pulled in (still outside, so clipping hides them): TeX
/// cannot handle 10¹⁶, and the visible part of the curve does not change noticeably.
fn clamp_y(axis: &Axis, y: f64) -> f64 {
    if axis.log {
        return y.clamp(axis.min * 1e-6, axis.max * 1e6);
    }
    let span = (axis.max - axis.min).abs().max(f64::MIN_POSITIVE);
    y.clamp(axis.min - 20.0 * span, axis.max + 20.0 * span)
}

/// The value axis a curve is drawn against.
fn axis_of(plot: &Plot, right: bool) -> &Axis {
    match (&plot.y2, right) {
        (Some(y2), true) => y2,
        _ => &plot.y,
    }
}

/// The value axis of a horizontal reference line (`'r'`: the right one).
fn ref_axis(plot: &Plot, axis: char) -> &Axis {
    match axis {
        'x' => &plot.x,
        'r' => axis_of(plot, true),
        _ => &plot.y,
    }
}

/// The name of a value axis: its curve, or its curves' list.
fn axis_name(spec: &Spec, plot: &Plot, right: bool) -> String {
    let names: Vec<&str> = plot
        .traces
        .iter()
        .filter(|t| t.right == right)
        .map(|t| t.label.as_str())
        .collect();
    match names.as_slice() {
        [] if !right => spec.traces.join(", "),
        _ => names.join(", "),
    }
}

/// The chart as standalone SVG (the app's look, without the hover readout).
pub(crate) fn svg(plot: &Plot, spec: &Spec) -> String {
    let (w, h) = (640.0, 280.0);
    let (ml, mr, mt, mb) = (
        58.0,
        if plot.y2.is_some() { 58.0 } else { 16.0 },
        26.0,
        38.0,
    );
    let (pw, ph) = (w - ml - mr, h - mt - mb);
    let (x, y) = (&plot.x, &plot.y);
    let sx = |v: f64| ml + frac(x, v) * pw;
    let sy = |a: &Axis, v: f64| mt + ph - frac(a, v) * ph;
    let mut out = format!(
        "<svg class=\"plot\" viewBox=\"0 0 {w} {h}\" role=\"img\" aria-label=\"{}\" xmlns=\"http://www.w3.org/2000/svg\">",
        esc(&format!(
            "Plot of {} for {} from {} to {}",
            spec.traces.join(", "),
            spec.var,
            spec.from,
            spec.to
        ))
    );
    let id = format!("c{:x}", (x.min.to_bits() ^ y.max.to_bits()) & 0xffff_ffff);
    out.push_str(&format!(
        "<defs><clipPath id=\"{id}\"><rect x=\"{ml}\" y=\"{mt}\" width=\"{pw}\" height=\"{ph}\"/></clipPath></defs>\
         <rect x=\"{ml}\" y=\"{mt}\" width=\"{pw}\" height=\"{ph}\" fill=\"#fff\" stroke=\"#c8ced8\"/>"
    ));
    for t in &x.minor {
        out.push_str(&format!(
            "<line x1=\"{0:.1}\" x2=\"{0:.1}\" y1=\"{mt}\" y2=\"{1}\" stroke=\"#f0f2f5\"/>",
            sx(*t),
            mt + ph
        ));
    }
    for t in &y.minor {
        out.push_str(&format!(
            "<line x1=\"{ml}\" x2=\"{0}\" y1=\"{1:.1}\" y2=\"{1:.1}\" stroke=\"#f0f2f5\"/>",
            ml + pw,
            sy(y, *t)
        ));
    }
    for t in &x.ticks {
        out.push_str(&format!(
            "<line x1=\"{0:.1}\" x2=\"{0:.1}\" y1=\"{mt}\" y2=\"{1}\" stroke=\"#e4e8ee\"/>\
             <text x=\"{0:.1}\" y=\"{2}\" text-anchor=\"middle\" class=\"tick\">{3}</text>",
            sx(*t),
            mt + ph,
            mt + ph + 15.0,
            num(*t)
        ));
    }
    for t in &y.ticks {
        out.push_str(&format!(
            "<line x1=\"{ml}\" x2=\"{0}\" y1=\"{1:.1}\" y2=\"{1:.1}\" stroke=\"#e4e8ee\"/>\
             <text x=\"{2}\" y=\"{3:.1}\" text-anchor=\"end\" class=\"tick\">{4}</text>",
            ml + pw,
            sy(y, *t),
            ml - 6.0,
            sy(y, *t) + 4.0,
            num(*t)
        ));
    }
    // The right axis has its own tick labels; the grid stays the left axis's.
    if let Some(y2) = &plot.y2 {
        for t in &y2.ticks {
            out.push_str(&format!(
                "<line x1=\"{0}\" x2=\"{1}\" y1=\"{2:.1}\" y2=\"{2:.1}\" stroke=\"#8a94a6\"/>\
                 <text x=\"{3}\" y=\"{4:.1}\" text-anchor=\"start\" class=\"tick\">{5}</text>",
                ml + pw,
                ml + pw + 4.0,
                sy(y2, *t),
                ml + pw + 6.0,
                sy(y2, *t) + 4.0,
                num(*t)
            ));
        }
    }
    if !y.log && y.min < 0.0 && y.max > 0.0 {
        out.push_str(&format!(
            "<line x1=\"{ml}\" x2=\"{}\" y1=\"{1:.1}\" y2=\"{1:.1}\" stroke=\"#4f5a6b\" stroke-opacity=\".6\"/>",
            ml + pw,
            sy(y, 0.0)
        ));
    }
    if !x.log && x.min < 0.0 && x.max > 0.0 {
        out.push_str(&format!(
            "<line x1=\"{0:.1}\" x2=\"{0:.1}\" y1=\"{mt}\" y2=\"{1}\" stroke=\"#4f5a6b\" stroke-opacity=\".6\"/>",
            sx(0.0),
            mt + ph
        ));
    }
    out.push_str(&format!("<g clip-path=\"url(#{id})\">"));
    for (i, t) in plot.traces.iter().enumerate() {
        let a = axis_of(plot, t.right);
        let mut d = String::new();
        for seg in &t.segments {
            for (k, [px, py]) in thin(seg, 1500).iter().enumerate() {
                d.push_str(&format!(
                    "{}{:.1} {:.1}",
                    if k == 0 { "M" } else { "L" },
                    sx(*px),
                    sy(a, clamp_y(a, *py))
                ));
            }
        }
        let dash = DASHES[i % DASHES.len()];
        out.push_str(&format!(
            "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.2\" stroke-linejoin=\"round\"{}/>",
            COLORS[i % COLORS.len()].0,
            if dash.is_empty() {
                String::new()
            } else {
                format!(" stroke-dasharray=\"{dash}\"")
            }
        ));
    }
    for r in &plot.ref_lines {
        let a = ref_axis(plot, r.axis);
        if r.axis == 'x' {
            out.push_str(&format!(
                "<line x1=\"{0:.1}\" x2=\"{0:.1}\" y1=\"{mt}\" y2=\"{1}\" stroke=\"{REF_COLOR}\" stroke-width=\"1.4\" stroke-dasharray=\"6 4\"/>",
                sx(r.value),
                mt + ph
            ));
        } else if r.value >= a.min && r.value <= a.max {
            out.push_str(&format!(
                "<line x1=\"{ml}\" x2=\"{0}\" y1=\"{1:.1}\" y2=\"{1:.1}\" stroke=\"{REF_COLOR}\" stroke-width=\"1.4\" stroke-dasharray=\"6 4\"/>",
                ml + pw,
                sy(a, r.value)
            ));
        }
    }
    out.push_str("</g>");
    for r in &plot.ref_lines {
        let a = ref_axis(plot, r.axis);
        let text = labelled(&r.label, r.value, &a.unit);
        let (tx, ty, anchor) = if r.axis == 'x' {
            (sx(r.value) + 4.0, mt + 12.0, "start")
        } else {
            (ml + pw - 4.0, sy(a, r.value) - 5.0, "end")
        };
        out.push_str(&format!(
            "<text x=\"{tx:.1}\" y=\"{ty:.1}\" text-anchor=\"{anchor}\" class=\"tick\" style=\"fill:{REF_COLOR}\">{}</text>",
            esc(&text)
        ));
    }
    for m in &plot.markers {
        for (i, (yv, t)) in m.ys.iter().zip(&plot.traces).enumerate() {
            let a = axis_of(plot, t.right);
            let Some(yv) = yv.filter(|v| *v >= a.min && *v <= a.max) else {
                continue;
            };
            let (cx, cy) = (sx(m.x), sy(a, yv));
            let right = cx > ml + pw * 0.7;
            out.push_str(&format!(
                "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"4\" fill=\"{0}\" stroke=\"#fff\" stroke-width=\"1.5\"/>\
                 <text x=\"{1:.1}\" y=\"{2:.1}\" text-anchor=\"{3}\" class=\"tick\" style=\"fill:{0}\">{4}</text>",
                COLORS[i % COLORS.len()].0,
                if right { cx - 7.0 } else { cx + 7.0 },
                cy - 7.0,
                if right { "end" } else { "start" },
                esc(&labelled(&m.label, yv, &a.unit))
            ));
        }
    }
    out.push_str(&format!(
        "<text x=\"{ml}\" y=\"{}\" class=\"axis\">{}</text>\
         <text x=\"{}\" y=\"{}\" text-anchor=\"end\" class=\"axis\">{}</text>",
        mt - 9.0,
        esc(&with_unit(&axis_name(spec, plot, false), &y.unit)),
        ml + pw,
        h - 4.0,
        esc(&with_unit(&spec.var, &x.unit))
    ));
    if let Some(y2) = &plot.y2 {
        out.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" text-anchor=\"end\" class=\"axis\">{}</text>",
            w - 4.0,
            mt - 9.0,
            esc(&with_unit(&axis_name(spec, plot, true), &y2.unit))
        ));
    }
    if plot.traces.len() > 1 {
        for (i, t) in plot.traces.iter().enumerate() {
            let (lx, ly) = (ml + 10.0 + i as f64 * 130.0, mt + 12.0);
            out.push_str(&format!(
                "<line x1=\"{lx}\" x2=\"{}\" y1=\"{ly}\" y2=\"{ly}\" stroke=\"{}\" stroke-width=\"2.2\"/>\
                 <text x=\"{}\" y=\"{}\" class=\"tick\">{}</text>",
                lx + 22.0,
                COLORS[i % COLORS.len()].0,
                lx + 27.0,
                ly + 4.0,
                esc(&legend_label(plot, t))
            ));
        }
    }
    out.push_str("</svg>");
    out
}

/// A legend entry: the curve, with `(right)` when two value axes could be confused.
fn legend_label(plot: &Plot, t: &lemma_plot::Trace) -> String {
    if plot.y2.is_some() && t.right {
        format!("{} (right)", t.label)
    } else {
        t.label.clone()
    }
}

/// Color definitions for the LaTeX preamble.
pub(crate) fn latex_colors() -> String {
    COLORS
        .iter()
        .enumerate()
        .map(|(i, (_, [r, g, b]))| {
            format!(
                "\\definecolor{{lemma{}}}{{RGB}}{{{r},{g},{b}}}\n",
                (b'A' + i as u8) as char
            )
        })
        .collect()
}

/// A log-axis tick label: `0.01`, `200`, or `$10^{-6}$` far from 1.
fn log_label(v: f64) -> String {
    let k = v.log10();
    if (k - k.round()).abs() < 1e-9 && !(1e-3..1e6).contains(&v) {
        format!("{{$10^{{{}}}$}}", k.round() as i64)
    } else {
        format!("{{{}}}", num(v))
    }
}

fn list(v: &[f64]) -> String {
    v.iter()
        .map(|t| format!("{t}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// `xmode=log` with the app's tick labels (not pgfplots' `10^{-2}` everywhere) and minor grid.
fn log_options(axes: &[(&str, &Axis)]) -> String {
    let mut out = String::new();
    for (name, a) in axes {
        if !a.log {
            continue;
        }
        let labels: Vec<String> = a.ticks.iter().map(|t| log_label(*t)).collect();
        out.push_str(&format!(
            "\n  {name}mode=log, log basis {name}=10, {name}ticklabels={{{}}},",
            labels.join(",")
        ));
        if !a.minor.is_empty() {
            out.push_str(&format!(" minor {name}tick={{{}}},", list(&a.minor)));
        }
    }
    out
}

const STYLES: [&str; 6] = [
    "solid",
    "dashed",
    "dotted",
    "dashdotted",
    "densely dashed",
    "loosely dotted",
];

/// The chart as a pgfplots axis; with a right axis, a second axis drawn on top of the first.
pub(crate) fn pgfplots(plot: &Plot, spec: &Spec) -> String {
    let label = |name: &str, unit: &str| {
        let math = format!("${}$", latex::math_text(name));
        if unit.is_empty() {
            math
        } else {
            format!("{math} ({})", latex::text(unit))
        }
    };
    let two = plot.y2.is_some();
    let mut out = format!(
        "\\begin{{center}}\n\\begin{{tikzpicture}}\n\\begin{{axis}}[width=0.92\\linewidth, height=6.2cm,\n  \
         xmin={}, xmax={}, ymin={}, ymax={},\n  xtick={{{}}}, ytick={{{}}},{}\n  \
         xlabel={{{}}}, ylabel={{{}}},\n  grid={}, grid style={{gray!25}}, minor grid style={{gray!12}}, axis background/.style={{fill=white}},\n  \
         legend pos=north west, legend cell align=left{}]\n",
        plot.x.min,
        plot.x.max,
        plot.y.min,
        plot.y.max,
        list(&plot.x.ticks),
        list(&plot.y.ticks),
        log_options(&[("x", &plot.x), ("y", &plot.y)]),
        label(&spec.var, &plot.x.unit),
        label(&axis_name(spec, plot, false), &plot.y.unit),
        if plot.x.minor.is_empty() && plot.y.minor.is_empty() {
            "major"
        } else {
            "both"
        },
        if two { ", axis y line*=left" } else { "" },
    );
    out.push_str(&axis_content(plot, false));
    out.push_str("\\end{axis}\n");
    if let Some(y2) = &plot.y2 {
        out.push_str(&format!(
            "\\begin{{axis}}[width=0.92\\linewidth, height=6.2cm,\n  \
             xmin={}, xmax={}, ymin={}, ymax={},\n  ytick={{{}}},{}\n  \
             axis y line*=right, axis x line=none, ylabel={{{}}},\n  \
             legend pos=north east, legend cell align=left]\n",
            plot.x.min,
            plot.x.max,
            y2.min,
            y2.max,
            list(&y2.ticks),
            log_options(&[("x", &plot.x), ("y", y2)]),
            label(&axis_name(spec, plot, true), &y2.unit),
        ));
        out.push_str(&axis_content(plot, true));
        out.push_str("\\end{axis}\n");
    }
    out.push_str("\\end{tikzpicture}\n\\end{center}\n");
    out
}

/// The curves, lines and markers of one value axis (pgfplots).
fn axis_content(plot: &Plot, right: bool) -> String {
    let mut out = String::new();
    let a = axis_of(plot, right);
    let mine: Vec<usize> = (0..plot.traces.len())
        .filter(|&i| plot.traces[i].right == right)
        .collect();
    for &i in &mine {
        for (k, seg) in plot.traces[i].segments.iter().enumerate() {
            let coords: String = thin(seg, 400)
                .iter()
                .map(|[x, y]| format!("({x:.6e},{:.6e})", clamp_y(a, *y)))
                .collect::<Vec<_>>()
                .join(" ");
            out.push_str(&format!(
                "\\addplot[color=lemma{}, {}, thick, no markers{}] coordinates {{{coords}}};\n",
                (b'A' + (i % COLORS.len()) as u8) as char,
                STYLES[i % STYLES.len()],
                if k > 0 { ", forget plot" } else { "" }
            ));
        }
    }
    if plot.traces.len() > 1 && !mine.is_empty() {
        let names: Vec<String> = mine
            .iter()
            .map(|&i| format!("${}$", latex::math_text(&plot.traces[i].label)))
            .collect();
        out.push_str(&format!("\\legend{{{}}}\n", names.join(",")));
    }
    for r in &plot.ref_lines {
        let on_this = match r.axis {
            'x' => !right,
            'r' => right,
            _ => !right,
        };
        if !on_this {
            continue;
        }
        let text = latex::text(&labelled(&r.label, r.value, &ref_axis(plot, r.axis).unit));
        if r.axis == 'x' {
            out.push_str(&format!(
                "\\draw[red!70!black, dashed, thick] (axis cs:{0},{1}) -- (axis cs:{0},{2}) node[pos=1, anchor=north west, font=\\footnotesize] {{{text}}};\n",
                r.value, a.min, a.max
            ));
        } else {
            out.push_str(&format!(
                "\\draw[red!70!black, dashed, thick] (axis cs:{1},{0}) -- (axis cs:{2},{0}) node[pos=1, anchor=south east, font=\\footnotesize] {{{text}}};\n",
                r.value, plot.x.min, plot.x.max
            ));
        }
    }
    for m in &plot.markers {
        for &i in &mine {
            let Some(yv) = m.ys[i].filter(|v| *v >= a.min && *v <= a.max) else {
                continue;
            };
            out.push_str(&format!(
                "\\addplot[only marks, mark=*, color=lemma{}, forget plot] coordinates {{({},{})}} node[pos=1, anchor=south east, font=\\footnotesize] {{{}}};\n",
                (b'A' + (i % COLORS.len()) as u8) as char,
                m.x,
                yv,
                latex::text(&labelled(&m.label, yv, &a.unit))
            ));
        }
    }
    out
}

/// Values at the bottom-axis ticks, as a Markdown table (Markdown has no drawings).
pub(crate) fn table(plot: &Plot, spec: &Spec) -> String {
    let mut out = format!("| {} |", with_unit(&spec.var, &plot.x.unit));
    for t in &plot.traces {
        out.push_str(&format!(
            " {} |",
            with_unit(&t.label, &axis_of(plot, t.right).unit)
        ));
    }
    out.push_str(&format!("\n|---|{}\n", "---:|".repeat(plot.traces.len())));
    for x in &plot.x.ticks {
        out.push_str(&format!("| {} |", num(*x)));
        for t in &plot.traces {
            let near = t
                .segments
                .iter()
                .flatten()
                .min_by(|a, b| (a[0] - x).abs().total_cmp(&(b[0] - x).abs()));
            let tol = (plot.x.max - plot.x.min).abs() * 1e-3;
            match near {
                Some([px, py]) if (px - x).abs() <= tol => {
                    // As results are shown: 4 significant digits.
                    out.push_str(&format!(" {} |", num_sig(*py, 4)));
                }
                _ => out.push_str(" — |"),
            }
        }
        out.push('\n');
    }
    if !plot.ref_lines.is_empty() || !plot.markers.is_empty() {
        out.push('\n');
    }
    for r in &plot.ref_lines {
        let name = if r.label.trim().is_empty() {
            "line"
        } else {
            r.label.trim()
        };
        out.push_str(&format!(
            "- {name}: {} = {}\n",
            match r.axis {
                'x' => spec.var.as_str(),
                'r' => "y (right axis)",
                _ => "y",
            },
            value(r.value, &ref_axis(plot, r.axis).unit)
        ));
    }
    for m in &plot.markers {
        let name = if m.label.trim().is_empty() {
            "marker"
        } else {
            m.label.trim()
        };
        let at = format!("{} = {}", spec.var, value(m.x, &plot.x.unit));
        let ys: Vec<String> = plot
            .traces
            .iter()
            .zip(&m.ys)
            .map(|(t, y)| match y {
                Some(y) => format!("{} = {}", t.label, value(*y, &axis_of(plot, t.right).unit)),
                None => format!("{} undefined", t.label),
            })
            .collect();
        out.push_str(&format!("- {name} at {at}: {}\n", ys.join(", ")));
    }
    out
}
