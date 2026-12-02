// Plot boxes (BLUEPRINT §2.5): the curves of one or more expressions over a range, with units
// on both axes. The engine samples (adaptive, breaks at jumps, gaps where undefined); this file
// only draws the result as SVG, so it is crisp on screen and in print.
import { useMemo, useState, type PointerEvent } from "react";
import type { PlotData, PlotResult, PlotSpec } from "./engine";

export const PLOT_HEIGHT = 250;

/** Colorblind-safe (Okabe–Ito), with dashes so curves also differ in black and white. */
const COLORS = ["#0072B2", "#D55E00", "#009E73", "#CC79A7", "#E69F00", "#56B4E9"];
const DASHES = ["", "7 4", "2 3", "9 3 2 3", "4 4", "1 2"];

export const DEFAULT_SPEC: PlotSpec = { traces: ["sin(x)"], var: "x", from: "0", to: "2π", xUnit: "", yUnit: "" };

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

const withUnit = (v: number, unit: string, digits = 4) => (unit ? `${fmt(v, digits)} ${unit}` : fmt(v, digits));

export function PlotChart(props: { data: PlotData; spec: PlotSpec; width: number; height?: number; interactive?: boolean }) {
  const { data, spec, width, height = PLOT_HEIGHT, interactive = true } = props;
  const [hover, setHover] = useState<number | null>(null); // x in display units
  const m = { left: 58, right: 16, top: 26, bottom: 38 };
  const pw = Math.max(40, width - m.left - m.right);
  const ph = Math.max(40, height - m.top - m.bottom);
  const { x, y } = data;
  const sx = (v: number) => m.left + ((v - x.min) / (x.max - x.min || 1)) * pw;
  const sy = (v: number) => m.top + ph - ((v - y.min) / (y.max - y.min || 1)) * ph;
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
    return data.traces.map((t) => {
      let best: [number, number] | null = null;
      for (const seg of t.segments) {
        for (let i = 0; i < seg.length; i += 2) {
          if (!best || Math.abs(seg[i]! - hover) < Math.abs(best[0] - hover)) best = [seg[i]!, seg[i + 1]!];
        }
      }
      return best;
    });
  }, [hover, data]);

  const onMove = (e: PointerEvent<SVGSVGElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const px = ((e.clientX - r.left) / r.width) * width;
    if (px < m.left || px > m.left + pw) return setHover(null);
    setHover(x.min + ((px - m.left) / pw) * (x.max - x.min));
  };

  const yLabel = `${data.traces.length === 1 ? data.traces[0]!.label : spec.traces.length > 1 ? "" : spec.traces[0] ?? ""}${y.unit ? ` (${y.unit})` : ""}`;
  const xLabel = `${spec.var}${x.unit ? ` (${x.unit})` : ""}`;
  const inside = (v: number, a: number, b: number) => v >= Math.min(a, b) && v <= Math.max(a, b);

  return (
    <svg
      className="plot-chart"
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
      {inside(0, y.min, y.max) && <line className="plot-zero" x1={m.left} x2={m.left + pw} y1={sy(0)} y2={sy(0)} />}
      {inside(0, x.min, x.max) && <line className="plot-zero" x1={sx(0)} x2={sx(0)} y1={m.top} y2={m.top + ph} />}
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
      </g>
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
