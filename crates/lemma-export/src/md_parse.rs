//! The Markdown subset of text boxes, parsed the same way as the app's renderer
//! (`app/src/markdown.tsx`), so exports show what the screen shows: `#`–`###` headings,
//! paragraphs (single line breaks kept), `**bold**`, `*italic*`, `_italic_`, `` `code` ``,
//! `[links](https://…)`, `-`/`*` lists, `1.` lists, `>` quotes and `---`.

/// Inline content.
#[derive(Debug, PartialEq)]
pub enum Inline {
    Text(String),
    Code(String),
    Bold(Vec<Inline>),
    Italic(Vec<Inline>),
    /// Label and an `http(s)` address.
    Link(String, String),
}

/// A block.
#[derive(Debug, PartialEq)]
pub enum MdBlock {
    /// Level 1–3.
    Heading(u8, Vec<Inline>),
    /// Lines of one paragraph.
    Para(Vec<Vec<Inline>>),
    /// Ordered?, items.
    List(bool, Vec<Vec<Inline>>),
    /// Lines of one quote.
    Quote(Vec<Vec<Inline>>),
    Rule,
}

/// Position of the closing `pat` after `from`, if the text in between is acceptable.
fn closing(cs: &[char], from: usize, pat: &[char], ok: impl Fn(char) -> bool) -> Option<usize> {
    let mut j = from;
    while j + pat.len() <= cs.len() {
        if cs[j..j + pat.len()] == *pat {
            return (j > from).then_some(j);
        }
        if !ok(cs[j]) {
            return None;
        }
        j += 1;
    }
    None
}

/// Inline spans, tried in the same order as the app: code, bold, italic, link.
pub fn inline(s: &str) -> Vec<Inline> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    let span = |a: usize, b: usize| cs[a..b].iter().collect::<String>();
    while i < cs.len() {
        let c = cs[i];
        let mut found: Option<(Inline, usize)> = None;
        if c == '`' {
            if let Some(j) = closing(&cs, i + 1, &['`'], |_| true) {
                found = Some((Inline::Code(span(i + 1, j)), j + 1));
            }
        }
        if found.is_none() && c == '*' && cs.get(i + 1) == Some(&'*') {
            if let Some(j) = closing(&cs, i + 2, &['*', '*'], |c| c != '*') {
                found = Some((Inline::Bold(inline(&span(i + 2, j))), j + 2));
            }
        }
        if found.is_none() && (c == '*' || c == '_') {
            let first = cs.get(i + 1).copied();
            if first.is_some_and(|f| f != c && !f.is_whitespace()) {
                if let Some(j) = closing(&cs, i + 2, &[c], |x| x != c) {
                    found = Some((Inline::Italic(inline(&span(i + 1, j))), j + 1));
                } else if cs.get(i + 2) == Some(&c) {
                    found = Some((Inline::Italic(inline(&span(i + 1, i + 2))), i + 3));
                }
            }
        }
        if found.is_none() && c == '[' {
            if let Some(j) = closing(&cs, i + 1, &[']', '('], |x| x != ']') {
                if let Some(k) = closing(&cs, j + 2, &[')'], |x| !x.is_whitespace() && x != ')') {
                    let href = span(j + 2, k);
                    if href.starts_with("http://") || href.starts_with("https://") {
                        found = Some((Inline::Link(span(i + 1, j), href), k + 1));
                    }
                }
            }
        }
        match found {
            Some((node, next)) => {
                if !text.is_empty() {
                    out.push(Inline::Text(std::mem::take(&mut text)));
                }
                out.push(node);
                i = next;
            }
            None => {
                text.push(c);
                i += 1;
            }
        }
    }
    if !text.is_empty() {
        out.push(Inline::Text(text));
    }
    out
}

fn heading(row: &str) -> Option<(u8, &str)> {
    let level = row.chars().take_while(|&c| c == '#').count();
    let rest = &row[level..];
    ((1..=3).contains(&level) && rest.starts_with(char::is_whitespace))
        .then(|| (level as u8, rest.trim_start()))
}

fn bullet(row: &str) -> Option<&str> {
    let t = row.trim_start();
    let rest = t.strip_prefix('-').or_else(|| t.strip_prefix('*'))?;
    rest.starts_with(char::is_whitespace)
        .then(|| rest.trim_start())
}

fn numbered(row: &str) -> Option<&str> {
    let t = row.trim_start();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    let rest = t[digits..].strip_prefix('.')?;
    (digits > 0 && rest.starts_with(char::is_whitespace)).then(|| rest.trim_start())
}

fn quote(row: &str) -> Option<&str> {
    let rest = row.strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

fn rule(row: &str) -> bool {
    let t = row.trim();
    t.len() >= 3 && t.chars().all(|c| c == '-')
}

/// Parses a text box.
pub fn parse(source: &str) -> Vec<MdBlock> {
    let rows: Vec<&str> = source.split('\n').collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let row = rows[i];
        if row.trim().is_empty() {
            i += 1;
        } else if let Some((level, text)) = heading(row) {
            out.push(MdBlock::Heading(level, inline(text)));
            i += 1;
        } else if rule(row) {
            out.push(MdBlock::Rule);
            i += 1;
        } else if bullet(row).is_some() || numbered(row).is_some() {
            let ordered = bullet(row).is_none();
            let mut items = Vec::new();
            while let Some(t) = rows
                .get(i)
                .and_then(|r| if ordered { numbered(r) } else { bullet(r) })
            {
                items.push(inline(t));
                i += 1;
            }
            out.push(MdBlock::List(ordered, items));
        } else if quote(row).is_some() {
            let mut lines = Vec::new();
            while let Some(t) = rows.get(i).and_then(|r| quote(r)) {
                lines.push(inline(t));
                i += 1;
            }
            out.push(MdBlock::Quote(lines));
        } else {
            let mut lines = Vec::new();
            while let Some(r) = rows.get(i) {
                let starts_block = heading(r).is_some()
                    || bullet(r).is_some()
                    || numbered(r).is_some()
                    || r.starts_with('>')
                    || rule(r);
                if r.trim().is_empty() || starts_block {
                    break;
                }
                lines.push(inline(r));
                i += 1;
            }
            out.push(MdBlock::Para(lines));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Inline::*;

    #[test]
    fn inline_spans() {
        assert_eq!(
            inline("a **b** *c* `d` [e](https://x.org) f"),
            vec![
                Text("a ".into()),
                Bold(vec![Text("b".into())]),
                Text(" ".into()),
                Italic(vec![Text("c".into())]),
                Text(" ".into()),
                Code("d".into()),
                Text(" ".into()),
                Link("e".into(), "https://x.org".into()),
                Text(" f".into()),
            ]
        );
        // Not a link without http(s); a lone star stays text.
        assert_eq!(
            inline("[x](javascript:1) 2 * 3"),
            vec![Text("[x](javascript:1) 2 * 3".into())]
        );
    }

    #[test]
    fn blocks() {
        let b = parse("# T\npara\nline 2\n\n- a\n- b\n1. c\n> q\n---");
        assert_eq!(b.len(), 6);
        assert!(matches!(&b[0], MdBlock::Heading(1, _)));
        assert!(matches!(&b[1], MdBlock::Para(l) if l.len() == 2));
        assert!(matches!(&b[2], MdBlock::List(false, l) if l.len() == 2));
        assert!(matches!(&b[3], MdBlock::List(true, _)));
        assert!(matches!(&b[4], MdBlock::Quote(_)));
        assert_eq!(b[5], MdBlock::Rule);
    }
}
