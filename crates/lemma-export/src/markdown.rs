//! Markdown writer: text boxes as written, calculations as `$$ \begin{aligned} … $$` blocks
//! (rendered by GitHub, GitLab, Obsidian, VS Code, Jupyter and most static-site tools).

use crate::ir::{Block, Document, Line};
use crate::latex;

fn calc(ls: &[Line], out: &mut String) {
    let mut group: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let flush = |group: &mut Vec<String>, errors: &mut Vec<String>, out: &mut String| {
        if !group.is_empty() {
            out.push_str("$$\n\\begin{aligned}\n");
            out.push_str(&group.join(" \\\\\n"));
            out.push_str("\n\\end{aligned}\n$$\n\n");
            group.clear();
        }
        for e in errors.drain(..) {
            out.push_str(&format!("> ✕ {e}\n\n"));
        }
    };
    for l in ls {
        match l {
            Line::Blank => {}
            Line::Note(t) => {
                flush(&mut group, &mut errors, out);
                out.push_str(&format!("*{}*\n\n", t.replace('*', "\\*")));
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
                    latex::line(source, pretty.as_ref(), result.as_ref(), None, false)
                        + &latex::check_mark(check.as_ref()),
                );
                group.extend(latex::step_lines(steps));
                if let Some(e) = error {
                    errors.push(format!("`{}`: {e}", source.trim().replace('`', "'")));
                }
            }
        }
    }
    flush(&mut group, &mut errors, out);
}

/// The whole document.
pub fn write(doc: &Document, engine: &str) -> String {
    let title = if doc.title.is_empty() {
        "Untitled"
    } else {
        &doc.title
    };
    let mut out = format!("# {title}\n\n*{}*\n\n", doc.settings_line());
    for (p, page) in doc.pages.iter().enumerate() {
        if p > 0 {
            out.push_str("---\n\n");
        }
        for row in page {
            for item in &row.items {
                match &item.block {
                    Block::Text(md) => {
                        let md = md.trim();
                        if !md.is_empty() {
                            out.push_str(md);
                            out.push_str("\n\n");
                        }
                    }
                    Block::Calc(ls) => calc(ls, &mut out),
                    Block::Plot(plot) => {
                        let (spec, result) = (&plot.spec, &plot.result);
                        let what = format!(
                            "*Plot of {} for {} from {} to {}*",
                            spec.traces.join(", "),
                            spec.var,
                            spec.from,
                            spec.to
                        );
                        match result {
                            Ok(p) => out.push_str(&format!(
                                "{what} (values; the HTML and LaTeX exports draw it):\n\n{}\n",
                                crate::plots::table(p, spec)
                            )),
                            Err(e) => out.push_str(&format!("{what}\n\n> ✕ {e}\n\n")),
                        }
                    }
                    Block::Figure(f) => out.push_str(&format!(
                        "*Figure: {}* (the HTML, LaTeX, PDF and Word exports draw it)\n\n",
                        if f.description.is_empty() {
                            "a geometry figure"
                        } else {
                            f.description.as_str()
                        }
                    )),
                    Block::Proof(p) => proof(p, &mut out),
                }
            }
        }
    }
    out.push_str(&format!(
        "<sub>Calculated with MathForge (engine {engine}), free and open source.</sub>\n"
    ));
    out
}

/// A proof as Given / Prove lines and a numbered table (or its paragraph).
fn proof(p: &crate::figures::ProofBlock, out: &mut String) {
    let cell = |s: &str| s.replace('|', "\\|").replace('\n', " ");
    if !p.given.is_empty() {
        out.push_str(&format!("**Given:** {}\n\n", p.given.join("; ")));
    }
    if !p.prove.is_empty() {
        out.push_str(&format!("**Prove:** {}\n\n", p.prove));
    }
    match &p.paragraph {
        Some(text) => out.push_str(&format!("{text}\n\n")),
        None => {
            out.push_str("| # | Statement | Reason |\n|---|---|---|\n");
            for (n, s, r) in crate::figures::rows(p) {
                out.push_str(&format!("| {n} | {} | {} |\n", cell(s), cell(r)));
            }
            out.push('\n');
        }
    }
}
