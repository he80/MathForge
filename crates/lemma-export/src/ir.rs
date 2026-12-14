//! Evaluating a notebook and the Export IR built from it.

use lemma_core::pretty::Pretty;
use lemma_core::{LineKind, Settings, SheetLine, evaluate_sheet};
use lemma_format::{Anchor, Notebook, Region, reading_order, reading_rows};

/// The results of one calculation box.
pub struct BoxResult {
    /// 1-based page number.
    pub page: usize,
    /// 1-based calculation number on its page, in reading order.
    pub number: usize,
    /// Region ID.
    pub id: String,
    /// Source lines with their results.
    pub lines: Vec<(String, Option<SheetLine>)>,
    /// The lines are a figure's measures (SPEC-011 §2.2), not a calculation.
    pub figure: bool,
}

/// Settings from the notebook (unit system and mode), defaulting like the app.
pub fn settings(nb: &Notebook) -> Settings {
    settings_with(nb, &[])
}

/// [`settings`] with overrides (an export profile: `showWorking` …).
pub fn settings_with(nb: &Notebook, extra: &[(String, String)]) -> Settings {
    // The app's defaults: a notebook without a mode is in Student mode.
    let mut pairs = vec![("mode".to_string(), "student".to_string())];
    for key in ["unitSystem", "mode", "secondaryUnitSystem"] {
        if let Some(v) = nb.setting(key) {
            pairs.push((key.to_string(), v.to_string()));
        }
    }
    // Switches, stored as JSON true/false (or as text).
    for key in ["showWorking", "checkWork", "showSteps"] {
        if let Some(v) = switch(nb, key) {
            pairs.push((key.to_string(), v.to_string()));
        }
    }
    pairs.extend(extra.iter().cloned());
    // Exam mode is the teacher's: an export profile cannot turn the helps back on.
    if let Some(v) = switch(nb, "examMode") {
        pairs.push(("examMode".to_string(), v.to_string()));
    }
    Settings::from_pairs(&pairs).unwrap_or_default()
}

/// A true/false notebook setting.
fn switch(nb: &Notebook, key: &str) -> Option<bool> {
    match nb.manifest.notebook.settings.get(key)? {
        serde_json::Value::Bool(b) => Some(*b),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// What answers a sheet's symbolic lines (`expand((x + 1)²) ->`): lemma-symbolic's
/// `answer_shared`, set by the front ends that can run it (the command line, the MCP server).
pub type SymbolicHook = fn(&str, &Settings, &mut [SheetLine]);

static SYMBOLIC: std::sync::OnceLock<SymbolicHook> = std::sync::OnceLock::new();

/// Sets the symbolic backend for every evaluation of a notebook (once per process).
pub fn set_symbolic(hook: SymbolicHook) {
    let _ = SYMBOLIC.set(hook);
}

/// Evaluates every calculation box, exactly as the playground evaluates the page. Pages are
/// read in order and share one scope (SPEC-001 §7.2, `scope: continue`); an `isolated` page
/// starts a fresh scope.
pub fn evaluate(nb: &Notebook) -> Vec<BoxResult> {
    evaluate_with(nb, &[])
}

/// [`evaluate`] with setting overrides (see [`settings_with`]).
pub fn evaluate_with(nb: &Notebook, extra: &[(String, String)]) -> Vec<BoxResult> {
    let settings = settings_with(nb, extra);
    let tolerance = nb.row_tolerance();
    let mut out = Vec::new();
    let mut chunk: Vec<(usize, usize, String, String)> = Vec::new();
    let flush = |chunk: &mut Vec<(usize, usize, String, String)>, out: &mut Vec<BoxResult>| {
        let joined = chunk
            .iter()
            .map(|c| c.3.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let mut results = evaluate_sheet(&joined, &settings);
        if let Some(answer) = SYMBOLIC.get()
            && results.iter().any(|l| l.symbolic.is_some())
        {
            answer(&joined, &settings, &mut results);
        }
        // Steps are always worked out (the app shows them on demand in Engineer mode);
        // a document or report has them only when `showSteps` is on.
        if !settings.show_steps {
            for l in &mut results {
                l.result.steps.clear();
            }
        }
        let mut results = results.into_iter();
        for (page, number, id, text) in chunk.drain(..) {
            let lines = text
                .split('\n')
                .map(|l| (l.to_string(), results.next()))
                .collect();
            out.push(BoxResult {
                page,
                number,
                id,
                lines,
                figure: number == 0,
            });
        }
    };
    for (p, page) in nb.pages_in_order().into_iter().enumerate() {
        if page.scope == "isolated" {
            flush(&mut chunk, &mut out);
        }
        let mut number = 0;
        for r in reading_order(&page.regions, tolerance) {
            // A figure's measures join the sheet where the figure is (number 0: not a calculation).
            if let Some(text) = r.sheet_text() {
                let sheet = r.kind == "sheet";
                number += usize::from(sheet);
                chunk.push((p + 1, if sheet { number } else { 0 }, r.id.clone(), text));
            }
        }
    }
    flush(&mut chunk, &mut out);
    out
}

/// A notebook ready to be written out.
pub struct Document {
    /// Notebook title.
    pub title: String,
    /// `SI`, `SI-mm` or `US`.
    pub unit_system: String,
    /// `student` or `engineer`.
    pub mode: String,
    /// Exam mode: working, unit chains and step checks are off.
    pub exam: bool,
    /// Pages, each a list of rows.
    pub pages: Vec<Vec<Row>>,
}

impl Document {
    /// `Units: SI · Student mode`, for document headers.
    pub fn settings_line(&self) -> String {
        let units = match self.unit_system.as_str() {
            "SI-mm" => "SI (mm, MPa)",
            "US" => "US customary",
            other => other,
        };
        let mode = if self.mode == "engineer" {
            "Engineer"
        } else {
            "Student"
        };
        let exam = if self.exam { " · exam" } else { "" };
        format!("Units: {units} · {mode} mode{exam}")
    }
}

/// Regions that sat side by side on the page.
pub struct Row {
    /// Left to right.
    pub items: Vec<Item>,
}

/// One region in a row.
pub struct Item {
    /// Share of the row's width (0–1), from the region widths on the canvas.
    pub width: f64,
    /// Content.
    pub block: Block,
}

/// Region content.
pub enum Block {
    /// Markdown text (SPEC-001 §2.6 `text` region).
    Text(String),
    /// Calculation lines.
    Calc(Vec<Line>),
    /// A plot (BLUEPRINT §2.5) and what was computed for it.
    Plot(Box<PlotBlock>),
    /// A geometry figure as the app drew it (SPEC-011 §2, §9).
    Figure(Box<crate::figures::FigureBlock>),
    /// A two-column or paragraph proof (SPEC-011 §5, §9).
    Proof(Box<crate::figures::ProofBlock>),
}

/// See [`Block::Plot`].
pub struct PlotBlock {
    /// What to draw.
    pub spec: lemma_plot::Spec,
    /// The curves, or why there are none.
    pub result: Result<lemma_plot::Plot, String>,
}

/// One calculation line.
pub enum Line {
    /// Empty line.
    Blank,
    /// `# comment` (without the marker).
    Note(String),
    /// A calculation.
    Math {
        /// The line as typed.
        source: String,
        /// Display tree, if the line parsed.
        pretty: Option<Pretty>,
        /// Shown result: (`=` or `≈`, value with unit). `None` when there is none, or when it
        /// only repeats what is written (`F = 12.5 kN`).
        result: Option<(&'static str, String)>,
        /// Error messages, if the line has errors.
        error: Option<String>,
        /// For a step of working (`= …`) that could be checked: whether it follows from the
        /// line above, and a hint when it does not ("check my work").
        check: Option<(bool, Option<String>)>,
        /// The verified working of an equation solved on its line: why, then the equation.
        steps: Vec<(String, Pretty)>,
    },
}

const SUPERSCRIPT: [(char, char); 12] = [
    ('0', '⁰'),
    ('1', '¹'),
    ('2', '²'),
    ('3', '³'),
    ('4', '⁴'),
    ('5', '⁵'),
    ('6', '⁶'),
    ('7', '⁷'),
    ('8', '⁸'),
    ('9', '⁹'),
    ('−', '⁻'),
    ('-', '⁻'),
];

/// Plain text of a display tree (`12.5 kN`, `8.33 × 10⁶ mm⁴`), for comparing with a result.
fn flat(p: &Pretty) -> Option<String> {
    match p {
        Pretty::Text(_, s) => Some(s.clone()),
        Pretty::Row(items) => items
            .iter()
            .map(flat)
            .collect::<Option<Vec<_>>>()
            .map(|v| v.join(" ")),
        Pretty::Sup(base, exp) => {
            let Pretty::Text(_, e) = exp.as_ref() else {
                return None;
            };
            let sup: Option<String> = e
                .chars()
                .map(|c| SUPERSCRIPT.iter().find(|(d, _)| *d == c).map(|(_, s)| *s))
                .collect();
            Some(format!("{}{}", flat(base)?, sup?))
        }
        _ => None,
    }
}

/// A definition whose value is exactly what is written needs no result (same rule as the app).
fn redundant(line: &SheetLine) -> bool {
    let (LineKind::Define, Some(display), Some(Pretty::Row(items))) =
        (line.kind, &line.result.display, &line.pretty)
    else {
        return false;
    };
    let squash = |s: &str| s.split_whitespace().collect::<String>();
    line.result.diagnostics.is_empty()
        && items
            .last()
            .and_then(flat)
            .is_some_and(|rhs| squash(&rhs) == squash(display))
}

fn plain(message: &str) -> &str {
    match message.split_once(": ") {
        Some((code, rest))
            if code.len() > 2 && matches!(code.get(..2), Some("E-" | "W-" | "I-")) =>
        {
            rest
        }
        _ => message,
    }
}

fn calc_lines(lines: &[(String, Option<SheetLine>)]) -> Vec<Line> {
    lines
        .iter()
        .map(|(source, r)| {
            let t = source.trim();
            if t.is_empty() {
                return Line::Blank;
            }
            if let Some(rest) = t.strip_prefix("//") {
                return Line::Note(rest.trim().to_string());
            }
            if t.starts_with('#') {
                return Line::Note(t.trim_start_matches('#').trim().to_string());
            }
            let Some(r) = r else {
                return Line::Math {
                    source: source.clone(),
                    pretty: None,
                    result: None,
                    error: None,
                    check: None,
                    steps: Vec::new(),
                };
            };
            // A symbolic line: the formula, then `→` and the backend's answer as math.
            if let (Some(answer), Some(p)) = (
                r.symbolic.as_ref().and_then(|a| a.answer.clone()),
                r.pretty.clone(),
            ) {
                let arrow = if r.kind == LineKind::Solve {
                    "⇒"
                } else {
                    "→"
                };
                let mut items = match p {
                    Pretty::Row(items) => items,
                    p => vec![p],
                };
                items.extend([Pretty::Text("eq", arrow.into()), answer]);
                return Line::Math {
                    source: source.clone(),
                    pretty: Some(Pretty::Row(items)),
                    result: None,
                    error: None,
                    check: None,
                    steps: Vec::new(),
                };
            }
            let result = match &r.result.display {
                Some(d) if !redundant(r) => {
                    let (sign, value) = match d.strip_prefix("≈ ") {
                        // A solved equation's result is a sentence: `2x + 3 = 7 ⇒ x = 2`.
                        _ if r.result.solved_for.is_some() => ("⇒", d.clone()),
                        Some(v) => ("≈", v.to_string()),
                        None => ("=", d.clone()),
                    };
                    // Dual units (Engineer mode): `50 MPa (7.252 ksi)`.
                    Some(match &r.result.secondary {
                        Some(s) => (sign, format!("{value} ({s})")),
                        None => (sign, value),
                    })
                }
                _ => None,
            };
            let has_error = r.result.has_error();
            let error = has_error.then(|| {
                r.result
                    .messages
                    .iter()
                    .map(|m| plain(m))
                    .collect::<Vec<_>>()
                    .join(" · ")
            });
            // The substitution line joins the formula: `σ = F/A = 12.5 kN / 250 mm²`.
            // Extending the line's own row keeps its first `=` the one that lines up.
            let pretty = r.pretty.clone().map(|p| match (&r.result.working, p) {
                (Some(w), Pretty::Row(mut items)) => {
                    items.extend([Pretty::Text("eq", "=".into()), w.clone()]);
                    Pretty::Row(items)
                }
                (Some(w), p) => Pretty::Row(vec![p, Pretty::Text("eq", "=".into()), w.clone()]),
                (None, p) => p,
            });
            let check = r
                .result
                .check
                .as_ref()
                .and_then(|c| Some((c.follows?, c.hint.clone())));
            Line::Math {
                source: source.clone(),
                pretty,
                result,
                error,
                check,
                steps: r
                    .result
                    .steps
                    .iter()
                    .map(|s| (s.why.clone(), s.pretty.clone()))
                    .collect(),
            }
        })
        .collect()
}

/// A zoomed view of one axis: `"view": {"x": ["0.5[m] ‥ 1[m]"], …}`.
fn view_range(r: &Region, axis: &str) -> Option<(String, String)> {
    let text = r
        .extra
        .get("view")?
        .get(axis)?
        .as_array()?
        .first()?
        .as_str()?;
    let (a, b) = text.split_once('‥')?;
    Some((a.trim().to_string(), b.trim().to_string()))
}

/// Reads a SPEC-001 `plot` region (`traces[].y`, `traces[0].x`, `x.range ["a ‥ b"]`, units).
pub fn plot_spec(r: &Region) -> lemma_plot::Spec {
    let str_at = |v: Option<&serde_json::Value>| -> Option<String> {
        v.and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|s| s.as_str())
            .map(str::to_string)
    };
    let traces = r.extra.get("traces").and_then(|t| t.as_array());
    let axis = |name: &str| r.extra.get(name);
    let range = str_at(axis("x").and_then(|x| x.get("range"))).unwrap_or_default();
    let (from, to) = range
        .split_once('‥')
        .map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
        .unwrap_or(("0".into(), range.trim().to_string()));
    lemma_plot::Spec {
        traces: traces
            .map(|ts| ts.iter().filter_map(|t| str_at(t.get("y"))).collect())
            .unwrap_or_default(),
        var: traces
            .and_then(|ts| ts.first())
            .and_then(|t| t.get("x"))
            .and_then(|x| x.as_str())
            .unwrap_or("x")
            .to_string(),
        from,
        to,
        x_unit: str_at(axis("x").and_then(|x| x.get("unit"))),
        y_unit: str_at(axis("y").and_then(|y| y.get("unit"))),
        y2_unit: str_at(axis("y2").and_then(|y| y.get("unit"))),
        view_x: view_range(r, "x"),
        view_y: view_range(r, "y"),
        view_y2: view_range(r, "y2"),
        x_log: axis("x")
            .and_then(|x| x.get("scale"))
            .and_then(|v| v.as_str())
            == Some("log"),
        y_log: axis("y")
            .and_then(|y| y.get("scale"))
            .and_then(|v| v.as_str())
            == Some("log"),
        ref_lines: r
            .extra
            .get("refLines")
            .and_then(|v| v.as_array())
            .map(|ls| {
                ls.iter()
                    .map(|l| lemma_plot::RefLineSpec {
                        axis: if l.get("axis").and_then(|a| a.as_str()) == Some("x") {
                            'x'
                        } else {
                            'y'
                        },
                        value: str_at(l.get("value")).unwrap_or_default(),
                        label: l
                            .get("label")
                            .and_then(|s| s.as_str())
                            .unwrap_or_default()
                            .to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        markers: r
            .extra
            .get("markers")
            .and_then(|v| v.as_array())
            .map(|ms| {
                ms.iter()
                    .map(|m| lemma_plot::MarkerSpec {
                        at: str_at(m.get("at")).unwrap_or_default(),
                        label: m
                            .get("label")
                            .and_then(|s| s.as_str())
                            .unwrap_or_default()
                            .to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn width_lu(r: &Region) -> i64 {
    r.props
        .get("width")
        .and_then(|w| w.as_i64())
        .unwrap_or(if r.kind == "sheet" { 12700 } else { 8467 })
}

/// Builds the Export IR: every page in order, regions in reading order grouped into rows,
/// calculations evaluated (SPEC-001 §3, §7). Region kinds without an export yet are skipped.
pub fn document(nb: &Notebook) -> Document {
    document_with(nb, &[])
}

/// [`document`] with setting overrides: an export profile (`calc-report` shows the
/// substitution lines, `clean` hides them).
pub fn document_with(nb: &Notebook, extra: &[(String, String)]) -> Document {
    let results = evaluate_with(nb, extra);
    let lines_of = |id: &str| {
        results
            .iter()
            .find(|b| b.id == id)
            .map(|b| calc_lines(&b.lines))
            .unwrap_or_default()
    };
    let tolerance = nb.row_tolerance();
    let settings = settings_with(nb, extra);
    let shown_kind = |r: &Region| {
        matches!(
            r.kind.as_str(),
            "sheet" | "text" | "plot" | "geometry" | "proof"
        )
    };
    // Plots see the calculation lines before them in reading order (SPEC-001 §3, §7.2).
    let mut sheet_so_far: Vec<String> = Vec::new();
    let mut pages = Vec::new();
    for page in nb.pages_in_order() {
        if page.scope == "isolated" {
            sheet_so_far.clear();
        }
        let x = |r: &Region| match r.anchor {
            Anchor::Canvas { x, .. } => x,
            Anchor::Flow { .. } => 0,
        };
        let shown: Vec<&Region> = page.regions.iter().filter(|r| shown_kind(r)).collect();
        let left = shown.iter().map(|r| x(r)).min().unwrap_or(0);
        let right = shown.iter().map(|r| x(r) + width_lu(r)).max().unwrap_or(1);
        let span = (right - left).max(1) as f64;
        let top = |r: &Region| match r.anchor {
            Anchor::Canvas { y, .. } => y,
            Anchor::Flow { .. } => 0,
        };
        // Rows with their top on the page, so the handwriting can go between them.
        let mut rows: Vec<(i64, Row)> = Vec::new();
        for row in reading_rows(&page.regions, tolerance) {
            let row: Vec<&Region> = row.into_iter().filter(|r| shown_kind(r)).collect();
            let row_top = row.iter().map(|r| top(r)).min().unwrap_or(0);
            let single = row.len() == 1;
            let items: Vec<Item> = row
                .into_iter()
                .map(|r| Item {
                    width: if single {
                        1.0
                    } else {
                        (width_lu(r) as f64 / span).min(1.0)
                    },
                    block: match r.kind.as_str() {
                        "sheet" => {
                            sheet_so_far.push(r.text.clone().unwrap_or_default());
                            Block::Calc(lines_of(&r.id))
                        }
                        "geometry" => {
                            if let Some(text) = r.sheet_text() {
                                sheet_so_far.push(text);
                            }
                            Block::Figure(Box::new(crate::figures::figure(r)))
                        }
                        "proof" => Block::Proof(Box::new(crate::figures::proof(r))),
                        "plot" => {
                            let spec = plot_spec(r);
                            let result =
                                lemma_plot::plot(&sheet_so_far.join("\n"), &settings, &spec)
                                    .map_err(|d| d.message);
                            Block::Plot(Box::new(PlotBlock { spec, result }))
                        }
                        _ => Block::Text(r.markdown.clone().unwrap_or_default()),
                    },
                })
                .collect();
            if !items.is_empty() {
                rows.push((row_top, Row { items }));
            }
        }
        for (y, w, figure) in crate::figures::ink_bands(&nb.page_ink(page)) {
            let width = if shown.is_empty() {
                1.0
            } else {
                (w as f64 / span).min(1.0)
            };
            rows.push((
                y,
                Row {
                    items: vec![Item {
                        width,
                        block: Block::Figure(Box::new(figure)),
                    }],
                },
            ));
        }
        rows.sort_by_key(|(y, _)| *y);
        pages.push(rows.into_iter().map(|(_, r)| r).collect());
    }
    Document {
        title: nb.manifest.notebook.title.clone(),
        unit_system: nb.setting("unitSystem").unwrap_or("SI").to_string(),
        mode: nb.setting("mode").unwrap_or("student").to_string(),
        exam: settings.exam,
        pages,
    }
}
