// Constraints (SPEC-011 §2.4): horizontal, vertical, parallel, perpendicular, equal, fixed, and
// dimensions (a length, a distance, a radius, an angle) that hold while points move.
//
// The unknowns are the free points' coordinates and the gliders' parameters. A damped
// least-squares solver (Levenberg–Marquardt, with a numeric Jacobian: figures are small) moves
// them. It runs in two phases:
//   1. soft: a dragged point is pulled toward the pointer, the constraints much harder, and every
//      unknown gently toward where it was (so nothing moves that needn't);
//   2. exact: the constraints alone, starting from there, so they hold to 1e-9.
// The figure's constructions (midpoints, crossings…) follow by evaluation, as always.
import { angleDeg, dist, evaluate, type Constraint, type Figure, type Val, type Vec } from "./figure.ts";

interface Unknown {
  id: string;
  k: 0 | 1 | "t";
}

/** The numbers the solver may change: free points' x and y, gliders' t (fixed points stay). */
function unknownsOf(f: Figure): Unknown[] {
  const fixed = new Set(f.constraints.filter((c) => c.type === "fixed").map((c) => c.of[0]!));
  const out: Unknown[] = [];
  for (const o of f.objects) {
    if (fixed.has(o.id)) continue;
    if ("free" in o.def) out.push({ id: o.id, k: 0 }, { id: o.id, k: 1 });
    else if ("on" in o.def) out.push({ id: o.id, k: "t" });
  }
  return out;
}

function read(f: Figure, u: Unknown[]): number[] {
  return u.map((x) => {
    const d = f.objects.find((o) => o.id === x.id)!.def;
    return x.k === "t" ? (d as { t: number }).t : (d as { free: Vec }).free[x.k];
  });
}

function write(f: Figure, u: Unknown[], x: number[]): Figure {
  const at = new Map<string, number[]>();
  u.forEach((v, i) => at.set(v.id, [...(at.get(v.id) ?? []), i]));
  return {
    ...f,
    objects: f.objects.map((o) => {
      const idx = at.get(o.id);
      if (!idx) return o;
      if ("free" in o.def) return { ...o, def: { free: [x[idx[0]!]!, x[idx[1]!]!] as Vec } };
      if ("on" in o.def) return { ...o, def: { on: o.def.on, t: x[idx[0]!]! } };
      return o;
    }),
  };
}

const direction = (v: Val | undefined): Vec | null =>
  v && (v.k === "seg" || v.k === "ray" || v.k === "line") ? [v.b[0] - v.a[0], v.b[1] - v.a[1]] : null;
const norm = (d: Vec) => Math.hypot(d[0], d[1]);

/** How far a constraint is from holding (0 when it holds), or null when its parts are undefined.
 *  Directions are compared by sines and cosines, sizes in diagram units, angles in radians. */
export function residual(c: Constraint, vals: Map<string, Val>): number | null {
  const [a, b] = [vals.get(c.of[0]!), c.of[1] ? vals.get(c.of[1]) : undefined];
  switch (c.type) {
    case "fixed":
      return 0;
    case "horizontal":
    case "vertical": {
      const d = direction(a);
      if (!d || norm(d) === 0) return null;
      return (c.type === "horizontal" ? d[1] : d[0]) / norm(d);
    }
    case "parallel":
    case "perpendicular": {
      const [d, e] = [direction(a), direction(b)];
      if (!d || !e || norm(d) === 0 || norm(e) === 0) return null;
      const n = norm(d) * norm(e);
      return c.type === "parallel" ? (d[0] * e[1] - d[1] * e[0]) / n : (d[0] * e[0] + d[1] * e[1]) / n;
    }
    case "equal":
      return a?.k === "seg" && b?.k === "seg" ? dist(a.a, a.b) - dist(b.a, b.b) : null;
    case "length":
      return a?.k === "seg" ? dist(a.a, a.b) - c.value! : null;
    case "distance":
      return a?.k === "pt" && b?.k === "pt" ? dist(a.p, b.p) - c.value! : null;
    case "radius":
      return a?.k === "circle" ? a.r - c.value! : null;
    case "angle":
      return a?.k === "angle" ? ((angleDeg(a.v, a.a, a.c) - c.value!) * Math.PI) / 180 : null;
  }
}

/** A dimension's size as the figure is now (diagram units, or degrees), or null when undefined. */
export function dimensionValue(c: Constraint, vals: Map<string, Val>): number | null {
  const r = residual({ ...c, value: 0 }, vals);
  return r === null ? null : c.type === "angle" ? (r * 180) / Math.PI : r;
}

/** Centimetres per unit, for typed sizes in another unit than the figure's. */
const CM: Record<string, number> = { mm: 0.1, cm: 1, dm: 10, m: 100, km: 1e5, in: 2.54, ft: 30.48, yd: 91.44, mi: 160934.4 };

/**
 * A typed size for a dimension, in the figure's units: `3`, `3 cm`, `25mm`, `2.5 in`, `60°`,
 * `60 deg`. A length in another unit is converted when both units are known. Null when it isn't
 * a positive size (or names a unit that can't be used here).
 */
export function parseDimension(text: string, type: Constraint["type"], figureUnit: string | undefined): number | null {
  const m = /^\s*(\d+(?:\.\d*)?|\.\d+)\s*(°|deg|degrees?|[a-z]+)?\s*$/i.exec(text);
  if (!m) return null;
  const x = Number(m[1]);
  const u = m[2]?.toLowerCase();
  if (!(x > 0)) return null;
  if (type === "angle") return !u || u === "°" || u.startsWith("deg") ? (x < 180 ? x : null) : null;
  if (!u || u === figureUnit) return x;
  if (u === "°" || u.startsWith("deg")) return null;
  const [from, to] = [CM[u], figureUnit ? CM[figureUnit] : undefined];
  return from && to ? (x * from) / to : null;
}

/** Solves A x = b (Gaussian elimination, partial pivoting); null when singular. */
function solveLinear(A: number[][], b: number[]): number[] | null {
  const n = b.length;
  const M = A.map((row, i) => [...row, b[i]!]);
  for (let col = 0; col < n; col++) {
    let piv = col;
    for (let r = col + 1; r < n; r++) if (Math.abs(M[r]![col]!) > Math.abs(M[piv]![col]!)) piv = r;
    if (Math.abs(M[piv]![col]!) < 1e-300) return null;
    [M[col], M[piv]] = [M[piv]!, M[col]!];
    for (let r = col + 1; r < n; r++) {
      const k = M[r]![col]! / M[col]![col]!;
      if (k) for (let c = col; c <= n; c++) M[r]![c]! -= k * M[col]![c]!;
    }
  }
  const x = new Array<number>(n).fill(0);
  for (let r = n - 1; r >= 0; r--) {
    let s = M[r]![n]!;
    for (let c = r + 1; c < n; c++) s -= M[r]![c]! * x[c]!;
    x[r] = s / M[r]![r]!;
  }
  return x.every(Number.isFinite) ? x : null;
}

const sumsq = (r: number[]) => r.reduce((s, v) => s + v * v, 0);

/** Levenberg–Marquardt on `resid` from `x0`. */
function minimize(resid: (x: number[]) => number[], x0: number[], iterations = 80): number[] {
  let x = x0.slice();
  let r = resid(x);
  let cost = sumsq(r);
  let lambda = 1e-3;
  const n = x.length;
  for (let it = 0; it < iterations && cost > 1e-24; it++) {
    // Numeric Jacobian, forward differences.
    const J: number[][] = r.map(() => new Array<number>(n).fill(0));
    for (let j = 0; j < n; j++) {
      const h = 1e-7 * Math.max(1, Math.abs(x[j]!));
      const xh = x.slice();
      xh[j]! += h;
      const rh = resid(xh);
      for (let i = 0; i < r.length; i++) J[i]![j] = (rh[i]! - r[i]!) / h;
    }
    const A: number[][] = [];
    const g: number[] = [];
    for (let a = 0; a < n; a++) {
      A.push(new Array<number>(n).fill(0));
      let s = 0;
      for (let i = 0; i < r.length; i++) s += J[i]![a]! * r[i]!;
      g.push(-s);
      for (let b = 0; b <= a; b++) {
        let t = 0;
        for (let i = 0; i < r.length; i++) t += J[i]![a]! * J[i]![b]!;
        A[a]![b] = t;
      }
    }
    for (let a = 0; a < n; a++) for (let b = a + 1; b < n; b++) A[a]![b] = A[b]![a]!;
    let improved = false;
    for (let tries = 0; tries < 10 && !improved; tries++) {
      const D = A.map((row, i) => row.map((v, j) => (i === j ? v * (1 + lambda) + 1e-12 : v)));
      const step = solveLinear(D, g);
      if (step) {
        const xn = x.map((v, i) => v + step[i]!);
        const rn = resid(xn);
        const cn = sumsq(rn);
        if (Number.isFinite(cn) && cn < cost) {
          const gain = cost - cn;
          x = xn;
          r = rn;
          cost = cn;
          lambda = Math.max(lambda / 3, 1e-12);
          improved = gain > 1e-30;
          continue;
        }
      }
      lambda *= 10;
    }
    if (!improved) break;
  }
  return x;
}

export interface Solved {
  figure: Figure;
  /** Every constraint holds. */
  ok: boolean;
  /** The constraints that don't (undefined parts, or too many constraints for the figure). */
  failing: string[];
}

/** The constraints that don't hold in `f`. */
export function failing(f: Figure, prev?: Map<string, Val>): string[] {
  const ev = evaluate(f, prev);
  return f.constraints.filter((c) => {
    const r = residual(c, ev.vals);
    return r === null || Math.abs(r) > 1e-7;
  }).map((c) => c.id);
}

/**
 * `f` with its free points moved so its constraints hold. With `drag`, that point is pulled to
 * `drag.to` as far as the constraints allow (a fixed point doesn't move at all).
 */
export function solve(f: Figure, opts: { drag?: { id: string; to: Vec }; prev?: Map<string, Val> } = {}): Solved {
  const { drag, prev } = opts;
  const u = unknownsOf(f);
  if (!u.length || (!f.constraints.length && !drag)) {
    const bad = failing(f, prev);
    return { figure: f, ok: !bad.length, failing: bad };
  }
  const x0 = read(f, u);
  const constraintResiduals = (g: Figure, w: number, out: number[]) => {
    const ev = evaluate(g, prev);
    for (const c of g.constraints) out.push(w * (residual(c, ev.vals) ?? 1));
    return ev;
  };
  // 1. Soft: follow the pointer as far as the constraints allow.
  const soft = (x: number[]) => {
    const g = write(f, u, x);
    const r: number[] = [];
    const ev = constraintResiduals(g, 100, r);
    if (drag) {
      const p = ev.vals.get(drag.id);
      if (p?.k === "pt") r.push(p.p[0] - drag.to[0], p.p[1] - drag.to[1]);
      else r.push(0, 0);
    }
    x.forEach((v, i) => r.push(0.05 * (v - x0[i]!)));
    return r;
  };
  const x1 = minimize(soft, x0);
  // 2. Exact: the constraints alone, moving as little as possible from there.
  const exact = (x: number[]) => {
    const r: number[] = [];
    constraintResiduals(write(f, u, x), 1, r);
    x.forEach((v, i) => r.push(1e-6 * (v - x1[i]!)));
    return r;
  };
  const x2 = f.constraints.length ? minimize(exact, x1) : x1;
  const figure = write(f, u, x2);
  const bad = failing(figure, prev);
  return { figure, ok: !bad.length, failing: bad };
}
