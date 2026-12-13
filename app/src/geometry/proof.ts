// Two-column proofs (SPEC-011 §5–§7): statements read against a figure, a theorem library, and
// validation that is honest: ✓ verified, ? not checkable, ✗ only when the problem is certain.

import { angleDeg, dist, evaluate, type Evaluated, type Figure, type Vec } from "./figure.ts";

// ---------------------------------------------------------------- the proof region

export type Reason = { given: string } | { theorem: string } | { step: string } | { text: string } | null;

export interface Step {
  id: string;
  statement: string;
  reason: Reason;
}

export interface Proof {
  /** The geometry box the statements are about (the nearest one above when unset). */
  diagram: string | null;
  given: { id: string; text: string }[];
  prove: string;
  steps: Step[];
  layout: "two-column" | "paragraph";
  /** `on-demand` (Check button), `live`, or `off` (forced in Exam mode, SPEC-011 §5). */
  validation: "on-demand" | "live" | "off";
}

export function emptyProof(): Proof {
  return { diagram: null, given: [], prove: "", steps: [], layout: "two-column", validation: "on-demand" };
}

const str = (v: unknown): string => (typeof v === "string" ? v : "");

function reasonOf(r: unknown): Reason {
  if (!r || typeof r !== "object") return null;
  const o = r as Record<string, unknown>;
  for (const k of ["given", "theorem", "step", "text"] as const) if (typeof o[k] === "string") return { [k]: o[k] } as Reason;
  return null;
}

export function proofOf(raw: unknown): Proof {
  const p = emptyProof();
  if (!raw || typeof raw !== "object") return p;
  const r = raw as Record<string, unknown>;
  p.diagram = typeof r.diagram === "string" ? r.diagram : null;
  const tree = (v: unknown) => (typeof v === "string" ? v : v && typeof v === "object" ? str((v as Record<string, unknown>).text) : "");
  p.given = (Array.isArray(r.given) ? r.given : []).flatMap((g: Record<string, unknown>) =>
    g && typeof g.id === "string" ? [{ id: g.id, text: str(g.text) }] : [],
  );
  p.prove = tree(r.prove);
  p.steps = (Array.isArray(r.steps) ? r.steps : []).flatMap((s: Record<string, unknown>) =>
    s && typeof s.id === "string" ? [{ id: s.id, statement: str(s.statement), reason: reasonOf(s.reason) }] : [],
  );
  p.layout = r.layout === "paragraph" ? "paragraph" : "two-column";
  const v = (r.policy as Record<string, unknown> | undefined)?.validation ?? r.validation;
  p.validation = v === "live" || v === "off" ? v : "on-demand";
  return p;
}

export function parseProof(text: string): Proof {
  try {
    return proofOf(JSON.parse(text));
  } catch {
    return emptyProof();
  }
}

export const proofText = (p: Proof): string => JSON.stringify(p);

// ---------------------------------------------------------------- theorem library (SPEC-011 §6)

export interface Theorem {
  id: string;
  name: string;
  category: string;
  /** One-line statement, shown in the reason list. */
  says: string;
}

export const THEOREMS: Theorem[] = [
  { id: "reflexive", name: "Reflexive Property", category: "Properties of congruence", says: "A figure is congruent to itself." },
  { id: "symmetric", name: "Symmetric Property", category: "Properties of congruence", says: "If a ≅ b, then b ≅ a." },
  { id: "transitive", name: "Transitive Property", category: "Properties of congruence", says: "If a ≅ b and b ≅ c, then a ≅ c." },
  { id: "def-congruent", name: "Definition of congruence", category: "Definitions", says: "Congruent segments have equal lengths, and the other way round." },
  { id: "def-midpoint", name: "Definition of midpoint", category: "Definitions", says: "A midpoint splits a segment into two congruent segments." },
  { id: "def-angle-bisector", name: "Definition of angle bisector", category: "Definitions", says: "An angle bisector splits an angle into two congruent angles." },
  { id: "def-perpendicular", name: "Definition of perpendicular", category: "Definitions", says: "Perpendicular lines form right angles." },
  { id: "right-angles", name: "All right angles are congruent", category: "Angle theorems", says: "Any two right angles are congruent." },
  { id: "vertical-angles", name: "Vertical Angles Theorem", category: "Angle theorems", says: "Vertical angles are congruent." },
  { id: "alt-interior", name: "Alternate Interior Angles Theorem", category: "Parallel lines", says: "Parallel lines cut by a transversal make congruent alternate interior angles." },
  { id: "alt-exterior", name: "Alternate Exterior Angles Theorem", category: "Parallel lines", says: "Parallel lines cut by a transversal make congruent alternate exterior angles." },
  { id: "corresponding", name: "Corresponding Angles Postulate", category: "Parallel lines", says: "Parallel lines cut by a transversal make congruent corresponding angles." },
  { id: "alt-interior-converse", name: "Converse of Alternate Interior Angles", category: "Parallel lines", says: "Congruent alternate interior angles make the lines parallel." },
  { id: "corresponding-converse", name: "Converse of Corresponding Angles", category: "Parallel lines", says: "Congruent corresponding angles make the lines parallel." },
  { id: "sss", name: "SSS Congruence", category: "Triangle congruence", says: "Three pairs of congruent sides." },
  { id: "sas", name: "SAS Congruence", category: "Triangle congruence", says: "Two pairs of sides and the angles between them." },
  { id: "asa", name: "ASA Congruence", category: "Triangle congruence", says: "Two pairs of angles and the sides between them." },
  { id: "aas", name: "AAS Congruence", category: "Triangle congruence", says: "Two pairs of angles and a pair of sides not between them." },
  { id: "hl", name: "HL Congruence", category: "Triangle congruence", says: "Right triangles with congruent hypotenuses and one pair of congruent legs." },
  { id: "cpctc", name: "CPCTC", category: "Triangle congruence", says: "Corresponding parts of congruent triangles are congruent." },
  { id: "isosceles", name: "Isosceles Triangle Theorem", category: "Triangle theorems", says: "The angles opposite congruent sides are congruent." },
  { id: "isosceles-converse", name: "Converse of the Isosceles Triangle Theorem", category: "Triangle theorems", says: "The sides opposite congruent angles are congruent." },
];

export const theorem = (id: string) => THEOREMS.find((t) => t.id === id);

/** The words a reason is shown and exported as. */
export function reasonText(p: Proof, r: Reason): string {
  if (!r) return "";
  if ("given" in r) return "Given";
  if ("theorem" in r) return theorem(r.theorem)?.name ?? r.theorem;
  if ("step" in r) return `From step ${p.steps.findIndex((s) => s.id === r.step) + 1}`;
  return r.text;
}

// ---------------------------------------------------------------- statements as facts

type Seg = [string, string];
type Ang = [string, string, string]; // arm, vertex, arm
type Tri = [string, string, string];
/** A line named by two of its points, or by its object. */
type Ln = { pts: Seg } | { obj: string };

export type Fact =
  | { k: "cong-seg"; a: Seg; b: Seg }
  | { k: "cong-ang"; a: Ang; b: Ang }
  | { k: "cong-tri"; a: Tri; b: Tri }
  | { k: "par" | "perp"; a: Ln; b: Ln }
  | { k: "mid"; m: string; s: Seg }
  | { k: "right"; a: Ang }
  | { k: "bisect"; ray: Seg; a: Ang };

/** A statement read against the figure; `unresolved` names what didn't match the figure. */
export type Reading = { fact: Fact } | { unresolved: string } | { unreadable: true };

const POINT = "[A-Z][₀-₉′']*";
const pointRe = new RegExp(POINT, "gu");

/** Typed forms to the symbols the parser reads: `~=` ≅, `||` ∥, `angle` ∠, `triangle` △ … */
export function normalize(s: string): string {
  return s
    .replace(/\s+/g, " ")
    .replace(/~=|=~|\bcong\b|\bis congruent to\b/gi, "≅")
    .replace(/\|\||\bis parallel to\b/gi, "∥")
    .replace(/_\|_|\bis perpendicular to\b|\bperp\b/gi, "⊥")
    .replace(/\bm\s*(?:∠|<|angle\s*)/gi, "m∠")
    .replace(/\bangle\s*|<(?=[A-Z])/gi, "∠")
    .replace(/\btriangle\s*|\btri\s+/gi, "△")
    .replace(/\bsegment\s+/gi, "")
    .replace(/°|\bdegrees?\b/g, "")
    .trim()
    .replace(/\.$/, "");
}

interface Ctx {
  f: Figure;
  ev: Evaluated;
  byName: Map<string, string>;
}

function ctxOf(f: Figure): Ctx {
  const byName = new Map<string, string>();
  for (const o of f.objects) if (o.label) byName.set(o.label.replace(/'/g, "′"), o.id);
  return { f, ev: evaluate(f), byName };
}

function points(ctx: Ctx, s: string, n: number): string[] | string {
  const t = s.replace(/'/g, "′").replace(/\s/g, "");
  const names = t.match(pointRe) ?? [];
  if (names.join("") !== t || names.length !== n) return `“${s}”`;
  const ids = names.map((x) => ctx.byName.get(x));
  const missing = names.find((_, i) => !ids[i] || ctx.f.objects.find((o) => o.id === ids[i])?.type !== "point");
  return missing ? missing : (ids as string[]);
}

/** `∠ABC`, `m∠ABC` or `∠B` (when the figure has one angle or triangle corner at B). */
function angleRef(ctx: Ctx, s: string): Ang | string {
  const t = s.replace(/^m?∠/, "");
  const three = points(ctx, t, 3);
  if (Array.isArray(three)) return three as Ang;
  const one = points(ctx, t, 1);
  if (!Array.isArray(one)) return `∠${t}`;
  const v = one[0]!;
  const found: Ang[] = [];
  for (const o of ctx.f.objects) {
    const d = o.def;
    if ("vertex" in d && d.vertex === v) found.push([d.arms[0], v, d.arms[1]]);
    if ("vertices" in d && d.vertices.length === 3) {
      const i = d.vertices.indexOf(v);
      if (i >= 0) found.push([d.vertices[(i + 2) % 3]!, v, d.vertices[(i + 1) % 3]!]);
    }
  }
  const distinct = found.filter((a, i) => found.findIndex((b) => sameAng(ctx, a, b)) === i);
  return distinct.length === 1 ? distinct[0]! : `∠${t}`;
}

function lineRef(ctx: Ctx, s: string): Ln | string {
  const t = s.replace(/^[↔]|[↔]$/g, "").trim();
  const id = ctx.byName.get(t);
  const o = id ? ctx.f.objects.find((x) => x.id === id) : undefined;
  if (o && (o.type === "line" || o.type === "ray" || o.type === "segment")) {
    const d = o.def;
    if ("through" in d && Array.isArray(d.through)) return { pts: d.through };
    return { obj: o.id };
  }
  const two = points(ctx, t, 2);
  return Array.isArray(two) ? { pts: two as Seg } : two;
}

/** Reads a statement: congruence, parallel, perpendicular, midpoint, right angle, bisector. */
export function readStatement(f: Figure, text: string, ctx = ctxOf(f)): Reading {
  const s = normalize(text);
  if (!s) return { unreadable: true };
  const fail = (x: string | null): Reading => (x ? { unresolved: x } : { unreadable: true });
  let m = s.match(/^(\S+) is (?:the )?midpoint of (\S+)$/i);
  if (m) {
    const [p, q] = [points(ctx, m[1]!, 1), points(ctx, m[2]!, 2)];
    if (!Array.isArray(p)) return fail(p);
    if (!Array.isArray(q)) return fail(q);
    return { fact: { k: "mid", m: p[0]!, s: q as Seg } };
  }
  m = s.match(/^(m?∠\S+) (?:is a right angle|is right)$/i) ?? s.match(/^(m∠\S+) ?= ?90$/i);
  if (m) {
    const a = angleRef(ctx, m[1]!);
    return Array.isArray(a) ? { fact: { k: "right", a: a as Ang } } : fail(a);
  }
  m = s.match(/^(\S+) bisects (∠\S+)$/i);
  if (m) {
    const [r, a] = [points(ctx, m[1]!, 2), angleRef(ctx, m[2]!)];
    if (!Array.isArray(r)) return fail(r);
    if (!Array.isArray(a)) return fail(a);
    return { fact: { k: "bisect", ray: r as Seg, a: a as Ang } };
  }
  m = s.match(/^(.+?) ?([∥⊥]) ?(.+)$/);
  if (m) {
    const [a, b] = [lineRef(ctx, m[1]!), lineRef(ctx, m[3]!)];
    if (typeof a === "string") return fail(a);
    if (typeof b === "string") return fail(b);
    return { fact: { k: m[2] === "∥" ? "par" : "perp", a, b } };
  }
  m = s.match(/^(.+?) ?[≅=] ?(.+)$/);
  if (!m) return { unreadable: true };
  const [l, r] = [m[1]!.trim(), m[2]!.trim()];
  if (l.startsWith("△") && r.startsWith("△")) {
    const [a, b] = [points(ctx, l.slice(1), 3), points(ctx, r.slice(1), 3)];
    if (!Array.isArray(a)) return fail(a);
    if (!Array.isArray(b)) return fail(b);
    return { fact: { k: "cong-tri", a: a as Tri, b: b as Tri } };
  }
  if (/^m?∠/.test(l) && /^m?∠/.test(r)) {
    const [a, b] = [angleRef(ctx, l), angleRef(ctx, r)];
    if (!Array.isArray(a)) return fail(a);
    if (!Array.isArray(b)) return fail(b);
    return { fact: { k: "cong-ang", a: a as Ang, b: b as Ang } };
  }
  const [a, b] = [points(ctx, l, 2), points(ctx, r, 2)];
  if (Array.isArray(a) && Array.isArray(b)) return { fact: { k: "cong-seg", a: a as Seg, b: b as Seg } };
  return /^[A-Z′₀-₉]+$/.test(l.replace(/\s/g, "")) && /^[A-Z′₀-₉]+$/.test(r.replace(/\s/g, "")) ? fail(Array.isArray(a) ? (b as string) : (a as string)) : { unreadable: true };
}

// ---------------------------------------------------------------- comparing facts

const pos = (ctx: Ctx, id: string): Vec | null => {
  const v = ctx.ev.vals.get(id);
  return v?.k === "pt" ? v.p : null;
};
const sameSeg = (a: Seg, b: Seg) => (a[0] === b[0] && a[1] === b[1]) || (a[0] === b[1] && a[1] === b[0]);

/** Do arm points `p` and `q` lie on the same ray from `v`? */
function sameRay(ctx: Ctx, v: string, p: string, q: string): boolean {
  if (p === q) return true;
  const [V, P, Q] = [pos(ctx, v), pos(ctx, p), pos(ctx, q)];
  if (!V || !P || !Q) return false;
  const [x, y] = [
    [P[0] - V[0], P[1] - V[1]],
    [Q[0] - V[0], Q[1] - V[1]],
  ];
  const cr = x[0]! * y[1]! - x[1]! * y[0]!;
  return Math.abs(cr) <= 1e-9 * Math.hypot(x[0]!, x[1]!) * Math.hypot(y[0]!, y[1]!) && x[0]! * y[0]! + x[1]! * y[1]! > 0;
}

function sameAng(ctx: Ctx, a: Ang, b: Ang): boolean {
  if (a[1] !== b[1]) return false;
  const v = a[1];
  return (sameRay(ctx, v, a[0], b[0]) && sameRay(ctx, v, a[2], b[2])) || (sameRay(ctx, v, a[0], b[2]) && sameRay(ctx, v, a[2], b[0]));
}

const PERMS: [number, number, number][] = [
  [0, 1, 2],
  [1, 2, 0],
  [2, 0, 1],
  [0, 2, 1],
  [2, 1, 0],
  [1, 0, 2],
];
const permute = (t: Tri, p: [number, number, number]): Tri => [t[p[0]]!, t[p[1]]!, t[p[2]]!];

/** The points a line goes through that the proof can name. */
function lineHas(ctx: Ctx, l: Ln, p: string): boolean {
  if ("pts" in l) {
    if (l.pts.includes(p)) return true;
    const [A, B, P] = [pos(ctx, l.pts[0]), pos(ctx, l.pts[1]), pos(ctx, p)];
    if (!A || !B || !P) return false;
    const d = [B[0] - A[0], B[1] - A[1]];
    return Math.abs(d[0]! * (P[1] - A[1]) - d[1]! * (P[0] - A[0])) <= 1e-9 * Math.hypot(d[0]!, d[1]!) * Math.max(1, dist(A, P));
  }
  const v = ctx.ev.vals.get(l.obj);
  const P = pos(ctx, p);
  if (!v || !P || !("b" in v)) return false;
  const d = [v.b[0] - v.a[0], v.b[1] - v.a[1]];
  return Math.abs(d[0]! * (P[1] - v.a[1]) - d[1]! * (P[0] - v.a[0])) <= 1e-9 * Math.hypot(d[0]!, d[1]!) * Math.max(1, dist(v.a, P));
}

const sameLn = (ctx: Ctx, a: Ln, b: Ln) =>
  "obj" in a && "obj" in b ? a.obj === b.obj : "pts" in b ? lineHas(ctx, a, b.pts[0]) && lineHas(ctx, a, b.pts[1]) : "pts" in a && lineHas(ctx, b, a.pts[0]) && lineHas(ctx, b, a.pts[1]);

/** Are two facts the same statement, up to symmetric forms (SPEC-011 §7 completion)? */
function same(ctx: Ctx, f: Fact, g: Fact): boolean {
  if (f.k !== g.k) return false;
  switch (f.k) {
    case "cong-seg": {
      const h = g as typeof f;
      return (sameSeg(f.a, h.a) && sameSeg(f.b, h.b)) || (sameSeg(f.a, h.b) && sameSeg(f.b, h.a));
    }
    case "cong-ang": {
      const h = g as typeof f;
      return (sameAng(ctx, f.a, h.a) && sameAng(ctx, f.b, h.b)) || (sameAng(ctx, f.a, h.b) && sameAng(ctx, f.b, h.a));
    }
    case "cong-tri": {
      const h = g as typeof f;
      return PERMS.some((p) => {
        const [a, b] = [permute(f.a, p), permute(f.b, p)];
        return (a.join() === h.a.join() && b.join() === h.b.join()) || (a.join() === h.b.join() && b.join() === h.a.join());
      });
    }
    case "par":
    case "perp": {
      const h = g as typeof f;
      return (sameLn(ctx, f.a, h.a) && sameLn(ctx, f.b, h.b)) || (sameLn(ctx, f.a, h.b) && sameLn(ctx, f.b, h.a));
    }
    case "mid": {
      const h = g as typeof f;
      return f.m === h.m && sameSeg(f.s, h.s);
    }
    case "right":
      return sameAng(ctx, f.a, (g as typeof f).a);
    case "bisect": {
      const h = g as typeof f;
      return f.ray[0] === h.ray[0] && sameRay(ctx, f.ray[0], f.ray[1], h.ray[1]) && sameAng(ctx, f.a, h.a);
    }
  }
}

// ---------------------------------------------------------------- validation (SPEC-011 §7)

export type Badge = "ok" | "unknown" | "bad";

export interface Check {
  badge: Badge;
  /** `W-PROOF-…` / `I-PROOF-UNCHECKED`, or empty when ✓. */
  code: string;
  /** Feedback level 1 and 2 (SPEC-011 §7 feedback ladder). */
  message: string;
  hint: string;
  /** The earlier lines this step relies on: "Given 1", "2". */
  uses: string[];
  /** Figure objects to highlight (feedback level 3). */
  objects: string[];
}

export interface ProofCheck {
  steps: Check[];
  complete: boolean;
  /** Why the proof is not complete yet, when every step is fine. */
  status: string;
}

interface Known {
  fact: Fact;
  label: string;
}

const okCheck = (uses: string[] = []): Check => ({ badge: "ok", code: "", message: "", hint: "", uses, objects: [] });
const unknown = (message: string, hint = ""): Check => ({ badge: "unknown", code: "I-PROOF-UNCHECKED", message, hint, uses: [], objects: [] });
const bad = (code: string, message: string, hint: string, objects: string[] = []): Check => ({ badge: "bad", code, message, hint, uses: [], objects });

/** Writes a fact the way the proof names things. */
export function factText(f: Figure, fact: Fact): string {
  const n = (id: string) => f.objects.find((o) => o.id === id)?.label ?? "?";
  const seg = (s: Seg) => n(s[0]) + n(s[1]);
  const ang = (a: Ang) => `∠${n(a[0])}${n(a[1])}${n(a[2])}`;
  const ln = (l: Ln) => ("pts" in l ? seg(l.pts) : n(l.obj));
  switch (fact.k) {
    case "cong-seg":
      return `${seg(fact.a)} ≅ ${seg(fact.b)}`;
    case "cong-ang":
      return `${ang(fact.a)} ≅ ${ang(fact.b)}`;
    case "cong-tri":
      return `△${fact.a.map(n).join("")} ≅ △${fact.b.map(n).join("")}`;
    case "par":
      return `${ln(fact.a)} ∥ ${ln(fact.b)}`;
    case "perp":
      return `${ln(fact.a)} ⊥ ${ln(fact.b)}`;
    case "mid":
      return `${n(fact.m)} is the midpoint of ${seg(fact.s)}`;
    case "right":
      return `${ang(fact.a)} is a right angle`;
    case "bisect":
      return `${seg(fact.ray)} bisects ${ang(fact.a)}`;
  }
}

/** The numeric truth of a fact in the drawing (V4): true, false, or null when it can't tell. */
function truthInFigure(ctx: Ctx, fact: Fact): boolean | null {
  const L = (s: Seg) => {
    const [a, b] = [pos(ctx, s[0]), pos(ctx, s[1])];
    return a && b ? dist(a, b) : null;
  };
  const A = (a: Ang) => {
    const [p, v, q] = [pos(ctx, a[0]), pos(ctx, a[1]), pos(ctx, a[2])];
    return p && v && q ? angleDeg(v, p, q) : null;
  };
  const near = (x: number | null, y: number | null, tol: number) => (x === null || y === null ? null : Math.abs(x - y) <= tol * Math.max(1, Math.abs(x), Math.abs(y)));
  switch (fact.k) {
    case "cong-seg":
      return near(L(fact.a), L(fact.b), 0.02);
    case "cong-ang":
      return near(A(fact.a), A(fact.b), 0.02);
    case "right":
      return near(A(fact.a), 90, 0.02);
    case "mid": {
      const [m, a, b] = [pos(ctx, fact.m), pos(ctx, fact.s[0]), pos(ctx, fact.s[1])];
      return m && a && b ? dist(m, [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]) <= 0.02 * Math.max(dist(a, b), 1e-9) : null;
    }
    case "cong-tri": {
      const sides = [0, 1, 2].map((i) => near(L([fact.a[i]!, fact.a[(i + 1) % 3]!]), L([fact.b[i]!, fact.b[(i + 1) % 3]!]), 0.02));
      return sides.includes(null) ? null : sides.every(Boolean);
    }
    default:
      return null;
  }
}

type Rule = (stmt: Fact, ctx: Ctx, find: (g: Fact) => Known | undefined) => Check;

const segAt = (t: Tri, i: number, j: number): Seg => [t[i]!, t[j]!];
const angAt = (t: Tri, i: number): Ang => [t[(i + 2) % 3]!, t[i]!, t[(i + 1) % 3]!];

/** Checks a triangle-congruence postulate: `needs(i)` lists the premises for one placement. */
function triangleRule(
  name: string,
  placements: (a: Tri, b: Tri) => { needs: Fact[] }[],
  wrongPlace?: (a: Tri, b: Tri, have: (g: Fact) => boolean, angle: (x: Ang) => string) => string | null,
): Rule {
  return (stmt, ctx, find) => {
    if (stmt.k !== "cong-tri") return bad("W-PROOF-REASON-FORM", `${name} proves two triangles congruent, like △ABC ≅ △DEF.`, "");
    let best: { missing: Fact[] } | null = null;
    for (const p of placements(stmt.a, stmt.b)) {
      const found = p.needs.map(find);
      const missing = p.needs.filter((_, i) => !found[i]);
      if (!missing.length) return okCheck(found.map((k) => k!.label));
      if (!best || missing.length < best.missing.length) best = { missing };
    }
    const angle = (x: Ang) => factText(ctx.f, { k: "right", a: x }).replace(/ is a right angle$/, "");
    const wrong = wrongPlace?.(stmt.a, stmt.b, (g) => !!find(g), angle);
    if (wrong) return bad("W-PROOF-CORRESPONDENCE", "Step needs another look: the parts don't match up.", wrong);
    const first = best?.missing[0];
    return bad(
      "W-PROOF-PREMISE-MISSING",
      "Step needs another look: something it relies on isn't shown yet.",
      first ? `${name} needs ${factText(ctx.f, first)} first (as a Given or an earlier step), with the vertices in the same order.` : "",
    );
  };
}

const segCong = (a: Tri, b: Tri, i: number, j: number): Fact => ({ k: "cong-seg", a: segAt(a, i, j), b: segAt(b, i, j) });
const angCong = (a: Tri, b: Tri, i: number): Fact => ({ k: "cong-ang", a: angAt(a, i), b: angAt(b, i) });

function verticalPair(ctx: Ctx, a: Ang, b: Ang): boolean | null {
  if (a[1] !== b[1]) return false;
  const v = pos(ctx, a[1]);
  const P = [a[0], a[2], b[0], b[2]].map((x) => pos(ctx, x));
  if (!v || P.some((x) => !x)) return null;
  const opposite = (p: Vec, q: Vec) => {
    const [x, y] = [
      [p[0] - v[0], p[1] - v[1]],
      [q[0] - v[0], q[1] - v[1]],
    ];
    return Math.abs(x[0]! * y[1]! - x[1]! * y[0]!) <= 1e-9 * Math.hypot(x[0]!, x[1]!) * Math.hypot(y[0]!, y[1]!) && x[0]! * y[0]! + x[1]! * y[1]! < 0;
  };
  const [p1, p2, q1, q2] = P as Vec[];
  return (opposite(p1!, q1!) && opposite(p2!, q2!)) || (opposite(p1!, q2!) && opposite(p2!, q1!));
}

/** Was point `id` placed by a construction (an intersection, midpoint, glider) rather than by hand? */
const constructed = (ctx: Ctx, id: string) => {
  const d = ctx.f.objects.find((o) => o.id === id)?.def;
  return !!d && !("free" in d);
};

type Pattern = "alt-interior" | "alt-exterior" | "corresponding";

/**
 * Angles `a` (vertex on line l1) and `b` (vertex on l2) with a transversal through both vertices:
 * which pattern they make, or null when they don't sit on a transversal at all.
 */
function transversalPattern(ctx: Ctx, a: Ang, b: Ang): Pattern | null {
  const [va, vb] = [pos(ctx, a[1]), pos(ctx, b[1])];
  if (!va || !vb || a[1] === b[1]) return null;
  const t: Vec = [vb[0] - va[0], vb[1] - va[1]];
  const along = (v: Vec, p: string) => {
    const P = pos(ctx, p);
    if (!P) return null;
    const x: Vec = [P[0] - v[0], P[1] - v[1]];
    const c = (x[0] * t[1] - x[1] * t[0]) / (Math.hypot(...x) * Math.hypot(...t));
    return Math.abs(c) <= 1e-9 ? Math.sign(x[0] * t[0] + x[1] * t[1]) : null;
  };
  // Each angle has one arm on the transversal and one off it.
  const arms = (ang: Ang, v: Vec) => {
    const [s0, s2] = [along(v, ang[0]), along(v, ang[2])];
    if (s0 !== null && s2 === null) return { tdir: s0, off: ang[2] };
    if (s2 !== null && s0 === null) return { tdir: s2, off: ang[0] };
    return null;
  };
  const [A, B] = [arms(a, va), arms(b, vb)];
  if (!A || !B) return null;
  const side = (v: Vec, p: string) => {
    const P = pos(ctx, p)!;
    return Math.sign((P[0] - v[0]) * t[1] - (P[1] - v[1]) * t[0]);
  };
  const sameSide = side(va, A.off) === side(vb, B.off);
  // Interior: both transversal arms point toward the other vertex.
  const towards = A.tdir > 0 && B.tdir < 0;
  const away = A.tdir < 0 && B.tdir > 0;
  if (!sameSide && towards) return "alt-interior";
  if (!sameSide && away) return "alt-exterior";
  if (sameSide && A.tdir === B.tdir) return "corresponding";
  return null;
}

function parallelRule(pattern: Pattern, words: string): Rule {
  return (stmt, ctx, find) => {
    if (stmt.k !== "cong-ang") return bad("W-PROOF-REASON-FORM", `This reason proves two angles congruent, like ∠1 ≅ ∠2.`, "");
    const got = transversalPattern(ctx, stmt.a, stmt.b);
    const sure = constructed(ctx, stmt.a[1]) && constructed(ctx, stmt.b[1]);
    if (got !== pattern) {
      return sure
        ? bad("W-PROOF-CONFIG", "Step needs another look: the angles aren't placed that way.", `These aren't ${words} angles in the figure.`, [stmt.a[1], stmt.b[1]])
        : unknown(`Can't check that these are ${words} angles: the figure isn't constructed that way.`);
    }
    // The parallel lines: one through each vertex, along the off-transversal arms.
    const par = find({ k: "par", a: { pts: [stmt.a[1], stmt.a[0]] }, b: { pts: [stmt.b[1], stmt.b[0]] } }) ??
      find({ k: "par", a: { pts: [stmt.a[1], stmt.a[2]] }, b: { pts: [stmt.b[1], stmt.b[2]] } }) ??
      find({ k: "par", a: { pts: [stmt.a[1], stmt.a[0]] }, b: { pts: [stmt.b[1], stmt.b[2]] } }) ??
      find({ k: "par", a: { pts: [stmt.a[1], stmt.a[2]] }, b: { pts: [stmt.b[1], stmt.b[0]] } });
    if (!par) return bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", "The lines must be shown parallel first.");
    return okCheck([par.label]);
  };
}

function converseRule(pattern: Pattern, words: string): Rule {
  return (stmt, ctx, find) => {
    if (stmt.k !== "par") return bad("W-PROOF-REASON-FORM", "This reason proves two lines parallel, like AB ∥ CD.", "");
    // Any earlier congruence of angles in that pattern, with vertices on the two lines.
    for (const k of known(find)) {
      if (k.fact.k !== "cong-ang") continue;
      const [a, b] = [k.fact.a, k.fact.b];
      for (const [x, y] of [
        [a, b],
        [b, a],
      ] as [Ang, Ang][]) {
        if (transversalPattern(ctx, x, y) !== pattern) continue;
        const onA = (p: string) => lineHas(ctx, stmt.a, p);
        const onB = (p: string) => lineHas(ctx, stmt.b, p);
        if ((onA(x[1]) && onB(y[1])) || (onB(x[1]) && onA(y[1]))) return okCheck([k.label]);
      }
    }
    return bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", `It needs two congruent ${words} angles first.`);
  };
}

/** Lets a rule walk every earlier fact (the finder carries them). */
const KNOWN = Symbol("known");
const known = (find: (g: Fact) => Known | undefined): Known[] => (find as unknown as { [KNOWN]: Known[] })[KNOWN] ?? [];

const RULES: Record<string, Rule> = {
  reflexive: (s, ctx) => {
    const self =
      s.k === "cong-seg" ? sameSeg(s.a, s.b) : s.k === "cong-ang" ? sameAng(ctx, s.a, s.b) : s.k === "cong-tri" ? s.a.join() === s.b.join() : null;
    if (self === null) return bad("W-PROOF-REASON-FORM", "The Reflexive Property relates a figure to itself, like AB ≅ AB.", "");
    return self ? okCheck() : bad("W-PROOF-REASON-FORM", "Step needs another look: the two sides aren't the same figure.", "The Reflexive Property only says a figure is congruent to itself.");
  },
  symmetric: (s, _ctx, find) => {
    const k = find(s);
    return k ? okCheck([k.label]) : bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", "It needs the same congruence the other way round first.");
  },
  "def-congruent": (s, _ctx, find) => {
    if (s.k !== "cong-seg" && s.k !== "cong-ang") return bad("W-PROOF-REASON-FORM", "This reason turns equal measures into congruence (or back).", "");
    const k = find(s);
    return k ? okCheck([k.label]) : bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", "It needs the equal lengths (or the congruence) first.");
  },
  transitive: (s, ctx, find) => {
    if (s.k !== "cong-seg" && s.k !== "cong-ang" && s.k !== "cong-tri") return bad("W-PROOF-REASON-FORM", "The Transitive Property joins two congruences, like a ≅ b and b ≅ c.", "");
    const all = known(find).filter((k) => k.fact.k === s.k);
    for (const x of all)
      for (const y of all) {
        if (x === y) continue;
        const [fx, fy] = [x.fact as typeof s, y.fact as typeof s];
        for (const [m1, o1] of [
          [fx.a, fx.b],
          [fx.b, fx.a],
        ])
          for (const [m2, o2] of [
            [fy.a, fy.b],
            [fy.b, fy.a],
          ]) {
            const ends = { ...s, a: o1, b: o2 } as Fact;
            const selfLink = s.k === "cong-seg" ? sameSeg(m1 as Seg, m2 as Seg) : s.k === "cong-ang" ? sameAng(ctx, m1 as Ang, m2 as Ang) : (m1 as Tri).join() === (m2 as Tri).join();
            if (selfLink && same(ctx, ends, s)) return okCheck([x.label, y.label]);
          }
      }
    return bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", "It needs two congruences that share a middle part, like a ≅ b and b ≅ c.");
  },
  "def-midpoint": (s, ctx, find) => {
    if (s.k !== "cong-seg") return bad("W-PROOF-REASON-FORM", "The Definition of midpoint gives two congruent segments, like AM ≅ MB.", "");
    const shared = s.a.find((p) => s.b.includes(p));
    const [x, y] = [s.a.find((p) => p !== shared), s.b.find((p) => p !== shared)];
    if (!shared || !x || !y || x === y) return bad("W-PROOF-REASON-FORM", "Step needs another look: the two segments should meet at the midpoint.", "Write it as AM ≅ MB, with M the midpoint of AB.");
    const k = find({ k: "mid", m: shared, s: [x, y] });
    return k
      ? okCheck([k.label])
      : bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", `It needs ${factText(ctx.f, { k: "mid", m: shared, s: [x, y] })} first.`);
  },
  "def-angle-bisector": (s, ctx, find) => {
    if (s.k !== "cong-ang" || s.a[1] !== s.b[1]) return bad("W-PROOF-REASON-FORM", "The Definition of angle bisector gives two congruent angles at one vertex, like ∠ABD ≅ ∠DBC.", "");
    const v = s.a[1];
    const shared = [s.a[0], s.a[2]].find((p) => sameRay(ctx, v, p, s.b[0]) || sameRay(ctx, v, p, s.b[2]));
    if (!shared) return bad("W-PROOF-REASON-FORM", "Step needs another look: the two angles should share the bisecting ray.", "");
    const x = s.a[0] === shared ? s.a[2] : s.a[0];
    const y = sameRay(ctx, v, s.b[0], shared) ? s.b[2] : s.b[0];
    const k = find({ k: "bisect", ray: [v, shared], a: [x, v, y] });
    return k ? okCheck([k.label]) : bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", `It needs ${factText(ctx.f, { k: "bisect", ray: [v, shared], a: [x, v, y] })} first.`);
  },
  "def-perpendicular": (s, ctx, find) => {
    if (s.k !== "right") return bad("W-PROOF-REASON-FORM", "The Definition of perpendicular gives a right angle, like ∠ABC is a right angle.", "");
    const [p, v, q] = s.a;
    const k = known(find).find(
      (x) => x.fact.k === "perp" && ((lineHas(ctx, x.fact.a, p) && lineHas(ctx, x.fact.a, v) && lineHas(ctx, x.fact.b, q) && lineHas(ctx, x.fact.b, v)) || (lineHas(ctx, x.fact.b, p) && lineHas(ctx, x.fact.b, v) && lineHas(ctx, x.fact.a, q) && lineHas(ctx, x.fact.a, v))),
    );
    return k ? okCheck([k.label]) : bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", "It needs the two arms shown perpendicular first.");
  },
  "right-angles": (s, _ctx, find) => {
    if (s.k !== "cong-ang") return bad("W-PROOF-REASON-FORM", "This reason proves two angles congruent.", "");
    const [x, y] = [find({ k: "right", a: s.a }), find({ k: "right", a: s.b })];
    return x && y ? okCheck([x.label, y.label]) : bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", "Both angles must be shown to be right angles first.");
  },
  "vertical-angles": (s, ctx) => {
    if (s.k !== "cong-ang") return bad("W-PROOF-REASON-FORM", "The Vertical Angles Theorem proves two angles congruent.", "");
    const v = verticalPair(ctx, s.a, s.b);
    if (v) return okCheck();
    if (v === false && constructed(ctx, s.a[1]))
      return bad("W-PROOF-CONFIG", "Step needs another look: these angles aren't vertical angles.", "Vertical angles share a vertex and their arms point in opposite directions.", [s.a[1]]);
    return unknown("Can't check that these are vertical angles: draw the crossing lines with an intersection point.");
  },
  "alt-interior": parallelRule("alt-interior", "alternate interior"),
  "alt-exterior": parallelRule("alt-exterior", "alternate exterior"),
  corresponding: parallelRule("corresponding", "corresponding"),
  "alt-interior-converse": converseRule("alt-interior", "alternate interior"),
  "corresponding-converse": converseRule("corresponding", "corresponding"),
  sss: triangleRule("SSS", (a, b) => [{ needs: [segCong(a, b, 0, 1), segCong(a, b, 1, 2), segCong(a, b, 2, 0)] }]),
  sas: triangleRule(
    "SAS",
    (a, b) => [0, 1, 2].map((i) => ({ needs: [segCong(a, b, (i + 2) % 3, i), angCong(a, b, i), segCong(a, b, i, (i + 1) % 3)] })),
    (a, b, have, angle) => {
      for (const i of [0, 1, 2]) {
        if (!have(segCong(a, b, (i + 2) % 3, i)) || !have(segCong(a, b, i, (i + 1) % 3))) continue;
        const other = [0, 1, 2].find((j) => j !== i && have(angCong(a, b, j)));
        if (other !== undefined) return `SAS needs the angle between the two sides: ${angle(angAt(a, i))}, not ${angle(angAt(a, other))}.`;
      }
      return null;
    },
  ),
  asa: triangleRule("ASA", (a, b) => [0, 1, 2].map((i) => ({ needs: [angCong(a, b, i), segCong(a, b, i, (i + 1) % 3), angCong(a, b, (i + 1) % 3)] }))),
  aas: triangleRule("AAS", (a, b) =>
    [0, 1, 2].flatMap((i) => [
      { needs: [angCong(a, b, i), angCong(a, b, (i + 1) % 3), segCong(a, b, (i + 1) % 3, (i + 2) % 3)] },
      { needs: [angCong(a, b, i), angCong(a, b, (i + 1) % 3), segCong(a, b, (i + 2) % 3, i)] },
    ]),
  ),
  hl: triangleRule("HL", (a, b) =>
    [0, 1, 2].flatMap((i) => {
      const right: Fact[] = [
        { k: "right", a: angAt(a, i) },
        { k: "right", a: angAt(b, i) },
      ];
      const hyp = segCong(a, b, (i + 1) % 3, (i + 2) % 3);
      return [
        { needs: [...right, hyp, segCong(a, b, i, (i + 1) % 3)] },
        { needs: [...right, hyp, segCong(a, b, (i + 2) % 3, i)] },
      ];
    }),
  ),
  cpctc: (s, ctx, find) => {
    if (s.k !== "cong-seg" && s.k !== "cong-ang") return bad("W-PROOF-REASON-FORM", "CPCTC proves a pair of sides or angles congruent.", "");
    for (const k of known(find)) {
      if (k.fact.k !== "cong-tri") continue;
      const [ta, tb] = [k.fact.a, k.fact.b];
      for (const [x, y] of [
        [ta, tb],
        [tb, ta],
      ] as [Tri, Tri][]) {
        const map = (p: string) => (x.indexOf(p) >= 0 ? y[x.indexOf(p)] : undefined);
        if (s.k === "cong-seg") {
          const m = s.a.map(map);
          if (m.every(Boolean) && sameSeg(m as Seg, s.b)) return okCheck([k.label]);
        } else {
          const m = s.a.map(map);
          if (m.every(Boolean) && sameAng(ctx, m as Ang, s.b)) return okCheck([k.label]);
        }
      }
    }
    return bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", "CPCTC needs two congruent triangles first, with these parts in matching places.");
  },
  isosceles: (s, ctx, find) => {
    if (s.k !== "cong-ang" || s.a[1] === s.b[1]) return bad("W-PROOF-REASON-FORM", "The Isosceles Triangle Theorem proves two base angles congruent.", "");
    const [v1, v2] = [s.a[1], s.b[1]];
    const apex = [s.a[0], s.a[2]].find((p) => p !== v2 && [s.b[0], s.b[2]].includes(p));
    if (!apex || ![s.a[0], s.a[2]].includes(v2) || ![s.b[0], s.b[2]].includes(v1)) return bad("W-PROOF-REASON-FORM", "Step needs another look: these should be the two base angles of one triangle.", "");
    const k = find({ k: "cong-seg", a: [apex, v1], b: [apex, v2] });
    return k ? okCheck([k.label]) : bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", `It needs ${factText(ctx.f, { k: "cong-seg", a: [apex, v1], b: [apex, v2] })} first.`);
  },
  "isosceles-converse": (s, ctx, find) => {
    if (s.k !== "cong-seg") return bad("W-PROOF-REASON-FORM", "The converse proves two sides congruent.", "");
    const apex = s.a.find((p) => s.b.includes(p));
    const [v1, v2] = [s.a.find((p) => p !== apex), s.b.find((p) => p !== apex)];
    if (!apex || !v1 || !v2) return bad("W-PROOF-REASON-FORM", "Step needs another look: the two sides should meet at the apex.", "");
    const want: Fact = { k: "cong-ang", a: [apex, v1, v2], b: [apex, v2, v1] };
    const k = find(want);
    return k ? okCheck([k.label]) : bad("W-PROOF-PREMISE-MISSING", "Step needs another look: something it relies on isn't shown yet.", `It needs ${factText(ctx.f, want)} first.`);
  },
};

/** Checks every step of a proof against its figure (SPEC-011 §7). */
export function checkProof(p: Proof, f: Figure | null): ProofCheck {
  const ctx = f ? ctxOf(f) : null;
  const facts: Known[] = [];
  const givenFacts: Known[] = [];
  const read = (t: string) => (ctx ? readStatement(ctx.f, t, ctx) : ({ unresolved: "the figure" } as Reading));
  p.given.forEach((g, i) => {
    const r = read(g.text);
    if ("fact" in r) givenFacts.push({ fact: r.fact, label: `Given ${i + 1}` });
  });
  facts.push(...givenFacts);
  const stepFacts = new Map<string, Fact>();
  const checks = p.steps.map((s, i) => {
    const r = read(s.statement);
    const finder = Object.assign((g: Fact) => facts.find((k) => ctx && same(ctx, k.fact, g)), { [KNOWN]: facts });
    let c: Check;
    if (!s.statement.trim()) c = unknown("Write the statement.");
    else if (!s.reason) c = unknown("Choose a reason.");
    else if ("unreadable" in r) c = unknown("Can't read this statement: write it like AB ≅ CD, ∠ABC ≅ ∠DEF, △ABC ≅ △DEF, AB ∥ CD or M is the midpoint of AB.");
    else if ("unresolved" in r) c = unknown(`Can't check: ${r.unresolved} isn't in the figure.`);
    else if ("text" in s.reason) c = unknown("A reason in your own words isn't checked.");
    else if ("given" in s.reason) {
      const gi = p.given.findIndex((g) => g.id === (s.reason as { given: string }).given);
      const k = givenFacts.find((g) => ctx && same(ctx, g.fact, r.fact));
      c = k ? okCheck([k.label]) : gi >= 0 && !("fact" in read(p.given[gi]!.text)) ? unknown("Can't read that Given item.") : bad("W-PROOF-PREMISE-MISSING", "Step needs another look: this isn't one of the Given items.", "Only the Given items can have the reason Given.");
    } else if ("step" in s.reason) {
      const before = stepFacts.get(s.reason.step);
      const at = p.steps.findIndex((x) => x.id === (s.reason as { step: string }).step);
      c = at < 0 || at >= i ? bad("W-PROOF-REASON-FORM", "Step needs another look: it can only restate an earlier step.", "") : before && ctx && same(ctx, before, r.fact) ? okCheck([String(at + 1)]) : bad("W-PROOF-REASON-FORM", "Step needs another look: it doesn't restate that step.", "");
    } else {
      const rule = RULES[s.reason.theorem];
      c = rule && ctx ? rule(r.fact, ctx, finder) : unknown("That reason isn't in the library this version checks.");
    }
    // V4: a step that checks out but looks false in the drawing can't be ✓ in a free figure.
    if (c.badge === "ok" && "fact" in r && ctx && truthInFigure(ctx, r.fact) === false)
      c = { ...unknown("Looks false in your drawing: check the figure (it isn't constrained, so this can't be ✗)."), uses: c.uses };
    if ("fact" in r) {
      stepFacts.set(s.id, r.fact);
      facts.push({ fact: r.fact, label: String(i + 1) });
    }
    return c;
  });
  const goal = read(p.prove);
  const last = p.steps[p.steps.length - 1];
  const lastFact = last ? stepFacts.get(last.id) : undefined;
  const reaches = !!("fact" in goal && lastFact && ctx && same(ctx, goal.fact, lastFact));
  const allOk = checks.length > 0 && checks.every((c) => c.badge === "ok");
  return {
    steps: checks,
    complete: reaches && allOk,
    status: !p.prove.trim() ? "" : !("fact" in goal) ? "Can't read what to prove." : reaches ? (allOk ? "Proof complete." : "The last step reaches what to prove; some steps still need a look.") : "The last step doesn't reach what to prove yet.",
  };
}

/** The proof as a paragraph (SPEC-011 §5 layout), from the steps and their reasons. */
export function paragraphOf(p: Proof, check?: ProofCheck): string {
  return p.steps
    .map((s, i) => {
      const r = reasonText(p, s.reason);
      const uses = check?.steps[i]?.uses ?? [];
      const since = uses.length && !(s.reason && "given" in s.reason) ? `Since ${uses.map((u) => (u.startsWith("Given") ? u.toLowerCase() : `step ${u}`)).join(" and ")}, ` : "";
      if (s.reason && "given" in s.reason) return `We are given that ${s.statement.trim()}.`;
      const body = `${s.statement.trim()}${r ? ` by ${r}` : ""}.`;
      return since ? since + body : body.charAt(0).toUpperCase() + body.slice(1);
    })
    .join(" ");
}

/**
 * A figure label renamed (SPEC-011 G1): every statement of a proof about the figure follows.
 * Point labels are matched as names in runs of capitals (`AM` → `PM`), other labels as words.
 */
export function renameInText(text: string, from: string, to: string): string {
  if (/^[A-Z][₀-₉′']*$/u.test(from)) {
    return text.replace(/(?<![a-z])[A-Z][A-Z₀-₉′']*(?![a-z])/gu, (run) => (run.match(new RegExp(POINT, "gu")) ?? []).map((p) => (p === from ? to : p)).join(""));
  }
  const esc = from.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return text.replace(new RegExp(`(?<![\\p{L}∠])${esc}(?![\\p{L}₀-₉∠])`, "gu"), to);
}

/** The proof with a figure label renamed in every statement. */
export function renameInProof(p: Proof, from: string, to: string): Proof {
  const r = (t: string) => renameInText(t, from, to);
  return { ...p, given: p.given.map((g) => ({ ...g, text: r(g.text) })), prove: r(p.prove), steps: p.steps.map((s) => ({ ...s, statement: r(s.statement) })) };
}

// ---------------------------------------------------------------- symbols as you type

/** Shortcuts that become symbols the moment they are complete: `~=` ≅, `||` ∥, `_|_` ⊥, `<A`
 *  (or `m<A`) ∠A, `angle A` ∠A, `tri A` / `triangle A` △A, `30 deg` 30°. */
const TYPED: [RegExp, string][] = [
  [/~=$/, "≅"],
  [/\|\|$/, "∥"],
  [/_\|_$/, "⊥"],
  [/(^|[^A-Za-z0-9]|(?<![A-Za-z])m)<([A-Z])$/, "$1∠$2"],
  [/(^|[^A-Za-z])[Aa]ngle ([A-Z])$/, "$1∠$2"],
  [/(^|[^A-Za-z])(?:[Tt]riangle|[Tt]ri) ([A-Z])$/, "$1△$2"],
  [/(\d) ?deg$/, "$1°"],
];

/** The text before the caret with a just-finished shortcut turned into its symbol. */
export function typedSymbols(before: string): string {
  for (const [re, to] of TYPED) if (re.test(before)) return before.replace(re, to);
  return before;
}
