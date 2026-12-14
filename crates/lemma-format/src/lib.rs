//! The `.lemma` file format (SPEC-001 §10): a ZIP container with a `mimetype` entry, a
//! `manifest.json`, one JSON file per page, and any other parts (assets, caches) which are
//! preserved untouched on save.
//!
//! Unknown JSON fields are preserved too (SPEC-001 §10.5), so a file written by a newer app
//! survives a round trip through an older one.

pub mod ink;

use std::cmp::Ordering;
use std::io::{Cursor, Read, Write};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Media type written to the `mimetype` entry of every `.lemma` file.
pub const MIME_TYPE: &str = "application/vnd.lemma+zip";

/// Current file format version (semver, SPEC-001 §10.5).
pub const FORMAT_VERSION: &str = "0.1.0";

/// Current math-tree parser version (SPEC-001 §10.5).
pub const PARSER_VERSION: u32 = 1;

/// Layout units per CSS pixel at 96 dpi (1 lu = 10 µm; SPEC-001 §2.2).
pub const LU_PER_PX: f64 = 26.458_333;

/// Default reading-order row tolerance in lu (3 mm; SPEC-001 §3).
pub const ROW_TOLERANCE_LU: i64 = 300;

/// Errors reading or writing a `.lemma` file.
#[derive(Debug)]
pub enum FormatError {
    /// The ZIP container is invalid.
    Zip(String),
    /// A JSON part is invalid.
    Json(String),
    /// A required part is missing.
    Missing(String),
    /// The `mimetype` entry is wrong (not a `.lemma` file).
    NotLemma(String),
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FormatError::Zip(m) => write!(f, "not a valid .lemma container: {m}"),
            FormatError::Json(m) => write!(f, "invalid .lemma content: {m}"),
            FormatError::Missing(p) => write!(f, "missing part `{p}`"),
            FormatError::NotLemma(m) => write!(f, "not a .lemma file (mimetype `{m}`)"),
        }
    }
}

impl std::error::Error for FormatError {}

impl From<zip::result::ZipError> for FormatError {
    fn from(e: zip::result::ZipError) -> Self {
        FormatError::Zip(e.to_string())
    }
}

/// The application that wrote the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppInfo {
    /// Name.
    pub name: String,
    /// Version.
    pub version: String,
}

/// Notebook identity and settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NotebookInfo {
    /// ULID.
    pub id: String,
    /// Title.
    #[serde(default)]
    pub title: String,
    /// Settings (`unitSystem`, `mode`, `rowTolerance`, …), kept as JSON.
    #[serde(default)]
    pub settings: Map<String, Value>,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A page reference in the manifest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageRef {
    /// Page ULID (its file is `pages/<id>.json`).
    pub id: String,
    /// Fractional order key.
    pub order: String,
}

/// `manifest.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// Always `"lemma"`.
    pub format: String,
    /// Format version.
    pub format_version: String,
    /// Parser version.
    pub parser_version: u32,
    /// Unit database version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_db_version: Option<String>,
    /// Writing application.
    pub app: AppInfo,
    /// Notebook info.
    pub notebook: NotebookInfo,
    /// Pages.
    pub pages: Vec<PageRef>,
    /// Plugins required by regions in this file.
    #[serde(default)]
    pub requires: Vec<String>,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Where a region sits (SPEC-001 §2.4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Anchor {
    /// Canvas position in lu.
    Canvas {
        /// Left, lu.
        x: i64,
        /// Top, lu.
        y: i64,
        /// Stacking order.
        #[serde(default)]
        z: i64,
    },
    /// Position in a flow page (fractional order key).
    Flow {
        /// Order key.
        flow: String,
    },
}

/// A region. Kind-specific fields used today are typed; everything else is preserved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    /// ULID.
    pub id: String,
    /// `sheet`, `text`, `math`, … (SPEC-001 §2.4).
    pub kind: String,
    /// Position.
    pub anchor: Anchor,
    /// Kind-specific properties (e.g. `width` in lu).
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub props: Map<String, Value>,
    /// `sheet`: linear-notation lines (SPEC-001 §2.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// `text`: Markdown source (SPEC-001 §2.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub markdown: Option<String>,
    /// Unknown fields (e.g. `tree` on math regions), preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Region {
    /// The calculation lines this region adds to the sheet: a `sheet`'s text, or a `geometry`
    /// figure's measures as `name = value` lines (SPEC-011 §2.2), from the values the app saved.
    pub fn sheet_text(&self) -> Option<String> {
        match self.kind.as_str() {
            "sheet" => Some(self.text.clone().unwrap_or_default()),
            "geometry" => {
                let lines: Vec<String> = self
                    .extra
                    .get("measures")
                    .and_then(Value::as_array)
                    .map(|ms| {
                        ms.iter()
                            .filter_map(|m| {
                                Some(format!(
                                    "{} = {}",
                                    m.get("name")?.as_str()?,
                                    m.get("value")?.as_str()?
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                (!lines.is_empty()).then(|| lines.join("\n"))
            }
            _ => None,
        }
    }
}

/// `pages/<id>.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page {
    /// ULID.
    pub id: String,
    /// `canvas` or `flow`.
    pub kind: String,
    /// Background template.
    #[serde(default)]
    pub template: Value,
    /// `continue` or `isolated` (SPEC-001 §2.3).
    #[serde(default = "default_scope")]
    pub scope: String,
    /// Regions.
    #[serde(default)]
    pub regions: Vec<Region>,
    /// Unknown fields (size, ink, …), preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn default_scope() -> String {
    "continue".to_string()
}

/// A whole notebook file.
#[derive(Clone, Debug, PartialEq)]
pub struct Notebook {
    /// The manifest.
    pub manifest: Manifest,
    /// Pages in manifest order.
    pub pages: Vec<Page>,
    /// Every other part (assets, caches, thumbnails), preserved byte-for-byte.
    pub other_parts: Vec<(String, Vec<u8>)>,
}

impl Notebook {
    /// Pages sorted by their order key.
    pub fn pages_in_order(&self) -> Vec<&Page> {
        let order = |id: &str| {
            self.manifest
                .pages
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.order.clone())
                .unwrap_or_default()
        };
        let mut pages: Vec<&Page> = self.pages.iter().collect();
        pages.sort_by_key(|p| order(&p.id));
        pages
    }

    /// The handwriting of a page (its `ink` part, SPEC-001 §10.4); none when it has none or the
    /// stream can't be read.
    pub fn page_ink(&self, page: &Page) -> Vec<ink::Stroke> {
        page.extra
            .get("ink")
            .and_then(Value::as_str)
            .and_then(|name| self.other_parts.iter().find(|(n, _)| n == name))
            .and_then(|(_, bytes)| ink::read(bytes).ok())
            .unwrap_or_default()
    }

    /// The notebook's row tolerance for reading order (lu).
    pub fn row_tolerance(&self) -> i64 {
        self.manifest
            .notebook
            .settings
            .get("rowTolerance")
            .and_then(Value::as_i64)
            .unwrap_or(ROW_TOLERANCE_LU)
    }

    /// A string setting (`unitSystem`, `mode`, …).
    pub fn setting(&self, key: &str) -> Option<&str> {
        self.manifest
            .notebook
            .settings
            .get(key)
            .and_then(Value::as_str)
    }
}

fn read_part(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>, FormatError> {
    let mut file = archive
        .by_name(name)
        .map_err(|_| FormatError::Missing(name.to_string()))?;
    let mut data = Vec::new();
    file.read_to_end(&mut data)
        .map_err(|e| FormatError::Zip(e.to_string()))?;
    Ok(data)
}

fn json<T: for<'de> Deserialize<'de>>(name: &str, data: &[u8]) -> Result<T, FormatError> {
    serde_json::from_slice(data).map_err(|e| FormatError::Json(format!("{name}: {e}")))
}

/// Reads a `.lemma` file.
pub fn read(bytes: &[u8]) -> Result<Notebook, FormatError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let mime = read_part(&mut archive, "mimetype")?;
    let mime = String::from_utf8_lossy(&mime).trim().to_string();
    if mime != MIME_TYPE {
        return Err(FormatError::NotLemma(mime));
    }
    let manifest: Manifest = json("manifest.json", &read_part(&mut archive, "manifest.json")?)?;
    let mut pages = Vec::new();
    let mut known = vec!["mimetype".to_string(), "manifest.json".to_string()];
    for p in &manifest.pages {
        let name = format!("pages/{}.json", p.id);
        pages.push(json::<Page>(&name, &read_part(&mut archive, &name)?)?);
        known.push(name);
    }
    let names = archive
        .file_names()
        .map(|n| n.map(|c| c.into_owned()))
        .collect::<Result<Vec<String>, _>>()?;
    let mut other_parts = Vec::new();
    for name in names {
        if !known.contains(&name) && !name.ends_with('/') {
            other_parts.push((name.clone(), read_part(&mut archive, &name)?));
        }
    }
    Ok(Notebook {
        manifest,
        pages,
        other_parts,
    })
}

/// Writes a `.lemma` file: `mimetype` first and stored, JSON parts deflated.
pub fn write(nb: &Notebook) -> Result<Vec<u8>, FormatError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let io = |e: std::io::Error| FormatError::Zip(e.to_string());
    let to_json = |v: &dyn erased::Json| v.pretty().map_err(|e| FormatError::Json(e.to_string()));

    zip.start_file("mimetype", stored)?;
    zip.write_all(MIME_TYPE.as_bytes()).map_err(io)?;
    zip.start_file("manifest.json", deflated)?;
    zip.write_all(&to_json(&nb.manifest)?).map_err(io)?;
    for page in &nb.pages {
        zip.start_file(format!("pages/{}.json", page.id), deflated)?;
        zip.write_all(&to_json(page)?).map_err(io)?;
    }
    for (name, data) in &nb.other_parts {
        zip.start_file(name.as_str(), deflated)?;
        zip.write_all(data).map_err(io)?;
    }
    Ok(zip.finish()?.into_inner())
}

mod erased {
    /// Pretty JSON for any serializable part (keeps `write` free of generic closures).
    pub trait Json {
        fn pretty(&self) -> Result<Vec<u8>, serde_json::Error>;
    }

    impl<T: serde::Serialize> Json for T {
        fn pretty(&self) -> Result<Vec<u8>, serde_json::Error> {
            serde_json::to_vec_pretty(self)
        }
    }
}

/// Regions of a page in reading order (SPEC-001 §3). Canvas regions are grouped into rows by
/// their top edge (within `row_tolerance` lu) and ordered left to right within a row; flow
/// regions follow their order key. Ties break on the ID, so the order is deterministic.
pub fn reading_order(regions: &[Region], row_tolerance: i64) -> Vec<&Region> {
    reading_rows(regions, row_tolerance)
        .into_iter()
        .flatten()
        .collect()
}

/// [`reading_order`] grouped into rows: regions side by side on a canvas share a row (for
/// layouts that keep them side by side, such as exports); each flow region is its own row.
pub fn reading_rows(regions: &[Region], row_tolerance: i64) -> Vec<Vec<&Region>> {
    let pos = |r: &Region| match &r.anchor {
        Anchor::Canvas { x, y, .. } => (*y, *x),
        Anchor::Flow { .. } => (i64::MAX, i64::MAX),
    };
    let mut canvas: Vec<&Region> = regions
        .iter()
        .filter(|r| matches!(r.anchor, Anchor::Canvas { .. }))
        .collect();
    canvas.sort_by(|a, b| pos(a).cmp(&pos(b)).then_with(|| a.id.cmp(&b.id)));
    let mut rows: Vec<Vec<&Region>> = Vec::new();
    for r in canvas {
        let starts_row = match rows.last() {
            Some(row) => pos(r).0 > pos(row[0]).0 + row_tolerance,
            None => true,
        };
        if starts_row {
            rows.push(vec![r]);
        } else if let Some(row) = rows.last_mut() {
            row.push(r);
        }
    }
    let mut out: Vec<Vec<&Region>> = Vec::new();
    for mut row in rows {
        row.sort_by(|a, b| {
            let (pa, pb) = (pos(a), pos(b));
            pa.1.cmp(&pb.1)
                .then(pa.0.cmp(&pb.0))
                .then_with(|| a.id.cmp(&b.id))
        });
        out.push(row);
    }
    let mut flow: Vec<&Region> = regions
        .iter()
        .filter(|r| matches!(r.anchor, Anchor::Flow { .. }))
        .collect();
    flow.sort_by(|a, b| match (&a.anchor, &b.anchor) {
        (Anchor::Flow { flow: fa }, Anchor::Flow { flow: fb }) => {
            fa.cmp(fb).then_with(|| a.id.cmp(&b.id))
        }
        _ => Ordering::Equal,
    });
    out.extend(flow.into_iter().map(|r| vec![r]));
    out
}

/// A new ULID (time-ordered, 26 Crockford base-32 characters), for ids of regions, pages and
/// notebooks written outside the app (CLI, MCP, text form).
pub fn new_id() -> String {
    use std::hash::BuildHasher;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let n = COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
    let state = std::collections::hash_map::RandomState::new();
    let r1 = state.hash_one((ms, n, std::process::id()));
    let r2 = state.hash_one((r1, n));
    let random = ((u128::from(r1) << 64) | u128::from(r2)) & ((1u128 << 80) - 1);
    let mut v = ((ms & ((1u128 << 48) - 1)) << 80) | random;
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut out = [0u8; 26];
    for c in out.iter_mut().rev() {
        *c = ALPHABET[(v & 31) as usize];
        v >>= 5;
    }
    String::from_utf8(out.to_vec()).expect("ASCII")
}

/// Canvas lu for CSS pixels, as the playground saves positions.
pub fn lu(px: f64) -> i64 {
    (px * LU_PER_PX).round() as i64
}

/// Height of a region on a canvas page, as the playground estimates it (lu).
pub fn estimated_height(r: &Region) -> i64 {
    match r.kind.as_str() {
        "plot" => lu(250.0 + 80.0),
        "geometry" => r
            .extra
            .get("size")
            .and_then(|s| s.get("h"))
            .and_then(Value::as_i64)
            .map_or(lu(410.0), |h| h + lu(110.0)),
        "proof" => {
            let n = |k: &str| r.extra.get(k).and_then(Value::as_array).map_or(0, Vec::len);
            lu(170.0 + 34.0 * (n("given") + n("steps")) as f64)
        }
        "sheet" => lu(r.text.as_deref().unwrap_or("").split('\n').count() as f64 * 34.0 + 52.0),
        _ => lu(r.markdown.as_deref().unwrap_or("").split('\n').count() as f64 * 24.0 + 60.0),
    }
}

/// Width of a region on a canvas page (lu), from `props.width`.
pub fn width(r: &Region) -> i64 {
    r.props
        .get("width")
        .and_then(Value::as_i64)
        .unwrap_or(lu(if r.kind == "sheet" { 480.0 } else { 560.0 }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn region(id: &str, kind: &str, x: i64, y: i64, text: &str) -> Region {
        Region {
            id: id.into(),
            kind: kind.into(),
            anchor: Anchor::Canvas { x, y, z: 0 },
            props: Map::new(),
            text: (kind == "sheet").then(|| text.into()),
            markdown: (kind == "text").then(|| text.into()),
            extra: Map::new(),
        }
    }

    fn sample() -> Notebook {
        let mut settings = Map::new();
        settings.insert("unitSystem".into(), json!("SI"));
        Notebook {
            manifest: Manifest {
                format: "lemma".into(),
                format_version: FORMAT_VERSION.into(),
                parser_version: PARSER_VERSION,
                unit_db_version: None,
                app: AppInfo {
                    name: "test".into(),
                    version: "0".into(),
                },
                notebook: NotebookInfo {
                    id: "N1".into(),
                    title: "T".into(),
                    settings,
                    extra: Map::new(),
                },
                pages: vec![PageRef {
                    id: "P1".into(),
                    order: "a0".into(),
                }],
                requires: vec![],
                extra: Map::new(),
            },
            pages: vec![Page {
                id: "P1".into(),
                kind: "canvas".into(),
                template: json!({"type": "grid"}),
                scope: "continue".into(),
                regions: vec![
                    region("R2", "sheet", 12000, 4000, "σ = F / A"),
                    region("R1", "sheet", 1000, 4100, "F = 12.5[kN]"),
                    region("R3", "text", 1000, 800, "## Title"),
                ],
                extra: Map::new(),
            }],
            other_parts: vec![("assets/note.txt".into(), b"kept".to_vec())],
        }
    }

    #[test]
    fn round_trip() {
        let nb = sample();
        let bytes = write(&nb).unwrap();
        assert_eq!(read(&bytes).unwrap(), nb);
    }

    #[test]
    fn mimetype_is_first_and_stored() {
        let bytes = write(&sample()).unwrap();
        // Local file header: name starts at offset 30; method at offset 8 (0 = stored).
        assert_eq!(&bytes[30..38], b"mimetype");
        assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), 0);
    }

    #[test]
    fn unknown_fields_survive() {
        let mut nb = sample();
        nb.pages[0].regions[0]
            .extra
            .insert("tree".into(), json!(["F≔1"]));
        nb.manifest.extra.insert("future".into(), json!({"x": 1}));
        let back = read(&write(&nb).unwrap()).unwrap();
        assert_eq!(back.pages[0].regions[0].extra["tree"], json!(["F≔1"]));
        assert_eq!(back.manifest.extra["future"], json!({"x": 1}));
    }

    #[test]
    fn reading_order_rows_then_columns() {
        let nb = sample();
        let ids: Vec<&str> = reading_order(&nb.pages[0].regions, ROW_TOLERANCE_LU)
            .iter()
            .map(|r| r.id.as_str())
            .collect();
        // R3 is on top; R1 and R2 are in one row (tops 100 lu apart), left to right.
        assert_eq!(ids, ["R3", "R1", "R2"]);
        let strict: Vec<&str> = reading_order(&nb.pages[0].regions, 50)
            .iter()
            .map(|r| r.id.as_str())
            .collect();
        assert_eq!(strict, ["R3", "R2", "R1"]);
    }

    #[test]
    fn rejects_non_lemma_files() {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("mimetype", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"application/zip").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(matches!(read(&bytes), Err(FormatError::NotLemma(_))));
        assert!(matches!(read(b"not a zip"), Err(FormatError::Zip(_))));
    }
}
