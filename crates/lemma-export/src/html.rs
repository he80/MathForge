//! HTML writer: one self-contained page (no scripts, no network), math as MathML, which every
//! current browser renders. Print it to get a PDF. All text is escaped; links are http(s) only.

use crate::ir::{Block, Document, Line};
use crate::md_parse::{Inline, MdBlock, parse};
use lemma_core::pretty::Pretty;

/// Escapes text for HTML content and attribute values.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// A display tree as MathML.
pub fn mathml(p: &Pretty) -> String {
    match p {
        Pretty::Text(kind, s) => {
            let s = esc(s);
            match *kind {
                "id" if s.chars().count() == 1 => format!("<mi>{s}</mi>"),
                "id" => format!("<mi class=\"v\">{s}</mi>"),
                "num" => format!("<mn>{s}</mn>"),
                "unit" if s == "°" => "<mo lspace=\"0\" rspace=\"0\">°</mo>".into(),
                "unit" => format!(
                    "<mspace width=\"0.2em\"></mspace><mi mathvariant=\"normal\" class=\"u\">{s}</mi>"
                ),
                "fn" => format!("<mi>{s}</mi><mo>&#x2061;</mo>"),
                "word" => format!(
                    "<mspace width=\"1em\"></mspace><mtext>{s}</mtext><mspace width=\"1em\"></mspace>"
                ),
                "const" if s == "e" => "<mi mathvariant=\"normal\">e</mi>".into(),
                "const" => format!("<mi>{s}</mi>"),
                "hole" => "<mi class=\"hole\">□</mi>".into(),
                "big" => format!("<mo largeop=\"true\">{s}</mo>"),
                _ => format!("<mo>{s}</mo>"),
            }
        }
        Pretty::Row(items) => format!(
            "<mrow>{}</mrow>",
            items.iter().map(mathml).collect::<String>()
        ),
        Pretty::Frac(a, b) => format!("<mfrac>{}{}</mfrac>", group(a), group(b)),
        Pretty::Sup(a, b) => format!("<msup>{}{}</msup>", group(a), group(b)),
        Pretty::Sub(a, b) => {
            let sub = match b.as_ref() {
                Pretty::Text(_, s) if s.chars().count() > 1 => {
                    format!("<mi mathvariant=\"normal\">{}</mi>", esc(s))
                }
                other => group(other),
            };
            format!("<msub>{}{sub}</msub>", group(a))
        }
        Pretty::Sqrt(a) => format!("<msqrt>{}</msqrt>", mathml(a)),
        Pretty::Paren(a) => format!(
            "<mrow><mo lspace=\"0\" rspace=\"0\">(</mo>{}<mo lspace=\"0\" rspace=\"0\">)</mo></mrow>",
            mathml(a)
        ),
        Pretty::Abs(a) => format!("<mrow><mo>|</mo>{}<mo>|</mo></mrow>", mathml(a)),
    }
}

fn group(p: &Pretty) -> String {
    match p {
        Pretty::Row(_) => mathml(p),
        other => format!("<mrow>{}</mrow>", mathml(other)),
    }
}

fn inline(items: &[Inline]) -> String {
    items
        .iter()
        .map(|i| match i {
            Inline::Text(s) => esc(s),
            Inline::Code(s) => format!("<code>{}</code>", esc(s)),
            Inline::Bold(v) => format!("<strong>{}</strong>", inline(v)),
            Inline::Italic(v) => format!("<em>{}</em>", inline(v)),
            Inline::Link(label, href) => {
                format!("<a href=\"{}\">{}</a>", esc(href), esc(label))
            }
        })
        .collect()
}

fn lines(ls: &[Vec<Inline>]) -> String {
    ls.iter()
        .map(|l| inline(l))
        .collect::<Vec<_>>()
        .join("<br>")
}

fn markdown(source: &str) -> String {
    let mut out = String::from("<div class=\"md\">");
    for b in parse(source) {
        out.push_str(&match b {
            MdBlock::Heading(level, t) => format!("<h{l}>{}</h{l}>", inline(&t), l = level + 1),
            MdBlock::Para(ls) => format!("<p>{}</p>", lines(&ls)),
            MdBlock::List(ordered, items) => {
                let tag = if ordered { "ol" } else { "ul" };
                let lis: String = items
                    .iter()
                    .map(|i| format!("<li>{}</li>", inline(i)))
                    .collect();
                format!("<{tag}>{lis}</{tag}>")
            }
            MdBlock::Quote(ls) => format!("<blockquote>{}</blockquote>", lines(&ls)),
            MdBlock::Rule => "<hr>".into(),
        });
    }
    out.push_str("</div>");
    out
}

fn calc(ls: &[Line]) -> String {
    let mut out = String::from("<div class=\"calc\">");
    for l in ls {
        match l {
            Line::Blank => out.push_str("<div class=\"gap\"></div>"),
            Line::Note(t) => out.push_str(&format!("<p class=\"note\">{}</p>", esc(t))),
            Line::Math {
                source,
                pretty,
                result,
                error,
                check,
                steps,
            } => {
                out.push_str("<div class=\"line\">");
                match pretty {
                    Some(p) => {
                        out.push_str(&format!("<math displaystyle=\"true\">{}</math>", mathml(p)))
                    }
                    None => out.push_str(&format!("<code>{}</code>", esc(source.trim()))),
                }
                if let Some((rel, v)) = result {
                    out.push_str(&format!("<span class=\"res\">{rel} {}</span>", esc(v)));
                }
                match check {
                    Some((true, _)) => out.push_str("<span class=\"check ok\">✓</span>"),
                    Some((false, hint)) => out.push_str(&format!(
                        "<span class=\"check no\">✗ {}</span>",
                        esc(hint
                            .as_deref()
                            .unwrap_or("does not follow from the line above"))
                    )),
                    None => {}
                }
                if let Some(e) = error {
                    out.push_str(&format!("<span class=\"err\">{}</span>", esc(e)));
                }
                out.push_str("</div>");
                for (why, p) in steps {
                    out.push_str(&format!(
                        "<div class=\"line step\"><math displaystyle=\"true\">{}</math><span class=\"why\">{}</span></div>",
                        mathml(p),
                        esc(why)
                    ));
                }
            }
        }
    }
    out.push_str("</div>");
    out
}

const STYLE: &str = "
body { margin: 0; background: #eef0f4; color: #1b2330; font: 15px/1.5 'Segoe UI', system-ui, sans-serif; }
main { max-width: 60rem; margin: 2rem auto; background: #fff; padding: 2.5rem 3rem; box-shadow: 0 2px 12px rgb(0 0 0 / .08); }
header { border-bottom: 1.5px solid #222; margin-bottom: 1.2rem; padding-bottom: .4rem; }
header h1 { margin: 0; font-size: 1.8rem; }
.meta, footer { color: #6b7686; font-size: .8rem; }
footer { border-top: 1px solid #ddd; margin-top: 2rem; padding-top: .4rem; }
.check { margin-left: 1.2rem; font-size: .85rem; }
.step { padding-left: 1.5rem; }
.why { margin-left: 1.2rem; font-size: .85rem; font-style: italic; color: #57606a; }
.check.ok { color: #1a7f37; }
.check.no { color: #c00000; }
.row { display: flex; gap: 1.5rem; align-items: flex-start; margin-bottom: 1rem; }
.item { min-width: 0; }
.calc { border-left: 3px solid #d5dbe5; padding-left: .9rem; }
.line { display: flex; align-items: center; flex-wrap: wrap; gap: .3rem 1rem; min-height: 2rem; }
math { font-family: 'Cambria Math', 'STIX Two Math', 'Latin Modern Math', math; font-size: 1.25rem; }
mi.v { font-style: italic; }
.u { color: #0d7a5e; }
.hole { color: #2f6fdb; }
.res { color: #1f56b3; font: 600 1.15rem 'Cambria Math', 'STIX Two Math', serif; }
.err { color: #c62f3a; font-size: .85rem; }
svg.plot { display: block; width: 100%; max-width: 44rem; height: auto; break-inside: avoid; }
svg.plot .tick { font: 11px 'Segoe UI', system-ui, sans-serif; fill: #6b7686; }
svg.plot .axis { font: italic 13px Cambria, 'STIX Two Text', serif; fill: #1b2330; }
svg.figure { display: block; width: 100%; height: auto; break-inside: avoid; font-family: Cambria, 'STIX Two Text', serif; }
.proof table { border-collapse: collapse; width: 100%; break-inside: avoid; }
.proof th, .proof td { border: 1px solid #d5dbe5; padding: 0.2rem 0.5rem; text-align: left; vertical-align: top; }
.proof th { color: #6b7686; font-weight: 600; }
.note { font-style: italic; color: #6b7686; margin: .3rem 0; }
.gap { height: .5rem; }
.md h2, .md h3, .md h4 { margin: .2rem 0 .4rem; }
.md blockquote { border-left: 3px solid #2f6fdb; margin: .4rem 0; padding-left: .8rem; }
.page-break { break-after: page; border: 0; border-top: 1px dashed #ccc; margin: 2rem 0; }
@media print {
  body { background: #fff; }
  main { box-shadow: none; margin: 0; padding: 0; max-width: none; }
  .calc, .line { break-inside: avoid; }
  .page-break { border: 0; margin: 0; }
}
";

/// The whole page.
pub fn write(doc: &Document, engine: &str) -> String {
    let title = esc(if doc.title.is_empty() {
        "Untitled"
    } else {
        &doc.title
    });
    let mut body = String::new();
    for (p, page) in doc.pages.iter().enumerate() {
        if p > 0 {
            body.push_str("<hr class=\"page-break\">\n");
        }
        for row in page {
            body.push_str("<div class=\"row\">");
            for item in &row.items {
                let basis = (item.width * 100.0).clamp(10.0, 100.0);
                body.push_str(&format!(
                    "<div class=\"item\" style=\"flex: 0 1 {basis:.1}%\">{}</div>",
                    match &item.block {
                        Block::Text(md) => markdown(md),
                        Block::Calc(ls) => calc(ls),
                        Block::Plot(plot) => match &plot.result {
                            Ok(p) => crate::plots::svg(p, &plot.spec),
                            Err(e) => format!("<p class=\"err\">Plot: {}</p>", esc(e)),
                        },
                        Block::Figure(f) => crate::figures::svg(f),
                        Block::Proof(p) => proof(p),
                    }
                ));
            }
            body.push_str("</div>\n");
        }
    }
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"generator\" content=\"MathForge {engine}\">\n<title>{title}</title>\n\
         <style>{STYLE}</style>\n</head>\n<body>\n<main>\n\
         <header><h1>{title}</h1><div class=\"meta\">{}</div></header>\n{body}\
         <footer>Calculated with MathForge (engine {engine}), free and open source.</footer>\n\
         </main>\n</body>\n</html>\n",
        esc(&doc.settings_line())
    )
}

/// A proof: Given and Prove, then a numbered two-column table (or the paragraph).
fn proof(p: &crate::figures::ProofBlock) -> String {
    let mut out = String::from("<div class=\"proof\">");
    if !p.given.is_empty() {
        out.push_str(&format!(
            "<p><b>Given:</b> {}</p>",
            esc(&p.given.join("; "))
        ));
    }
    if !p.prove.is_empty() {
        out.push_str(&format!("<p><b>Prove:</b> {}</p>", esc(&p.prove)));
    }
    match &p.paragraph {
        Some(text) => out.push_str(&format!("<p>{}</p>", esc(text))),
        None => {
            out.push_str("<table><thead><tr><th scope=\"col\">#</th><th scope=\"col\">Statement</th><th scope=\"col\">Reason</th></tr></thead><tbody>");
            for (n, s, r) in crate::figures::rows(p) {
                out.push_str(&format!(
                    "<tr><td>{n}</td><td>{}</td><td>{}</td></tr>",
                    esc(s),
                    esc(r)
                ));
            }
            out.push_str("</tbody></table>");
        }
    }
    out.push_str("</div>");
    out
}
