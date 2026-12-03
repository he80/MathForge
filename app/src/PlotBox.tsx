// Plot boxes (BLUEPRINT §2.5): the curves of one or more expressions over a range, with units
// on both axes. The engine samples (adaptive, breaks at jumps, gaps where undefined); this file
// only draws the result as SVG, so it is crisp on screen and in print.
import { useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import type { PlotAxis, PlotData, PlotResult, PlotSpec, PlotView } from "./engine";

export const PLOT_HEIGHT = 250;

/** Colorblind-safe (Okabe–Ito), with dashes so curves also differ in black and white. */
const COLORS = ["#0072B2", "#D55E00", "#009E73", "#CC79A7", "#E69F00", "#56B4E9"];
const DASHES = ["", "7 4", "2 3", "9 3 2 3", "4 4", "1 2"];

export const DEFAULT_SPEC: PlotSpec = {
  traces: ["sin(x)"],
  var: "x",
  from: "0",
  to: "2π",
  xUnit: "",
  yUnit: "",
  y2Unit: "",
  refLines: [],
  markers: [],
  xLog: false,
  yLog: false,
  view: null,
};

const pairOf = (v: unknown): [string, string] | null =>
  Array.isArray(v) && v.length === 2 && v.every((t) => typeof t === "string" && t.trim()) ? [v[0] as string, v[1] as string] : null;

/** A stored view, or null when neither axis is zoomed. */
export function viewOf(v: unknown): PlotView | null {
  const o = (v ?? {}) as { x?: unknown; y?: unknown };
  const o2 = o as { y2?: unknown };
  const view = { x: pairOf(o.x), y: pairOf(o.y), y2: pairOf(o2.y2) };
  return view.x || view.y || view.y2 ? view : null;
}

/** A plot box stores its spec as JSON text. */
export function parseSpec(text: string): PlotSpec {
  try {
    const v = JSON.parse(text) as Partial<PlotSpec>;
    return {
      traces: Array.isArray(v.traces) ? v.traces.map(String) : DEFAULT_SPEC.traces,
      var: typeof v.var === "string" ? v.var : "x",
      from: typeof v.from === "string" ? v.from : "0",
      to: typeof v.to === "string" ? v.to : "1",
      xUnit: typeof v.xUnit === "string" ? v.xUnit : "",
      yUnit: typeof v.yUnit === "string" ? v.yUnit : "",
      y2Unit: typeof v.y2Unit === "string" ? v.y2Unit : "",
      refLines: Array.isArray(v.refLines)
        ? v.refLines.map((r) => ({ axis: r.axis === "x" ? "x" : "y", value: String(r.value ?? ""), label: String(r.label ?? "") }))
        : [],
      markers: Array.isArray(v.markers) ? v.markers.map((m) => ({ at: String(m.at ?? ""), label: String(m.label ?? "") })) : [],
      xLog: v.xLog === true,
      yLog: v.yLog === true,
      view: viewOf(v.view),
    };
  } catch {
    return DEFAULT_SPEC;
  }
}

export const specText = (s: PlotSpec) => JSON.stringify(s);

/** Tick and readout numbers: short, with a real minus sign. */
export function fmt(v: number, digits = 6): string {
  if (v === 0 || !Number.isFinite(v)) return v === 0 ? "0" : "—";
  const a = Math.abs(v);
  const s = a >= 1e6 || a < 1e-3 ? v.toExponential(2).replace(/\.?0+e/, "e") : String(parseFloat(v.toPrecision(digits)));
  return s.replace("-", "−");
}

/** Where `v` lies along an axis, from 0 (min) to 1 (max): by log₁₀ on a log axis. */
export function axisPos(a: PlotAxis, v: number): number {
  if (a.log) return Math.log10(Math.max(v, Number.MIN_VALUE) / a.min) / (Math.log10(a.max / a.min) || 1);
  return (v - a.min) / (a.max - a.min || 1);
}

/** The value at position `f` (0 … 1) along an axis. */
const axisValue = (a: PlotAxis, f: number) => (a.log ? a.min * (a.max / a.min) ** f : a.min + f * (a.max - a.min));

/** Visible ends of both axes, in their display units. */
export interface ViewNums {
  x: [number, number];
  y: [number, number];
  /** The right axis, if there is one. */
  y2?: [number, number];
}

/** An axis end as the engine reads it back: `0.5[m]`, `1.2e-5[m]`, `3`. */
export const endText = (v: number, unit: string) => {
  const n = String(parseFloat(v.toPrecision(10)));
  return unit ? `${n}[${unit}]` : n;
};

/** A view of `data`'s axes as stored text (with the units shown now). */
export const viewText = (v: ViewNums, data: PlotData): PlotView => ({
  x: [endText(v.x[0], data.x.unit), endText(v.x[1], data.x.unit)],
  y: [endText(v.y[0], data.y.unit), endText(v.y[1], data.y.unit)],
  y2: v.y2 && data.y2 ? [endText(v.y2[0], data.y2.unit), endText(v.y2[1], data.y2.unit)] : null,
});

/** The ends of `a` zoomed by `k` (< 1: in) around position `f` (0 … 1). */
const zoomAxis = (a: PlotAxis, f: number, k: number): [number, number] => [axisValue(a, f - f * k), axisValue(a, f + (1 - f) * k)];

/** Both axes zoomed by `k` around the point at fractions `fx`, `fy`. */
export const zoomed = (d: PlotData, k: number, fx = 0.5, fy = 0.5): ViewNums => ({
  x: zoomAxis(d.x, fx, k),
  y: zoomAxis(d.y, fy, k),
  y2: d.y2 ? zoomAxis(d.y2, fy, k) : undefined,
});

/** All axes moved by fractions `dx`, `dy` of the plot (a drag). */
const panned = (a: { x: PlotAxis; y: PlotAxis; y2: PlotAxis | null }, dx: number, dy: number): ViewNums => ({
  x: [axisValue(a.x, -dx), axisValue(a.x, 1 - dx)],
  y: [axisValue(a.y, dy), axisValue(a.y, 1 + dy)],
  y2: a.y2 ? [axisValue(a.y2, dy), axisValue(a.y2, 1 + dy)] : undefined,
});

/** The curves' names on one value axis, for its title. */
const axisNames = (data: PlotData, spec: PlotSpec, right: boolean) => {
  const names = data.traces.filter((t) => t.right === right).map((t) => t.label);
  return names.length || right ? names.join(", ") : spec.traces.join(", ");
};

const withUnit = (v: number, unit: string, digits = 4) => (unit ? `${fmt(v, digits)} ${unit}` : fmt(v, digits));

/** `limit = 10 mm`, or just the value without a label. */
const labelled = (label: string, v: number, unit: string) =>
  label.trim() ? `${label.trim()} = ${withUnit(v, unit)}` : withUnit(v, unit);

export function PlotChart(props: {
  data: PlotData;
  spec: PlotSpec;
  width: number;
  height?: number;
  interactive?: boolean;
  /** Pan (drag) and zoom (Ctrl+wheel, pinch): the new view while it changes, `done` at the end. */
  onView?: (v: ViewNums, done: boolean) => void;
  /** Double-click: back to the whole range. */
  onResetView?: () => void;
  /** Shift+click: a marker at this position along the bottom axis (display units). */
  onMark?: (x: number) => void;
}) {
  const { data, spec, width, height = PLOT_HEIGHT, interactive = true, onView, onResetView, onMark } = props;
  const [hover, setHover] = useState<number | null>(null); // x in display units
  const [dragging, setDragging] = useState(false);
  const drag = useRef<{ x: PlotAxis; y: PlotAxis; y2: PlotAxis | null; px: number; py: number; moved: boolean } | null>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const latest = useRef({ data, onView });
  latest.current = { data, onView };
  const m = { left: 58, right: data.y2 ? 58 : 16, top: 26, bottom: 38 };
  const pw = Math.max(40, width - m.left - m.right);
  const ph = Math.max(40, height - m.top - m.bottom);
  const { x, y, y2 } = data;
  const sx = (v: number) => m.left + axisPos(x, v) * pw;
  const sy = (v: number, a: PlotAxis = y) => m.top + ph - axisPos(a, v) * ph;
  /** The value axis a curve is drawn against. */
  const axisOf = (i: number) => (data.traces[i]?.right && y2) || y;
  const clip = useMemo(() => `clip${Math.random().toString(36).slice(2, 9)}`, []);

  const paths = data.traces.map((t, k) =>
    t.segments
      .map((seg) => {
        const a = axisOf(k);
        let d = "";
        for (let i = 0; i < seg.length; i += 2) d += `${i ? "L" : "M"}${sx(seg[i]!).toFixed(1)} ${sy(seg[i + 1]!, a).toFixed(1)}`;
        return d;
      })
      .join(""),
  );

  // Hover readout: the nearest sample of each curve.
  const readout = useMemo(() => {
    if (hover === null) return null;
    const at = axisPos(x, hover);
    return data.traces.map((t) => {
      let best: [number, number] | null = null;
      let gap = Infinity;
      for (const seg of t.segments) {
        for (let i = 0; i < seg.length; i += 2) {
          const d = Math.abs(axisPos(x, seg[i]!) - at);
          if (d < gap) [best, gap] = [[seg[i]!, seg[i + 1]!], d];
        }
      }
      return best;
    });
  }, [hover, data]);

  /** Pointer position in chart coordinates. */
  const at = (e: { clientX: number; clientY: number }, el: Element) => {
    const r = el.getBoundingClientRect();
    return { px: ((e.clientX - r.left) / r.width) * width, py: ((e.clientY - r.top) / r.height) * height };
  };
  const inArea = (p: { px: number; py: number }) => p.px >= m.left && p.px <= m.left + pw && p.py >= m.top && p.py <= m.top + ph;

  const onMove = (e: PointerEvent<SVGSVGElement>) => {
    const p = at(e, e.currentTarget);
    const d = drag.current;
    if (d) {
      const dx = (p.px - d.px) / pw;
      const dy = (p.py - d.py) / ph;
      if (!d.moved && Math.hypot(p.px - d.px, p.py - d.py) < 3) return;
      d.moved = true;
      onView?.(panned(d, dx, dy), false);
      return;
    }
    if (p.px < m.left || p.px > m.left + pw) return setHover(null);
    setHover(axisValue(x, (p.px - m.left) / pw));
  };

  const onDown = (e: PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0) return;
    const p = at(e, e.currentTarget);
    if (!inArea(p)) return;
    if (e.shiftKey && onMark) {
      e.preventDefault();
      onMark(axisValue(x, (p.px - m.left) / pw));
      return;
    }
    if (!onView) return;
    e.preventDefault(); // no text selection while dragging
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { x, y, y2, ...p, moved: false };
    setDragging(true);
    setHover(null);
  };

  const onUp = (e: PointerEvent<SVGSVGElement>) => {
    const d = drag.current;
    if (!d) return;
    drag.current = null;
    setDragging(false);
    if (!d.moved) return;
    const p = at(e, e.currentTarget);
    const dx = (p.px - d.px) / pw;
    const dy = (p.py - d.py) / ph;
    onView?.(panned(d, dx, dy), true);
  };

  // Ctrl+wheel (and trackpad pinch, which arrives as Ctrl+wheel) zooms around the pointer; a
  // plain wheel still scrolls the page. Native listener: React's wheel events cannot be cancelled.
  useEffect(() => {
    const el = svgRef.current;
    if (!el || !interactive) return;
    let idle = 0;
    const onWheel = (e: WheelEvent) => {
      const { data: d, onView: view } = latest.current;
      if (!e.ctrlKey || !view) return;
      const p = at(e, el);
      if (!inArea(p)) return;
      e.preventDefault();
      const k = Math.min(4, Math.max(0.25, Math.exp(e.deltaY * 0.002)));
      const next = zoomed(d, k, (p.px - m.left) / pw, 1 - (p.py - m.top) / ph);
      view(next, false);
      window.clearTimeout(idle);
      idle = window.setTimeout(() => view(next, true), 350);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      el.removeEventListener("wheel", onWheel);
      window.clearTimeout(idle);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [interactive, width, height]);

  const named = (name: string, unit: string) => `${name}${unit ? ` (${unit})` : ""}`;
  const yLabel = named(y2 || data.traces.length === 1 ? axisNames(data, spec, false) : spec.traces.length > 1 ? "" : spec.traces[0] ?? "", y.unit);
  const xLabel = `${spec.var}${x.unit ? ` (${x.unit})` : ""}`;
  const inside = (v: number, a: number, b: number) => v >= Math.min(a, b) && v <= Math.max(a, b);

  return (
    <svg
      ref={svgRef}
      className={`plot-chart${hover !== null ? " hovering" : ""}${onView && interactive ? " pannable" : ""}${dragging ? " dragging" : ""}`}
      viewBox={`0 0 ${width} ${height}`}
      width={width}
      height={height}
      role="img"
      aria-label={`Plot of ${spec.traces.join(", ")} for ${spec.var} from ${spec.from} to ${spec.to}`}
      onPointerMove={interactive ? onMove : undefined}
      onPointerDown={interactive ? onDown : undefined}
      onPointerUp={interactive ? onUp : undefined}
      onPointerCancel={interactive ? onUp : undefined}
      onDoubleClick={interactive && onResetView ? (e) => inArea(at(e, e.currentTarget)) && onResetView() : undefined}
      onPointerLeave={interactive ? () => setHover(null) : undefined}
    >
      <defs>
        <clipPath id={clip}>
          <rect x={m.left} y={m.top} width={pw} height={ph} />
        </clipPath>
      </defs>
      <rect className="plot-area" x={m.left} y={m.top} width={pw} height={ph} />
      {x.minor.map((t) => (
        <line key={`xm${t}`} className="plot-grid minor" x1={sx(t)} x2={sx(t)} y1={m.top} y2={m.top + ph} />
      ))}
      {y.minor.map((t) => (
        <line key={`ym${t}`} className="plot-grid minor" x1={m.left} x2={m.left + pw} y1={sy(t)} y2={sy(t)} />
      ))}
      {x.ticks.map((t) => (
        <g key={`x${t}`}>
          <line className="plot-grid" x1={sx(t)} x2={sx(t)} y1={m.top} y2={m.top + ph} />
          <text className="plot-tick" x={sx(t)} y={m.top + ph + 15} textAnchor="middle">
            {fmt(t)}
          </text>
        </g>
      ))}
      {y.ticks.map((t) => (
        <g key={`y${t}`}>
          <line className="plot-grid" x1={m.left} x2={m.left + pw} y1={sy(t)} y2={sy(t)} />
          <text className="plot-tick" x={m.left - 6} y={sy(t) + 4} textAnchor="end">
            {fmt(t)}
          </text>
        </g>
      ))}
      {y2 &&
        y2.ticks.map((t) => (
          <g key={`y2${t}`}>
            <line className="plot-tick-mark" x1={m.left + pw} x2={m.left + pw + 4} y1={sy(t, y2)} y2={sy(t, y2)} />
            <text className="plot-tick right" x={m.left + pw + 6} y={sy(t, y2) + 4} textAnchor="start">
              {fmt(t)}
            </text>
          </g>
        ))}
      {!y.log && inside(0, y.min, y.max) && <line className="plot-zero" x1={m.left} x2={m.left + pw} y1={sy(0)} y2={sy(0)} />}
      {!x.log && inside(0, x.min, x.max) && <line className="plot-zero" x1={sx(0)} x2={sx(0)} y1={m.top} y2={m.top + ph} />}
      <g clipPath={`url(#${clip})`}>
        {paths.map((d, i) => (
          <path
            key={i}
            className="plot-line"
            d={d}
            stroke={COLORS[i % COLORS.length]}
            strokeDasharray={DASHES[i % DASHES.length] || undefined}
          />
        ))}
        {data.refLines.map((r, i) =>
          r.axis === "x" ? (
            <line key={`ref${i}`} className="plot-ref" x1={sx(r.value)} x2={sx(r.value)} y1={m.top} y2={m.top + ph} />
          ) : (
            <line
              key={`ref${i}`}
              className="plot-ref"
              x1={m.left}
              x2={m.left + pw}
              y1={sy(r.value, r.axis === "y2" && y2 ? y2 : y)}
              y2={sy(r.value, r.axis === "y2" && y2 ? y2 : y)}
            />
          ),
        )}
      </g>
      {data.refLines.map((r, i) => (
        <text
          key={`reft${i}`}
          className="plot-ref-label"
          x={r.axis === "x" ? sx(r.value) + 4 : m.left + pw - 4}
          y={r.axis === "x" ? m.top + 12 : sy(r.value, r.axis === "y2" && y2 ? y2 : y) - 5}
          textAnchor={r.axis === "x" ? "start" : "end"}
        >
          {labelled(r.label, r.value, r.axis === "x" ? x.unit : r.axis === "y2" && y2 ? y2.unit : y.unit)}
        </text>
      ))}
      {data.markers.map((mk, k) =>
        mk.ys.map((yv, i) => {
          const a = axisOf(i);
          if (yv === null || !inside(yv, a.min, a.max)) return null;
          const cx = sx(mk.x);
          const cy = sy(yv, a);
          const right = cx > m.left + pw * 0.7;
          return (
            <g key={`mk${k}-${i}`} className="plot-marker">
              <circle cx={cx} cy={cy} r={4} fill={COLORS[i % COLORS.length]} />
              <text x={right ? cx - 7 : cx + 7} y={cy - 7} textAnchor={right ? "end" : "start"} fill={COLORS[i % COLORS.length]}>
                {labelled(mk.label, yv, a.unit)}
              </text>
            </g>
          );
        }),
      )}
      <text className="plot-label" x={m.left} y={m.top - 9}>
        {yLabel}
      </text>
      <text className="plot-label" x={m.left + pw} y={height - 4} textAnchor="end">
        {xLabel}
      </text>
      {y2 && (
        <text className="plot-label right" x={width - 4} y={m.top - 9} textAnchor="end">
          {named(axisNames(data, spec, true), y2.unit)}
        </text>
      )}
      {data.traces.length > 1 &&
        data.traces.map((t, i) => (
          <g key={`legend${i}`} transform={`translate(${m.left + 10 + i * 130}, ${m.top + 12})`}>
            <line x1={0} x2={22} y1={0} y2={0} stroke={COLORS[i % COLORS.length]} strokeWidth={2.2} strokeDasharray={DASHES[i % DASHES.length] || undefined} />
            <text className="plot-legend" x={27} y={4}>
              {y2 && t.right ? `${t.label} (right)` : t.label}
            </text>
          </g>
        ))}
      {readout && hover !== null && (
        <g className="plot-readout">
          <line x1={sx(hover)} x2={sx(hover)} y1={m.top} y2={m.top + ph} />
          {readout.map(
            (p, i) =>
              p &&
              inside(p[1], axisOf(i).min, axisOf(i).max) && <circle key={i} cx={sx(p[0])} cy={sy(p[1], axisOf(i))} r={3.5} fill={COLORS[i % COLORS.length]} />,
          )}
          <text x={Math.min(sx(hover) + 8, m.left + pw - 150)} y={m.top + 14}>
            <tspan>{`${spec.var} = ${withUnit(readout.find(Boolean)?.[0] ?? hover, x.unit)}`}</tspan>
            {readout.map(
              (p, i) =>
                p && (
                  <tspan key={i} x={Math.min(sx(hover) + 8, m.left + pw - 150)} dy={15} fill={COLORS[i % COLORS.length]}>
                    {`${data.traces[i]!.label} = ${withUnit(p[1], axisOf(i).unit)}`}
                  </tspan>
                ),
            )}
          </text>
        </g>
      )}
    </svg>
  );
}

function Field(props: { label: string; value: string; onChange: (v: string) => void; size: number; title: string; placeholder?: string }) {
  return (
    <label className="plot-field" title={props.title}>
      <span>{props.label}</span>
      <input
        value={props.value}
        size={props.size}
        spellCheck={false}
        placeholder={props.placeholder}
        onChange={(e) => props.onChange(e.target.value)}
      />
    </label>
  );
}

/**
 * Where each curve first reaches each horizontal limit line, e.g. "w(x) reaches limit L/250
 * (10 mm) at x = 1.33 m" — the check an engineer makes by eye, done exactly on the samples.
 */
export function crossings(data: PlotData, spec: PlotSpec): string[] {
  const out: string[] = [];
  for (const r of data.refLines) {
    if (r.axis === "x") continue;
    const right = r.axis === "y2";
    const unit = right && data.y2 ? data.y2.unit : data.y.unit;
    const name = r.label.trim() || "the line";
    for (const t of data.traces) {
      if (t.right !== right) continue;
      let at: number | null = null;
      let startsAbove = false;
      for (const seg of t.segments) {
        for (let i = 0; i + 3 < seg.length && at === null; i += 2) {
          const [x0, y0, x1, y1] = [seg[i]!, seg[i + 1]! - r.value, seg[i + 2]!, seg[i + 3]! - r.value];
          if (i === 0 && seg === t.segments[0] && y0 > 0) startsAbove = true;
          if (y0 === 0) at = x0;
          else if (y0 * y1 < 0) at = x0 + ((x1 - x0) * -y0) / (y1 - y0);
        }
        if (at !== null) break;
      }
      const limit = `${name} (${withUnit(r.value, unit)})`;
      if (at !== null) {
        out.push(`${t.label} ${startsAbove ? "drops below" : "reaches"} ${limit} at ${spec.var} = ${withUnit(at, data.x.unit)}`);
      } else if (t.segments.length > 0) {
        const above = (t.segments[0]![1] ?? 0) > r.value;
        out.push(`${t.label} stays ${above ? "above" : "below"} ${limit} in this ${spec.view ? "view" : "range"}`);
      }
    }
  }
  return out;
}

export function PlotBox(props: {
  spec: PlotSpec;
  result: PlotResult | null;
  width: number;
  onChange: (s: PlotSpec) => void;
  /** Computes this box's plot for another spec (a preview while panning or zooming). */
  compute?: (s: PlotSpec) => PlotResult | null;
  /** A marker's "define": its position becomes a named value in the calculation above. */
  onDefine?: (marker: number) => void;
}) {
  const { spec, result, width, onChange, compute, onDefine } = props;
  const set = (patch: Partial<PlotSpec>) => onChange({ ...spec, ...patch });
  // While the view changes, only this plot is resampled (once per frame); the page is updated
  // when the gesture ends.
  const [live, setLive] = useState<PlotSpec | null>(null);
  const pending = useRef<PlotSpec | null>(null);
  const frame = useRef(0);
  useEffect(() => () => cancelAnimationFrame(frame.current), []);
  const liveResult = useMemo(() => (live && compute ? compute(live) : null), [live, compute]);
  const shown = liveResult && !("error" in liveResult) ? liveResult : result && !("error" in result) ? result : null;
  const onView = (v: ViewNums, done: boolean) => {
    if (!shown) return;
    const next = { ...spec, view: viewText(v, shown) };
    if (done) {
      cancelAnimationFrame(frame.current);
      pending.current = null;
      setLive(null);
      onChange(next);
      return;
    }
    pending.current = next;
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => setLive(pending.current));
  };
  const zoomBy = (k: number) => shown && onView(zoomed(shown, k), true);
  /** Shift+click: a marker at a round position (about 1/500 of the axis), e.g. `1.27[m]`. */
  const onMark = (v: number) => {
    if (!shown) return;
    const a = shown.x;
    const round = a.log
      ? parseFloat(v.toPrecision(3))
      : parseFloat(v.toFixed(Math.max(0, Math.ceil(-Math.log10((a.max - a.min) / 500)))));
    set({ markers: [...spec.markers, { at: endText(round, a.unit), label: "" }] });
  };
  const resetView = () => {
    setLive(null);
    set({ view: null });
  };
  return (
    <div className="plot-box">
      <div className="plot-form">
        <Field
          label="plot"
          value={spec.traces.join("; ")}
          size={Math.max(8, spec.traces.join("; ").length + 1)}
          title="What to draw, e.g. w(x). Several curves: separate with ;"
          onChange={(v) => set({ traces: v.split(";") })}
        />
        <Field label="for" value={spec.var} size={Math.max(2, spec.var.length + 1)} title="The variable along the bottom axis" onChange={(v) => set({ var: v })} />
        <Field label="from" value={spec.from} size={Math.max(3, spec.from.length + 1)} title="Start of the range (can use names, e.g. 0)" onChange={(v) => set({ from: v })} />
        <Field label="to" value={spec.to} size={Math.max(3, spec.to.length + 1)} title="End of the range (can use names, e.g. L)" onChange={(v) => set({ to: v })} />
        <Field label="units" value={spec.xUnit} size={4} placeholder="auto" title="Unit of the bottom axis (empty = automatic)" onChange={(v) => set({ xUnit: v })} />
        <Field label="/" value={spec.yUnit} size={4} placeholder="auto" title="Unit of the side axis (empty = automatic)" onChange={(v) => set({ yUnit: v })} />
        {(spec.y2Unit || (result && !("error" in result) && result.y2)) && (
          <Field
            label="right"
            value={spec.y2Unit}
            size={4}
            placeholder="auto"
            title="Unit of the right axis, for curves of a second kind of value (empty = automatic)"
            onChange={(v) => set({ y2Unit: v })}
          />
        )}
        <label className="plot-field" title="Logarithmic axes, e.g. for a Bode plot or an S-N curve. A log axis shows only values above zero.">
          <span>scale</span>
          <select
            value={spec.xLog ? (spec.yLog ? "loglog" : "logx") : spec.yLog ? "logy" : "linear"}
            onChange={(e) => set({ xLog: e.target.value === "logx" || e.target.value === "loglog", yLog: e.target.value === "logy" || e.target.value === "loglog" })}
          >
            <option value="linear">linear</option>
            <option value="logx">log {spec.var || "x"}</option>
            <option value="logy">log value</option>
            <option value="loglog">log–log</option>
          </select>
        </label>
      </div>
      <div className="plot-extras">
        {spec.refLines.map((r, i) => {
          const change = (patch: Partial<PlotSpec["refLines"][number]>) =>
            set({ refLines: spec.refLines.map((o, k) => (k === i ? { ...o, ...patch } : o)) });
          return (
            <span className="plot-extra ref" key={`r${i}`}>
              <select
                value={r.axis}
                aria-label="Line direction"
                onChange={(e) => change({ axis: e.target.value === "x" ? "x" : "y" })}
              >
                <option value="y">line at value</option>
                <option value="x">line at {spec.var || "x"}</option>
              </select>
              <input
                value={r.value}
                size={Math.max(6, r.value.length + 1)}
                placeholder="L/250"
                aria-label="Line position"
                spellCheck={false}
                onChange={(e) => change({ value: e.target.value })}
              />
              <input
                value={r.label}
                size={Math.max(6, r.label.length + 1)}
                placeholder="label"
                aria-label="Line label"
                spellCheck={false}
                onChange={(e) => change({ label: e.target.value })}
              />
              <button className="plot-remove" title="Remove this line" onClick={() => set({ refLines: spec.refLines.filter((_, k) => k !== i) })}>
                ×
              </button>
            </span>
          );
        })}
        {spec.markers.map((mk, i) => {
          const change = (patch: Partial<PlotSpec["markers"][number]>) =>
            set({ markers: spec.markers.map((o, k) => (k === i ? { ...o, ...patch } : o)) });
          return (
            <span className="plot-extra marker" key={`m${i}`}>
              <span>marker at {spec.var || "x"} =</span>
              <input
                value={mk.at}
                size={Math.max(4, mk.at.length + 1)}
                placeholder="L"
                aria-label="Marker position"
                spellCheck={false}
                onChange={(e) => change({ at: e.target.value })}
              />
              <input
                value={mk.label}
                size={Math.max(6, mk.label.length + 1)}
                placeholder="label"
                aria-label="Marker label"
                spellCheck={false}
                onChange={(e) => change({ label: e.target.value })}
              />
              {onDefine && mk.at.trim() && !/^\p{L}[\p{L}\p{N}_′₀-₉]*$/u.test(mk.at.trim()) && (
                <button
                  className="plot-define"
                  title="Make this position a named value (x₁ = …) in the calculation above, with the curves' values there"
                  onClick={() => onDefine(i)}
                >
                  define
                </button>
              )}
              <button className="plot-remove" title="Remove this marker" onClick={() => set({ markers: spec.markers.filter((_, k) => k !== i) })}>
                ×
              </button>
            </span>
          );
        })}
        <button
          className="plot-add"
          title="A dashed line at a value, e.g. an allowed deflection L/250 or a yield stress"
          onClick={() => set({ refLines: [...spec.refLines, { axis: "y", value: "", label: "limit" }] })}
        >
          + limit line
        </button>
        <button
          className="plot-add"
          title="A labelled point on each curve, e.g. at the end of the beam"
          onClick={() => set({ markers: [...spec.markers, { at: spec.to, label: "" }] })}
        >
          + marker
        </button>
      </div>
      {!result ? (
        <div className="plot-message">Loading the engine…</div>
      ) : "error" in result ? (
        <div className="plot-message error">
          <span className="badge">✕</span> {result.error.message.replace(/^[EWI]-[A-Z-]+: /, "")}
        </div>
      ) : (
        <>
          <div className="plot-chart-wrap">
            <PlotChart
              data={shown ?? result}
              spec={spec}
              width={width}
              onView={compute ? onView : undefined}
              onResetView={resetView}
              onMark={onMark}
            />
            <div className="plot-zoom" role="group" aria-label="Zoom" style={(shown ?? result).y2 ? { right: 64 } : undefined}>
              <button title="Zoom in (or Ctrl+wheel / pinch on the plot; drag to move; Shift+click drops a marker)" onClick={() => zoomBy(0.5)}>
                +
              </button>
              <button title="Zoom out" onClick={() => zoomBy(2)}>
                −
              </button>
              {spec.view && (
                <button className="plot-fit" title="Show the whole range again (or double-click the plot)" onClick={resetView}>
                  fit
                </button>
              )}
            </div>
          </div>
          {crossings(result, spec).map((c, i) => (
            <div className="plot-message info" key={`c${i}`}>
              <span className="badge">i</span> {c}
            </div>
          ))}
          {result.warnings.map((w, i) => (
            <div className="plot-message warning" key={i}>
              <span className="badge">!</span> {w}
            </div>
          ))}
        </>
      )}
    </div>
  );
}
