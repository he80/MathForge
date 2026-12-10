//! LaTeX writer. The output uses only `amsmath`, `amssymb`, `xcolor`, `geometry` and
//! `hyperref`, and maps Greek letters and symbols to macros, so it compiles with pdflatex as
//! well as xelatex and lualatex. Variables are italic, units upright (`\mathrm`), as on screen.

use crate::ir::{Block, Document, Line};
use crate::md_parse::{Inline, MdBlock, parse};
use lemma_core::pretty::Pretty;

fn greek(c: char) -> Option<&'static str> {
    Some(match c {
        'α' => "\\alpha",
        'β' => "\\beta",
        'γ' => "\\gamma",
        'δ' => "\\delta",
        'ε' => "\\varepsilon",
        'ϵ' => "\\epsilon",
        'ζ' => "\\zeta",
        'η' => "\\eta",
        'θ' => "\\theta",
        'ϑ' => "\\vartheta",
        'ι' => "\\iota",
        'κ' => "\\kappa",
        'λ' => "\\lambda",
        'μ' | 'µ' => "\\mu",
        'ν' => "\\nu",
        'ξ' => "\\xi",
        'π' => "\\pi",
        'ρ' => "\\rho",
        'σ' => "\\sigma",
        'ς' => "\\varsigma",
        'τ' => "\\tau",
        'υ' => "\\upsilon",
        'φ' => "\\varphi",
        'ϕ' => "\\phi",
        'χ' => "\\chi",
        'ψ' => "\\psi",
        'ω' => "\\omega",
        'Γ' => "\\Gamma",
        'Δ' => "\\Delta",
        'Θ' => "\\Theta",
        'Λ' => "\\Lambda",
        'Ξ' => "\\Xi",
        'Π' => "\\Pi",
        'Σ' => "\\Sigma",
        'Φ' => "\\Phi",
        'Ψ' => "\\Psi",
        'Ω' => "\\Omega",
        'ħ' => "\\hbar",
        _ => return None,
    })
}

fn symbol(c: char) -> Option<&'static str> {
    Some(match c {
        '·' | '⋅' => "\\cdot",
        '×' => "\\times",
        '÷' => "\\div",
        '≈' => "\\approx",
        '⇔' => "\\Leftrightarrow",
        '⇒' => "\\Rightarrow",
        '≤' => "\\le",
        '≥' => "\\ge",
        '≠' => "\\ne",
        '≡' => "\\equiv",
        '≟' => "\\stackrel{?}{=}",
        '→' => "\\rightarrow",
        '∞' => "\\infty",
        '□' => "\\square",
        '±' => "\\pm",
        '√' => "\\surd",
        '≅' => "\\cong",
        '∠' => "\\angle",
        '△' => "\\triangle",
        '∥' => "\\parallel",
        '⊥' => "\\perp",
        'ℓ' => "\\ell",
        '⊙' => "\\odot",
        '∼' => "\\sim",
        '↔' => "\\leftrightarrow",
        _ => return None,
    })
}

fn superscript(c: char) -> Option<char> {
    Some(match c {
        '⁰' => '0',
        '¹' => '1',
        '²' => '2',
        '³' => '3',
        '⁴' => '4',
        '⁵' => '5',
        '⁶' => '6',
        '⁷' => '7',
        '⁸' => '8',
        '⁹' => '9',
        '⁻' => '-',
        _ => return None,
    })
}

fn subscript(c: char) -> Option<char> {
    ('₀'..='₉')
        .contains(&c)
        .then(|| char::from(b'0' + (c as u32 - '₀' as u32) as u8))
}

/// Text in math mode: macros for Greek and symbols, `^{…}` for superscript runs, `_{…}` for
/// subscript digits, escapes for LaTeX specials.
pub fn math_text(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let word = |out: &mut String, m: &str| {
        out.push_str(m);
        out.push(' ');
    };
    while i < cs.len() {
        let c = cs[i];
        if superscript(c).is_some() || subscript(c).is_some() {
            let (marker, f): (char, fn(char) -> Option<char>) = if superscript(c).is_some() {
                ('^', superscript)
            } else {
                ('_', subscript)
            };
            let mut run = String::new();
            while let Some(d) = cs.get(i).copied().and_then(f) {
                run.push(d);
                i += 1;
            }
            out.push_str(&format!("{marker}{{{run}}}"));
            continue;
        }
        match c {
            _ if greek(c).is_some() => word(&mut out, greek(c).unwrap_or_default()),
            _ if symbol(c).is_some() => word(&mut out, symbol(c).unwrap_or_default()),
            '−' => out.push('-'),
            '°' => out.push_str("{}^{\\circ}"),
            '′' => out.push('\''),
            '%' | '#' | '$' | '&' | '_' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            '\\' => word(&mut out, "\\backslash"),
            '~' => word(&mut out, "\\sim"),
            '^' => out.push_str("\\hat{}"),
            c if c.is_ascii() => out.push(c),
            c => out.push_str(&format!("\\text{{{c}}}")),
        }
        i += 1;
    }
    out.trim_end().to_string()
}

/// Text in text mode, safe for pdflatex.
pub fn text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' | '}' | '#' | '$' | '%' | '&' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '·' => out.push_str("\\textperiodcentered{}"),
            '°' => out.push_str("\\textdegree{}"),
            '×' => out.push_str("\\texttimes{}"),
            '−' => out.push_str("\\textminus{}"),
            c if superscript(c).is_some() => {
                out.push_str(&format!(
                    "\\textsuperscript{{{}}}",
                    superscript(c).unwrap_or('?')
                ));
            }
            c if subscript(c).is_some() => {
                out.push_str(&format!(
                    "\\textsubscript{{{}}}",
                    subscript(c).unwrap_or('?')
                ));
            }
            c if greek(c).is_some() || symbol(c).is_some() => {
                let m = greek(c).or(symbol(c)).unwrap_or_default();
                out.push_str(&format!("\\ensuremath{{{m}}}"));
            }
            c => out.push(c),
        }
    }
    out
}

fn function(name: &str) -> String {
    match name {
        "sin" | "cos" | "tan" | "sinh" | "cosh" | "tanh" | "ln" | "log" | "exp" => {
            format!("\\{name}")
        }
        "asin" => "\\arcsin".into(),
        "acos" => "\\arccos".into(),
        "atan" => "\\arctan".into(),
        _ => format!("\\operatorname{{{}}}", math_text(name)),
    }
}

fn unit(u: &str) -> String {
    if u == "°" {
        "{}^{\\circ}".into()
    } else {
        format!("\\,\\mathrm{{{}}}", math_text(u))
    }
}

/// A display tree as LaTeX math.
pub fn pretty(p: &Pretty) -> String {
    match p {
        Pretty::Text(kind, s) => match *kind {
            "id" if s.chars().count() > 1 && s.chars().all(char::is_alphabetic) => {
                format!("\\mathit{{{}}}", math_text(s))
            }
            "unit" => unit(s),
            "fn" => function(s),
            "word" => format!(r"\quad\text{{{s}}}\quad"),
            "const" if s == "e" => "\\mathrm{e}".into(),
            "op" if s == "," => ",\\,".into(),
            "big" if s == "∫" => "\\int".into(),
            "big" => "\\sum".into(),
            _ => math_text(s),
        },
        Pretty::Row(items) => items.iter().map(pretty).collect::<Vec<_>>().join(" "),
        Pretty::Frac(a, b) => format!("\\frac{{{}}}{{{}}}", pretty(a), pretty(b)),
        Pretty::Sup(a, b) => format!("{{{}}}^{{{}}}", pretty(a), pretty(b)),
        Pretty::Sub(a, b) => {
            let sub = match b.as_ref() {
                Pretty::Text(_, s) if s.chars().count() > 1 => {
                    format!("\\mathrm{{{}}}", math_text(s))
                }
                other => pretty(other),
            };
            format!("{{{}}}_{{{sub}}}", pretty(a))
        }
        Pretty::Sqrt(a) => format!("\\sqrt{{{}}}", pretty(a)),
        Pretty::Paren(a) => format!("\\left( {} \\right)", pretty(a)),
        Pretty::Abs(a) => format!("\\left| {} \\right|", pretty(a)),
    }
}

/// A result value (`50 MPa`, `8.33×10⁶ mm⁴`, `true`) as LaTeX math.
pub fn value(v: &str) -> String {
    let (num, rest) = v.split_once(' ').unwrap_or((v, ""));
    let numeric = num
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit() || c == '-' || c == '−' || c == '.')
        && num
            .chars()
            .all(|c| c.is_ascii_digit() || ".-−×".contains(c) || superscript(c).is_some());
    if !numeric {
        return format!("\\text{{{}}}", text(v));
    }
    let mut out = math_text(num);
    if !rest.is_empty() {
        out.push_str(&unit(rest));
    }
    out
}

/// A name in a sentence (`x`, `σ_y`): italic, its subscript upright.
fn name_tex(name: &str) -> String {
    match name.split_once('_') {
        Some((base, sub)) => format!(
            r"{}_{{\mathrm{{{}}}}}",
            text(base),
            text(&sub.replace('_', ","))
        ),
        None => text(name),
    }
}

/// `&` goes before the first top-level `=` or relation, so a box's lines align on it.
fn aligned(p: &Pretty) -> (String, bool) {
    if let Pretty::Row(items) = p {
        if let Some(k) = items
            .iter()
            .position(|x| matches!(x, Pretty::Text("eq" | "rel", _)))
        {
            let head = items[..k].iter().map(pretty).collect::<Vec<_>>().join(" ");
            let tail = items[k..].iter().map(pretty).collect::<Vec<_>>().join(" ");
            return (format!("{head} &{tail}"), true);
        }
    }
    (pretty(p), false)
}

/// One calculation line for an `align*` / `aligned` environment.
pub(crate) fn line(
    source: &str,
    pretty_tree: Option<&Pretty>,
    result: Option<&(&'static str, String)>,
    error: Option<&str>,
    with_error: bool,
) -> String {
    let (mut out, mut has_amp) = match pretty_tree {
        Some(p) => aligned(p),
        None => (
            format!("&\\text{{\\texttt{{{}}}}}", text(source.trim())),
            true,
        ),
    };
    if let Some((rel, v)) = result {
        if v == "true" || v == "false" {
            out.push_str(if v == "true" {
                " \\quad \\checkmark"
            } else {
                " \\quad \\text{false}"
            });
        } else {
            let rel = match *rel {
                "≈" => "\\approx",
                "⇒" => "\\;\\Rightarrow\\;",
                _ => "=",
            };
            let amp = if has_amp { "" } else { "&" };
            has_amp = true;
            // A sentence (`x = 2`): its `=` stays a relation, not text.
            let sentence = [(" = ", "="), (" ≈ ", r"\approx")]
                .iter()
                .find_map(|(sep, tex)| v.split_once(sep).map(|(n, val)| (n, *tex, val)));
            let shown = match sentence {
                Some((name, tex, val)) => format!("{} {tex} {}", name_tex(name), value(val)),
                None => value(v),
            };
            out.push_str(&format!(" {amp}{rel} {shown}"));
        }
    }
    if !has_amp {
        out.insert(0, '&');
    }
    if let (Some(e), true) = (error, with_error) {
        out.push_str(&format!(
            " \\quad \\text{{\\color{{red}}\\footnotesize {}}}",
            text(e)
        ));
    }
    out
}

/// The working of a solved equation, one line per step, aligned on `=` with the equation.
pub(crate) fn step_lines(steps: &[(String, Pretty)]) -> Vec<String> {
    steps
        .iter()
        .map(|(why, p)| {
            let (mut out, has_amp) = aligned(p);
            if !has_amp {
                out.insert(0, '&');
            }
            out.push_str(&format!(
                r" \quad \text{{\footnotesize\itshape {}}}",
                text(why)
            ));
            out
        })
        .collect()
}

/// The verdict on a step of working: `\checkmark`, or `\times` with the hint.
pub(crate) fn check_mark(check: Option<&(bool, Option<String>)>) -> String {
    match check {
        Some((true, _)) => r" \quad \checkmark".into(),
        Some((false, hint)) => format!(
            r" \quad \times\ \text{{\footnotesize {}}}",
            text(
                hint.as_deref()
                    .unwrap_or("does not follow from the line above")
            )
        ),
        None => String::new(),
    }
}

fn inline(items: &[Inline]) -> String {
    items
        .iter()
        .map(|i| match i {
            Inline::Text(s) => text(s),
            Inline::Code(s) => format!("\\texttt{{{}}}", text(s)),
            Inline::Bold(v) => format!("\\textbf{{{}}}", inline(v)),
            Inline::Italic(v) => format!("\\emph{{{}}}", inline(v)),
            Inline::Link(label, href) => {
                let href = href.replace('\\', "").replace(['{', '}'], "");
                let href = href.replace('#', "\\#").replace('%', "\\%");
                format!("\\href{{{href}}}{{{}}}", text(label))
            }
        })
        .collect()
}

fn lines(ls: &[Vec<Inline>]) -> String {
    ls.iter()
        .map(|l| inline(l))
        .collect::<Vec<_>>()
        .join(" \\\\\n")
}

fn markdown(source: &str, out: &mut String) {
    for b in parse(source) {
        match b {
            MdBlock::Heading(level, t) => {
                let cmd = ["section", "subsection", "subsubsection"][(level as usize - 1).min(2)];
                out.push_str(&format!("\\{cmd}*{{{}}}\n", inline(&t)));
            }
            MdBlock::Para(ls) => out.push_str(&format!("{}\n\n", lines(&ls))),
            MdBlock::List(ordered, items) => {
                let env = if ordered { "enumerate" } else { "itemize" };
                out.push_str(&format!("\\begin{{{env}}}\n"));
                for item in items {
                    out.push_str(&format!("  \\item {}\n", inline(&item)));
                }
                out.push_str(&format!("\\end{{{env}}}\n"));
            }
            MdBlock::Quote(ls) => {
                out.push_str(&format!(
                    "\\begin{{quote}}\n{}\n\\end{{quote}}\n",
                    lines(&ls)
                ));
            }
            MdBlock::Rule => out.push_str("\\par\\noindent\\rule{\\linewidth}{0.4pt}\\par\n"),
        }
    }
}

fn calc(ls: &[Line], out: &mut String) {
    let mut group: Vec<String> = Vec::new();
    let flush = |group: &mut Vec<String>, out: &mut String| {
        if !group.is_empty() {
            out.push_str("\\begin{align*}\n");
            out.push_str(&group.join(" \\\\\n"));
            out.push_str("\n\\end{align*}\n");
            group.clear();
        }
    };
    for l in ls {
        match l {
            Line::Blank => {}
            Line::Note(t) => {
                flush(&mut group, out);
                out.push_str(&format!("\\textit{{{}}}\\par\n", text(t)));
            }
            Line::Math {
                source,
                pretty,
                result,
                error,
                check,
                steps,
            } => {
                group.push(
                    line(
                        source,
                        pretty.as_ref(),
                        result.as_ref(),
                        error.as_deref(),
                        true,
                    ) + &check_mark(check.as_ref()),
                );
                group.extend(step_lines(steps));
            }
        }
    }
    flush(&mut group, out);
}

fn has_plots(doc: &Document) -> bool {
    doc.pages
        .iter()
        .flatten()
        .flat_map(|r| &r.items)
        .any(|i| matches!(i.block, Block::Plot(_)))
}

fn has_figures(doc: &Document) -> bool {
    doc.pages
        .iter()
        .flatten()
        .flat_map(|r| &r.items)
        .any(|i| matches!(i.block, Block::Figure(_)))
}

/// A proof: Given and Prove, then a numbered `tabular` (or the paragraph).
fn proof(p: &crate::figures::ProofBlock, out: &mut String) {
    if !p.given.is_empty() {
        out.push_str(&format!(
            "\\textbf{{Given:}} {}\\par\n",
            text(&p.given.join("; "))
        ));
    }
    if !p.prove.is_empty() {
        out.push_str(&format!("\\textbf{{Prove:}} {}\\par\n", text(&p.prove)));
    }
    match &p.paragraph {
        Some(t) => out.push_str(&format!("{}\\par\n", text(t))),
        None => {
            out.push_str("\\begin{tabular}{|r|p{0.5\\linewidth}|p{0.32\\linewidth}|}\n\\hline\n\\# & \\textbf{Statement} & \\textbf{Reason} \\\\ \\hline\n");
            for (n, s, r) in crate::figures::rows(p) {
                out.push_str(&format!("{n} & {} & {} \\\\ \\hline\n", text(s), text(r)));
            }
            out.push_str("\\end{tabular}\\par\n");
        }
    }
}

/// The whole document. `source` names the file it came from (for the header comment).
pub fn write(doc: &Document, source: &str, engine: &str) -> String {
    let paper = if doc.unit_system == "US" {
        "letterpaper"
    } else {
        "a4paper"
    };
    let mut out = format!(
        "% Generated by MathForge (engine {engine}) from {}.\n\
         % Compiles with pdflatex, xelatex or lualatex.\n\
         \\documentclass[11pt]{{article}}\n\
         \\usepackage[{paper},margin=2cm]{{geometry}}\n\
         \\usepackage{{amsmath,amssymb}}\n\
         \\usepackage{{xcolor}}\n\
         \\usepackage[hidelinks]{{hyperref}}\n\
         {}\
         \\setlength{{\\parindent}}{{0pt}}\n\
         \\setlength{{\\parskip}}{{0.5em}}\n\
         \\begin{{document}}\n\n\
         {{\\LARGE\\bfseries {}\\par}}\n\
         {{\\small {}\\par}}\n\
         \\medskip\\hrule\\medskip\n\n",
        source.replace(['\n', '\r'], " "),
        if has_plots(doc) {
            format!(
                "\\usepackage{{pgfplots}}\n\\pgfplotsset{{compat=1.16}}\n{}",
                crate::plots::latex_colors()
            )
        } else if has_figures(doc) {
            "\\usepackage{tikz}\n".to_string()
        } else {
            String::new()
        },
        text(if doc.title.is_empty() {
            "Untitled"
        } else {
            &doc.title
        }),
        text(&doc.settings_line()),
    );
    for (p, page) in doc.pages.iter().enumerate() {
        if p > 0 {
            out.push_str("\\newpage\n");
        }
        for row in page {
            let n = row.items.len();
            let total: f64 = row.items.iter().map(|i| i.width).sum::<f64>().max(1e-9);
            let usable = 1.0 - 0.04 * (n as f64 - 1.0);
            for (k, item) in row.items.iter().enumerate() {
                let mut body = String::new();
                match &item.block {
                    Block::Text(md) => markdown(md, &mut body),
                    Block::Calc(ls) => calc(ls, &mut body),
                    Block::Figure(f) => body.push_str(&crate::figures::tikz(f)),
                    Block::Proof(p) => proof(p, &mut body),
                    Block::Plot(plot) => match &plot.result {
                        Ok(p) => body.push_str(&crate::plots::pgfplots(p, &plot.spec)),
                        Err(e) => body.push_str(&format!(
                            "\\textit{{\\color{{red}}Plot of {}: {}}}\\par\n",
                            text(&plot.spec.traces.join(", ")),
                            text(e)
                        )),
                    },
                }
                if n == 1 {
                    out.push_str(&body);
                } else {
                    let w = item.width / total * usable;
                    out.push_str(&format!(
                        "\\begin{{minipage}}[t]{{{w:.3}\\linewidth}}\n{body}\\end{{minipage}}"
                    ));
                    out.push_str(if k + 1 < n { "\\hfill\n" } else { "\n" });
                }
            }
            if n > 1 {
                out.push_str("\\par\\medskip\n");
            }
            out.push('\n');
        }
    }
    out.push_str(&format!(
        "\\vfill{{\\footnotesize\\color{{gray}} Calculated with MathForge (engine {engine}), free and open source.\\par}}\n\\end{{document}}\n"
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use lemma_core::pretty::region;

    fn tex(s: &str) -> String {
        pretty(&region(
            &lemma_core::linear::parse_region(s).expect("parses"),
        ))
    }

    #[test]
    fn math() {
        assert_eq!(tex("σ := F/A="), "\\sigma = \\frac{F}{A}");
        assert_eq!(
            tex("δ := P·L³/(3·E·I)="),
            "\\delta = \\frac{P \\cdot {L}^{3}}{3 E \\cdot I}"
        );
        assert_eq!(
            tex("σ_y := 250[MPa]"),
            "{\\sigma}_{y} = 250 \\,\\mathrm{MPa}"
        );
        assert_eq!(tex("M_max := 3="), "{M}_{\\mathrm{max}} = 3");
        assert_eq!(tex("sin(30°)="), "\\sin \\left( 30 {}^{\\circ} \\right)");
        assert_eq!(tex("(□)/(□)="), "\\frac{\\square}{\\square}");
    }

    #[test]
    fn values_and_text() {
        assert_eq!(value("50 MPa"), "50\\,\\mathrm{MPa}");
        assert_eq!(
            value("8.33×10⁶ mm⁴"),
            "8.33\\times 10^{6}\\,\\mathrm{mm^{4}}"
        );
        assert_eq!(value("25 kN·m"), "25\\,\\mathrm{kN\\cdot m}");
        assert_eq!(value("−3 °C"), "-3\\,\\mathrm{{}^{\\circ}C}");
        assert_eq!(value("true"), "\\text{true}");
        assert_eq!(
            text("50% of σ & $x_1"),
            "50\\% of \\ensuremath{\\sigma} \\& \\$x\\_1"
        );
    }

    #[test]
    fn aligned_lines() {
        let p = region(&lemma_core::linear::parse_region("σ := F/A=").expect("parses"));
        let l = line(
            "σ = F/A",
            Some(&p),
            Some(&("=", "50 MPa".into())),
            None,
            true,
        );
        assert_eq!(l, "\\sigma &= \\frac{F}{A} = 50\\,\\mathrm{MPa}");
        let p = region(&lemma_core::linear::parse_region("F/A=").expect("parses"));
        let l = line(
            "F/A ==",
            Some(&p),
            Some(&("≈", "7252 psi".into())),
            None,
            true,
        );
        assert_eq!(l, "\\frac{F}{A} &\\approx 7252\\,\\mathrm{psi}");
    }
}
