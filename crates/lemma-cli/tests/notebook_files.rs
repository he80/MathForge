//! `lemma eval` / `lemma check` on `.lemma` files, including one written by the browser
//! playground (tests/fixtures/playground-cantilever.lemma, produced by app/scripts/smoke-test.mjs).

use std::path::PathBuf;
use std::process::Command;

use lemma_format::{Anchor, AppInfo, Manifest, Notebook, NotebookInfo, Page, PageRef, Region};
use serde_json::{Map, Value, json};

fn lemma(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_lemma"))
        .args(args)
        .output()
        .expect("run lemma");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

fn fixture() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/playground-cantilever.lemma")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn reads_a_file_written_by_the_browser() {
    let (code, out) = lemma(&["eval", "--json", &fixture()]);
    assert_eq!(code, 0, "{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    let displays: Vec<&str> = report["calculations"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["lines"].as_array().unwrap())
        .filter_map(|l| l["display"].as_str())
        .collect();
    assert_eq!(
        displays,
        [
            "2.5 m",
            "10 kN",
            "200 GPa",
            "8.33×10⁶ mm⁴",
            "≈ 31.26 mm",
            "25 kN·m",
            "≈ 0.01251"
        ]
    );
    assert_eq!(report["errors"], 0);
    let (code, out) = lemma(&["check", &fixture()]);
    assert_eq!(code, 0, "{out}");
}

fn sheet(id: &str, x: i64, y: i64, text: &str) -> Region {
    Region {
        id: id.into(),
        kind: "sheet".into(),
        anchor: Anchor::Canvas { x, y, z: 0 },
        props: Map::new(),
        text: Some(text.into()),
        markdown: None,
        extra: Map::new(),
    }
}

fn notebook(title: &str, regions: Vec<Region>) -> Notebook {
    let mut settings = Map::new();
    settings.insert("unitSystem".into(), json!("SI"));
    Notebook {
        manifest: Manifest {
            format: "lemma".into(),
            format_version: lemma_format::FORMAT_VERSION.into(),
            parser_version: lemma_format::PARSER_VERSION,
            unit_db_version: None,
            app: AppInfo {
                name: "test".into(),
                version: "0".into(),
            },
            notebook: NotebookInfo {
                id: "N".into(),
                title: title.into(),
                settings,
                extra: Map::new(),
            },
            pages: vec![PageRef {
                id: "P".into(),
                order: "a0".into(),
            }],
            requires: vec![],
            extra: Map::new(),
        },
        pages: vec![Page {
            id: "P".into(),
            kind: "canvas".into(),
            template: json!({"type": "grid"}),
            scope: "continue".into(),
            regions,
            extra: Map::new(),
        }],
        other_parts: vec![],
    }
}

#[test]
fn check_reports_errors_with_exit_code_1() {
    // The right box is read after the left one (same row), so `F` is defined.
    let nb = notebook(
        "Errors",
        vec![
            sheet("R2", 12000, 1000, "F + 3[s] ==\nF =="),
            sheet("R1", 1000, 1000, "F = 12[kN]"),
        ],
    );
    let path = std::env::temp_dir().join(format!("lemma-check-{}.lemma", std::process::id()));
    std::fs::write(&path, lemma_format::write(&nb).unwrap()).unwrap();
    let path_str = path.to_string_lossy().into_owned();

    let (code, out) = lemma(&["check", &path_str]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("Calculation 2"), "{out}");
    assert!(out.contains("line 1: F + 3[s] =="), "{out}");
    assert!(out.contains("cannot add a force and a time"), "{out}");
    assert!(out.contains("1 line(s) with errors"), "{out}");

    let (code, out) = lemma(&["eval", &path_str]);
    assert_eq!(code, 0);
    assert!(out.contains("= 12 kN"), "{out}");
    let _ = std::fs::remove_file(path);
}

#[test]
fn rejects_files_that_are_not_lemma() {
    let path = std::env::temp_dir().join(format!("not-lemma-{}.lemma", std::process::id()));
    std::fs::write(&path, b"hello").unwrap();
    let (code, _) = lemma(&["eval", &path.to_string_lossy()]);
    assert_eq!(code, 2);
    let _ = std::fs::remove_file(path);
}

fn export(nb: &Notebook, to: &str) -> String {
    // Tests run in parallel: every export gets its own file.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir();
    let input = dir.join(format!(
        "lemma-export-{}-{n}-{to}.lemma",
        std::process::id()
    ));
    std::fs::write(&input, lemma_format::write(nb).unwrap()).unwrap();
    let (code, out) = lemma(&["export", &input.to_string_lossy(), "--to", to, "-o", "-"]);
    let _ = std::fs::remove_file(input);
    assert_eq!(code, 0, "{out}");
    out
}

#[test]
fn exports_latex_markdown_and_html() {
    let mut note = sheet("T", 1000, 0, "");
    note.kind = "text".into();
    note.text = None;
    note.markdown = Some("## Stress <script>alert(1)</script>\nσ = **F / A**".into());
    let source = "# Inputs\nF = 12.5 kN\nA = 250 mm²\nσ = F / A\nσ == MPa\nF + 3 s ==";
    let nb = notebook("Bar & <b>", vec![note, sheet("S", 1000, 2000, source)]);

    let tex = export(&nb, "tex");
    for expected in [
        r"\documentclass",
        r"{\LARGE\bfseries Bar \& <b>\par}",
        r"\textit{Inputs}",
        r"F &= 12.5 \,\mathrm{kN}",
        r"\sigma &= \frac{F}{A}",
        r"&= 50\,\mathrm{MPa}",
        r"\color{red}",
        r"\ensuremath{\sigma} = \textbf{F / A}",
    ] {
        assert!(tex.contains(expected), "missing {expected}:\n{tex}");
    }

    let md = export(&nb, "md");
    assert!(md.starts_with("# Bar & <b>\n"), "{md}");
    assert!(
        md.contains("$$\n\\begin{aligned}\nF &= 12.5 \\,\\mathrm{kN}"),
        "{md}"
    );
    assert!(md.contains("> ✕ `F + 3 s ==`: cannot add"), "{md}");

    let html = export(&nb, "html");
    assert!(html.starts_with("<!doctype html>"), "{html}");
    assert!(
        html.contains("<title>Bar &amp; &lt;b&gt;</title>"),
        "{html}"
    );
    assert!(!html.contains("<script>"), "text is escaped: {html}");
    assert!(
        html.contains("<mfrac><mrow><mi>F</mi></mrow><mrow><mi>A</mi></mrow></mfrac>"),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"res\">= 50 MPa</span>"),
        "{html}"
    );
    assert!(html.contains("class=\"err\""), "{html}");
}

#[test]
fn exports_a_pdf_without_a_browser() {
    let dir = std::env::temp_dir().join(format!("lemma-pdf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let (a, b) = (dir.join("a.pdf"), dir.join("b.pdf"));
    for out in [&a, &b] {
        let (code, _) = lemma(&[
            "export",
            &fixture(),
            "--to",
            "pdf",
            "-o",
            &out.to_string_lossy(),
        ]);
        assert_eq!(code, 0);
    }
    let pdf = std::fs::read(&a).expect("written");
    assert!(pdf.starts_with(b"%PDF-"), "a PDF file");
    assert!(
        pdf.ends_with(
            b"%%EOF
"
        ) || pdf.ends_with(b"%%EOF"),
        "complete"
    );
    assert_eq!(
        pdf,
        std::fs::read(&b).expect("written"),
        "the same notebook gives the same bytes"
    );
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/FontFile2"), "fonts are embedded");
    assert!(
        text.contains("/Type /Page") || text.contains("/Type/Page"),
        "has pages"
    );
    // The text can be copied: each font maps its glyphs back to characters (δ is U+03B4).
    assert!(
        text.contains("<03B4>") || text.contains("<03b4>"),
        "δ is in a ToUnicode map"
    );
    // To standard output it is refused: it is binary.
    let (code, _) = lemma(&["export", &fixture(), "--to", "pdf", "-o", "-"]);
    assert_eq!(code, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

fn plot_region(id: &str, y: i64, trace: &str, range: &str) -> Region {
    let mut r = sheet(id, 1000, y, "");
    r.kind = "plot".into();
    r.text = None;
    r.extra
        .insert("traces".into(), json!([{ "y": [trace], "x": "x" }]));
    r.extra.insert("x".into(), json!({ "range": [range] }));
    r.extra.insert("y".into(), json!({ "range": "auto" }));
    r
}

#[test]
fn exports_plots() {
    let beam = "L = 2.5 m\nP = 10 kN\nE = 200 GPa\nI = 8.33e6 mm^4\nw(x) = P·x²·(3L − x)/(6·E·I)";
    let nb = notebook(
        "Beam",
        vec![
            // Above the definitions: it sees nothing, so it reports why instead of a curve.
            plot_region("G0", 0, "w(x)", "0 ‥ L"),
            sheet("S", 1000, 1000, beam),
            {
                let mut p = plot_region("G1", 9000, "w(x)", "0 ‥ L");
                p.extra.insert(
                    "refLines".into(),
                    json!([{ "axis": "y", "value": ["L/250"], "label": "limit" }]),
                );
                p.extra
                    .insert("markers".into(), json!([{ "at": ["L"], "label": "δ_max" }]));
                p
            },
        ],
    );

    let html = export(&nb, "html");
    assert!(html.contains("<svg class=\"plot\""), "{html}");
    assert!(html.contains(">w(x) (mm)</text>"), "{html}");
    assert!(html.contains(">x (m)</text>"), "{html}");
    assert!(html.contains("<p class=\"err\">Plot: "), "{html}");
    assert!(html.contains(">limit = 10 mm</text>"), "{html}");
    assert!(html.contains(">δ_max = 31.26 mm</text>"), "{html}");

    let tex = export(&nb, "tex");
    for expected in [
        r"\usepackage{pgfplots}",
        r"\addplot[color=lemmaA, solid, thick, no markers]",
        "xtick={0,0.5,1,1.5,2,2.5}",
        r"xlabel={$x$ (m)}",
        r"{limit = 10 mm};",
        r"\addplot[only marks, mark=*, color=lemmaA, forget plot]",
    ] {
        assert!(tex.contains(expected), "missing {expected}:\n{tex}");
    }

    let md = export(&nb, "md");
    assert!(md.contains("| x (m) | w(x) (mm) |"), "{md}");
    assert!(md.contains("| 2.5 | 31.26 |"), "{md}");
    assert!(md.contains("- limit: y = 10 mm\n"), "{md}");
    assert!(
        md.contains("- δ_max at x = 2.5 m: w(x) = 31.26 mm\n"),
        "{md}"
    );
}

#[test]
fn exports_log_axes() {
    let rc = "R = 1 kΩ\nC = 100 nF\nf_c = 1/(2π·R·C)\nH(f) = 1/sqrt(1 + (f/f_c)²)";
    let nb = notebook(
        "Filter",
        vec![sheet("S", 1000, 0, rc), {
            let mut p = plot_region("G", 5000, "H(f)", "10 Hz ‥ 100 kHz");
            p.extra
                .insert("traces".into(), json!([{ "y": ["H(f)"], "x": "f" }]));
            p.extra.insert(
                "x".into(),
                json!({ "range": ["10 Hz ‥ 100 kHz"], "scale": "log" }),
            );
            p.extra
                .insert("y".into(), json!({ "range": "auto", "scale": "log" }));
            p
        }],
    );

    let tex = export(&nb, "tex");
    for expected in [
        "xmode=log, log basis x=10, xticklabels={{0.01},{0.1},{1},{10},{100}},",
        "ymode=log, log basis y=10,",
        "minor xtick={0.02,",
        "grid=both",
        r"xlabel={$f$ (kHz)}",
    ] {
        assert!(tex.contains(expected), "missing {expected}:\n{tex}");
    }

    let html = export(&nb, "html");
    assert!(html.contains(">f (kHz)</text>"), "{html}");
    assert!(html.contains("stroke=\"#f0f2f5\""), "minor grid: {html}");

    // Values at the decades.
    let md = export(&nb, "md");
    assert!(md.contains("| f (kHz) | H(f) |"), "{md}");
    assert!(md.contains("| 0.01 | 1 |"), "{md}");
    assert!(md.contains("| 100 | 0.01591 |"), "{md}");
}

#[test]
fn exports_the_zoomed_view() {
    let beam = "L = 2.5 m\nP = 10 kN\nE = 200 GPa\nI = 8.33e6 mm^4\nw(x) = P·x²·(3L − x)/(6·E·I)";
    let nb = notebook(
        "Beam",
        vec![sheet("S", 1000, 0, beam), {
            let mut p = plot_region("G", 9000, "w(x)", "0 ‥ L");
            p.extra.insert(
                "view".into(),
                json!({ "x": ["1[m] ‥ 2[m]"], "y": ["5[mm] ‥ 25[mm]"] }),
            );
            p
        }],
    );
    let tex = export(&nb, "tex");
    assert!(tex.contains("xmin=1, xmax=2, ymin=5, ymax=25,"), "{tex}");
    let md = export(&nb, "md");
    assert!(md.contains("| 1 | 6.503 |"), "{md}");
    assert!(!md.contains("| 0.5 |"), "{md}");
}

#[test]
fn exports_a_right_axis() {
    let beam = "L = 2.5 m\nP = 10 kN\nE = 200 GPa\nI = 8.33e6 mm^4\nw(x) = P·x²·(3L − x)/(6·E·I)\nM(x) = P·(L − x)";
    let nb = notebook(
        "Beam",
        vec![sheet("S", 1000, 0, beam), {
            let mut p = plot_region("G", 9000, "w(x)", "0 ‥ L");
            p.extra.insert(
                "traces".into(),
                json!([{ "y": ["w(x)"], "x": "x" }, { "y": ["M(x)"], "x": "x" }]),
            );
            p.extra
                .insert("y2".into(), json!({ "range": "auto", "unit": ["kN·m"] }));
            p.extra.insert(
                "refLines".into(),
                json!([{ "axis": "y", "value": ["20 kN·m"], "label": "M_allow" }]),
            );
            p
        }],
    );
    let html = export(&nb, "html");
    assert!(html.contains(">w(x) (mm)</text>"), "{html}");
    assert!(
        html.contains(">M(x) (kN·m)</text>"),
        "right axis title: {html}"
    );
    assert!(html.contains(">M(x) (right)</text>"), "legend: {html}");
    assert!(html.contains(">M_allow = 20 kN·m</text>"), "{html}");

    let tex = export(&nb, "tex");
    for expected in [
        "axis y line*=left",
        r"axis y line*=right, axis x line=none, ylabel={$M(x)$ (kN\textperiodcentered{}m)}",
        r"\addplot[color=lemmaB, dashed, thick, no markers]",
        r"{M\_allow = 20 kN\textperiodcentered{}m};",
    ] {
        assert!(tex.contains(expected), "missing {expected}:\n{tex}");
    }
    assert_eq!(tex.matches(r"\begin{axis}").count(), 2, "{tex}");

    let md = export(&nb, "md");
    assert!(md.contains("| x (m) | w(x) (mm) | M(x) (kN·m) |"), "{md}");
    assert!(md.contains("| 0 | 0 | 25 |"), "{md}");
    assert!(md.contains("- M_allow: y (right axis) = 20 kN·m\n"), "{md}");
}

/// The parts of a .docx written by `lemma export --to docx` (kept in the target folder, so the
/// Open XML validator in tools/docx-validate can check the same file).
fn export_docx(nb: &Notebook, name: &str) -> std::collections::BTreeMap<String, String> {
    use std::io::Read;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("docx");
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join(format!("{name}.lemma"));
    let output = dir.join(format!("{name}.docx"));
    std::fs::write(&input, lemma_format::write(nb).unwrap()).unwrap();
    let (code, out) = lemma(&[
        "export",
        &input.to_string_lossy(),
        "--to",
        "docx",
        "-o",
        &output.to_string_lossy(),
    ]);
    assert_eq!(code, 0, "{out}");
    let bytes = std::fs::read(&output).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut parts = std::collections::BTreeMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        parts.insert(name, s);
    }
    parts
}

#[test]
fn exports_word_documents() {
    let beam = "L = 2.5 m\nP = 10 kN\nE = 200 GPa\nI = 8.33e6 mm^4\nw(x) = P·x²·(3L − x)/(6·E·I)\nδ = w(L) == mm\n# Load and a solve block\nq(x) = 4 kN/m · (1 − x/L)\nR = ∫_0^L q(x) dx == kN\nsolve a ≈ 1 m/s², t ≈ 1 s:\n  25 m/s = a·t\n  40 m = 25 m/s·t − a·t²/2\nM(x) = P·(L − x)";
    let mut text = sheet("T", 1000, 0, "");
    text.kind = "text".into();
    text.text = None;
    text.markdown = Some(
        "## Cantilever\nA **point load** at the free end, see [Eurocode](https://example.org/ec3).\n- deflection\n- moment"
            .into(),
    );
    text.props.insert("width".into(), json!(8000));
    let mut calc = sheet("S", 10000, 0, beam);
    calc.props.insert("width".into(), json!(12000));
    let mut limits = plot_region("G1", 20000, "w(x)", "0 ‥ L");
    limits.extra.insert(
        "refLines".into(),
        json!([{ "axis": "y", "value": ["L/250"], "label": "limit" }]),
    );
    limits
        .extra
        .insert("markers".into(), json!([{ "at": ["L"], "label": "δ" }]));
    let mut two = plot_region("G2", 30000, "w(x)", "0 ‥ L");
    two.extra.insert(
        "traces".into(),
        json!([{ "y": ["w(x)"], "x": "x" }, { "y": ["M(x)"], "x": "x" }]),
    );
    let mut log = plot_region("G3", 40000, "1/x", "0.01 ‥ 100");
    log.extra.insert(
        "x".into(),
        json!({ "range": ["0.01 ‥ 100"], "scale": "log" }),
    );
    log.extra
        .insert("y".into(), json!({ "range": "auto", "scale": "log" }));
    let nb = notebook("Beam & load", vec![text, calc, limits, two, log]);
    let parts = export_docx(&nb, "full");

    for name in [
        "[Content_Types].xml",
        "_rels/.rels",
        "word/document.xml",
        "word/_rels/document.xml.rels",
        "word/styles.xml",
        "word/charts/chart1.xml",
        "word/charts/chart3.xml",
        "docProps/core.xml",
    ] {
        assert!(
            parts.contains_key(name),
            "missing {name}: {:?}",
            parts.keys()
        );
    }
    let doc = &parts["word/document.xml"];
    for expected in [
        "<w:pStyle w:val=\"Title\"/></w:pPr><w:r><w:t xml:space=\"preserve\">Beam &amp; load</w:t>",
        "<w:pStyle w:val=\"Heading2\"/>",
        "<w:b/></w:rPr><w:t xml:space=\"preserve\">point load</w:t>",
        "<w:hyperlink r:id=\"rIdLink1\">",
        // Text and calculation side by side.
        "<w:tbl>",
        // Editable equations: a fraction, an integral with limits, upright units, results.
        "<m:oMath>",
        "<m:f><m:num>",
        "<m:nary><m:naryPr><m:chr m:val=\"∫\"/>",
        " ≈ </m:t></m:r><m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr><m:t xml:space=\"preserve\">31.26 mm</m:t>",
        "5 kN",
        "⇒  a = 7.81",
        // Comments as notes, charts as drawings.
        "<w:pStyle w:val=\"Note\"/>",
        "<c:chart xmlns:c=",
    ] {
        assert!(doc.contains(expected), "missing {expected}");
    }
    assert!(parts["word/_rels/document.xml.rels"].contains("TargetMode=\"External\""));
    // Charts: limit line and marker series, a right axis, log scales.
    let c1 = &parts["word/charts/chart1.xml"];
    assert!(c1.contains("<c:v>limit = 10 mm</c:v>") && c1.contains("<c:symbol val=\"circle\"/>"));
    assert!(
        c1.contains("<c:v>x (m)</c:v>") || c1.contains("<a:t>x (m)</a:t>"),
        "{c1}"
    );
    let c2 = &parts["word/charts/chart2.xml"];
    assert!(c2.contains("<c:axPos val=\"r\"/>") && c2.matches("<c:scatterChart>").count() == 2);
    let c3 = &parts["word/charts/chart3.xml"];
    assert!(c3.matches("<c:logBase val=\"10\"/>").count() == 2);
}

/// A scratch copy of the browser-saved fixture.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-tools");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.lemma"));
    std::fs::copy(fixture(), &path).unwrap();
    path
}

#[test]
fn set_sweep_convert_and_diff() {
    let base = scratch("base");
    let p = |p: &PathBuf| p.to_string_lossy().into_owned();

    // set: change an input, save, list what changed.
    let changed = scratch("changed");
    let (code, out) = lemma(&["set", &p(&changed), "L=3 m"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("L = 2.5[m]  →  L = 3 m"), "{out}");
    assert!(out.contains("≈ 31.26 mm  →  ≈ 54.02 mm"), "{out}");
    let (_, evals) = lemma(&["eval", &p(&changed)]);
    assert!(evals.contains("≈ 54.02 mm"), "{evals}");
    let (code, out) = lemma(&["set", &p(&changed), "nope=1"]);
    assert_eq!(code, 2);
    assert!(out.is_empty());

    // sweep: a table, and CSV with units in the header.
    let (code, out) = lemma(&[
        "sweep",
        &p(&base),
        "--param",
        "L=2m..3m:0.5m",
        "--out",
        "δ",
        "--out",
        "M",
    ]);
    assert_eq!(code, 0, "{out}");
    let rows: Vec<&str> = out.lines().collect();
    assert_eq!(
        rows[0].split_whitespace().collect::<Vec<_>>(),
        ["L", "(m)", "δ", "(mm)", "M", "(kN·m)"]
    );
    assert_eq!(
        rows[2].split_whitespace().collect::<Vec<_>>(),
        ["2.5", "31.26", "25"]
    );
    let (_, csv) = lemma(&[
        "sweep",
        &p(&base),
        "--param",
        "L=2 m..3 m:0.5 m",
        "--out",
        "δ",
        "--csv",
    ]);
    assert_eq!(csv, "L (m),δ (mm)\n2,16.01\n2.5,31.26\n3,54.02\n");

    // convert: to the text form and back, and the text form can be used directly.
    let md = base.with_extension("lemma.md");
    let (code, out) = lemma(&["convert", &p(&base), "-o", &p(&md)]);
    assert_eq!(code, 0, "{out}");
    let text = std::fs::read_to_string(&md).unwrap();
    assert!(
        text.contains("```calc {#") && text.contains("δ = P·L³ / (3·E·I) == mm"),
        "{text}"
    );
    let back = base.with_file_name("back.lemma");
    assert_eq!(lemma(&["convert", &p(&md), "-o", &p(&back)]).0, 0);
    let read = |path: &PathBuf| lemma_format::read(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(read(&back).pages, read(&base).pages);
    let (code, out) = lemma(&["check", &p(&md)]);
    assert_eq!(code, 0, "{out}");
    // Exporting the text form to Markdown writes `name.md` beside it, never over it.
    let before = std::fs::read_to_string(&md).unwrap();
    let (code, out) = lemma(&["export", &p(&md), "--to", "md"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(std::fs::read_to_string(&md).unwrap(), before);
    assert!(base.with_extension("md").exists());
    let (code, _) = lemma(&["export", &p(&md), "--to", "md", "-o", &p(&md)]);
    assert_eq!(code, 2, "the notebook itself is not an export target");
    assert_eq!(std::fs::read_to_string(&md).unwrap(), before);

    // diff: changed definitions and results; exit 1 when they differ, 0 when not.
    let (code, out) = lemma(&["diff", &p(&base), &p(&changed)]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("~ L = 2.5[m]  →  L = 3 m"), "{out}");
    assert!(out.contains("δ: ≈ 31.26 mm  →  ≈ 54.02 mm"), "{out}");
    assert!(out.contains("δ / L: ≈ 0.01251  →  ≈ 0.01801"), "{out}");
    let (code, out) = lemma(&["diff", &p(&base), &p(&md)]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn export_profiles_show_or_hide_the_working() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("profiles");
    std::fs::create_dir_all(&dir).unwrap();
    let source = "F = 12.5 kN\nA = 250 mm²\nσ = F/A == MPa";
    let tex = |mode: &str, profile: Option<&str>| {
        let mut nb = notebook("Bar", vec![sheet("S", 1000, 0, source)]);
        nb.manifest
            .notebook
            .settings
            .insert("mode".into(), json!(mode));
        let input = dir.join(format!("{mode}-{}.lemma", profile.unwrap_or("default")));
        std::fs::write(&input, lemma_format::write(&nb).unwrap()).unwrap();
        let path = input.to_string_lossy().into_owned();
        let mut args = vec!["export", &path, "--to", "tex", "-o", "-"];
        if let Some(p) = profile {
            args.extend(["--profile", p]);
        }
        let (code, out) = lemma(&args);
        assert_eq!(code, 0, "{out}");
        out
    };
    let working = r"\frac{12.5 \,\mathrm{kN}}{250 \,\mathrm{mm^{2}}}";
    // Student mode shows the substitution line; a clean export leaves it out.
    assert!(tex("student", None).contains(working));
    assert!(!tex("student", Some("clean")).contains(working));
    // Engineer mode hides it on screen, and a calc report shows it.
    assert!(!tex("engineer", None).contains(working));
    assert!(tex("engineer", Some("calc-report")).contains(working));
    let (code, _) = lemma(&[
        "export",
        &fixture(),
        "--to",
        "tex",
        "--profile",
        "nope",
        "-o",
        "-",
    ]);
    assert_eq!(code, 2);
}

#[test]
fn check_my_work_in_eval_and_exports() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("check-work");
    std::fs::create_dir_all(&dir).unwrap();
    let source = "F = 12.5 kN
A = 250 mm²
σ = F/A
  = 12.5 kN / 250 mm²
  = 5 MPa";
    let mut nb = notebook("Bar", vec![sheet("S", 1000, 0, source)]);
    nb.manifest
        .notebook
        .settings
        .insert("mode".into(), json!("student"));
    let input = dir.join("steps.lemma");
    std::fs::write(&input, lemma_format::write(&nb).unwrap()).unwrap();
    let path = input.to_string_lossy().into_owned();
    let (code, out) = lemma(&["eval", &path]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("✓") && out.contains("✗ This line is 10⁻¹ times"),
        "{out}"
    );
    assert!(!out.contains("50 MPa"), "the answer stays hidden: {out}");
    let (_, out) = lemma(&["eval", &path, "--json"]);
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let lines = &report["calculations"][0]["lines"];
    assert_eq!(lines[3]["check"]["follows"], json!(true));
    assert_eq!(lines[4]["check"]["follows"], json!(false));
    let (_, html) = lemma(&["export", &path, "--to", "html", "-o", "-"]);
    assert!(
        html.contains("check ok") && html.contains("check no"),
        "{html}"
    );
    let (_, tex) = lemma(&["export", &path, "--to", "tex", "-o", "-"]);
    assert!(
        tex.contains(r"\checkmark") && tex.contains(r"\times"),
        "{tex}"
    );
}

#[test]
fn exam_mode_keeps_the_helps_off_in_exports() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("exam");
    std::fs::create_dir_all(&dir).unwrap();
    let source = "F = 12.5 kN\nA = 250 mm²\nσ = F/A == MPa\nL = 12 in\nL == mm\nx = 2·3\n  = 6";
    let mut nb = notebook("Test", vec![sheet("S", 1000, 0, source)]);
    let settings = &mut nb.manifest.notebook.settings;
    settings.insert("mode".into(), json!("student"));
    settings.insert("examMode".into(), json!(true));
    let input = dir.join("test.lemma");
    std::fs::write(&input, lemma_format::write(&nb).unwrap()).unwrap();
    let path = input.to_string_lossy().into_owned();
    // Even a calc report: no working, no unit chain, no ✓ / ✗.
    let (code, tex) = lemma(&[
        "export",
        &path,
        "--to",
        "tex",
        "--profile",
        "calc-report",
        "-o",
        "-",
    ]);
    assert_eq!(code, 0, "{tex}");
    assert!(!tex.contains(r"\frac{12.5"), "{tex}");
    assert!(!tex.contains("25.4"), "{tex}");
    assert!(!tex.contains(r"\checkmark"), "{tex}");
    assert!(tex.contains("exam"), "the header says it is an exam: {tex}");
    let (_, out) = lemma(&["eval", &path]);
    assert!(out.contains("= 50 MPa") && !out.contains('✓'), "{out}");
}

#[test]
fn solved_equations_show_their_steps() {
    let mut nb = notebook("Steps", vec![sheet("S", 1058, 3969, "2x + 3 = 7")]);
    let tex = export(&nb, "tex");
    assert!(tex.contains(r"\;\Rightarrow\; x = 2"), "{tex}");
    assert!(
        tex.contains(r"2 x &= 4 \quad \text{\footnotesize\itshape subtract 3 from both sides}"),
        "{tex}"
    );
    let html = export(&nb, "html");
    assert!(
        html.contains("<span class=\"res\">⇒ x = 2</span>"),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"why\">divide both sides by 2</span>"),
        "{html}"
    );
    let dir = std::env::temp_dir();
    let input = dir.join(format!("lemma-steps-{}.lemma", std::process::id()));
    std::fs::write(&input, lemma_format::write(&nb).unwrap()).unwrap();
    let (_, text) = lemma(&["eval", &input.to_string_lossy()]);
    assert!(text.contains("⇒ x = 2"), "{text}");
    assert!(
        text.contains("2x = 4   (subtract 3 from both sides)"),
        "{text}"
    );
    // Engineer mode: solved, the steps only on request.
    nb.manifest
        .notebook
        .settings
        .insert("mode".into(), json!("engineer"));
    let tex = export(&nb, "tex");
    assert!(tex.contains(r"\Rightarrow\; x = 2"), "{tex}");
    assert!(!tex.contains("subtract 3"), "{tex}");
    nb.manifest
        .notebook
        .settings
        .insert("showSteps".into(), json!(true));
    std::fs::write(&input, lemma_format::write(&nb).unwrap()).unwrap();
    let (_, text) = lemma(&["eval", &input.to_string_lossy()]);
    let _ = std::fs::remove_file(&input);
    assert!(text.contains("(subtract 3 from both sides)"), "{text}");
}
