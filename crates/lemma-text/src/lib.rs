//! The `.lemma.md` text form (BLUEPRINT §1.6): a notebook as Markdown, for git diffs, review
//! and AI clients. It renders as a readable document on any Markdown viewer, and converts back
//! without loss for everything a page holds except binary parts (assets, caches).
//!
//! ````markdown
//! ---
//! lemma: 1
//! id: 01J…
//! title: Cantilever deflection
//! units: SI
//! mode: student
//! ---
//!
//! <!-- page {#01J… order=a0 kind=canvas} -->
//!
//! <!-- text {#01J… x=1058 y=794 w=21696} -->
//! ## Cantilever beam with an end load
//! The box on the right uses the inputs from the box on the left.
//!
//! ```calc {#01J… x=1058 y=3969 w=9525}
//! L = 2.5[m]
//! δ = P·L³ / (3·E·I) == mm
//! ```
//!
//! ```plot {#01J… x=1058 y=15346 w=22225}
//! { "traces": [{ "y": ["w(x)"], "x": "x" }], "x": { "range": ["0 ‥ L"] } }
//! ```
//! ````
//!
//! * Calculations are fenced `calc` blocks, one statement per line (the calculation syntax).
//! * Text regions are plain Markdown after a `<!-- text {…} -->` marker (or a fenced `markdown`
//!   block when their text could be mistaken for a marker).
//! * Plots are fenced `plot` blocks holding the plot's settings as JSON.
//! * Any other region (ink, geometry, …) is a fenced `lemma` block with the region's JSON.
//! * Attributes: `#id`, the canvas position `x y z` or flow key `flow` (lu), width `w`, and
//!   anything else as JSON in single quotes (`props='…'`, `data='…'`).
//! * Hand-written Markdown without markers becomes text regions, and missing ids and positions
//!   are filled in (stacked down the page), so the form can be written by hand or by an AI.

use std::fmt::Write as _;

use lemma_format::{Anchor, AppInfo, Manifest, Notebook, NotebookInfo, Page, PageRef, Region};
use serde_json::{Map, Value, json};

/// A problem reading the text form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextError {
    /// 1-based line.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl std::fmt::Display for TextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for TextError {}

/// Version of the text form written in the front matter.
pub const TEXT_FORM_VERSION: u32 = 1;

// ---- writing ----

/// JSON in a single-quoted attribute: compact, with `'` escaped so it cannot end the value.
fn json_attr(v: &Value) -> String {
    format!("'{}'", v.to_string().replace('\'', "\\u0027"))
}

/// The `{#id x=… y=… w=…}` attributes of a region; `with_data`: its other fields as `data='…'`.
fn region_attrs(r: &Region, with_data: bool) -> String {
    let mut a = vec![format!("#{}", r.id)];
    match &r.anchor {
        Anchor::Canvas { x, y, z } => {
            a.push(format!("x={x}"));
            a.push(format!("y={y}"));
            if *z != 0 {
                a.push(format!("z={z}"));
            }
        }
        Anchor::Flow { flow } => a.push(format!("flow={flow}")),
    }
    match (r.props.len(), r.props.get("width").and_then(Value::as_i64)) {
        (0, _) => {}
        (1, Some(w)) => a.push(format!("w={w}")),
        _ => a.push(format!(
            "props={}",
            json_attr(&Value::Object(r.props.clone()))
        )),
    }
    if with_data && !r.extra.is_empty() {
        a.push(format!(
            "data={}",
            json_attr(&Value::Object(r.extra.clone()))
        ));
    }
    format!("{{{}}}", a.join(" "))
}

/// A fence longer than any run of backticks starting a line of `body`.
fn fence(body: &str) -> String {
    let longest = body
        .lines()
        .map(|l| l.chars().take_while(|c| *c == '`').count())
        .max()
        .unwrap_or(0);
    "`".repeat(longest.max(2) + 1)
}

fn fenced(out: &mut String, info: &str, body: &str) {
    let f = fence(body);
    let _ = writeln!(out, "{f}{info}");
    if !body.is_empty() {
        out.push_str(body);
        out.push('\n');
    }
    let _ = writeln!(out, "{f}\n");
}

/// Whether Markdown can follow a `<!-- text -->` marker as is (no line looks like a marker).
fn plain_markdown(md: &str) -> bool {
    !md.lines().any(|l| {
        let t = l.trim_start();
        t.starts_with("```") || t.starts_with("~~~") || t.starts_with("<!--")
    }) && !md.starts_with('\n')
        && !md.ends_with('\n')
}

/// The notebook as `.lemma.md` text. Binary parts (assets, caches) are not included.
pub fn to_text(nb: &Notebook) -> String {
    let m = &nb.manifest;
    let mut out = String::from("---\n");
    let _ = writeln!(out, "lemma: {TEXT_FORM_VERSION}");
    let _ = writeln!(out, "id: {}", m.notebook.id);
    let _ = writeln!(out, "title: {}", m.notebook.title.replace('\n', " "));
    let mut settings = m.notebook.settings.clone();
    for (key, name) in [("unitSystem", "units"), ("mode", "mode")] {
        if let Some(Value::String(v)) = settings.remove(key) {
            let _ = writeln!(out, "{name}: {v}");
        }
    }
    if !settings.is_empty() {
        let _ = writeln!(out, "settings: {}", Value::Object(settings));
    }
    if !m.notebook.extra.is_empty() {
        let _ = writeln!(out, "notebook: {}", Value::Object(m.notebook.extra.clone()));
    }
    if let Some(v) = &m.unit_db_version {
        let _ = writeln!(out, "unit-db: {v}");
    }
    if !m.requires.is_empty() {
        let _ = writeln!(out, "requires: {}", json!(m.requires));
    }
    if !m.extra.is_empty() {
        let _ = writeln!(out, "manifest: {}", Value::Object(m.extra.clone()));
    }
    out.push_str("---\n\n");
    for pref in &m.pages {
        let Some(page) = nb.pages.iter().find(|p| p.id == pref.id) else {
            continue;
        };
        let mut attrs = vec![
            format!("#{}", page.id),
            format!("order={}", pref.order),
            format!("kind={}", page.kind),
        ];
        if page.scope != "continue" {
            attrs.push(format!("scope={}", page.scope));
        }
        if !page.template.is_null() {
            attrs.push(format!("template={}", json_attr(&page.template)));
        }
        if !page.extra.is_empty() {
            attrs.push(format!(
                "extra={}",
                json_attr(&Value::Object(page.extra.clone()))
            ));
        }
        let _ = writeln!(out, "<!-- page {{{}}} -->\n", attrs.join(" "));
        for r in &page.regions {
            match r.kind.as_str() {
                "sheet" if r.markdown.is_none() => {
                    let a = region_attrs(r, true);
                    fenced(
                        &mut out,
                        &format!("calc {a}"),
                        r.text.as_deref().unwrap_or(""),
                    );
                }
                "text" if r.text.is_none() => {
                    let md = r.markdown.as_deref().unwrap_or("");
                    let a = region_attrs(r, true);
                    if plain_markdown(md) {
                        let _ = writeln!(out, "<!-- text {a} -->");
                        if !md.is_empty() {
                            out.push_str(md);
                            out.push('\n');
                        }
                        out.push('\n');
                    } else {
                        fenced(&mut out, &format!("markdown {a}"), md);
                    }
                }
                "plot" if r.text.is_none() && r.markdown.is_none() => {
                    let body = serde_json::to_string_pretty(&Value::Object(r.extra.clone()))
                        .unwrap_or_else(|_| "{}".into());
                    fenced(&mut out, &format!("plot {}", region_attrs(r, false)), &body);
                }
                _ => {
                    let body = serde_json::to_string_pretty(r).unwrap_or_else(|_| "{}".into());
                    fenced(&mut out, &format!("lemma {{#{}}}", r.id), &body);
                }
            }
        }
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

// ---- reading ----

/// Parsed `{#id key=value …}` attributes.
#[derive(Default)]
struct Attrs {
    id: Option<String>,
    pairs: Vec<(String, String)>,
}

impl Attrs {
    fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn int(&self, key: &str, line: usize) -> Result<Option<i64>, TextError> {
        self.get(key)
            .map(|v| {
                v.parse().map_err(|_| TextError {
                    line,
                    message: format!("`{key}` must be a whole number, not `{v}`"),
                })
            })
            .transpose()
    }

    fn json(&self, key: &str, line: usize) -> Result<Option<Value>, TextError> {
        self.get(key)
            .map(|v| {
                serde_json::from_str(v).map_err(|e| TextError {
                    line,
                    message: format!("`{key}` is not valid JSON: {e}"),
                })
            })
            .transpose()
    }
}

fn parse_attrs(s: &str, line: usize) -> Result<Attrs, TextError> {
    let s = s.trim();
    let inner = match (s.strip_prefix('{'), s.ends_with('}')) {
        (Some(rest), true) => &rest[..rest.len() - 1],
        _ if s.is_empty() => "",
        _ => {
            return Err(TextError {
                line,
                message: format!("attributes are written `{{#id x=… y=…}}`, not `{s}`"),
            });
        }
    };
    let mut attrs = Attrs::default();
    let cs: Vec<char> = inner.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        if cs[i].is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < cs.len() && !cs[i].is_whitespace() && cs[i] != '=' {
            i += 1;
        }
        let key: String = cs[start..i].iter().collect();
        if let Some(id) = key.strip_prefix('#') {
            attrs.id = Some(id.to_string());
            continue;
        }
        if cs.get(i) != Some(&'=') {
            return Err(TextError {
                line,
                message: format!("expected `{key}=…`"),
            });
        }
        i += 1;
        let value = if cs.get(i) == Some(&'\'') {
            let from = i + 1;
            let to = cs[from..]
                .iter()
                .position(|c| *c == '\'')
                .map(|p| from + p)
                .ok_or_else(|| TextError {
                    line,
                    message: format!("`{key}` has no closing quote"),
                })?;
            i = to + 1;
            cs[from..to].iter().collect()
        } else {
            let from = i;
            while i < cs.len() && !cs[i].is_whitespace() {
                i += 1;
            }
            cs[from..i].iter().collect()
        };
        attrs.pairs.push((key, value));
    }
    Ok(attrs)
}

/// Builds a region from its attributes; a missing position is filled in later.
fn region_from(kind: &str, a: &Attrs, line: usize) -> Result<(Region, bool), TextError> {
    let (anchor, placed) = match (a.get("flow"), a.int("x", line)?, a.int("y", line)?) {
        (Some(flow), _, _) => (
            Anchor::Flow {
                flow: flow.to_string(),
            },
            true,
        ),
        (None, Some(x), Some(y)) => (
            Anchor::Canvas {
                x,
                y,
                z: a.int("z", line)?.unwrap_or(0),
            },
            true,
        ),
        _ => (Anchor::Canvas { x: 0, y: 0, z: 0 }, false),
    };
    let mut props = match a.json("props", line)? {
        Some(Value::Object(m)) => m,
        Some(_) => {
            return Err(TextError {
                line,
                message: "`props` must be a JSON object".into(),
            });
        }
        None => Map::new(),
    };
    if let Some(w) = a.int("w", line)? {
        props.insert("width".into(), json!(w));
    }
    let extra = match a.json("data", line)? {
        Some(Value::Object(m)) => m,
        Some(_) => {
            return Err(TextError {
                line,
                message: "`data` must be a JSON object".into(),
            });
        }
        None => Map::new(),
    };
    Ok((
        Region {
            id: a.id.clone().unwrap_or_else(lemma_format::new_id),
            kind: kind.into(),
            anchor,
            props,
            text: None,
            markdown: None,
            extra,
        },
        placed,
    ))
}

/// Front matter `key: value` lines.
fn front_matter(lines: &[&str]) -> Result<(Vec<(String, String)>, usize), TextError> {
    if lines.first().map(|l| l.trim()) != Some("---") {
        return Ok((Vec::new(), 0));
    }
    let mut pairs = Vec::new();
    for (i, l) in lines.iter().enumerate().skip(1) {
        if l.trim() == "---" {
            return Ok((pairs, i + 1));
        }
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            continue;
        }
        let (k, v) = l.split_once(':').ok_or_else(|| TextError {
            line: i + 1,
            message: "front matter lines are `key: value`".into(),
        })?;
        pairs.push((k.trim().to_string(), v.trim().to_string()));
    }
    Err(TextError {
        line: 1,
        message: "the front matter has no closing `---`".into(),
    })
}

/// A marker line: `<!-- page {…} -->` or `<!-- text {…} -->` → (kind, attributes text).
fn marker(line: &str) -> Option<(&str, &str)> {
    let inner = line
        .trim()
        .strip_prefix("<!--")?
        .strip_suffix("-->")?
        .trim();
    let (kind, rest) = inner.split_once(' ').unwrap_or((inner, ""));
    matches!(kind, "page" | "text").then_some((kind, rest))
}

/// An opening fence: (fence, info word, attributes text).
fn fence_open(line: &str) -> Option<(String, &str, &str)> {
    let n = line.chars().take_while(|c| *c == '`').count();
    if n < 3 {
        return None;
    }
    let info = line[n..].trim();
    let (word, rest) = info.split_once(' ').unwrap_or((info, ""));
    Some(("`".repeat(n), word, rest))
}

/// Reads `.lemma.md` text into a notebook.
pub fn from_text(text: &str) -> Result<Notebook, TextError> {
    let lines: Vec<&str> = text.lines().collect();
    let (front, mut i) = front_matter(&lines)?;
    let get = |k: &str| {
        front
            .iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    };
    let json_field = |k: &str| -> Result<Option<Value>, TextError> {
        get(k)
            .map(|v| {
                serde_json::from_str(v).map_err(|e| TextError {
                    line: 1,
                    message: format!("`{k}` is not valid JSON: {e}"),
                })
            })
            .transpose()
    };
    let mut settings = match json_field("settings")? {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    if let Some(u) = get("units") {
        settings.insert("unitSystem".into(), json!(u));
    }
    if let Some(m) = get("mode") {
        settings.insert("mode".into(), json!(m));
    }
    let obj = |v: Option<Value>| match v {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    let mut manifest = Manifest {
        format: "lemma".into(),
        format_version: lemma_format::FORMAT_VERSION.into(),
        parser_version: lemma_format::PARSER_VERSION,
        unit_db_version: get("unit-db").map(str::to_string),
        app: AppInfo {
            name: "lemma convert".into(),
            version: env!("CARGO_PKG_VERSION").into(),
        },
        notebook: NotebookInfo {
            id: get("id").map_or_else(lemma_format::new_id, str::to_string),
            title: get("title").unwrap_or("Untitled").to_string(),
            settings,
            extra: obj(json_field("notebook")?),
        },
        pages: Vec::new(),
        requires: match json_field("requires")? {
            Some(Value::Array(a)) => a
                .into_iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        },
        extra: obj(json_field("manifest")?),
    };
    let mut pages: Vec<(Page, String)> = Vec::new();
    // Regions without a position, per page, placed when the page is complete.
    let mut unplaced: Vec<Vec<usize>> = Vec::new();
    let new_page = |attrs: &Attrs, n: usize, line: usize| -> Result<(Page, String), TextError> {
        Ok((
            Page {
                id: attrs.id.clone().unwrap_or_else(lemma_format::new_id),
                kind: attrs.get("kind").unwrap_or("canvas").to_string(),
                template: attrs
                    .json("template", line)?
                    .unwrap_or(json!({ "type": "grid" })),
                scope: attrs.get("scope").unwrap_or("continue").to_string(),
                regions: Vec::new(),
                extra: obj(attrs.json("extra", line)?),
            },
            attrs
                .get("order")
                .map_or_else(|| format!("a{n}"), str::to_string),
        ))
    };
    let push = |pages: &mut Vec<(Page, String)>,
                unplaced: &mut Vec<Vec<usize>>,
                r: Region,
                placed: bool| {
        if pages.is_empty() {
            pages.push((
                Page {
                    id: lemma_format::new_id(),
                    kind: "canvas".into(),
                    template: json!({ "type": "grid" }),
                    scope: "continue".into(),
                    regions: Vec::new(),
                    extra: Map::new(),
                },
                "a0".into(),
            ));
            unplaced.push(Vec::new());
        }
        let page = &mut pages.last_mut().expect("a page").0;
        if !placed {
            unplaced
                .last_mut()
                .expect("a page")
                .push(page.regions.len());
        }
        page.regions.push(r);
    };
    while i < lines.len() {
        let line = lines[i];
        let n = i + 1;
        if let Some((kind, attrs)) = marker(line) {
            let a = parse_attrs(attrs, n)?;
            i += 1;
            if kind == "page" {
                pages.push(new_page(&a, pages.len(), n)?);
                unplaced.push(Vec::new());
                continue;
            }
            // Markdown up to the next marker or fence.
            let start = i;
            while i < lines.len() && marker(lines[i]).is_none() && fence_open(lines[i]).is_none() {
                i += 1;
            }
            let mut body: Vec<&str> = lines[start..i].to_vec();
            while body.last().is_some_and(|l| l.trim().is_empty()) {
                body.pop();
            }
            let (mut r, placed) = region_from("text", &a, n)?;
            r.markdown = Some(body.join("\n"));
            push(&mut pages, &mut unplaced, r, placed);
            continue;
        }
        if let Some((f, word, attrs)) = fence_open(line) {
            let start = i + 1;
            let end = (start..lines.len())
                .find(|&k| lines[k].trim_end() == f)
                .ok_or_else(|| TextError {
                    line: n,
                    message: format!("the `{word}` block has no closing {f}"),
                })?;
            let body = lines[start..end].join("\n");
            i = end + 1;
            let a = parse_attrs(attrs, n)?;
            match word {
                "calc" => {
                    let (mut r, placed) = region_from("sheet", &a, n)?;
                    r.text = Some(body);
                    push(&mut pages, &mut unplaced, r, placed);
                }
                "markdown" => {
                    let (mut r, placed) = region_from("text", &a, n)?;
                    r.markdown = Some(body);
                    push(&mut pages, &mut unplaced, r, placed);
                }
                "plot" => {
                    let (mut r, placed) = region_from("plot", &a, n)?;
                    r.extra = match serde_json::from_str(&body) {
                        Ok(Value::Object(m)) => m,
                        Ok(_) | Err(_) => {
                            return Err(TextError {
                                line: n,
                                message: "a plot block holds the plot's settings as a JSON object"
                                    .into(),
                            });
                        }
                    };
                    push(&mut pages, &mut unplaced, r, placed);
                }
                "lemma" => {
                    let r: Region = serde_json::from_str(&body).map_err(|e| TextError {
                        line: n,
                        message: format!("not a region: {e}"),
                    })?;
                    push(&mut pages, &mut unplaced, r, true);
                }
                other => {
                    // Any other fenced block is text (code in Markdown).
                    let (mut r, _) = region_from("text", &Attrs::default(), n)?;
                    r.markdown =
                        Some(format!("{f}{other} {attrs}\n{body}\n{f}").replace(" \n", "\n"));
                    push(&mut pages, &mut unplaced, r, false);
                }
            }
            continue;
        }
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        // Prose without a marker: a text region of its own, up to the next blank-separated block
        // that is a marker or a fence.
        let start = i;
        while i < lines.len() && marker(lines[i]).is_none() && fence_open(lines[i]).is_none() {
            i += 1;
        }
        let mut body: Vec<&str> = lines[start..i].to_vec();
        while body.last().is_some_and(|l| l.trim().is_empty()) {
            body.pop();
        }
        let (mut r, _) = region_from("text", &Attrs::default(), start + 1)?;
        r.markdown = Some(body.join("\n"));
        push(&mut pages, &mut unplaced, r, false);
    }
    // Regions without a position go below what is on the page, in order.
    for ((page, _), todo) in pages.iter_mut().zip(&unplaced) {
        let gap = lemma_format::lu(20.0);
        let mut bottom = page
            .regions
            .iter()
            .enumerate()
            .filter(|(k, _)| !todo.contains(k))
            .filter_map(|(_, r)| match r.anchor {
                Anchor::Canvas { y, .. } => Some(y + lemma_format::estimated_height(r)),
                Anchor::Flow { .. } => None,
            })
            .max()
            .unwrap_or(lemma_format::lu(30.0) - gap);
        for &k in todo {
            let r = &mut page.regions[k];
            if page.kind == "flow" {
                r.anchor = Anchor::Flow {
                    flow: format!("a{k:04}"),
                };
                continue;
            }
            r.anchor = Anchor::Canvas {
                x: lemma_format::lu(40.0),
                y: bottom + gap,
                z: 0,
            };
            if !r.props.contains_key("width") {
                let w = if r.kind == "sheet" { 480.0 } else { 820.0 };
                r.props.insert("width".into(), json!(lemma_format::lu(w)));
            }
            bottom += gap + lemma_format::estimated_height(r);
        }
    }
    manifest.pages = pages
        .iter()
        .map(|(p, order)| PageRef {
            id: p.id.clone(),
            order: order.clone(),
        })
        .collect();
    Ok(Notebook {
        manifest,
        pages: pages.into_iter().map(|(p, _)| p).collect(),
        other_parts: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(id: &str, kind: &str, y: i64) -> Region {
        let mut props = Map::new();
        props.insert("width".into(), json!(12700));
        Region {
            id: id.into(),
            kind: kind.into(),
            anchor: Anchor::Canvas { x: 1058, y, z: 0 },
            props,
            text: None,
            markdown: None,
            extra: Map::new(),
        }
    }

    fn sample() -> Notebook {
        let mut calc = region("01S", "sheet", 3969);
        calc.text = Some(
            "# Inputs\nL = 2.5[m]\nP = 10[kN]\nδ = P·L³/(3·E·I) == mm\nsolve x ≈ 1:\n  x² = 2"
                .into(),
        );
        calc.extra.insert(
            "origin".into(),
            json!({ "type": "ai", "client": "it's me", "accepted": false }),
        );
        let mut text = region("01T", "text", 794);
        text.markdown = Some(
            "## Beam\nA **load** at the end, see [docs](https://example.org).\n- one\n- two".into(),
        );
        let mut odd = region("01U", "text", 9000);
        odd.markdown = Some("```\ncode in text\n```".into());
        let mut plot = region("01P", "plot", 15346);
        plot.extra
            .insert("traces".into(), json!([{ "y": ["w(x)"], "x": "x" }]));
        plot.extra
            .insert("x".into(), json!({ "range": ["0 ‥ L"], "scale": "log" }));
        let mut ink = region("01I", "ink-block", 20000);
        ink.extra.insert("strokes".into(), json!([[1, 2, 3]]));
        ink.props.insert("height".into(), json!(400));
        let mut settings = Map::new();
        settings.insert("unitSystem".into(), json!("SI-mm"));
        settings.insert("mode".into(), json!("engineer"));
        settings.insert("rowTolerance".into(), json!(300));
        Notebook {
            manifest: Manifest {
                format: "lemma".into(),
                format_version: lemma_format::FORMAT_VERSION.into(),
                parser_version: lemma_format::PARSER_VERSION,
                unit_db_version: None,
                app: AppInfo {
                    name: "lemma convert".into(),
                    version: env!("CARGO_PKG_VERSION").into(),
                },
                notebook: NotebookInfo {
                    id: "01N".into(),
                    title: "Beam: notes".into(),
                    settings,
                    extra: Map::new(),
                },
                pages: vec![
                    PageRef {
                        id: "01G".into(),
                        order: "a0".into(),
                    },
                    PageRef {
                        id: "01H".into(),
                        order: "a1".into(),
                    },
                ],
                requires: vec![],
                extra: Map::new(),
            },
            pages: vec![
                Page {
                    id: "01G".into(),
                    kind: "canvas".into(),
                    template: json!({ "type": "grid", "spacing": 529 }),
                    scope: "continue".into(),
                    regions: vec![text, calc, odd, plot, ink],
                    extra: Map::new(),
                },
                Page {
                    id: "01H".into(),
                    kind: "canvas".into(),
                    template: json!({ "type": "blank" }),
                    scope: "isolated".into(),
                    regions: vec![],
                    extra: Map::new(),
                },
            ],
            other_parts: vec![],
        }
    }

    #[test]
    fn round_trip_without_loss() {
        let nb = sample();
        let text = to_text(&nb);
        let back = from_text(&text).unwrap();
        assert_eq!(back, nb, "\n{text}");
        // Readable: prose as Markdown, calculations as fenced blocks.
        assert!(
            text.contains("title: Beam: notes\nunits: SI-mm\nmode: engineer\n"),
            "{text}"
        );
        assert!(
            text.contains("<!-- text {#01T x=1058 y=794 w=12700} -->\n## Beam\n"),
            "{text}"
        );
        assert!(
            text.contains("```calc {#01S x=1058 y=3969 w=12700 data='"),
            "{text}"
        );
        assert!(
            text.contains("it\\u0027s me"),
            "a quote cannot end the attribute: {text}"
        );
        assert!(
            text.contains("````markdown {#01U"),
            "text with a fence is fenced longer: {text}"
        );
        assert!(text.contains("```lemma {#01I}"), "{text}");
        // And the text form itself round-trips.
        assert_eq!(to_text(&back), text);
    }

    #[test]
    fn hand_written_text_is_accepted() {
        let nb = from_text(
            "---\ntitle: Quick check\nunits: US\n---\n\n# Bolt\nShear on one bolt.\n\n```calc\nF = 2000 lbf\nτ = F/(π·(0.5 in)²/4) == psi\n```\n",
        )
        .unwrap();
        assert_eq!(nb.manifest.notebook.title, "Quick check");
        assert_eq!(nb.setting("unitSystem"), Some("US"));
        let regions = &nb.pages[0].regions;
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].kind, "text");
        assert_eq!(
            regions[0].markdown.as_deref(),
            Some("# Bolt\nShear on one bolt.")
        );
        assert_eq!(regions[1].kind, "sheet");
        // Stacked down the page in order, so reading order follows the text.
        let y = |r: &Region| match r.anchor {
            Anchor::Canvas { y, .. } => y,
            Anchor::Flow { .. } => 0,
        };
        assert!(y(&regions[1]) > y(&regions[0]));
        assert_eq!(regions[1].id.len(), 26);
    }

    #[test]
    fn mistakes_are_reported_with_a_line() {
        let e = from_text("```calc {#a x=1}\nL = 1\n").unwrap_err();
        assert_eq!(e.line, 1);
        assert!(e.message.contains("no closing"));
        let e = from_text("```calc {#a x=one y=2}\nL = 1\n```").unwrap_err();
        assert!(e.message.contains("whole number"), "{e}");
        let e = from_text("```plot {#p}\nnot json\n```").unwrap_err();
        assert!(e.message.contains("JSON"), "{e}");
    }
}
