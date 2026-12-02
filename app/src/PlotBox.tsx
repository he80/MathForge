// Plot boxes (BLUEPRINT §2.5): the curves of one or more expressions over a range, with units
// on both axes. The engine samples (adaptive, breaks at jumps, gaps where undefined); this file
// only draws the result as SVG, so it is crisp on screen and in print.
import { useMemo, useState, type PointerEvent } from "react";
import type { PlotAxis, PlotData, PlotResult, PlotSpec } from "./engine";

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
  refLines: [],
  markers: [],
  xLog: false,
  yLog: false,
};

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
      refLines: Array.isArray(v.refLines)
        ? v.refLines.map((r) => ({ axis: r.axis === "x" ? "x" : "y", value: String(r.value ?? ""), label: String(r.label ?? "") }))
        : [],
      markers: Array.isArray(v.markers) ? v.markers.map((m) => ({ at: String(m.at ?? ""), label: String(m.label ?? "") })) : [],
      xLog: v.xLog === true,
      yLog: v.yLog === true,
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

const withUnit = (v: number, unit: string, digits = 4) => (unit ? `${fmt(v, digits)} ${unit}` : fmt(v, digits));

/** `limit = 10 mm`, or just the value without a label. */
const labelled = (label: string, v: number, unit: string) =>
  label.trim() ? `${label.trim()} = ${withUnit(v, unit)}` : withUnit(v, unit);

export function PlotChart(props: { data: PlotData; spec: PlotSpec; width: number; height?: number; interactive?: boolean }) {
  const { data, spec, width, height = PLOT_HEIGHT, interactive = true } = props;
  const [hover, setHover] = useState<number | null>(null); // x in display units
  const m = { left: 58, right: 16, top: 26, bottom: 38 };
  const pw = Math.max(40, width - m.left - m.right);
  const ph = Math.max(40, height - m.top - m.bottom);
  const { x, y } = data;
  const sx = (v: number) => m.left + axisPos(x, v) * pw;
  const sy = (v: number) => m.top + ph - axisPos(y, v) * ph;
  const clip = useMemo(() => `clip${Math.random().toString(36).slice(2, 9)}`, []);

  const paths = data.traces.map((t) =>
    t.segments
      .map((seg) => {
        let d = "";
        for (let i = 0; i < seg.length; i += 2) d += `${i ? "L" : "M"}${sx(seg[i]!).toFixed(1)} ${sy(seg[i + 1]!).toFixed(1)}`;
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

  const onMove = (e: PointerEvent<SVGSVGElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const px = ((e.clientX - r.left) / r.width) * width;
    if (px < m.left || px > m.left + pw) return setHover(null);
    setHover(axisValue(x, (px - m.left) / pw));
  };

  const yLabel = `${data.traces.length === 1 ? data.traces[0]!.label : spec.traces.length > 1 ? "" : spec.traces[0] ?? ""}${y.unit ? ` (${y.unit})` : ""}`;
  const xLabel = `${spec.var}${x.unit ? ` (${x.unit})` : ""}`;
  const inside = (v: number, a: number, b: number) => v >= Math.min(a, b) && v <= Math.max(a, b);

  return (
    <svg
      className={`plot-chart${hover !== null ? " hovering" : ""}`}
      viewBox={`0 0 ${width} ${height}`}
      width={width}
      height={height}
      role="img"
      aria-label={`Plot of ${spec.traces.join(", ")} for ${spec.var} from ${spec.from} to ${spec.to}`}
      onPointerMove={interactive ? onMove : undefined}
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
            <line key={`ref${i}`} className="plot-ref" x1={m.left} x2={m.left + pw} y1={sy(r.value)} y2={sy(r.value)} />
          ),
        )}
      </g>
      {data.refLines.map((r, i) => (
        <text
          key={`reft${i}`}
          className="plot-ref-label"
          x={r.axis === "x" ? sx(r.value) + 4 : m.left + pw - 4}
          y={r.axis === "x" ? m.top + 12 : sy(r.value) - 5}
          textAnchor={r.axis === "x" ? "start" : "end"}
        >
          {labelled(r.label, r.value, r.axis === "x" ? x.unit : y.unit)}
        </text>
      ))}
      {data.markers.map((mk, k) =>
        mk.ys.map((yv, i) => {
          if (yv === null || !inside(yv, y.min, y.max)) return null;
          const cx = sx(mk.x);
          const cy = sy(yv);
          const right = cx > m.left + pw * 0.7;
          return (
            <g key={`mk${k}-${i}`} className="plot-marker">
              <circle cx={cx} cy={cy} r={4} fill={COLORS[i % COLORS.length]} />
              <text x={right ? cx - 7 : cx + 7} y={cy - 7} textAnchor={right ? "end" : "start"} fill={COLORS[i % COLORS.length]}>
                {labelled(mk.label, yv, y.unit)}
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
      {data.traces.length > 1 &&
        data.traces.map((t, i) => (
          <g key={`legend${i}`} transform={`translate(${m.left + 10 + i * 130}, ${m.top + 12})`}>
            <line x1={0} x2={22} y1={0} y2={0} stroke={COLORS[i % COLORS.length]} strokeWidth={2.2} strokeDasharray={DASHES[i % DASHES.length] || undefined} />
            <text className="plot-legend" x={27} y={4}>
              {t.label}
            </text>
          </g>
        ))}
      {readout && hover !== null && (
        <g className="plot-readout">
          <line x1={sx(hover)} x2={sx(hover)} y1={m.top} y2={m.top + ph} />
          {readout.map(
            (p, i) => p && inside(p[1], y.min, y.max) && <circle key={i} cx={sx(p[0])} cy={sy(p[1])} r={3.5} fill={COLORS[i % COLORS.length]} />,
          )}
          <text x={Math.min(sx(hover) + 8, m.left + pw - 150)} y={m.top + 14}>
            <tspan>{`${spec.var} = ${withUnit(readout.find(Boolean)?.[0] ?? hover, x.unit)}`}</tspan>
            {readout.map(
              (p, i) =>
                p && (
                  <tspan key={i} x={Math.min(sx(hover) + 8, m.left + pw - 150)} dy={15} fill={COLORS[i % COLORS.length]}>
                    {`${data.traces[i]!.label} = ${withUnit(p[1], y.unit)}`}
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
    if (r.axis !== "y") continue;
    const name = r.label.trim() || "the line";
    for (const t of data.traces) {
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
      const limit = `${name} (${withUnit(r.value, data.y.unit)})`;
      if (at !== null) {
        out.push(`${t.label} ${startsAbove ? "drops below" : "reaches"} ${limit} at ${spec.var} = ${withUnit(at, data.x.unit)}`);
      } else if (t.segments.length > 0) {
        const above = (t.segments[0]![1] ?? 0) > r.value;
        out.push(`${t.label} stays ${above ? "above" : "below"} ${limit} in this range`);
      }
    }
  }
  return out;
}

export function PlotBox(props: { spec: PlotSpec; result: PlotResult | null; width: number; onChange: (s: PlotSpec) => void }) {
  const { spec, result, width, onChange } = props;
  const set = (patch: Partial<PlotSpec>) => onChange({ ...spec, ...patch });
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
          <PlotChart data={result} spec={spec} width={width} />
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
