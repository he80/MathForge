// Loads the Rust engine (WebAssembly) and exposes typed calls.
import init, { answer_function_probe, answer_probe, diagnostic_catalog, engine_version, evaluate_sheet_with, plot, plot_range } from "./engine/pkg/lemma_wasm.js";
// In the single-file build this becomes a base64 data URL (vite.config.ts assetsInlineLimit).
import wasmUrl from "./engine/pkg/lemma_wasm_bg.wasm?url";

export type UnitSystem = "SI" | "SI-mm" | "US";
export type Mode = "student" | "engineer";
/** `solve`: the header of a solve block (its display lists the solution); `constraint`: one of its equations;
 *  `step`: a line of the student's own working (`= …`), checked against the line above. */
export type LineKind = "empty" | "comment" | "define" | "evaluate" | "error" | "solve" | "constraint" | "step";

/** "Check my work": whether a step follows from the line above (`null`: not checked), and a hint
 *  for one that does not. Never the answer. */
export interface StepCheck {
  follows: boolean | null;
  hint: string | null;
}

/** How serious a diagnostic is, in the notebook's mode (Engineer mode is stricter). */
export type Severity = "error" | "warning" | "info";

export interface LineResult {
  kind: LineKind;
  display: string | null;
  /** The result in the second unit system (Engineer mode's dual units), e.g. `7252 psi`. */
  secondary: string | null;
  diagnostics: string[];
  /** The severity of each diagnostic, parallel to `diagnostics`. */
  severities: Severity[];
  /** Parallel to `diagnostics`: `"CODE: message"`, short in Engineer mode, with what to do in
   *  Student mode. */
  messages: string[];
  units: string[];
  unitSpans: [number, number][];
  pretty: PrettyNode | null;
  /** The substitution line (Student mode): the formula with each name's shown value, e.g.
   *  `12.5 kN / 250 mm²`. Present only when it gives the shown result. */
  working: PrettyNode | null;
  /** Names the line defines (a definition, or a solve block's unknowns). */
  defines: string[];
  /** Names the line uses. */
  uses: string[];
  /** A name defined as a typed value (`L = 2.5 m`): shown in the Inputs panel. */
  input: boolean;
  /** For a step of working in Student mode: the verdict. */
  check: StepCheck | null;
  /** An equation solved on its line (`2x + 3 = 7` → `x = 2`): the unknown. */
  solvedFor: string | null;
  /** Its working, one equation per step with the reason; only steps the engine verified. */
  steps: DerivStep[];
}

/** One step of the working of a solved equation. */
export interface DerivStep {
  /** `subtract 3 from both sides` */
  why: string;
  pretty: PrettyNode;
}

/** Textbook-style display tree from the engine (see crates/lemma-core/src/pretty.rs). */
export type PrettyNode =
  | { k: "num" | "id" | "unit" | "op" | "rel" | "fn" | "const" | "eq" | "hole"; s: string }
  | { row: PrettyNode[] }
  | { frac: [PrettyNode, PrettyNode] }
  | { sup: [PrettyNode, PrettyNode] }
  | { sub: [PrettyNode, PrettyNode] }
  | { sqrt: PrettyNode }
  | { paren: PrettyNode }
  | { abs: PrettyNode };

async function wasmBytes(url: string): Promise<Uint8Array | ArrayBuffer> {
  if (url.startsWith("data:")) {
    // Decode locally: works from file:// without any fetch.
    const binary = atob(url.slice(url.indexOf(",") + 1));
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    return bytes;
  }
  const response = await fetch(url);
  return response.arrayBuffer();
}

let loading: Promise<void> | undefined;

export function loadEngine(): Promise<void> {
  loading ??= wasmBytes(wasmUrl).then((bytes) => init({ module_or_path: bytes }).then(() => undefined));
  return loading;
}

/** `units` is `SI`, `SI-mm` or `US`, optionally with the dual-units system: `SI+US`, `SI+none`. */
/** `mode` may carry exam mode: `student+exam`. */
export function evaluateSheet(text: string, units: UnitSystem | string, mode: Mode | `${Mode}+exam`, working: "auto" | "on" | "off" = "auto"): LineResult[] {
  return JSON.parse(evaluate_sheet_with(text, units, mode, working)) as LineResult[];
}

/** The worst severity of a line's diagnostics, or null if it has none. */
export function worstSeverity(r: LineResult): Severity | null {
  for (const s of ["error", "warning", "info"] as const) if (r.severities.includes(s)) return s;
  return null;
}

/** A diagnostic code with what it means (the Help panel's list of messages). */
export interface CatalogEntry {
  code: string;
  /** Severity in Student mode, and in Engineer mode. */
  severity: Severity;
  engineer: Severity;
  text: string;
}

let catalog: CatalogEntry[] | undefined;

export function diagnosticCatalog(): CatalogEntry[] {
  catalog ??= JSON.parse(diagnostic_catalog()) as CatalogEntry[];
  return catalog;
}

/** An answer box's canonical forms of `name` at the end of `source` (SPEC-011 §8.4). */
export function answerProbe(source: string, units: UnitSystem | string, name: string, sig: number): { nearest: string; down: string; up: string; quantity: string } | { error: string } {
  return JSON.parse(answer_probe(source, units, name, sig)) as { nearest: string; down: string; up: string; quantity: string } | { error: string };
}

/** An expression answer's canonical form: the function `name` at fixed sample points, its
 *  parameters in `units` (comma-separated; empty for plain numbers). */
export function answerFunctionProbe(source: string, units: UnitSystem | string, name: string, paramUnits: string): { form: string; quantity: string; params: string[] } | { error: string } {
  return JSON.parse(answer_function_probe(source, units, name, paramUnits)) as { form: string; quantity: string; params: string[] } | { error: string };
}

export function engineVersion(): string {
  return engine_version();
}

/** What a plot box draws (stored in the box; saved as a SPEC-001 `plot` region). */
export interface PlotSpec {
  /** Curves, e.g. `w(x)`. */
  traces: string[];
  /** Horizontal variable. */
  var: string;
  /** Range ends (expressions such as `0` and `L`). */
  from: string;
  to: string;
  /** Display units; empty = automatic. */
  xUnit: string;
  yUnit: string;
  /** Unit of the right axis, which curves of a second kind of value get (a moment beside a deflection). */
  y2Unit: string;
  /** Reference lines, e.g. a deflection limit `y = L/250`. */
  refLines: { axis: "x" | "y"; value: string; label: string }[];
  /** Labelled points on the curves, e.g. at `x = L`. */
  markers: { at: string; label: string }[];
  /** Logarithmic axes (Bode plots, S-N curves). */
  xLog: boolean;
  yLog: boolean;
  /** Zoomed / panned view: ends with units, e.g. `["0.5[m]", "1.2[m]"]`; null = not zoomed. */
  view: PlotView | null;
}

export interface PlotView {
  x: [string, string] | null;
  y: [string, string] | null;
  y2?: [string, string] | null;
}

export interface PlotAxis {
  unit: string;
  min: number;
  max: number;
  ticks: number[];
  /** Logarithmic: positions go by log₁₀, and every value is above zero. */
  log: boolean;
  /** Unlabelled grid lines (2 … 9 × 10ⁿ on a log axis). */
  minor: number[];
}

export interface PlotData {
  x: PlotAxis;
  y: PlotAxis;
  /** Right axis, when the curves show a second kind of value. */
  y2: PlotAxis | null;
  /** Segments are flat `[x, y, x, y, …]` lists in display units (of the right axis if `right`). */
  traces: { label: string; right: boolean; segments: number[][] }[];
  /** `y2`: a horizontal line on the right axis. */
  refLines: { axis: "x" | "y" | "y2"; value: number; label: string }[];
  /** `ys[i]` is curve i at `x` (null where it is undefined). */
  markers: { x: number; ys: (number | null)[]; label: string }[];
  warnings: string[];
}

export type PlotResult = PlotData | { error: { code: string; message: string } };

/** Plots `spec` in the scope after `source` (the calculation lines above the plot). */
export function computePlot(source: string, units: UnitSystem | string, mode: Mode, spec: PlotSpec): PlotResult {
  const traces = spec.traces.map((t) => t.trim()).filter(Boolean).join("\n");
  const clean = (t: string) => t.replace(/[\t\n]/g, " ");
  const refs = spec.refLines.map((r) => `${r.axis}\t${clean(r.value)}\t${clean(r.label)}`).join("\n");
  const marks = spec.markers.map((m) => `${clean(m.at)}\t${clean(m.label)}`).join("\n");
  const v = spec.view;
  const view = [v?.x?.[0], v?.x?.[1], v?.y?.[0], v?.y?.[1], v?.y2?.[0], v?.y2?.[1]].map((t) => clean(t ?? "")).join("\t");
  return JSON.parse(
    plot(source, units, mode, traces, spec.var, spec.from, spec.to, spec.xUnit, spec.yUnit, spec.y2Unit, refs, marks, spec.xLog, spec.yLog, view),
  ) as PlotResult;
}

/** Default range for plotting the one-parameter function `name`, or null. */
export function plotRange(source: string, units: UnitSystem | string, mode: Mode, name: string): { var: string; from: string; to: string } | null {
  return JSON.parse(plot_range(source, units, mode, name)) as { var: string; from: string; to: string } | null;
}
