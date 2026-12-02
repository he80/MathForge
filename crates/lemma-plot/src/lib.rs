//! Inline 2D plotting (BLUEPRINT §2.5): unit-aware axes, adaptive sampling that breaks at
//! jumps and leaves gaps where a function is undefined, and 1-2-5 ticks, as a small
//! renderer-independent result the UI draws (SVG) and exporters can reuse.
//!
//! Units are checked once, exactly, by the engine's own evaluator. Samples use its float
//! numbers, so plots follow exactly the same rules as results (units, angles, °C …). A compiled
//! f64 closure (§2.5 "Sampling") can replace this later as a pure speed-up.

use lemma_core::ast::Expr;
use lemma_core::units::{Diag, Dim, Number, Quantity, db, format_quantity};
use lemma_core::{Settings, sheet_scope};

/// What to plot.
#[derive(Clone, Debug, Default)]
pub struct Spec {
    /// Expressions in `var`, e.g. `w(x)`.
    pub traces: Vec<String>,
    /// The horizontal variable, e.g. `x`.
    pub var: String,
    /// Range ends (expressions, e.g. `0` and `L`).
    pub from: String,
    /// See `from`.
    pub to: String,
    /// Display unit of the horizontal axis (automatic if `None`).
    pub x_unit: Option<String>,
    /// Display unit of the vertical axis (automatic if `None`).
    pub y_unit: Option<String>,
    /// Reference lines (allowable stress, deflection limit …).
    pub ref_lines: Vec<RefLineSpec>,
    /// Labelled points on the curves.
    pub markers: Vec<MarkerSpec>,
    /// Logarithmic bottom axis (the range must stay above zero).
    pub x_log: bool,
    /// Logarithmic side axis (values at or below zero are left out, as gaps).
    pub y_log: bool,
    /// Zoomed / panned view of the bottom axis (two values with units, e.g. `0.5[m]`), shown
    /// instead of the range. `None`: the whole range.
    pub view_x: Option<(String, String)>,
    /// Zoomed / panned view of the side axis. `None`: fitted to the values.
    pub view_y: Option<(String, String)>,
}

/// A reference line: `y = L/250` (horizontal) or `x = a` (vertical).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefLineSpec {
    /// `'y'` for a horizontal line at a value, `'x'` for a vertical one.
    pub axis: char,
    /// Expression, e.g. `L/250`.
    pub value: String,
    /// Shown next to the line.
    pub label: String,
}

/// A marker at a position along the bottom axis, on every curve.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkerSpec {
    /// Expression, e.g. `L`.
    pub at: String,
    /// Shown next to the points.
    pub label: String,
}

/// A computed reference line, in display units.
#[derive(Clone, Debug, PartialEq)]
pub struct RefLine {
    /// `'x'` or `'y'`.
    pub axis: char,
    /// Position.
    pub value: f64,
    /// Label.
    pub label: String,
}

/// A computed marker, in display units.
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    /// Position along the bottom axis.
    pub x: f64,
    /// Value of each curve there (`None` where a curve is undefined).
    pub ys: Vec<Option<f64>>,
    /// Label.
    pub label: String,
}

/// One axis, in its display unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    /// Display unit (empty for plain numbers).
    pub unit: String,
    /// Lower end.
    pub min: f64,
    /// Upper end.
    pub max: f64,
    /// Tick positions (1-2-5 steps; decades on a log axis).
    pub ticks: Vec<f64>,
    /// Logarithmic.
    pub log: bool,
    /// Unlabelled grid lines between the ticks (2 … 9 × 10ⁿ on a log axis; empty otherwise).
    pub minor: Vec<f64>,
}

/// One curve, as polylines (a break between them is a jump or a gap).
#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    /// The expression as typed.
    pub label: String,
    /// Polylines of `[x, y]` points in display units.
    pub segments: Vec<Vec<[f64; 2]>>,
}

/// A computed plot.
#[derive(Clone, Debug, PartialEq)]
pub struct Plot {
    /// Horizontal axis.
    pub x: Axis,
    /// Vertical axis.
    pub y: Axis,
    /// Curves.
    pub traces: Vec<Trace>,
    /// Reference lines inside the plot.
    pub ref_lines: Vec<RefLine>,
    /// Markers inside the plot.
    pub markers: Vec<Marker>,
    /// Warnings (`W-PLOT-ALIASING`, traces that are undefined everywhere, …).
    pub warnings: Vec<Diag>,
}

const START: usize = 200;
const MAX_POINTS: usize = 4000;
const PASSES: usize = 8;

fn err(code: &'static str, msg: impl Into<String>) -> Diag {
    Diag::new(code, msg)
}

/// A display unit: `display = (si − shift) / scale`.
struct DisplayUnit {
    label: String,
    scale: f64,
    shift: f64,
}

impl DisplayUnit {
    fn show(&self, si: f64) -> f64 {
        (si - self.shift) / self.scale
    }
}

/// The unit a value is shown in: the one given, or the one the engine picks for results.
fn display_unit(
    probe: &Quantity,
    given: Option<&str>,
    settings: &Settings,
) -> Result<DisplayUnit, Diag> {
    let parse = |text: &str| db().parse(text, &settings.units, &mut Vec::new());
    let unit = match given.map(str::trim).filter(|t| !t.is_empty()) {
        Some(text) => {
            let u = parse(text)?;
            if !u.dim.compatible(&probe.dim) {
                return Err(err(
                    "E-PLOT-UNIT",
                    format!(
                        "`{text}` is {}, but the values are {}",
                        u.dim.describe(),
                        probe.dim.describe()
                    ),
                ));
            }
            u
        }
        None if probe.dim == Dim::DIMENSIONLESS => {
            return Ok(DisplayUnit {
                label: String::new(),
                scale: 1.0,
                shift: 0.0,
            });
        }
        None => {
            let shown = format_quantity(
                probe,
                None,
                settings.system,
                settings.display,
                &mut Vec::new(),
            )?;
            let shown = shown.trim_start_matches("≈ ");
            match shown.split_once(' ').map(|(_, u)| parse(u)) {
                Some(Ok(u)) => u,
                _ => {
                    return Ok(DisplayUnit {
                        label: lemma_core::units::composite_label(&probe.dim),
                        scale: 1.0,
                        shift: 0.0,
                    });
                }
            }
        }
    };
    Ok(DisplayUnit {
        label: unit.text.clone(),
        scale: unit.scale.to_f64(),
        shift: match (&unit.shift, probe.point) {
            (Some(s), true) => s.to_f64(),
            _ => 0.0,
        },
    })
}

/// `1, 2, 5 × 10ⁿ` step for about `target` intervals.
fn nice_step(span: f64, target: f64) -> f64 {
    let raw = (span / target).abs().max(f64::MIN_POSITIVE);
    let mag = 10f64.powf(raw.log10().floor());
    let f = raw / mag;
    let nice = if f <= 1.0 {
        1.0
    } else if f <= 2.0 {
        2.0
    } else if f <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * mag
}

fn ticks(min: f64, max: f64, step: f64) -> Vec<f64> {
    let first = (min / step - 1e-9).ceil() as i64;
    let last = (max / step + 1e-9).floor() as i64;
    (first..=last)
        .map(|k| {
            let v = k as f64 * step;
            // Clean float noise (0.30000000000000004 → 0.3).
            let digits = (-(step.log10().floor()) as i32 + 1).clamp(0, 15);
            let p = 10f64.powi(digits);
            if v.abs() < step * 1e-9 {
                0.0
            } else {
                (v * p).round() / p
            }
        })
        .collect()
}

/// `m × 10ᵏ` as the nearest float (`0.3`, not `0.30000000000000004`): powers of ten up to 10²²
/// are exact, and one multiplication or division of exact values is correctly rounded.
fn pow10(m: u32, k: i64) -> f64 {
    let p = 10f64.powi(k.unsigned_abs().min(400) as i32);
    if k >= 0 {
        f64::from(m) * p
    } else {
        f64::from(m) / p
    }
}

/// Ticks of a log axis from `min` to `max` (both above zero): decades, also 2 and 5 × 10ⁿ when
/// the axis spans few decades, every n-th decade when it spans many. Less than a decade looks
/// almost linear, so it gets 1-2-5 steps. Returns `(ticks, minor grid lines)`.
fn log_ticks(min: f64, max: f64) -> (Vec<f64>, Vec<f64>) {
    let (lo, hi) = (min.log10(), max.log10());
    let span = hi - lo;
    let inside = |v: f64| v >= min * (1.0 - 1e-9) && v <= max * (1.0 + 1e-9);
    let decades = ((lo - 1e-9).floor() as i64)..=((hi + 1e-9).ceil() as i64);
    if span < 1.0 - 1e-9 {
        let major: Vec<f64> = ticks(min, max, nice_step(max - min, 4.0))
            .into_iter()
            .filter(|v| *v > 0.0)
            .collect();
        let minor = decades
            .flat_map(|k| (1..=9).map(move |m| pow10(m, k)))
            .filter(|v| inside(*v) && !major.contains(v))
            .collect();
        return (major, minor);
    }
    let every = ((span / 8.0).ceil() as i64).max(1);
    let (mut major, mut minor) = (Vec::new(), Vec::new());
    for k in decades {
        for m in 1..=9 {
            let v = pow10(m, k);
            if !inside(v) {
                continue;
            }
            if (m == 1 && k.rem_euclid(every) == 0) || (span <= 2.5 && (m == 2 || m == 5)) {
                major.push(v);
            } else if span <= 8.0 || m == 1 {
                minor.push(v);
            }
        }
    }
    (major, minor)
}

/// How values map to plot coordinates: on a log axis they are sampled, refined and compared as
/// log₁₀, so the curve is refined where it bends on screen; values at or below zero are gaps.
#[derive(Clone, Copy)]
struct Scale {
    log: bool,
}

impl Scale {
    fn to(self, v: f64) -> Option<f64> {
        if !self.log {
            Some(v)
        } else if v > 0.0 {
            Some(v.log10())
        } else {
            None
        }
    }

    fn from(self, u: f64) -> f64 {
        if self.log { 10f64.powf(u) } else { u }
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let i = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

/// Value range shown on the vertical axis: all samples, unless a few huge ones (asymptotes of
/// `tan x`, `1/x`) would squash the rest. `zero_start`: start at zero when the data almost does
/// (not for the exponents of a log axis).
fn value_range(values: &[f64], zero_start: bool) -> (f64, f64) {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return (-1.0, 1.0);
    }
    v.sort_by(f64::total_cmp);
    let (min, max) = (v[0], v[v.len() - 1]);
    let (lo, hi) = (percentile(&v, 0.03), percentile(&v, 0.97));
    let (mut a, mut b) = if hi > lo && max - min > 6.0 * (hi - lo) {
        (lo - 0.6 * (hi - lo), hi + 0.6 * (hi - lo))
    } else {
        (min, max)
    };
    // Start at zero when the data almost does (deflections, stresses).
    if zero_start && a > 0.0 && a < 0.35 * b {
        a = 0.0;
    }
    if zero_start && b < 0.0 && b > 0.35 * a {
        b = 0.0;
    }
    if b - a <= f64::EPSILON * a.abs().max(b.abs()).max(1.0) {
        let pad = if a == 0.0 { 1.0 } else { a.abs() * 0.1 };
        return (a - pad, b + pad);
    }
    (a, b)
}

/// Samples `f` on `[a, b]`: uniform start, then midpoints where the curve bends or a gap begins.
/// Returns the points, how many intervals never settled (a sign of aliasing) and the values on
/// the uniform start grid (for the value range: refinement crowds points near asymptotes).
#[allow(clippy::type_complexity)]
fn sample(
    a: f64,
    b: f64,
    shown: Option<f64>,
    mut f: impl FnMut(f64) -> Option<f64>,
) -> (Vec<(f64, Option<f64>)>, usize, Vec<f64>) {
    let mut pts: Vec<(f64, Option<f64>)> = (0..=START)
        .map(|i| {
            let x = a + (b - a) * i as f64 / START as f64;
            (x, f(x))
        })
        .collect();
    let uniform: Vec<f64> = pts.iter().filter_map(|p| p.1).collect();
    // Refine to 1/800 of the height shown: the given one (a zoomed view) or the values' own.
    let height = shown.unwrap_or_else(|| {
        let (lo, hi) = value_range(&uniform, true);
        hi - lo
    });
    let tol = height.abs().max(f64::MIN_POSITIVE) / 800.0;
    let mut unsettled = 0;
    for _ in 0..PASSES {
        let mut next = Vec::with_capacity(pts.len() * 2);
        unsettled = 0;
        for w in pts.windows(2) {
            let (p, q) = (w[0], w[1]);
            next.push(p);
            if pts.len() + next.len() > 2 * MAX_POINTS {
                continue;
            }
            let x = 0.5 * (p.0 + q.0);
            let m = f(x);
            let refine = match (p.1, m, q.1) {
                (Some(py), Some(my), Some(qy)) => (my - 0.5 * (py + qy)).abs() > tol,
                (None, None, None) => false,
                _ => true,
            };
            if refine {
                next.push((x, m));
                unsettled += 1;
            }
        }
        if let Some(last) = pts.last() {
            next.push(*last);
        }
        let added = next.len() - pts.len();
        pts = next;
        if added == 0 || pts.len() >= MAX_POINTS {
            break;
        }
    }
    (pts, unsettled, uniform)
}

/// Splits samples into polylines at gaps and at jumps (no false vertical connectors).
fn polylines(
    pts: &[(f64, Option<f64>)],
    span: f64,
    mut f: impl FnMut(f64) -> Option<f64>,
) -> Vec<Vec<(f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cur: Vec<(f64, f64)> = Vec::new();
    for (i, &(x, y)) in pts.iter().enumerate() {
        let Some(y) = y else {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        };
        if let (Some(&(px, py)), Some(_)) = (cur.last(), i.checked_sub(1)) {
            if (y - py).abs() > 0.25 * span {
                // A big step: continuous only if the midpoint lies between the two values.
                let between = f(0.5 * (px + x)).is_some_and(|m| {
                    m >= py.min(y) - 1e-12 * span && m <= py.max(y) + 1e-12 * span
                });
                if !between {
                    out.push(std::mem::take(&mut cur));
                }
            }
        }
        cur.push((x, y));
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn with_value(like: &Quantity, v: f64) -> Quantity {
    Quantity {
        value: Number::Float(v),
        ..like.clone()
    }
}

/// Computes a plot of `spec` in the scope after `sheet` (the calculation lines above the plot).
pub fn plot(sheet: &str, settings: &Settings, spec: &Spec) -> Result<Plot, Diag> {
    let s = sheet_scope(sheet, settings);
    let var = spec.var.trim();
    if var.is_empty() || !var.chars().next().is_some_and(char::is_alphabetic) {
        return Err(err(
            "E-PLOT-VAR",
            "the plot variable must be a name, e.g. x",
        ));
    }
    let mut from = s.scope.eval(&s.parse(&spec.from)?)?;
    let mut to = s.scope.eval(&s.parse(&spec.to)?)?;
    // A plain 0 takes the unit of the other end: `0 … L`.
    let zero = |q: &Quantity| q.dim == Dim::DIMENSIONLESS && q.value.to_f64() == 0.0;
    if zero(&from) {
        from = with_value(&to, 0.0);
        from.point = false;
    } else if zero(&to) {
        to = with_value(&from, 0.0);
        to.point = false;
    }
    if !from.dim.compatible(&to.dim) {
        return Err(err(
            "E-PLOT-RANGE",
            format!(
                "the range goes from {} to {}",
                from.dim.describe(),
                to.dim.describe()
            ),
        ));
    }
    let (a, b) = (from.value.to_f64(), to.value.to_f64());
    if !(a.is_finite() && b.is_finite()) || a == b {
        return Err(err("E-PLOT-RANGE", "the range is empty"));
    }
    let (a, b) = (a.min(b), a.max(b));
    if spec.x_log && a <= 0.0 {
        return Err(err(
            "E-PLOT-LOG",
            "a log axis cannot show 0 or below; start the range at a small value above zero",
        ));
    }
    let (xs, ys) = (Scale { log: spec.x_log }, Scale { log: spec.y_log });
    let x_like = Quantity {
        point: to.point,
        ..to.clone()
    };
    let mut warnings = Vec::new();
    // A zoomed view: two values with units, checked like the range. A bad one is ignored.
    let mut view = |pair: &Option<(String, String)>, like: &Quantity, scale: Scale, what: &str| {
        let (p, q) = pair.as_ref()?;
        let value = |text: &str| -> Result<f64, String> {
            let q = s
                .parse(text)
                .and_then(|e| s.scope.eval(&e))
                .map_err(|d| d.message)?;
            if !(q.dim.compatible(&like.dim)
                || (q.dim == Dim::DIMENSIONLESS && q.value.to_f64() == 0.0))
            {
                return Err(format!("it is {}", q.dim.describe()));
            }
            let v = q.value.to_f64();
            scale
                .to(v)
                .filter(|u| u.is_finite())
                .ok_or_else(|| "a log axis shows only values above zero".to_string())
        };
        match (value(p), value(q)) {
            (Ok(u), Ok(w)) if u != w => Some((u.min(w), u.max(w))),
            (Err(m), _) | (_, Err(m)) => {
                warnings.push(err(
                    "W-PLOT-VIEW",
                    format!("the zoomed view of the {what} axis is ignored: {m}"),
                ));
                None
            }
            _ => None,
        }
    };
    let view_x = view(&spec.view_x, &x_like, xs, "bottom");
    let exprs: Vec<Expr> = spec
        .traces
        .iter()
        .filter(|t| !t.trim().is_empty())
        .map(|t| s.parse(t))
        .collect::<Result<_, _>>()?;
    if exprs.is_empty() {
        return Err(err("E-PLOT-EXPR", "nothing to plot"));
    }

    // Units, checked exactly at a few points: every trace must share one dimension.
    let mut binder = s.scope.binder(var);
    let probes = [0.5, 0.37, 0.71, 0.13, 0.0, 1.0];
    let mut y_like: Option<Quantity> = None;
    for (e, text) in exprs.iter().zip(&spec.traces) {
        let mut first_err = None;
        let mut found = None;
        for t in probes {
            match binder.eval(e, with_value(&x_like, a + t * (b - a))) {
                Ok(q) => {
                    found = Some(q);
                    break;
                }
                Err(d) => {
                    first_err.get_or_insert(d);
                }
            }
        }
        let Some(q) = found else {
            let d = first_err.unwrap_or_else(|| err("E-PLOT-EXPR", "cannot be evaluated"));
            return Err(Diag::new(d.code, format!("{}: {}", text.trim(), d.message)));
        };
        match &y_like {
            Some(y) if !y.dim.compatible(&q.dim) => {
                return Err(err(
                    "E-PLOT-DIM-MISMATCH",
                    format!(
                        "`{}` is {}, but the first curve is {}",
                        text.trim(),
                        q.dim.describe(),
                        y.dim.describe()
                    ),
                ));
            }
            Some(_) => {}
            None => y_like = Some(q),
        }
    }
    let y_like = y_like.unwrap_or_else(|| Quantity::number(Number::Float(0.0)));
    let view_y = view(&spec.view_y, &y_like, ys, "side");

    // Sample every trace in SI, in plot coordinates (log₁₀ on a log axis): the view if zoomed.
    let (ta, tb) = view_x.unwrap_or((xs.to(a).unwrap_or(a), xs.to(b).unwrap_or(b)));
    let (a, b) = (xs.from(ta), xs.from(tb));
    let mut raw = Vec::new();
    let mut all_y = Vec::new();
    for (e, text) in exprs.iter().zip(&spec.traces) {
        let mut f = |t: f64| {
            binder
                .eval(e, with_value(&x_like, xs.from(t)))
                .ok()
                .map(|q| q.value.to_f64())
                .filter(|v| v.is_finite())
                .and_then(|v| ys.to(v))
        };
        let (pts, unsettled, uniform) = sample(ta, tb, view_y.map(|(l, h)| h - l), &mut f);
        if unsettled > 60 {
            warnings.push(err(
                "W-PLOT-ALIASING",
                format!(
                    "`{}` changes faster than the plot can show; zoom in (narrow the range)",
                    text.trim()
                ),
            ));
        }
        all_y.extend(uniform);
        raw.push((text.trim().to_string(), pts));
    }
    // A zoomed side axis stays as it is; otherwise it is fitted to the values, and grows below
    // to show limit lines and markers.
    let (mut lo, mut hi) = view_y.unwrap_or_else(|| value_range(&all_y, !spec.y_log));
    let fit = view_y.is_none();
    let span = hi - lo;
    let off_log = |what: &str, text: &str| {
        err(
            "W-PLOT-REF",
            format!(
                "{what} `{}` is not above zero, so a log axis cannot show it",
                text.trim()
            ),
        )
    };

    // Reference lines and markers: evaluated in the same scope, units checked against the axis.
    // A problem with one of them is a warning; the curves are still drawn.
    let fits = |q: &Quantity, like: &Quantity| {
        q.dim.compatible(&like.dim) || (q.dim == Dim::DIMENSIONLESS && q.value.to_f64() == 0.0)
    };
    let mut refs = Vec::new();
    for r in spec.ref_lines.iter().filter(|r| !r.value.trim().is_empty()) {
        let like = if r.axis == 'x' { &x_like } else { &y_like };
        match s.parse(&r.value).and_then(|e| s.scope.eval(&e)) {
            Ok(q) if fits(&q, like) => {
                let v = q.value.to_f64();
                let scale = if r.axis == 'x' { xs } else { ys };
                let Some(u) = scale.to(v) else {
                    warnings.push(off_log("line", &r.value));
                    continue;
                };
                if fit && r.axis != 'x' && u.is_finite() {
                    lo = lo.min(u);
                    hi = hi.max(u);
                }
                refs.push((r.axis, v, r.label.clone()));
            }
            Ok(q) => warnings.push(err(
                "W-PLOT-REF",
                format!(
                    "line `{}` is {}, but the {} axis is {}",
                    r.value.trim(),
                    q.dim.describe(),
                    if r.axis == 'x' { "bottom" } else { "side" },
                    like.dim.describe()
                ),
            )),
            Err(d) => warnings.push(err(
                "W-PLOT-REF",
                format!("line `{}`: {}", r.value.trim(), d.message),
            )),
        }
    }
    let mut marks = Vec::new();
    for m in spec.markers.iter().filter(|m| !m.at.trim().is_empty()) {
        match s.parse(&m.at).and_then(|e| s.scope.eval(&e)) {
            Ok(q) if fits(&q, &x_like) => {
                let x = q.value.to_f64();
                if xs.to(x).is_none() {
                    warnings.push(off_log("marker", &m.at));
                    continue;
                }
                let values: Vec<Option<f64>> = exprs
                    .iter()
                    .map(|e| {
                        binder
                            .eval(e, with_value(&x_like, x))
                            .ok()
                            .map(|q| q.value.to_f64())
                            .filter(|v| v.is_finite())
                    })
                    .collect();
                if fit && (a..=b).contains(&x) {
                    for u in values.iter().flatten().filter_map(|y| ys.to(*y)) {
                        lo = lo.min(u);
                        hi = hi.max(u);
                    }
                }
                marks.push((x, values, m.label.clone()));
            }
            Ok(q) => warnings.push(err(
                "W-PLOT-REF",
                format!(
                    "marker `{}` is {}, but the bottom axis is {}",
                    m.at.trim(),
                    q.dim.describe(),
                    x_like.dim.describe()
                ),
            )),
            Err(d) => warnings.push(err(
                "W-PLOT-REF",
                format!("marker `{}`: {}", m.at.trim(), d.message),
            )),
        }
    }

    // Display units, picked from the largest values (as a result would be shown).
    let x_unit = display_unit(
        &with_value(&x_like, a.abs().max(b.abs())),
        spec.x_unit.as_deref(),
        settings,
    )?;
    let y_big = if spec.y_log {
        ys.from(hi)
    } else {
        lo.abs().max(hi.abs())
    };
    let y_unit = display_unit(
        &with_value(&y_like, y_big),
        spec.y_unit.as_deref(),
        settings,
    )?;
    for (log, unit) in [(spec.x_log, &x_unit), (spec.y_log, &y_unit)] {
        if log && unit.shift != 0.0 {
            return Err(err(
                "E-PLOT-LOG",
                format!(
                    "`{}` does not start at zero, so it cannot be on a log axis; use an absolute unit (K, not °C)",
                    unit.label
                ),
            ));
        }
    }

    let mut traces = Vec::new();
    for ((label, pts), e) in raw.into_iter().zip(&exprs) {
        let mut f = |t: f64| {
            binder
                .eval(e, with_value(&x_like, xs.from(t)))
                .ok()
                .map(|q| q.value.to_f64())
                .filter(|v| v.is_finite())
                .and_then(|v| ys.to(v))
        };
        let lines = polylines(&pts, span, &mut f);
        if lines.is_empty() {
            warnings.push(err(
                "W-PLOT-EMPTY",
                if spec.y_log {
                    format!(
                        "`{label}` has no values above zero in this range, and a log axis shows only those"
                    )
                } else {
                    format!("`{label}` has no values in this range")
                },
            ));
        }
        traces.push(Trace {
            label,
            segments: lines
                .into_iter()
                .map(|l| {
                    l.into_iter()
                        .map(|(t, u)| [x_unit.show(xs.from(t)), y_unit.show(ys.from(u))])
                        .collect()
                })
                .collect(),
        });
    }

    let (xa, xb) = (x_unit.show(a), x_unit.show(b));
    let (xa, xb) = (xa.min(xb), xa.max(xb));
    let inside_x = |v: f64| v >= xa - 1e-9 * (xb - xa) && v <= xb + 1e-9 * (xb - xa);
    let ref_lines = refs
        .into_iter()
        .map(|(axis, v, label)| RefLine {
            axis,
            value: if axis == 'x' {
                x_unit.show(v)
            } else {
                y_unit.show(v)
            },
            label,
        })
        .filter(|r| r.axis != 'x' || inside_x(r.value))
        .collect();
    let markers = marks
        .into_iter()
        .map(|(x, ys, label)| Marker {
            x: x_unit.show(x),
            ys: ys.into_iter().map(|y| y.map(|y| y_unit.show(y))).collect(),
            label,
        })
        .filter(|m| inside_x(m.x))
        .collect();
    let (x_ticks, x_minor) = if spec.x_log {
        log_ticks(xa, xb)
    } else {
        (ticks(xa, xb, nice_step(xb - xa, 6.0)), Vec::new())
    };
    let (ya, yb) = (y_unit.show(ys.from(lo)), y_unit.show(ys.from(hi)));
    let (ya, yb) = (ya.min(yb), ya.max(yb));
    let (ya, yb, y_ticks, y_minor) = if !fit {
        // Zoomed: exactly the view.
        let (t, m) = if spec.y_log {
            log_ticks(ya, yb)
        } else {
            (ticks(ya, yb, nice_step(yb - ya, 5.0)), Vec::new())
        };
        (ya, yb, t, m)
    } else if spec.y_log {
        // Whole decades, at least one.
        let (ka, mut kb) = ((ya.log10() + 1e-9).floor(), (yb.log10() - 1e-9).ceil());
        if kb <= ka {
            kb = ka + 1.0;
        }
        let (ya, yb) = (pow10(1, ka as i64), pow10(1, kb as i64));
        let (t, m) = log_ticks(ya, yb);
        (ya, yb, t, m)
    } else {
        let y_step = nice_step(yb - ya, 5.0);
        let (ya, yb) = (
            (ya / y_step + 1e-9).floor() * y_step,
            (yb / y_step - 1e-9).ceil() * y_step,
        );
        (ya, yb, ticks(ya, yb, y_step), Vec::new())
    };
    Ok(Plot {
        x: Axis {
            unit: x_unit.label,
            min: xa,
            max: xb,
            ticks: x_ticks,
            log: spec.x_log,
            minor: x_minor,
        },
        y: Axis {
            unit: y_unit.label,
            min: ya,
            max: yb,
            ticks: y_ticks,
            log: spec.y_log,
            minor: y_minor,
        },
        traces,
        ref_lines,
        markers,
        warnings,
    })
}

fn idents(e: &Expr, out: &mut Vec<String>) {
    use Expr::*;
    match e {
        Ident(n) => out.push(n.clone()),
        Num(_) | Hole => {}
        WithUnit(a, _)
        | Degree(a)
        | Neg(a)
        | PowLit(a, _)
        | Sqrt(a)
        | Factorial(a)
        | Percent(a) => idents(a, out),
        Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => {
            idents(a, out);
            idents(b, out);
        }
        Call(_, args) => args.iter().for_each(|a| idents(a, out)),
        ApplyOrMul(n, args) => {
            out.push(n.clone());
            args.iter().for_each(|a| idents(a, out));
        }
        Compare(a, chain) => {
            idents(a, out);
            chain.iter().for_each(|(_, x)| idents(x, out));
        }
    }
}

fn has_trig(e: &Expr) -> bool {
    use Expr::*;
    match e {
        Call(n, args) => matches!(n.as_str(), "sin" | "cos" | "tan") || args.iter().any(has_trig),
        WithUnit(a, _)
        | Degree(a)
        | Neg(a)
        | PowLit(a, _)
        | Sqrt(a)
        | Factorial(a)
        | Percent(a) => has_trig(a),
        Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => has_trig(a) || has_trig(b),
        ApplyOrMul(_, args) => args.iter().any(has_trig),
        Compare(a, chain) => has_trig(a) || chain.iter().any(|(_, x)| has_trig(x)),
        _ => false,
    }
}

/// Default range for plotting the one-parameter function `name` (§2.5): `0 … L` when the body
/// uses a defined value `L` that works as the argument (so the plot follows `L`); otherwise
/// `0 … 2π` for trigonometric functions and `−10 … 10` for the rest.
/// Returns `(variable, from, to)`.
pub fn default_range(
    sheet: &str,
    settings: &Settings,
    name: &str,
) -> Option<(String, String, String)> {
    let s = sheet_scope(sheet, settings);
    let [param] = s.scope.params(name)? else {
        return None;
    };
    let body = s.scope.body(name)?;
    let mut names = Vec::new();
    idents(body, &mut names);
    let mut seen = Vec::new();
    for c in names {
        if c == *param || seen.contains(&c) {
            continue;
        }
        seen.push(c.clone());
        let Some(q) = s.scope.quantity(&c) else {
            continue;
        };
        if q.dim == Dim::DIMENSIONLESS || q.value.to_f64() <= 0.0 {
            continue;
        }
        let call = Expr::ApplyOrMul(name.to_string(), vec![Expr::Ident(c.clone())]);
        if s.scope.eval(&call).is_ok() {
            return Some((param.clone(), "0".into(), c));
        }
    }
    Some(if has_trig(body) {
        (param.clone(), "0".into(), "2π".into())
    } else {
        (param.clone(), "-10".into(), "10".into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings::from_pairs(&[("mode".into(), "student".into())]).unwrap()
    }

    fn spec(traces: &[&str], var: &str, from: &str, to: &str) -> Spec {
        Spec {
            traces: traces.iter().map(|s| s.to_string()).collect(),
            var: var.into(),
            from: from.into(),
            to: to.into(),
            x_unit: None,
            y_unit: None,
            ref_lines: vec![],
            markers: vec![],
            x_log: false,
            y_log: false,
            view_x: None,
            view_y: None,
        }
    }

    fn pair(a: &str, b: &str) -> Option<(String, String)> {
        Some((a.into(), b.into()))
    }

    fn log_log(traces: &[&str], var: &str, from: &str, to: &str) -> Spec {
        Spec {
            x_log: true,
            y_log: true,
            ..spec(traces, var, from, to)
        }
    }

    const BEAM: &str =
        "L = 2.5 m\nP = 10 kN\nE = 200 GPa\nI = 8.33e6 mm^4\nw(x) = P·x²·(3L − x)/(6·E·I)";

    #[test]
    fn beam_deflection_with_units() {
        let p = plot(BEAM, &settings(), &spec(&["w(x)"], "x", "0", "L")).unwrap();
        assert_eq!(p.x.unit, "m");
        assert_eq!(p.y.unit, "mm");
        assert_eq!((p.x.min, p.x.max), (0.0, 2.5));
        assert_eq!(p.x.ticks, [0.0, 0.5, 1.0, 1.5, 2.0, 2.5]);
        let line = &p.traces[0].segments;
        assert_eq!(line.len(), 1, "one continuous curve");
        let [x, y] = *line[0].last().unwrap();
        assert!((x - 2.5).abs() < 1e-12);
        // δ = P·L³/(3·E·I) = 31.26 mm at the free end.
        assert!((y - 31.26).abs() < 0.01, "{y}");
        assert_eq!(p.y.min, 0.0);
        assert!(p.y.max >= 31.26 && p.y.max <= 40.0, "{}", p.y.max);
    }

    #[test]
    fn range_follows_names_and_units() {
        assert_eq!(
            default_range(BEAM, &settings(), "w"),
            Some(("x".into(), "0".into(), "L".into()))
        );
        assert_eq!(
            default_range("f(t) = sin(t)", &settings(), "f"),
            Some(("t".into(), "0".into(), "2π".into()))
        );
        assert_eq!(
            default_range("g(u) = u² − 1", &settings(), "g"),
            Some(("u".into(), "-10".into(), "10".into()))
        );
        assert_eq!(default_range("a = 3", &settings(), "a"), None);
        // A range in mm is shown in mm.
        let p = plot(
            BEAM,
            &settings(),
            &Spec {
                x_unit: Some("mm".into()),
                ..spec(&["w(x)"], "x", "0", "2500 mm")
            },
        )
        .unwrap();
        assert_eq!((p.x.unit.as_str(), p.x.max), ("mm", 2500.0));
    }

    #[test]
    fn jumps_and_gaps_break_the_line() {
        let p = plot("", &settings(), &spec(&["1/x"], "x", "-2", "2")).unwrap();
        assert_eq!(p.traces[0].segments.len(), 2, "no line through the pole");
        assert!(
            p.y.max < 1000.0,
            "asymptote does not squash the axis: {}",
            p.y.max
        );
        let p = plot("", &settings(), &spec(&["sqrt(x)"], "x", "-4", "4")).unwrap();
        let seg = &p.traces[0].segments;
        assert_eq!(seg.len(), 1);
        assert!(
            seg[0][0][0] >= -1e-6,
            "nothing drawn left of 0: {:?}",
            seg[0][0]
        );
        let p = plot("", &settings(), &spec(&["tan(x)"], "x", "0", "2π")).unwrap();
        assert_eq!(p.traces[0].segments.len(), 3);
    }

    #[test]
    fn errors_are_explained() {
        let code = |sp: Spec| plot(BEAM, &settings(), &sp).err().map(|e| e.code);
        assert_eq!(
            code(spec(&["w(x)", "x"], "x", "0", "L")),
            None,
            "both are lengths"
        );
        assert_eq!(
            code(spec(&["w(x)", "P"], "x", "0", "L")),
            Some("E-PLOT-DIM-MISMATCH")
        );
        let e = plot(BEAM, &settings(), &spec(&["w(x)"], "x", "0 s", "L")).unwrap_err();
        assert_eq!(e.code, "E-PLOT-RANGE");
        let e = plot(BEAM, &settings(), &spec(&["w(x)"], "x", "0", "P")).unwrap_err();
        assert!(e.code.starts_with("E-DIM"), "{e:?}");
        let e = plot(
            BEAM,
            &settings(),
            &Spec {
                y_unit: Some("kg".into()),
                ..spec(&["w(x)"], "x", "0", "L")
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "E-PLOT-UNIT");
    }

    #[test]
    fn limit_lines_and_markers() {
        let line = |value: &str, label: &str| RefLineSpec {
            axis: 'y',
            value: value.into(),
            label: label.into(),
        };
        let p = plot(
            BEAM,
            &settings(),
            &Spec {
                ref_lines: vec![
                    line("L/250", "limit"),
                    line("P", "wrong"),
                    line("50 mm", "high"),
                ],
                markers: vec![MarkerSpec {
                    at: "L".into(),
                    label: "δ_max".into(),
                }],
                ..spec(&["w(x)"], "x", "0", "L")
            },
        )
        .unwrap();
        let values: Vec<f64> = p.ref_lines.iter().map(|r| r.value).collect();
        assert_eq!(values.len(), 2, "the force line is left out");
        assert!((values[0] - 10.0).abs() < 1e-9, "L/250 = 10 mm: {values:?}");
        assert!(p.y.max >= 50.0, "the axis grows to show the 50 mm line");
        assert_eq!(p.warnings.len(), 1);
        assert_eq!(p.warnings[0].code, "W-PLOT-REF");
        assert!(p.warnings[0].message.contains("force"), "{:?}", p.warnings);
        let m = &p.markers[0];
        assert!((m.x - 2.5).abs() < 1e-12);
        assert!((m.ys[0].unwrap() - 31.2625).abs() < 1e-3, "{:?}", m.ys);
    }

    #[test]
    fn log_log_axes() {
        // 1/x is a straight line on log–log paper: no refinement needed.
        let p = plot("", &settings(), &log_log(&["1/x"], "x", "0.01", "100")).unwrap();
        assert!(p.x.log && p.y.log);
        assert_eq!(p.x.ticks, [0.01, 0.1, 1.0, 10.0, 100.0]);
        assert_eq!((p.y.min, p.y.max), (0.01, 100.0));
        assert_eq!(p.y.ticks, [0.01, 0.1, 1.0, 10.0, 100.0]);
        assert!(p.x.minor.contains(&0.2) && p.x.minor.contains(&90.0));
        let seg = &p.traces[0].segments;
        assert_eq!(seg.len(), 1);
        assert_eq!(seg[0].len(), START + 1, "straight in log space");
        // Samples are spread evenly in log space: half of them below x = 1.
        let below = seg[0].iter().filter(|[x, _]| *x < 1.0).count();
        assert_eq!(below, START / 2);
    }

    #[test]
    fn bode_magnitude_in_units() {
        let sheet = "R = 1 kΩ
C = 100 nF
f_c = 1/(2π·R·C)
H(f) = 1/sqrt(1 + (f/f_c)²)";
        let p = plot(
            sheet,
            &settings(),
            &log_log(&["H(f)"], "f", "10 Hz", "100 kHz"),
        )
        .unwrap();
        assert_eq!(p.x.unit, "kHz");
        assert_eq!(p.x.ticks, [0.01, 0.1, 1.0, 10.0, 100.0]);
        // Flat at 1, then −20 dB/decade: 100 kHz is ≈ 63 × f_c.
        assert_eq!(p.y.max, 1.0);
        assert!(p.y.min <= 0.0158 && p.y.min >= 0.001, "{}", p.y.min);
        let [x, y] = *p.traces[0].segments[0].last().unwrap();
        assert!((x - 100.0).abs() < 1e-9);
        assert!((y - 0.015_913).abs() < 1e-5, "{y}");
    }

    #[test]
    fn log_axes_leave_out_zero_and_below() {
        // x² − 1 is negative between −1 and 1: a gap on a log side axis.
        let p = plot(
            "",
            &settings(),
            &Spec {
                y_log: true,
                ..spec(&["x² − 1"], "x", "-3", "3")
            },
        )
        .unwrap();
        assert_eq!(p.traces[0].segments.len(), 2);
        assert!(p.traces[0].segments.iter().flatten().all(|[_, y]| *y > 0.0));
        assert_eq!(p.y.max, 10.0);
        // A log bottom axis cannot start at 0.
        let e = plot(BEAM, &settings(), &log_log(&["w(x)"], "x", "0", "L")).unwrap_err();
        assert_eq!(e.code, "E-PLOT-LOG");
        // Nothing above zero.
        let p = plot(
            "",
            &settings(),
            &Spec {
                y_log: true,
                ..spec(&["-x"], "x", "1", "2")
            },
        )
        .unwrap();
        assert_eq!(p.warnings[0].code, "W-PLOT-EMPTY");
        // A limit line at 0 cannot be shown; one at 1 mm can.
        let p = plot(
            BEAM,
            &settings(),
            &Spec {
                ref_lines: vec![
                    RefLineSpec {
                        axis: 'y',
                        value: "0".into(),
                        label: String::new(),
                    },
                    RefLineSpec {
                        axis: 'y',
                        value: "1 mm".into(),
                        label: String::new(),
                    },
                ],
                ..log_log(&["w(x)"], "x", "L/100", "L")
            },
        )
        .unwrap();
        assert_eq!(p.ref_lines.len(), 1);
        assert_eq!(p.warnings.len(), 1);
        assert!(p.warnings[0].message.contains("above zero"));
        // °C has a shifted zero.
        let e = plot(
            "T(t) = 20 °C + t·1 K/s",
            &settings(),
            &Spec {
                y_log: true,
                y_unit: Some("°C".into()),
                ..spec(&["T(t)"], "t", "1 s", "10 s")
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "E-PLOT-LOG", "{e:?}");
    }

    #[test]
    fn zoomed_view() {
        let limit = RefLineSpec {
            axis: 'y',
            value: "L/250".into(),
            label: String::new(),
        };
        let high = RefLineSpec {
            value: "50 mm".into(),
            ..limit.clone()
        };
        let p = plot(
            BEAM,
            &settings(),
            &Spec {
                view_x: pair("1[m]", "2[m]"),
                view_y: pair("5[mm]", "20[mm]"),
                ref_lines: vec![limit, high],
                ..spec(&["w(x)"], "x", "0", "L")
            },
        )
        .unwrap();
        assert_eq!((p.x.unit.as_str(), p.x.min, p.x.max), ("m", 1.0, 2.0));
        assert_eq!((p.y.unit.as_str(), p.y.min, p.y.max), ("mm", 5.0, 20.0));
        assert_eq!(p.y.ticks, [5.0, 10.0, 15.0, 20.0]);
        let seg = &p.traces[0].segments[0];
        assert!((seg[0][0] - 1.0).abs() < 1e-12 && (seg[seg.len() - 1][0] - 2.0).abs() < 1e-12);
        // w(1 m) = 6.50 mm, w(2 m) = 22.0 mm (above the view: drawn, then clipped).
        assert!((seg[0][1] - 6.503).abs() < 0.01, "{:?}", seg[0]);
        // The view stays put: the 50 mm line does not stretch it.
        assert_eq!(p.ref_lines.len(), 2);

        // Only the bottom axis zoomed: the side axis fits what is visible.
        let p = plot(
            BEAM,
            &settings(),
            &Spec {
                view_x: pair("0[m]", "1[m]"),
                ..spec(&["w(x)"], "x", "0", "L")
            },
        )
        .unwrap();
        assert_eq!((p.x.min, p.x.max), (0.0, 1.0));
        assert!(p.y.max >= 6.5 && p.y.max <= 8.0, "{}", p.y.max);

        // A view that does not fit is ignored, with a warning.
        let p = plot(
            BEAM,
            &settings(),
            &Spec {
                view_x: pair("1 s", "2 s"),
                ..spec(&["w(x)"], "x", "0", "L")
            },
        )
        .unwrap();
        assert_eq!((p.x.min, p.x.max), (0.0, 2.5));
        assert_eq!(p.warnings[0].code, "W-PLOT-VIEW");
        let p = plot(
            "",
            &settings(),
            &Spec {
                view_y: pair("0", "10"),
                ..log_log(&["x"], "x", "1", "100")
            },
        )
        .unwrap();
        assert_eq!((p.y.min, p.y.max), (1.0, 100.0));
        assert!(
            p.warnings[0].message.contains("above zero"),
            "{:?}",
            p.warnings
        );
    }

    #[test]
    fn zooming_in_refines_the_curve() {
        // sin(x) with the side axis zoomed onto its peak: the bend that is now visible is
        // refined to the window's height, not to the whole curve's.
        let whole = plot("", &settings(), &spec(&["sin(x)"], "x", "0", "2π")).unwrap();
        let near = plot(
            "",
            &settings(),
            &Spec {
                view_y: pair("0.99", "1.0001"),
                ..spec(&["sin(x)"], "x", "0", "2π")
            },
        )
        .unwrap();
        assert_eq!(near.y.min, 0.99);
        let n = |p: &Plot| p.traces[0].segments.iter().map(Vec::len).sum::<usize>();
        assert!(n(&near) > START + 1, "refined: {}", n(&near));
        assert!(n(&whole) < 1000);
    }

    #[test]
    fn log_tick_choice() {
        assert_eq!(log_ticks(1.0, 50.0).0, [1.0, 2.0, 5.0, 10.0, 20.0, 50.0]);
        assert_eq!(log_ticks(1.0, 1000.0).0, [1.0, 10.0, 100.0, 1000.0]);
        let (major, minor) = log_ticks(1.0, 1e12);
        assert_eq!(major, [1.0, 1e2, 1e4, 1e6, 1e8, 1e10, 1e12]);
        assert!(minor.contains(&10.0) && !minor.contains(&20.0));
        // Less than a decade: 1-2-5 steps.
        let (major, minor) = log_ticks(2.0, 7.0);
        assert_eq!(major, [2.0, 4.0, 6.0]);
        assert_eq!(minor, [3.0, 5.0, 7.0]);
    }

    #[test]
    fn nice_ticks() {
        assert_eq!(
            ticks(0.0, 1.0, nice_step(1.0, 5.0)),
            [0.0, 0.2, 0.4, 0.6, 0.8, 1.0]
        );
        assert_eq!(nice_step(37.0, 5.0), 10.0);
        assert_eq!(ticks(-10.0, 10.0, 5.0), [-10.0, -5.0, 0.0, 5.0, 10.0]);
    }
}
