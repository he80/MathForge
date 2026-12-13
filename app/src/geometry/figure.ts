// Geometry figures (SPEC-011 §2–§3): a list of constructions evaluated in order, the drawing
// they make, hit testing for the sketch tool, labels, measures and a spoken description.
// Pure functions, so the node tests and the app share them.

export type Vec = [number, number];
export type ObjType = "point" | "segment" | "ray" | "line" | "circle" | "polygon" | "angle";

/** SPEC-011 §2.1 `def` forms (the subset built so far). */
export type Def =
  | { free: Vec }
  | { on: string; t: number }
  | { midpoint: [string, string] }
  | { intersect: [string, string]; branch: 0 | 1 }
  | { through: [string, string] }
  | { from: string; through: string }
  | { parallelTo: string; through: string }
  | { perpendicularTo: string; through: string }
  | { perpBisector: [string, string] }
  | { center: string; through: string }
  | { through3: [string, string, string] }
  | { vertices: string[] }
  | { vertex: string; arms: [string, string] };

export interface GeoObject {
  id: string;
  type: ObjType;
  def: Def;
  label?: string;
  /** Polygon: its side segments, real objects that can be marked (SPEC-011 §2.1). */
  sides?: string[];
  hidden?: boolean;
  /** Where its label is, moved from the usual place (px, y down): to get it out from under a line. */
  labelAt?: Vec;
  /** Text written at a segment, angle, circle or polygon: `50°`, `x`, `2x + 5`, `7 cm`. */
  note?: string;
  /** Its size is written at it, and follows a drag: `3 cm`, `60°`, `r = 2 cm`, `6 cm²`. */
  showSize?: boolean;
}

export type MarkType = "ticks" | "arcs" | "right" | "parallel";
/** SPEC-011 §3: markup is data. */
export interface Markup {
  id: string;
  type: MarkType;
  targets: string[];
  count: number;
}

/** A value of the figure the calculator sees by name (SPEC-011 §2.2 measurements). */
export interface Measure {
  id: string;
  of: string;
  name: string;
}

/** SPEC-011 §2.4 constraints, kept true by the solver (geometry/constrain.ts) while points move:
 *  - `horizontal` / `vertical`: a segment, ray or line (`of: [line]`);
 *  - `parallel` / `perpendicular`: two of them; `equal`: two segments of equal length;
 *  - `fixed`: a point that stays where it is;
 *  - dimensions with a `value`: `length` of a segment, `distance` between two points (diagram
 *    units), `radius` of a circle, `angle` of an angle object (degrees). */
export type ConstraintType = "horizontal" | "vertical" | "parallel" | "perpendicular" | "equal" | "fixed" | "length" | "distance" | "radius" | "angle";
export interface Constraint {
  id: string;
  type: ConstraintType;
  of: string[];
  value?: number;
}

/** How many objects each constraint refers to. */
export const CONSTRAINT_ARITY: Record<ConstraintType, number> = {
  horizontal: 1,
  vertical: 1,
  parallel: 2,
  perpendicular: 2,
  equal: 2,
  fixed: 1,
  length: 1,
  distance: 2,
  radius: 1,
  angle: 1,
};
const DIMENSIONS: ConstraintType[] = ["length", "distance", "radius", "angle"];
export const isDimension = (c: Constraint) => DIMENSIONS.includes(c.type);

export interface Figure {
  /** Diagram-space centre and lu per diagram unit (1000 lu = 1 cm). */
  view: { center: Vec; scale: number };
  /** `null`: unitless; else lengths are quantities in `length[0]`. */
  units: { length: string[] } | null;
  /** Height of the drawing in px. */
  height: number;
  objects: GeoObject[];
  markup: Markup[];
  measures: Measure[];
  constraints: Constraint[];
}

export const LU_PER_PX = 26.458333;

export function emptyFigure(): Figure {
  return { view: { center: [0, 0], scale: 1000 }, units: { length: ["cm"] }, height: 300, objects: [], markup: [], measures: [], constraints: [] };
}

// ---------------------------------------------------------------- reading and writing

const isVec = (v: unknown): v is Vec => Array.isArray(v) && v.length === 2 && v.every((n) => typeof n === "number" && Number.isFinite(n));
const isStr = (v: unknown): v is string => typeof v === "string";
const strs = (v: unknown, n?: number): v is string[] => Array.isArray(v) && v.every(isStr) && (n === undefined || v.length === n);

function defOf(d: Record<string, unknown>): Def | null {
  if (isVec(d.free)) return { free: d.free };
  if (isStr(d.on) && typeof d.t === "number") return { on: d.on, t: d.t };
  if (strs(d.midpoint, 2)) return { midpoint: d.midpoint as [string, string] };
  if (strs(d.intersect, 2)) return { intersect: d.intersect as [string, string], branch: d.branch === 1 ? 1 : 0 };
  if (isStr(d.from) && isStr(d.through)) return { from: d.from, through: d.through };
  if (isStr(d.parallelTo) && isStr(d.through)) return { parallelTo: d.parallelTo, through: d.through };
  if (isStr(d.perpendicularTo) && isStr(d.through)) return { perpendicularTo: d.perpendicularTo, through: d.through };
  if (strs(d.through, 2)) return { through: d.through as [string, string] };
  if (strs(d.perpBisector, 2)) return { perpBisector: d.perpBisector as [string, string] };
  if (isStr(d.center) && isStr(d.through)) return { center: d.center, through: d.through };
  if (strs(d.through3, 3)) return { through3: d.through3 as [string, string, string] };
  if (strs(d.vertices) && (d.vertices as string[]).length >= 3) return { vertices: d.vertices as string[] };
  if (isStr(d.vertex) && strs(d.arms, 2)) return { vertex: d.vertex, arms: d.arms as [string, string] };
  return null;
}

const TYPES: ObjType[] = ["point", "segment", "ray", "line", "circle", "polygon", "angle"];
const MARKS: MarkType[] = ["ticks", "arcs", "right", "parallel"];

/** A figure from stored JSON; objects it can't read (or that refer to ones it dropped) are left out. */
export function figureOf(raw: unknown): Figure {
  const f = emptyFigure();
  if (!raw || typeof raw !== "object") return f;
  const r = raw as Record<string, unknown>;
  const view = r.view as Record<string, unknown> | undefined;
  if (view && isVec(view.center) && typeof view.scale === "number" && view.scale > 0) f.view = { center: view.center, scale: view.scale };
  const units = r.units as Record<string, unknown> | null | undefined;
  f.units = units === null ? null : units && strs(units.length) && units.length.length ? { length: units.length as string[] } : f.units;
  if (typeof r.height === "number" && r.height >= 80) f.height = Math.min(2000, r.height);
  const known = new Set<string>();
  for (const o of Array.isArray(r.objects) ? (r.objects as Record<string, unknown>[]) : []) {
    if (!o || !isStr(o.id) || !TYPES.includes(o.type as ObjType) || !o.def || typeof o.def !== "object") continue;
    const def = defOf(o.def as Record<string, unknown>);
    if (!def || !refsOf(def).every((x) => known.has(x))) continue;
    known.add(o.id);
    f.objects.push({
      id: o.id,
      type: o.type as ObjType,
      def,
      ...(isStr(o.label) && o.label ? { label: o.label } : {}),
      ...(strs(o.sides) ? { sides: o.sides as string[] } : {}),
      ...(o.hidden === true ? { hidden: true } : {}),
      ...(isVec(o.labelAt) && (o.labelAt[0] || o.labelAt[1]) ? { labelAt: o.labelAt } : {}),
      ...(isStr(o.note) && o.note.trim() ? { note: o.note.trim().slice(0, 40) } : {}),
      ...(o.showSize === true ? { showSize: true } : {}),
    });
  }
  for (const m of Array.isArray(r.markup) ? (r.markup as Record<string, unknown>[]) : []) {
    if (!m || !isStr(m.id) || !MARKS.includes(m.type as MarkType)) continue;
    const targets = strs(m.targets) ? (m.targets as string[]) : isStr(m.target) ? [m.target] : [];
    if (!targets.length || !targets.every((t) => known.has(t))) continue;
    f.markup.push({ id: m.id, type: m.type as MarkType, targets, count: Math.max(1, Math.min(4, Number(m.count) || 1)) });
  }
  for (const m of Array.isArray(r.measures) ? (r.measures as Record<string, unknown>[]) : []) {
    if (m && isStr(m.id) && isStr(m.of) && isStr(m.name) && known.has(m.of)) f.measures.push({ id: m.id, of: m.of, name: m.name });
  }
  for (const c of Array.isArray(r.constraints) ? (r.constraints as Record<string, unknown>[]) : []) {
    const type = c?.type as ConstraintType;
    if (!c || !isStr(c.id) || !(type in CONSTRAINT_ARITY) || !strs(c.of, CONSTRAINT_ARITY[type]) || !(c.of as string[]).every((x) => known.has(x))) continue;
    const dim = DIMENSIONS.includes(type);
    if (dim && !(typeof c.value === "number" && Number.isFinite(c.value) && c.value > 0)) continue;
    f.constraints.push({ id: c.id, type, of: c.of as string[], ...(dim ? { value: c.value as number } : {}) });
  }
  return f;
}

const cache = new Map<string, Figure>();
/** The figure in a geometry box's text (JSON), parsed once per text. */
export function parseFigure(text: string): Figure {
  const hit = cache.get(text);
  if (hit) return hit;
  let f: Figure;
  try {
    f = figureOf(JSON.parse(text));
  } catch {
    f = emptyFigure();
  }
  if (cache.size > 200) cache.clear();
  cache.set(text, f);
  return f;
}

export const figureText = (f: Figure): string => JSON.stringify(f);

/** The objects a definition refers to. */
export function refsOf(d: Def): string[] {
  if ("free" in d) return [];
  if ("on" in d) return [d.on];
  if ("midpoint" in d) return d.midpoint;
  if ("intersect" in d) return d.intersect;
  if ("from" in d) return [d.from, d.through];
  if ("parallelTo" in d) return [d.parallelTo, d.through];
  if ("perpendicularTo" in d) return [d.perpendicularTo, d.through];
  if ("through" in d && Array.isArray(d.through)) return d.through;
  if ("perpBisector" in d) return d.perpBisector;
  if ("center" in d) return [d.center, d.through];
  if ("through3" in d) return d.through3;
  if ("vertices" in d) return d.vertices;
  if ("vertex" in d) return [d.arms[0], d.vertex, d.arms[1]];
  return [];
}

/** `id` and everything built on it, in list order. */
export function dependents(f: Figure, id: string): Set<string> {
  const out = new Set([id]);
  for (const o of f.objects) {
    if (refsOf(o.def).some((r) => out.has(r)) || o.sides?.some((s) => out.has(s))) out.add(o.id);
  }
  return out;
}

/** The figure without `id` and what depends on it, its marks and measures. */
export function removeObject(f: Figure, id: string): Figure {
  const gone = dependents(f, id);
  // A polygon side going takes the polygon with it; the polygon going leaves its sides.
  return {
    ...f,
    objects: f.objects.filter((o) => !gone.has(o.id)),
    markup: f.markup.filter((m) => m.targets.every((t) => !gone.has(t))),
    measures: f.measures.filter((m) => !gone.has(m.of)),
    constraints: f.constraints.filter((c) => c.of.every((x) => !gone.has(x))),
  };
}

// ---------------------------------------------------------------- vectors

const add = (a: Vec, b: Vec): Vec => [a[0] + b[0], a[1] + b[1]];
const sub = (a: Vec, b: Vec): Vec => [a[0] - b[0], a[1] - b[1]];
const mul = (a: Vec, k: number): Vec => [a[0] * k, a[1] * k];
const dot = (a: Vec, b: Vec) => a[0] * b[0] + a[1] * b[1];
const cross = (a: Vec, b: Vec) => a[0] * b[1] - a[1] * b[0];
const len = (a: Vec) => Math.hypot(a[0], a[1]);
const perp = (a: Vec): Vec => [-a[1], a[0]];
export const dist = (a: Vec, b: Vec) => len(sub(a, b));

// ---------------------------------------------------------------- evaluation (SPEC-011 §2.2)

export type Val =
  | { k: "pt"; p: Vec }
  | { k: "seg" | "ray" | "line"; a: Vec; b: Vec }
  | { k: "circle"; c: Vec; r: number }
  | { k: "poly"; pts: Vec[] }
  | { k: "angle"; v: Vec; a: Vec; c: Vec };

export interface Evaluated {
  vals: Map<string, Val>;
  /** Intersection branches picked for continuity (stored back into the figure while dragging). */
  branches: Map<string, 0 | 1>;
  /** Objects that are undefined in this position (`W-GEO-UNDEFINED`). */
  undefined: Set<string>;
  /** 10⁻⁹ × the extent of the figure: the tolerance of the predicates. */
  eps: number;
}

type Linear = Extract<Val, { k: "seg" | "ray" | "line" }>;
const isLinear = (v: Val | undefined): v is Linear => !!v && (v.k === "seg" || v.k === "ray" || v.k === "line");

/** Is parameter `t` on the linear object (segment 0‥1, ray ≥ 0)? */
const inRange = (v: Linear, t: number, tol = 1e-9) => (v.k === "seg" ? t >= -tol && t <= 1 + tol : v.k === "ray" ? t >= -tol : true);

/** The intersection points of two objects, in a fixed order (branch 0, 1). */
function intersections(a: Val, b: Val, eps: number): (Vec | null)[] {
  if (isLinear(a) && isLinear(b)) {
    const d1 = sub(a.b, a.a);
    const d2 = sub(b.b, b.a);
    const den = cross(d1, d2);
    if (Math.abs(den) <= 1e-12 * len(d1) * len(d2) || len(d1) < eps || len(d2) < eps) return [];
    const w = sub(b.a, a.a);
    const t = cross(w, d2) / den;
    const s = cross(w, d1) / den;
    return [inRange(a, t) && inRange(b, s) ? add(a.a, mul(d1, t)) : null];
  }
  if (isLinear(b) && a.k === "circle") return intersections(b, a, eps);
  if (isLinear(a) && b.k === "circle") {
    const d = sub(a.b, a.a);
    const f = sub(a.a, b.c);
    const A = dot(d, d);
    const B = 2 * dot(f, d);
    const C = dot(f, f) - b.r * b.r;
    const disc = B * B - 4 * A * C;
    if (A < eps * eps || disc < -1e-12 * B * B) return [];
    const q = Math.sqrt(Math.max(0, disc));
    return [(-B - q) / (2 * A), (-B + q) / (2 * A)].map((t) => (inRange(a, t) ? add(a.a, mul(d, t)) : null));
  }
  if (a.k === "circle" && b.k === "circle") {
    const dv = sub(b.c, a.c);
    const d = len(dv);
    if (d < eps || d > a.r + b.r + eps || d < Math.abs(a.r - b.r) - eps) return [];
    const x = (a.r * a.r - b.r * b.r + d * d) / (2 * d);
    const h = Math.sqrt(Math.max(0, a.r * a.r - x * x));
    const base = add(a.c, mul(dv, x / d));
    const n = mul(perp(dv), h / d);
    return [add(base, n), sub(base, n)];
  }
  return [];
}

function circumcenter(a: Vec, b: Vec, c: Vec): Vec | null {
  const d = 2 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
  if (Math.abs(d) < 1e-12) return null;
  const s = (p: Vec) => p[0] * p[0] + p[1] * p[1];
  return [
    (s(a) * (b[1] - c[1]) + s(b) * (c[1] - a[1]) + s(c) * (a[1] - b[1])) / d,
    (s(a) * (c[0] - b[0]) + s(b) * (a[0] - c[0]) + s(c) * (b[0] - a[0])) / d,
  ];
}

/** The point at parameter `t` of an object a glider is on. */
export function along(v: Val, t: number): Vec | null {
  if (isLinear(v)) return add(v.a, mul(sub(v.b, v.a), t));
  if (v.k === "circle") return [v.c[0] + v.r * Math.cos(t), v.c[1] + v.r * Math.sin(t)];
  return null;
}

/** The parameter of the point of `v` nearest `p` (for dragging a glider). */
export function paramOf(v: Val, p: Vec): number | null {
  if (isLinear(v)) {
    const d = sub(v.b, v.a);
    const l2 = dot(d, d);
    if (l2 === 0) return null;
    const t = dot(sub(p, v.a), d) / l2;
    return v.k === "seg" ? Math.min(1, Math.max(0, t)) : v.k === "ray" ? Math.max(0, t) : t;
  }
  if (v.k === "circle") return Math.atan2(p[1] - v.c[1], p[0] - v.c[0]);
  return null;
}

/**
 * Evaluates the constructions in order. `prev` holds the positions of the last evaluation: a
 * two-solution intersection takes the solution nearest its previous position (continuity while
 * dragging, SPEC-011 §2.2); without it the stored branch decides.
 */
export function evaluate(f: Figure, prev?: Map<string, Val>): Evaluated {
  const vals = new Map<string, Val>();
  const branches = new Map<string, 0 | 1>();
  const undef = new Set<string>();
  let extent = 1;
  for (const o of f.objects) if ("free" in o.def) extent = Math.max(extent, Math.abs(o.def.free[0]), Math.abs(o.def.free[1]));
  const eps = 1e-9 * extent;
  const pt = (id: string) => {
    const v = vals.get(id);
    return v?.k === "pt" ? v.p : null;
  };
  for (const o of f.objects) {
    const d = o.def;
    let v: Val | null = null;
    if ("free" in d) v = { k: "pt", p: d.free };
    else if ("on" in d) {
      const host = vals.get(d.on);
      const p = host ? along(host, d.t) : null;
      v = p ? { k: "pt", p } : null;
    } else if ("midpoint" in d) {
      const [p, q] = [pt(d.midpoint[0]), pt(d.midpoint[1])];
      v = p && q ? { k: "pt", p: mul(add(p, q), 0.5) } : null;
    } else if ("intersect" in d) {
      const [a, b] = [vals.get(d.intersect[0]), vals.get(d.intersect[1])];
      const xs = a && b ? intersections(a, b, eps) : [];
      let branch: 0 | 1 = xs.length > 1 ? d.branch : 0;
      const before = prev?.get(o.id);
      if (before?.k === "pt" && xs.length > 1 && xs[0] && xs[1]) branch = dist(xs[0], before.p) <= dist(xs[1], before.p) ? 0 : 1;
      const p = xs[branch] ?? null;
      if (xs.length > 1) branches.set(o.id, branch);
      v = p ? { k: "pt", p } : null;
    } else if (o.type === "circle" && "center" in d) {
      const [c, q] = [pt(d.center), pt(d.through)];
      v = c && q ? { k: "circle", c, r: dist(c, q) } : null;
    } else if ("through3" in d) {
      const [a, b, c] = d.through3.map(pt);
      const m = a && b && c ? circumcenter(a, b, c) : null;
      v = m && a ? { k: "circle", c: m, r: dist(m, a) } : null;
    } else if ("from" in d) {
      const [a, b] = [pt(d.from), pt(d.through)];
      v = a && b && dist(a, b) > eps ? { k: "ray", a, b } : null;
    } else if ("parallelTo" in d || "perpendicularTo" in d) {
      const host = vals.get("parallelTo" in d ? d.parallelTo : d.perpendicularTo);
      const p = pt(d.through);
      if (isLinear(host) && p && dist(host.a, host.b) > eps) {
        const dir = sub(host.b, host.a);
        v = { k: "line", a: p, b: add(p, "parallelTo" in d ? dir : perp(dir)) };
      }
    } else if ("perpBisector" in d) {
      const [p, q] = [pt(d.perpBisector[0]), pt(d.perpBisector[1])];
      if (p && q && dist(p, q) > eps) {
        const m = mul(add(p, q), 0.5);
        v = { k: "line", a: m, b: add(m, perp(sub(q, p))) };
      }
    } else if ("through" in d && Array.isArray(d.through)) {
      const [a, b] = [pt(d.through[0]), pt(d.through[1])];
      if (a && b && dist(a, b) > eps) v = { k: o.type === "segment" ? "seg" : o.type === "ray" ? "ray" : "line", a, b };
    } else if ("vertices" in d) {
      const pts = d.vertices.map(pt);
      v = pts.every(Boolean) ? { k: "poly", pts: pts as Vec[] } : null;
    } else if ("vertex" in d) {
      const [a, b, c] = [pt(d.arms[0]), pt(d.vertex), pt(d.arms[1])];
      v = a && b && c && dist(a, b) > eps && dist(c, b) > eps ? { k: "angle", v: b, a, c } : null;
    }
    if (v) vals.set(o.id, v);
    else undef.add(o.id);
  }
  return { vals, branches, undefined: undef, eps };
}

// ---------------------------------------------------------------- labels (SPEC-011 §2.3)

const SUB = "₀₁₂₃₄₅₆₇₈₉";
const subscript = (n: number) => String(n).replace(/\d/g, (c) => SUB[Number(c)]!);

export function labelsInUse(f: Figure): Set<string> {
  return new Set(f.objects.flatMap((o) => (o.label ? [o.label] : [])));
}

/** The next free point label: A, B, …, Z, then A₁, B₁, … */
export function nextPointLabel(f: Figure): string {
  const used = labelsInUse(f);
  for (let n = 0; ; n++) {
    for (let c = 65; c <= 90; c++) {
      const l = String.fromCharCode(c) + (n ? subscript(n) : "");
      if (!used.has(l)) return l;
    }
  }
}

export function nextLineLabel(f: Figure): string {
  const used = labelsInUse(f);
  for (let n = 0; ; n++) {
    for (const c of ["ℓ", "m", "n", "k"]) {
      const l = c + (n ? subscript(n) : "");
      if (!used.has(l)) return l;
    }
  }
}

/** The name an object is spoken and written by: `A`, `AB`, `ℓ`, `⊙O`, `△ABC`, `∠ABC`. */
export function nameOf(f: Figure, id: string): string {
  const o = f.objects.find((x) => x.id === id);
  if (!o) return "?";
  if (o.label) return o.label;
  const n = (x: string) => nameOf(f, x);
  const d = o.def;
  if (o.type === "point") return "?";
  if (o.type === "circle") return "center" in d ? `⊙${n(d.center)}` : "⊙";
  if ("vertices" in d) return (d.vertices.length === 3 ? "△" : "") + d.vertices.map(n).join("");
  if ("vertex" in d) return `∠${n(d.arms[0])}${n(d.vertex)}${n(d.arms[1])}`;
  if ("from" in d) return n(d.from) + n(d.through);
  if ("through" in d && Array.isArray(d.through)) return n(d.through[0]) + n(d.through[1]);
  if ("perpBisector" in d) return `perpendicular bisector of ${n(d.perpBisector[0])}${n(d.perpBisector[1])}`;
  return "line";
}

/** The objects whose label is `label` (labels are unique, so at most one). */
export const byLabel = (f: Figure, label: string) => f.objects.find((o) => o.label === label);

// ---------------------------------------------------------------- measures

/** Area of a polygon (shoelace). */
export function area(pts: Vec[]): number {
  let s = 0;
  pts.forEach((p, i) => (s += cross(p, pts[(i + 1) % pts.length]!)));
  return Math.abs(s) / 2;
}

/** The angle ∠a v c in degrees, 0‥180. */
export function angleDeg(v: Vec, a: Vec, c: Vec): number {
  const x = sub(a, v);
  const y = sub(c, v);
  return (Math.atan2(Math.abs(cross(x, y)), dot(x, y)) * 180) / Math.PI;
}

export type MeasureKind = "length" | "angle" | "radius" | "area";

/** What a measure of `id` measures and its default name: `AB`, `m∠ABC`, `r_O`, `area_ABC`. */
export function measureFor(f: Figure, id: string): { kind: MeasureKind; name: string } | null {
  const o = f.objects.find((x) => x.id === id);
  if (!o) return null;
  const clean = (s: string) => s.replace(/[^\p{L}\p{N}₀-₉′]/gu, "");
  if (o.type === "segment") return { kind: "length", name: clean(nameOf(f, id)) };
  if (o.type === "angle") return { kind: "angle", name: `m${nameOf(f, id)}` };
  if (o.type === "circle") return { kind: "radius", name: `r_${clean(nameOf(f, id)) || "c"}` };
  if (o.type === "polygon") return { kind: "area", name: `area_${clean(nameOf(f, id))}` };
  return null;
}

/** The value of a measure in diagram units (degrees for angles), or null when undefined. */
export function measureValue(ev: Evaluated, m: Measure): number | null {
  const v = ev.vals.get(m.of);
  if (!v) return null;
  if (v.k === "seg") return dist(v.a, v.b);
  if (v.k === "angle") return angleDeg(v.v, v.a, v.c);
  if (v.k === "circle") return v.r;
  if (v.k === "poly") return area(v.pts);
  return null;
}

/** 12 significant digits, plain notation where it fits. */
const num = (x: number) => {
  const s = x.toPrecision(12);
  return String(Number(s));
};

/** The value a measure gives the calculator, as engine text: `5.25[cm]`, `37.5°`, or null. */
export function measureText(f: Figure, ev: Evaluated, m: Measure): string | null {
  const kind = measureFor(f, m.of)?.kind;
  const x = measureValue(ev, m);
  if (x === null || !kind) return null;
  const unit = f.units?.length[0];
  if (kind === "angle") return `${num(x)}°`;
  if (!unit) return num(x);
  return `${num(x)}[${kind === "area" ? `${unit}²` : unit}]`;
}

/** The calculator lines the figure's measures define (SPEC-011 §2.2): `AB = 5.25[cm]`, `m∠ABC = 37.5°`. */
export function measureLines(f: Figure, ev = evaluate(f)): string[] {
  return f.measures.flatMap((m) => {
    const t = measureText(f, ev, m);
    return t === null ? [] : [`${m.name} = ${t}`];
  });
}

// ---------------------------------------------------------------- view

export interface View {
  w: number;
  h: number;
  /** px per diagram unit. */
  k: number;
  center: Vec;
}

export const viewOf = (f: Figure, w: number): View => ({ w, h: f.height, k: f.view.scale / LU_PER_PX, center: f.view.center });
export const toScreen = (v: View, p: Vec): Vec => [v.w / 2 + (p[0] - v.center[0]) * v.k, v.h / 2 - (p[1] - v.center[1]) * v.k];
export const toDiagram = (v: View, s: Vec): Vec => [v.center[0] + (s[0] - v.w / 2) / v.k, v.center[1] - (s[1] - v.h / 2) / v.k];

// ---------------------------------------------------------------- drawing

/**
 * The drawing, in px of the box (y down). The app draws it, and the file keeps it (`drawing`) so
 * exporters that don't run constructions can draw the same scene (SPEC-011 §9).
 */
/** `kind`: what draws it besides the figure's own parts: a constraint's mark or a dimension
 *  (their `ref` is the constraint's id). */
export type ShapeKind = "constraint" | "dim" | "note";
export type Shape =
  | { t: "seg"; a: Vec; b: Vec; ref?: string; thin?: boolean; kind?: ShapeKind }
  | { t: "path"; pts: Vec[]; closed: boolean; fill?: boolean; ref?: string; kind?: ShapeKind }
  | { t: "circle"; c: Vec; r: number; ref?: string }
  | { t: "dot"; p: Vec; ref?: string; free?: boolean }
  | { t: "label"; p: Vec; text: string; ref?: string; kind?: ShapeKind };

/** The part of a line (or ray) inside the rectangle, as a segment. */
function clip(a: Vec, b: Vec, kind: "line" | "ray", w: number, h: number): [Vec, Vec] | null {
  const d = sub(b, a);
  let lo = kind === "ray" ? 0 : -Infinity;
  let hi = Infinity;
  const edges: [number, number, number][] = [
    [d[0], a[0], 0],
    [-d[0], -a[0], -w],
    [d[1], a[1], 0],
    [-d[1], -a[1], -h],
  ];
  // a + t d inside: for each edge p·t + q ≥ r.
  for (const [p, q, r] of edges) {
    if (Math.abs(p) < 1e-12) {
      if (q < r) return null;
    } else {
      const t = (r - q) / p;
      if (p > 0) lo = Math.max(lo, t);
      else hi = Math.min(hi, t);
    }
  }
  if (lo > hi || !Number.isFinite(lo) || !Number.isFinite(hi)) return null;
  return [add(a, mul(d, lo)), add(a, mul(d, hi))];
}

/** An arc around `c` from direction `u` turning to direction `v` (the smaller way), as points. */
function arcPts(c: Vec, u: Vec, v: Vec, r: number): Vec[] {
  const a0 = Math.atan2(u[1], u[0]);
  let da = Math.atan2(v[1], v[0]) - a0;
  while (da > Math.PI) da -= 2 * Math.PI;
  while (da < -Math.PI) da += 2 * Math.PI;
  const n = Math.max(4, Math.ceil(Math.abs(da) / 0.2));
  return Array.from({ length: n + 1 }, (_, i) => add(c, [r * Math.cos(a0 + (da * i) / n), r * Math.sin(a0 + (da * i) / n)]));
}

const unit = (a: Vec): Vec => {
  const l = len(a);
  return l ? mul(a, 1 / l) : [1, 0];
};

export function draw(f: Figure, ev: Evaluated, w: number): Shape[] {
  const view = viewOf(f, w);
  const S = (p: Vec) => toScreen(view, p);
  const out: Shape[] = [];
  const marks = new Map<string, Markup[]>();
  for (const m of f.markup) for (const t of m.targets) marks.set(t, [...(marks.get(t) ?? []), m]);
  const shown = f.objects.filter((o) => !o.hidden && ev.vals.has(o.id));
  // Fills first, then curves, then points and labels on top.
  for (const o of shown) {
    const v = ev.vals.get(o.id)!;
    if (v.k === "poly") out.push({ t: "path", pts: v.pts.map(S), closed: true, fill: true, ref: o.id });
  }
  for (const o of shown) {
    const v = ev.vals.get(o.id)!;
    if (v.k === "circle") out.push({ t: "circle", c: S(v.c), r: v.r * view.k, ref: o.id });
    if (v.k === "seg") out.push({ t: "seg", a: S(v.a), b: S(v.b), ref: o.id });
    if (v.k === "line" || v.k === "ray") {
      const c = clip(S(v.a), S(v.b), v.k, w, view.h);
      if (c) out.push({ t: "seg", a: c[0], b: c[1], ref: o.id });
      if (c && v.k === "line" && o.label) {
        const at = add(c[1], mul(unit(sub(c[0], c[1])), 14));
        out.push({ t: "label", p: add(at, [4, -6]), text: o.label, ref: o.id });
      }
    }
    if (v.k === "angle") {
      const [vs, as, cs] = [S(v.v), S(v.a), S(v.c)];
      const u = unit(sub(as, vs));
      const z = unit(sub(cs, vs));
      const ms = marks.get(o.id) ?? [];
      if (ms.some((m) => m.type === "right")) {
        const r = 10;
        out.push({ t: "path", pts: [add(vs, mul(u, r)), add(add(vs, mul(u, r)), mul(z, r)), add(vs, mul(z, r))], closed: false, ref: o.id });
      } else {
        const n = ms.find((m) => m.type === "arcs")?.count ?? 1;
        for (let i = 0; i < n; i++) out.push({ t: "path", pts: arcPts(vs, u, z, 16 + 4 * i), closed: false, ref: o.id });
      }
    }
  }
  // Ticks and parallel arrows on segments and lines.
  for (const o of shown) {
    const v = ev.vals.get(o.id)!;
    if (!isLinear(v)) continue;
    for (const m of marks.get(o.id) ?? []) {
      const [a, b] = [S(v.a), S(v.b)];
      const c = v.k === "seg" ? mul(add(a, b), 0.5) : clip(a, b, v.k, w, view.h)?.reduce((x, y) => mul(add(x, y), 0.5)) ?? a;
      const d = unit(sub(b, a));
      const n = perp(d);
      if (m.type === "ticks") {
        for (let i = 0; i < m.count; i++) {
          const at = add(c, mul(d, (i - (m.count - 1) / 2) * 4));
          out.push({ t: "seg", a: add(at, mul(n, 5)), b: sub(at, mul(n, 5)), ref: o.id, thin: true });
        }
      }
      if (m.type === "parallel") {
        for (let i = 0; i < m.count; i++) {
          const tip = add(c, mul(d, 6 + (i - (m.count - 1) / 2) * 5));
          out.push({ t: "path", pts: [add(sub(tip, mul(d, 5)), mul(n, 4)), tip, sub(sub(tip, mul(d, 5)), mul(n, 4))], closed: false, ref: o.id });
        }
      }
    }
  }
  out.push(...constraintShapes(f, ev, S));
  out.push(...noteShapes(f, ev, S, shown));
  for (const o of shown) {
    const v = ev.vals.get(o.id)!;
    if (v.k === "circle" && o.label) out.push({ t: "label", p: add(S([v.c[0] + v.r * 0.72, v.c[1] + v.r * 0.72]), [4, -4]), text: o.label, ref: o.id });
    if (v.k !== "pt") continue;
    const p = S(v.p);
    out.push({ t: "dot", p, ref: o.id, ...("free" in o.def || "on" in o.def ? { free: true } : {}) });
    if (o.label) out.push({ t: "label", p: add(p, [6, -7]), text: o.label, ref: o.id });
  }
  // Labels moved by hand.
  const moved = new Map(shown.filter((o) => o.labelAt).map((o) => [o.id, o.labelAt!]));
  return moved.size ? out.map((s) => (s.t === "label" && s.ref && (!s.kind || s.kind === "note") && moved.has(s.ref) ? { ...s, p: add(s.p, moved.get(s.ref)!) } : s)) : out;
}

/** A part's size as written on the figure: `3 cm`, `60°`, `r = 2 cm`, `6 cm²` (3 digits). */
export function sizeText(f: Figure, ev: Evaluated, id: string): string | null {
  const kind = measureFor(f, id)?.kind;
  const x = measureValue(ev, { id: "", of: id, name: "" });
  if (x === null || !kind) return null;
  const n = String(Number(x.toPrecision(3)));
  if (kind === "angle") return `${n}°`;
  const unit = f.units?.length[0];
  const u = unit ? ` ${unit}${kind === "area" ? "²" : ""}` : "";
  return `${kind === "radius" ? "r = " : ""}${n}${u}`;
}

/** What is written at a part: its note (a bare number on an angle gets °), its size, or both. */
export function noteText(f: Figure, ev: Evaluated, o: GeoObject): string | null {
  const note = o.note && o.type === "angle" && /^\d+(\.\d+)?$/.test(o.note) ? `${o.note}°` : o.note;
  const size = o.showSize ? sizeText(f, ev, o.id) : null;
  return note && size ? `${note} = ${size}` : (note ?? size);
}

/** Notes and sizes written at segments (beside the middle, outside the figure), angles (inside
 *  the arc), circles (above) and polygons (in the middle). */
function noteShapes(f: Figure, ev: Evaluated, S: (p: Vec) => Vec, shown: GeoObject[]): Shape[] {
  const out: Shape[] = [];
  const pts = [...ev.vals.values()].flatMap((v) => (v.k === "pt" ? [S(v.p)] : []));
  const centre = pts.length ? mul(pts.reduce(add, [0, 0] as Vec), 1 / pts.length) : ([0, 0] as Vec);
  const centred = (p: Vec, text: string): Vec => add(p, [-text.length * 3.4, 5]);
  for (const o of shown) {
    if (!o.note && !o.showSize) continue;
    const text = noteText(f, ev, o);
    const v = ev.vals.get(o.id);
    if (!text || !v) continue;
    let at: Vec | null = null;
    if (v.k === "seg") {
      const [a, b] = [S(v.a), S(v.b)];
      const mid = mul(add(a, b), 0.5);
      const n0 = perp(unit(sub(b, a)));
      const n = dot(sub(centre, mid), n0) > 0 ? mul(n0, -1) : n0;
      const dimmed = f.constraints.some((c) => c.type === "length" && c.of[0] === o.id);
      at = add(mid, mul(n, dimmed ? -14 : 14));
    } else if (v.k === "angle") {
      const vs = S(v.v);
      const bis = unit(add(unit(sub(S(v.a), vs)), unit(sub(S(v.c), vs))));
      const dimmed = f.constraints.some((c) => c.type === "angle" && c.of[0] === o.id);
      at = add(vs, mul(bis, dimmed ? 54 : 34));
    } else if (v.k === "circle") {
      at = add(S([v.c[0], v.c[1] + v.r]), [0, -10]);
    } else if (v.k === "poly") {
      const ps = v.pts.map(S);
      at = mul(ps.reduce(add, [0, 0] as Vec), 1 / ps.length);
    }
    if (at) out.push({ t: "label", p: centred(at, text), text, ref: o.id, kind: "note" });
  }
  return out;
}

/** A dimension's value as shown on the figure: `3 cm`, `60°`. */
export function dimensionText(f: Figure, c: Constraint): string {
  const x = String(Number((c.value ?? 0).toPrecision(4)));
  if (c.type === "angle") return `${x}°`;
  const unit = f.units?.length[0];
  return `${c.type === "radius" ? "r = " : ""}${x}${unit ? ` ${unit}` : ""}`;
}

/** The marks of the constraints (H, V, ∥, ⊥, =, a pin under a fixed point) and the dimensions
 *  (a dimension line with its value; an angle's value inside its arc). */
function constraintShapes(f: Figure, ev: Evaluated, S: (p: Vec) => Vec): Shape[] {
  const out: Shape[] = [];
  const middle = (v: Val | undefined): [Vec, Vec] | null => {
    if (!v || !isLinear(v)) return null;
    const [a, b] = [S(v.a), S(v.b)];
    return [mul(add(a, b), 0.5), unit(sub(b, a))];
  };
  // Pairs (∥, ⊥, =) are numbered when there is more than one of a kind, so their marks match up.
  const count = new Map<string, number>();
  const seen = new Map<string, number>();
  for (const c of f.constraints) count.set(c.type, (count.get(c.type) ?? 0) + 1);
  for (const c of f.constraints) {
    const n = (seen.get(c.type) ?? 0) + 1;
    seen.set(c.type, n);
    const vals = c.of.map((id) => ev.vals.get(id));
    const glyph = { horizontal: "H", vertical: "V", parallel: "∥", perpendicular: "⊥", equal: "=" }[c.type as string];
    if (glyph) {
      const tag = glyph + ((count.get(c.type) ?? 0) > 1 && c.of.length > 1 ? String(n) : "");
      for (const v of c.of.length > 1 ? vals : vals.slice(0, 1)) {
        const m = middle(v);
        if (m) out.push({ t: "label", p: add(add(m[0], mul(perp(m[1]), -12)), [-4, 4]), text: tag, ref: c.id, kind: "constraint" });
      }
      continue;
    }
    if (c.type === "fixed") {
      const v = vals[0];
      if (v?.k === "pt") {
        const p = S(v.p);
        out.push({ t: "path", pts: [p, add(p, [-6, 10]), add(p, [6, 10])], closed: true, ref: c.id, kind: "constraint" });
      }
      continue;
    }
    // Dimensions.
    let ends: [Vec, Vec] | null = null;
    if (c.type === "length" && vals[0]?.k === "seg") ends = [S(vals[0].a), S(vals[0].b)];
    if (c.type === "distance" && vals[0]?.k === "pt" && vals[1]?.k === "pt") ends = [S(vals[0].p), S(vals[1].p)];
    if (ends) {
      const d = unit(sub(ends[1], ends[0]));
      const n0 = perp(d);
      // On the side away from the figure's middle.
      const mid = mul(add(ends[0], ends[1]), 0.5);
      const pts = [...ev.vals.values()].flatMap((v) => (v.k === "pt" ? [S(v.p)] : []));
      const centre = pts.length ? mul(pts.reduce(add, [0, 0] as Vec), 1 / pts.length) : mid;
      const n = dot(sub(centre, mid), n0) > 0 ? mul(n0, -1) : n0;
      const [a, b] = [add(ends[0], mul(n, 16)), add(ends[1], mul(n, 16))];
      out.push({ t: "seg", a: add(ends[0], mul(n, 4)), b: add(a, mul(n, 4)), thin: true, ref: c.id, kind: "dim" });
      out.push({ t: "seg", a: add(ends[1], mul(n, 4)), b: add(b, mul(n, 4)), thin: true, ref: c.id, kind: "dim" });
      out.push({ t: "seg", a, b, thin: true, ref: c.id, kind: "dim" });
      for (const [p, s] of [[a, 1], [b, -1]] as [Vec, number][]) {
        out.push({ t: "path", pts: [add(add(p, mul(d, 6 * s)), mul(n, 3)), p, add(add(p, mul(d, 6 * s)), mul(n, -3))], closed: false, ref: c.id, kind: "dim" });
      }
      const text = dimensionText(f, c);
      out.push({ t: "label", p: add(add(mul(add(a, b), 0.5), mul(n, 10)), [-text.length * 3.2, 4]), text, ref: c.id, kind: "dim" });
      continue;
    }
    if (c.type === "radius" && vals[0]?.k === "circle") {
      const v = vals[0];
      const [cs, edge] = [S(v.c), S([v.c[0] + v.r * Math.SQRT1_2, v.c[1] + v.r * Math.SQRT1_2])];
      out.push({ t: "seg", a: cs, b: edge, thin: true, ref: c.id, kind: "dim" });
      out.push({ t: "label", p: add(mul(add(cs, edge), 0.5), [6, 12]), text: dimensionText(f, c), ref: c.id, kind: "dim" });
      continue;
    }
    if (c.type === "angle" && vals[0]?.k === "angle") {
      const v = vals[0];
      const vs = S(v.v);
      const bis = unit(add(unit(sub(S(v.a), vs)), unit(sub(S(v.c), vs))));
      const text = dimensionText(f, c);
      out.push({ t: "label", p: add(add(vs, mul(bis, 34)), [-text.length * 3.2, 4]), text, ref: c.id, kind: "dim" });
    }
  }
  return out;
}

// ---------------------------------------------------------------- hit testing (SPEC-011 §4.4)

function distToVal(v: Val, p: Vec): number {
  if (v.k === "pt") return dist(v.p, p);
  if (isLinear(v)) {
    const d = sub(v.b, v.a);
    const t = dot(sub(p, v.a), d) / dot(d, d);
    const tt = v.k === "seg" ? Math.min(1, Math.max(0, t)) : v.k === "ray" ? Math.max(0, t) : t;
    return dist(p, add(v.a, mul(d, tt)));
  }
  if (v.k === "circle") return Math.abs(dist(v.c, p) - v.r);
  return Infinity;
}

function insidePoly(pts: Vec[], p: Vec): boolean {
  let inside = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [a, b] = [pts[i]!, pts[j]!];
    if (a[1] > p[1] !== b[1] > p[1] && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0]) inside = !inside;
  }
  return inside;
}

/**
 * What lies under a pointer at `p` (diagram units), nearest first: points, then curves, then
 * angles (near the vertex, between the arms), then polygons (inside). `tol` is in diagram units.
 */
export function hitTest(f: Figure, ev: Evaluated, p: Vec, tol: number): string[] {
  const near: [number, number, string][] = [];
  for (const o of f.objects) {
    const v = ev.vals.get(o.id);
    if (!v || o.hidden) continue;
    if (v.k === "angle") {
      const r = dist(v.v, p);
      if (r < tol * 6 && r > 1e-12 && angleDeg(v.v, v.a, p) + angleDeg(v.v, p, v.c) <= angleDeg(v.v, v.a, v.c) + 0.5) near.push([2, r, o.id]);
      continue;
    }
    if (v.k === "poly") {
      if (insidePoly(v.pts, p)) near.push([3, 0, o.id]);
      continue;
    }
    const d = distToVal(v, p);
    if (d <= tol) near.push([v.k === "pt" ? 0 : 1, d, o.id]);
  }
  return near.sort((a, b) => a[0] - b[0] || a[1] - b[1]).map((x) => x[2]);
}

/** The two curves crossing nearest `p` (for a point dropped on an intersection). */
export function crossingAt(f: Figure, ev: Evaluated, p: Vec, tol: number): { ids: [string, string]; branch: 0 | 1 } | null {
  const curves = f.objects.filter((o) => {
    const v = ev.vals.get(o.id);
    return v && !o.hidden && (isLinear(v) || v.k === "circle") && distToVal(v, p) <= tol;
  });
  let best: { ids: [string, string]; branch: 0 | 1; d: number } | null = null;
  for (let i = 0; i < curves.length; i++)
    for (let j = i + 1; j < curves.length; j++) {
      const xs = intersections(ev.vals.get(curves[i]!.id)!, ev.vals.get(curves[j]!.id)!, ev.eps);
      xs.forEach((x, b) => {
        if (x && dist(x, p) <= tol && (!best || dist(x, p) < best.d)) best = { ids: [curves[i]!.id, curves[j]!.id], branch: b as 0 | 1, d: dist(x, p) };
      });
    }
  return best ? { ids: (best as { ids: [string, string] }).ids, branch: (best as { branch: 0 | 1 }).branch } : null;
}

// ---------------------------------------------------------------- description (SPEC-011 §10)

/** A plain-language description of the figure, for screen readers and exported alt text. */
export function describe(f: Figure): string {
  const n = (id: string) => nameOf(f, id);
  const out: string[] = [];
  const sides = new Set(f.objects.flatMap((o) => o.sides ?? []));
  for (const o of f.objects) {
    if (o.hidden) continue;
    const d = o.def;
    if ("midpoint" in d) out.push(`${n(o.id)} is the midpoint of ${n(d.midpoint[0])}${n(d.midpoint[1])}.`);
    else if ("intersect" in d) out.push(`${n(o.id)} is where ${n(d.intersect[0])} and ${n(d.intersect[1])} cross.`);
    else if ("on" in d) out.push(`${n(o.id)} lies on ${n(d.on)}.`);
    else if ("vertices" in d) out.push(`${d.vertices.length === 3 ? "Triangle" : "Polygon"} ${d.vertices.map(n).join("")}.`);
    else if (o.type === "segment" && !sides.has(o.id)) out.push(`Segment ${n(o.id)}.`);
    else if ("parallelTo" in d) out.push(`Line ${n(o.id)} through ${n(d.through)} parallel to ${n(d.parallelTo)}.`);
    else if ("perpendicularTo" in d) out.push(`Line ${n(o.id)} through ${n(d.through)} perpendicular to ${n(d.perpendicularTo)}.`);
    else if ("perpBisector" in d) out.push(`The perpendicular bisector of ${n(d.perpBisector[0])}${n(d.perpBisector[1])}.`);
    else if (o.type === "line") out.push(`Line ${n(o.id)}.`);
    else if (o.type === "ray") out.push(`Ray ${n(o.id)}.`);
    else if (o.type === "circle") out.push("center" in d ? `Circle with center ${n(d.center)} through ${n(d.through)}.` : `Circle ${n(o.id)}.`);
    else if (o.type === "angle") out.push(`Angle ${n(o.id)}.`);
  }
  const byCount = (type: MarkType, word: string) => {
    for (const c of [1, 2, 3, 4]) {
      const ts = f.markup.filter((m) => m.type === type && m.count === c).flatMap((m) => m.targets);
      if (ts.length > 1) out.push(`${ts.map(n).join(", ")} are marked ${word}.`);
    }
  };
  byCount("ticks", "congruent");
  byCount("arcs", "congruent");
  byCount("parallel", "parallel");
  for (const m of f.markup.filter((x) => x.type === "right")) out.push(`${n(m.targets[0]!)} is marked as a right angle.`);
  if (!out.length) out.push("An empty figure.");
  return out.join(" ");
}

// ---------------------------------------------------------------- keyboard walking (SPEC-011 §10)

/** The parts a keyboard walks through, in the order they were built (hidden ones skipped). */
export function walkOrder(f: Figure): string[] {
  return f.objects.filter((o) => !o.hidden).map((o) => o.id);
}

/** One part of the figure in words, with its size: "point M, the midpoint of AB, at (2, 0)",
 *  "segment AB, 4 cm", "angle ∠ACB, 90°". */
export function speakPart(f: Figure, ev: Evaluated, id: string): string {
  const o = f.objects.find((x) => x.id === id);
  const base = speakBase(f, ev, id);
  return o?.note ? `${base}, marked ${o.note}` : base;
}

function speakBase(f: Figure, ev: Evaluated, id: string): string {
  const o = f.objects.find((x) => x.id === id);
  if (!o) return "";
  const n = (x: string) => nameOf(f, x);
  const name = nameOf(f, id);
  const short = (x: number) => String(Number(x.toPrecision(4)));
  const unit = f.units?.length[0];
  const len = (x: number, squared = false) => `${short(x)}${unit ? ` ${unit}${squared ? "²" : ""}` : ""}`;
  const v = ev.vals.get(id);
  if (!v) return `${o.type} ${name}, undefined here`;
  const x = measureValue(ev, { id: "", of: id, name: "" });
  const d = o.def;
  if (o.type === "point") {
    const how =
      "midpoint" in d
        ? `, the midpoint of ${n(d.midpoint[0])}${n(d.midpoint[1])}`
        : "intersect" in d
          ? `, where ${n(d.intersect[0])} and ${n(d.intersect[1])} cross`
          : "on" in d
            ? `, on ${n(d.on)}`
            : "";
    return `point ${name}${how}${v.k === "pt" ? `, at (${short(v.p[0])}, ${short(v.p[1])})` : ""}`;
  }
  if (o.type === "segment" && x !== null) return `segment ${name}, ${len(x)}`;
  if (o.type === "angle" && x !== null) return `angle ${name}, ${short(x)}°`;
  if (o.type === "circle" && x !== null) return `circle ${name}, radius ${len(x)}`;
  if (o.type === "polygon" && x !== null) return `${"vertices" in d && d.vertices.length === 3 ? "triangle" : "polygon"} ${name}, area ${len(x, true)}`;
  return `${o.type} ${name}`;
}
