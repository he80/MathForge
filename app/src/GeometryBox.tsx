// The geometry sketch (SPEC-011 §2–§4): build a figure from constructions, drag it (constructions
// follow, crossings keep their side), mark it, measure it into the calculator, and click its
// parts into the line being written (a calculation or a proof cell keeps the caret).
import { useId, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type PointerEvent as ReactPointerEvent } from "react";
import {
  crossingAt,
  dependents,
  describe,
  dimensionText,
  draw,
  evaluate,
  hitTest,
  measureFor,
  measureValue,
  nameOf,
  nextLineLabel,
  nextPointLabel,
  paramOf,
  removeObject,
  speakPart,
  toDiagram,
  walkOrder,
  viewOf,
  type Constraint,
  type ConstraintType,
  type Def,
  type Evaluated,
  type Figure,
  type GeoObject,
  type MarkType,
  type ObjType,
  type Shape,
  type Val,
  type Vec,
} from "./geometry/figure";
import { dimensionValue, parseDimension, solve } from "./geometry/constrain";

type Tool =
  | "move"
  | "point"
  | "segment"
  | "line"
  | "ray"
  | "circle"
  | "polygon"
  | "midpoint"
  | "parallel"
  | "perpendicular"
  | "bisector"
  | "angle"
  | "ticks"
  | "arcs"
  | "right"
  | "parallel-mark"
  | "measure"
  | "delete"
  | "c-horizontal"
  | "c-vertical"
  | "c-perpendicular"
  | "c-parallel"
  | "c-equal"
  | "c-fixed"
  | "dimension";

const TOOLS: { id: Tool; icon: string; name: string; steps: string[] }[] = [
  { id: "move", icon: "↖", name: "Move (drag points; click a part to put it in the line you are writing)", steps: ["Drag a point, or click a part"] },
  { id: "point", icon: "•", name: "Point (on a line or circle it stays on it; on a crossing it is the intersection)", steps: ["Click to place a point"] },
  { id: "segment", icon: "⁄", name: "Segment", steps: ["Pick the first point", "Pick the second point"] },
  { id: "line", icon: "↔", name: "Line", steps: ["Pick a point of the line", "Pick another point"] },
  { id: "ray", icon: "→", name: "Ray", steps: ["Pick where the ray starts", "Pick a point it goes through"] },
  { id: "circle", icon: "○", name: "Circle", steps: ["Pick the center", "Pick a point on the circle"] },
  { id: "polygon", icon: "△", name: "Polygon (click the first point again to close it)", steps: ["Pick the first vertex", "Pick the next vertex (the first one closes it)"] },
  { id: "midpoint", icon: "⋅|⋅", name: "Midpoint", steps: ["Pick a segment, or the first point", "Pick the second point"] },
  { id: "parallel", icon: "∥", name: "Parallel line", steps: ["Pick a line or segment", "Pick the point it goes through"] },
  { id: "perpendicular", icon: "⊥", name: "Perpendicular line", steps: ["Pick a line or segment", "Pick the point it goes through"] },
  { id: "bisector", icon: "⊥⋅", name: "Perpendicular bisector", steps: ["Pick a segment, or the first point", "Pick the second point"] },
  { id: "angle", icon: "∠", name: "Angle (arm, vertex, arm)", steps: ["Pick a point on the first arm", "Pick the vertex", "Pick a point on the second arm"] },
  { id: "ticks", icon: "⫽", name: "Tick marks: congruent segments (click again for more ticks)", steps: ["Click a segment"] },
  { id: "arcs", icon: "◜", name: "Arc marks: congruent angles (click again for more arcs)", steps: ["Click an angle"] },
  { id: "right", icon: "⦜", name: "Right-angle mark", steps: ["Click an angle"] },
  { id: "parallel-mark", icon: "≫", name: "Parallel arrows (click again for more)", steps: ["Click a segment or line"] },
  { id: "measure", icon: "📏", name: "Measure: a length, angle, radius or area the calculator can use by name", steps: ["Click a segment, angle, circle or polygon"] },
  { id: "delete", icon: "✕", name: "Delete (and what is built on it)", steps: ["Click what to delete"] },
];

/** Constraints (SPEC-011 §2.4): they hold while you drag; a dimension sets a size by its value. */
const CONSTRAINT_TOOLS: { id: Tool; icon: string; name: string; steps: string[] }[] = [
  { id: "c-horizontal", icon: "H", name: "Horizontal: keep a segment or line level", steps: ["Click a segment or line"] },
  { id: "c-vertical", icon: "V", name: "Vertical: keep a segment or line upright", steps: ["Click a segment or line"] },
  { id: "c-perpendicular", icon: "⊥", name: "Perpendicular: keep two segments or lines at a right angle", steps: ["Click the first segment or line", "Click the second"] },
  { id: "c-parallel", icon: "∥", name: "Parallel: keep two segments or lines parallel", steps: ["Click the first segment or line", "Click the second"] },
  { id: "c-equal", icon: "=", name: "Equal: keep two segments the same length", steps: ["Click the first segment", "Click the second segment"] },
  { id: "c-fixed", icon: "📌", name: "Fix a point where it is (click again to free it)", steps: ["Click a point"] },
  {
    id: "dimension",
    icon: "|↔|",
    name: "Dimension: type a length, distance, radius or angle and the figure takes it",
    steps: ["Click a segment, circle or angle, or a first point", "Click the second point"],
  },
];
const ALL_TOOLS = [...TOOLS, ...CONSTRAINT_TOOLS];
const CONSTRAINT_ARITY_UI: Partial<Record<ConstraintType, number>> = { perpendicular: 2, parallel: 2, equal: 2 };

const LINEAR: ObjType[] = ["segment", "ray", "line"];

/** The next free id with a prefix: `p1`, `s3` … */
function uid(f: Figure, prefix: string): string {
  const used = new Set([...f.objects.map((o) => o.id), ...f.markup.map((m) => m.id), ...f.measures.map((m) => m.id), ...f.constraints.map((c) => c.id)]);
  for (let n = 1; ; n++) if (!used.has(`${prefix}${n}`)) return `${prefix}${n}`;
}

const withObject = (f: Figure, o: GeoObject): Figure => ({ ...f, objects: [...f.objects, o] });

/** Sets the mark of `type` on `target` to `count` (0 removes it); marks group by count. */
function setMark(f: Figure, type: MarkType, target: string, count: number): Figure {
  let markup = f.markup.map((m) => (m.type === type ? { ...m, targets: m.targets.filter((t) => t !== target) } : m)).filter((m) => m.targets.length);
  if (count > 0) {
    const group = markup.find((m) => m.type === type && m.count === count);
    if (group) markup = markup.map((m) => (m === group ? { ...m, targets: [...m.targets, target] } : m));
    else markup = [...markup, { id: uid(f, "k"), type, targets: [target], count }];
  }
  return { ...f, markup };
}

const markCount = (f: Figure, type: MarkType, target: string) => f.markup.find((m) => m.type === type && m.targets.includes(target))?.count ?? 0;

/** Adds a measure of `id` (once), with a name not taken yet. */
export function withMeasure(f: Figure, id: string): Figure {
  if (f.measures.some((m) => m.of === id)) return f;
  const m = measureFor(f, id);
  if (!m) return f;
  let name = m.name;
  for (let n = 2; f.measures.some((x) => x.name === name); n++) name = `${m.name}_${n}`;
  return { ...f, measures: [...f.measures, { id: uid(f, "q"), of: id, name }] };
}

/** A constraint in words: `AB horizontal`, `AB ⊥ CD`, `∠ABC = 60°`, `A fixed`. */
export function constraintText(f: Figure, c: Constraint): string {
  const [a, b] = [nameOf(f, c.of[0]!), c.of[1] ? nameOf(f, c.of[1]) : ""];
  switch (c.type) {
    case "horizontal":
    case "vertical":
    case "fixed":
      return `${a} ${c.type}`;
    case "parallel":
      return `${a} ∥ ${b}`;
    case "perpendicular":
      return `${a} ⊥ ${b}`;
    case "equal":
      return `${a} = ${b}`;
    case "length":
    case "radius":
    case "angle":
      return `${c.type === "radius" ? `radius of ${a}` : a} = ${dimensionText(f, c).replace(/^r = /, "")}`;
    case "distance":
      return `${a} to ${b} = ${dimensionText(f, c)}`;
  }
}

/** How a part of the figure is written where the caret is (SPEC-011 §4.4 context forms). */
export function referenceText(f: Figure, id: string, calculation: boolean): string {
  const o = f.objects.find((x) => x.id === id);
  if (!o) return "";
  if (calculation) {
    const m = f.measures.find((x) => x.of === id) ?? (measureFor(f, id) ? { name: measureFor(f, id)!.name } : null);
    return m ? m.name : nameOf(f, id);
  }
  return nameOf(f, id);
}

const SNAP = 0.1;

// The calculation line or proof cell written in last, so Enter on a part of a figure (from the
// keyboard) can put its name there, as a click does.
let lastField: HTMLTextAreaElement | HTMLInputElement | null = null;
if (typeof document !== "undefined") {
  document.addEventListener("focusin", (e) => {
    const el = e.target;
    if ((el instanceof HTMLTextAreaElement || el instanceof HTMLInputElement) && el.closest(".frame.math, .proof-box")) lastField = el;
  });
}
const snapTo = (p: Vec): Vec => [Math.round(p[0] / SNAP) * SNAP, Math.round(p[1] / SNAP) * SNAP];

function fmt(x: number): string {
  const s = Math.abs(x) >= 100 ? x.toFixed(1) : Math.abs(x) >= 1 ? x.toPrecision(3) : x.toPrecision(2);
  return String(Number(s));
}

/** The figure's drawing as SVG: shared by the sketch, print and the stored `drawing`. */
export function FigureSvg(props: {
  shapes: Shape[];
  width: number;
  height: number;
  label: string;
  hot?: Set<string>;
  picked?: Set<string>;
  className?: string;
}) {
  const { shapes, width, height, label, hot, picked } = props;
  const cls = (s: { ref?: string; kind?: string }) =>
    (s.kind ? ` g-${s.kind}` : "") + (s.ref && picked?.has(s.ref) ? " picked" : s.ref && hot?.has(s.ref) ? " hot" : "");
  return (
    <svg className={props.className ?? "figure-svg"} width={width} height={height} viewBox={`0 0 ${width} ${height}`} role="img" aria-label={label}>
      {shapes.map((s, i) => {
        switch (s.t) {
          case "seg":
            return <line key={i} className={`g-seg${s.thin ? " thin" : ""}${cls(s)}`} x1={s.a[0]} y1={s.a[1]} x2={s.b[0]} y2={s.b[1]} />;
          case "path":
            return s.fill ? (
              <polygon key={i} className={`g-fill${cls(s)}`} points={s.pts.map((p) => p.join(",")).join(" ")} />
            ) : s.closed ? (
              <polygon key={i} className={`g-mark${cls(s)}`} points={s.pts.map((p) => p.join(",")).join(" ")} />
            ) : (
              <polyline key={i} className={`g-mark${cls(s)}`} points={s.pts.map((p) => p.join(",")).join(" ")} />
            );
          case "circle":
            return <circle key={i} className={`g-circle${cls(s)}`} cx={s.c[0]} cy={s.c[1]} r={s.r} />;
          case "dot":
            return <circle key={i} className={`g-dot${s.free ? " free" : ""}${cls(s)}`} cx={s.p[0]} cy={s.p[1]} r={3.5} />;
          case "label":
            return (
              <text key={i} className={`g-label${cls(s)}`} x={s.p[0]} y={s.p[1]}>
                {s.text}
              </text>
            );
        }
      })}
    </svg>
  );
}

export function GeometryBox(props: {
  figure: Figure;
  width: number;
  readOnly: boolean;
  /** Objects a proof's feedback points at (SPEC-011 §7 ladder, level 3). */
  highlight?: string[];
  onChange: (f: Figure) => void;
  /** A label changed: proofs about this figure rewrite their statements. */
  onRename?: (from: string, to: string) => void;
}) {
  const { figure: f, width, readOnly, highlight, onChange, onRename } = props;
  const [tool, setTool] = useState<Tool>("move");
  const [picks, setPicks] = useState<string[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  /** The dimension whose value is being typed (new, or one already on the figure). */
  const [dimEdit, setDimEdit] = useState<{ c: Constraint; isNew: boolean } | null>(null);
  const [dimText, setDimText] = useState("");
  /** What the keyboard walk last said (read by screen readers). */
  const [spoken, setSpoken] = useState("");
  const descId = useId();
  const last = useRef<Map<string, Val>>(new Map());
  const drag = useRef<{ id: string | null; start: Vec; center: Vec; moved: boolean; hit: string | null; label?: { screen: Vec; from: Vec } } | null>(null);
  const svgWrap = useRef<HTMLDivElement>(null);

  const view = viewOf(f, width);
  const ev: Evaluated = useMemo(() => evaluate(f, last.current), [f]);
  // Remember the last place of everything, so a crossing that vanishes and comes back mid-drag
  // reappears on its own side.
  for (const [k, v] of ev.vals) last.current.set(k, v);
  const shapes = useMemo(() => draw(f, ev, width), [f, ev, width]);
  const description = useMemo(() => describe(f), [f]);
  const step = ALL_TOOLS.find((t) => t.id === tool)!;
  const figUnit = f.units?.length[0];
  const tol = 7 / view.k;

  const at = (e: { clientX: number; clientY: number }): Vec => {
    const r = svgWrap.current!.getBoundingClientRect();
    return toDiagram(view, [e.clientX - r.left, e.clientY - r.top]);
  };

  /** The point under the pointer, or a new one: on a crossing, on a curve, or free. */
  const pointAt = (g: Figure, gev: Evaluated, p: Vec): { g: Figure; id: string } => {
    const hit = hitTest(g, gev, p, tol).find((id) => g.objects.find((o) => o.id === id)?.type === "point");
    if (hit) return { g, id: hit };
    const label = nextPointLabel(g);
    const id = uid(g, "p");
    const cross = crossingAt(g, gev, p, tol);
    if (cross) return { g: withObject(g, { id, type: "point", label, def: { intersect: cross.ids, branch: cross.branch } }), id };
    const on = hitTest(g, gev, p, tol).find((x) => {
      const t = g.objects.find((o) => o.id === x)?.type;
      return t && (LINEAR.includes(t) || t === "circle");
    });
    if (on) {
      const t = paramOf(gev.vals.get(on)!, p);
      if (t !== null) return { g: withObject(g, { id, type: "point", label, def: { on, t } }), id };
    }
    return { g: withObject(g, { id, type: "point", label, def: { free: snapTo(p) } }), id };
  };

  const kindOf = (id: string | undefined) => f.objects.find((o) => o.id === id)?.type;

  /** Puts a part of the figure into the focused calculation line or proof cell. */
  const insert = (id: string): boolean => {
    const el = document.activeElement;
    if (!(el instanceof HTMLTextAreaElement || el instanceof HTMLInputElement)) return false;
    const calc = !!el.closest(".frame.math");
    if (!calc && !el.closest(".proof-box")) return false;
    let g = f;
    if (calc && !readOnly && measureFor(f, id) && !f.measures.some((m) => m.of === id)) {
      g = withMeasure(f, id);
      onChange(g);
    }
    const text = referenceText(g, id, calc);
    if (!text) return false;
    document.execCommand("insertText", false, text);
    setMessage(`Put ${text} in the ${calc ? "calculation" : "proof"}.`);
    return true;
  };

  /** `g` with its constraints holding, or null (with a message) when they can't all hold. */
  const solved = (g: Figure, what: string, added: string): Figure | null => {
    const r = solve(g, { prev: last.current });
    if (r.ok) return r.figure;
    let names = r.failing.map((id) => g.constraints.find((c) => c.id === id)).filter((c): c is Constraint => !!c && c.id !== added);
    // Only the new one fails: the ones it conflicts with are those without which it would hold.
    if (!names.length) names = g.constraints.filter((c) => c.id !== added && solve({ ...g, constraints: g.constraints.filter((x) => x !== c) }, { prev: last.current }).ok);
    // Or else (too far for the solver to tell), those on the same parts.
    const of = new Set(g.constraints.find((c) => c.id === added)?.of);
    if (!names.length) names = g.constraints.filter((c) => c.id !== added && c.of.some((x) => of.has(x)));
    setMessage(`Can't ${what}: it conflicts with ${names.map((c) => constraintText(g, c)).join(", ") || "the figure"}.`);
    return null;
  };

  const addConstraint = (type: ConstraintType, of: string[], value?: number) => {
    const same = f.constraints.find((c) => c.type === type && c.of.length === of.length && c.of.every((x) => of.includes(x)));
    if (same && type === "fixed") {
      onChange({ ...f, constraints: f.constraints.filter((c) => c !== same) });
      setMessage(`${nameOf(f, of[0]!)} is free again.`);
      return;
    }
    if (same) {
      setMessage(`Already: ${constraintText(f, same)}.`);
      return;
    }
    const c: Constraint = { id: uid(f, "k"), type, of, ...(value !== undefined ? { value } : {}) };
    const g = solved({ ...f, constraints: [...f.constraints, c] }, `add ${constraintText(f, c)}`, c.id);
    if (g) {
      onChange(g);
      setMessage(`${constraintText(g, c)}: it holds as you drag.`);
    }
  };

  /** Starts typing the value of a dimension (the figure's size now is filled in). */
  const editDimension = (c: Constraint, isNew: boolean) => {
    const now = dimensionValue(c, ev.vals);
    const x = c.value ?? now ?? 1;
    setDimEdit({ c, isNew });
    setDimText(c.type === "angle" ? `${fmt(x)}°` : `${fmt(x)}${figUnit ? ` ${figUnit}` : ""}`);
    setPicks([]);
  };

  const applyDimension = () => {
    if (!dimEdit) return;
    const value = parseDimension(dimText, dimEdit.c.type, figUnit);
    if (value === null) {
      setMessage(dimEdit.c.type === "angle" ? "Type an angle between 0° and 180°, like 60°." : `Type a size, like 3${figUnit ? ` ${figUnit}` : ""}.`);
      return;
    }
    const c = { ...dimEdit.c, value };
    const constraints = dimEdit.isNew ? [...f.constraints, c] : f.constraints.map((x) => (x.id === c.id ? c : x));
    const g = solved({ ...f, constraints }, `make ${constraintText(f, c)}`, c.id);
    if (!g) return;
    onChange(g);
    setDimEdit(null);
    setMessage(`${constraintText(g, c)}.`);
  };

  const removeConstraint = (id: string) => {
    const c = f.constraints.find((x) => x.id === id);
    onChange({ ...f, constraints: f.constraints.filter((x) => x.id !== id) });
    if (c) setMessage(`Removed: ${constraintText(f, c)}.`);
    if (dimEdit?.c.id === id) setDimEdit(null);
  };

  const act = (p: Vec) => {
    const hits = hitTest(f, ev, p, tol);
    const first = hits[0];
    setMessage(null);
    if (tool.startsWith("c-")) {
      const type = tool.slice(2) as ConstraintType;
      const wants: ObjType[] = type === "fixed" ? ["point"] : type === "equal" ? ["segment"] : LINEAR;
      const id = hits.find((h) => wants.includes(kindOf(h)!));
      if (!id) {
        setMessage(type === "fixed" ? "Click a point." : type === "equal" ? "Click a segment." : "Click a segment or line.");
        return;
      }
      if (type === "fixed" && !f.objects.some((o) => o.id === id && ("free" in o.def || "on" in o.def))) {
        setMessage(`${nameOf(f, id)} is built from other parts: fix those instead.`);
        return;
      }
      if (CONSTRAINT_ARITY_UI[type] === 2 && picks.length === 0) {
        setPicks([id]);
        return;
      }
      if (picks[0] === id) return;
      addConstraint(type, picks.length ? [picks[0]!, id] : [id]);
      setPicks([]);
      return;
    }
    if (tool === "dimension") {
      const pt = hits.find((h) => kindOf(h) === "point");
      if (picks.length === 1) {
        if (!pt || pt === picks[0]) {
          setMessage("Click a second point.");
          return;
        }
        editDimension({ id: uid(f, "k"), type: "distance", of: [picks[0]!, pt] }, true);
        return;
      }
      if (pt) {
        setPicks([pt]);
        return;
      }
      const id = hits.find((h) => ["segment", "circle", "angle"].includes(kindOf(h)!));
      if (!id) {
        setMessage("Click a segment, a circle, an angle (make one with ∠ first), or a point.");
        return;
      }
      const type: ConstraintType = { segment: "length", circle: "radius", angle: "angle" }[kindOf(id) as "segment"] as ConstraintType;
      const existing = f.constraints.find((c) => c.type === type && c.of[0] === id);
      editDimension(existing ?? { id: uid(f, "k"), type, of: [id] }, !existing);
      return;
    }
    if (tool === "delete") {
      if (!first) return;
      const n = dependents(f, first).size - 1;
      onChange(removeObject(f, first));
      setMessage(`Deleted ${nameOf(f, first)}${n ? ` and ${n} part${n > 1 ? "s" : ""} built on it` : ""}.`);
      return;
    }
    if (tool === "measure") {
      const id = hits.find((h) => measureFor(f, h));
      if (id) onChange(withMeasure(f, id));
      else setMessage("Click a segment, an angle, a circle or a polygon.");
      return;
    }
    if (tool === "ticks" || tool === "parallel-mark" || tool === "arcs" || tool === "right") {
      const wants = tool === "arcs" || tool === "right" ? ["angle"] : tool === "ticks" ? ["segment"] : LINEAR;
      const id = hits.find((h) => wants.includes(kindOf(h)!));
      if (!id) {
        setMessage(tool === "arcs" || tool === "right" ? "Click an angle (make one with ∠ first)." : "Click a segment.");
        return;
      }
      const type: MarkType = tool === "parallel-mark" ? "parallel" : tool;
      const max = type === "right" ? 1 : type === "parallel" ? 3 : 4;
      const c = markCount(f, type, id);
      onChange(setMark(f, type, id, c >= max ? 0 : c + 1));
      return;
    }
    if (tool === "point") {
      onChange(pointAt(f, ev, p).g);
      return;
    }
    // Tools that pick objects in turn.
    const add = (o: Omit<GeoObject, "id">, g: Figure, prefix: string) => {
      onChange(withObject(g, { ...o, id: uid(g, prefix) } as GeoObject));
      setPicks([]);
    };
    if ((tool === "midpoint" || tool === "bisector") && picks.length === 0 && first && kindOf(first) === "segment") {
      const d = f.objects.find((o) => o.id === first)!.def as { through: [string, string] };
      if (tool === "midpoint") add({ type: "point", label: nextPointLabel(f), def: { midpoint: d.through } }, f, "p");
      else add({ type: "line", def: { perpBisector: d.through } }, f, "l");
      return;
    }
    if ((tool === "parallel" || tool === "perpendicular") && picks.length === 0) {
      const id = hits.find((h) => LINEAR.includes(kindOf(h)!));
      if (id) setPicks([id]);
      else setMessage("Pick a line or segment first.");
      return;
    }
    const { g, id } = pointAt(f, ev, p);
    const next = [...picks, id];
    if (tool === "polygon") {
      if (picks.length >= 3 && id === picks[0]) {
        let h = g;
        const sides: string[] = [];
        for (let i = 0; i < picks.length; i++) {
          const [a, b] = [picks[i]!, picks[(i + 1) % picks.length]!];
          const existing = h.objects.find((o) => o.type === "segment" && "through" in o.def && Array.isArray(o.def.through) && o.def.through.includes(a) && o.def.through.includes(b));
          if (existing) sides.push(existing.id);
          else {
            const sid = uid(h, "s");
            h = withObject(h, { id: sid, type: "segment", def: { through: [a, b] } });
            sides.push(sid);
          }
        }
        add({ type: "polygon", def: { vertices: picks }, sides }, h, "t");
        return;
      }
      if (picks.includes(id)) return;
    }
    if (g !== f) onChange(g);
    const need = tool === "angle" ? 3 : tool === "polygon" ? Infinity : 2;
    if (next.length < need) {
      setPicks(next);
      return;
    }
    const [a, b, c] = next as [string, string, string];
    if (a === b) return;
    const lineLabel = () => nextLineLabel(g);
    const defs: Partial<Record<Tool, [ObjType, Def, string, string?]>> = {
      segment: ["segment", { through: [a, b] }, "s"],
      line: ["line", { through: [a, b] }, "l"],
      ray: ["ray", { from: a, through: b }, "r"],
      circle: ["circle", { center: a, through: b }, "c"],
      midpoint: ["point", { midpoint: [a, b] }, "p", nextPointLabel(g)],
      bisector: ["line", { perpBisector: [a, b] }, "l"],
      parallel: ["line", { parallelTo: a, through: b }, "l", lineLabel()],
      perpendicular: ["line", { perpendicularTo: a, through: b }, "l", lineLabel()],
      angle: ["angle", { vertex: b, arms: [a, c] }, "g"],
    };
    const d = defs[tool];
    if (d) add({ type: d[0], def: d[1], ...(d[3] ? { label: d[3] } : {}) }, g, d[2]);
  };

  const down = (e: ReactPointerEvent<SVGSVGElement>) => {
    e.preventDefault(); // keeps the caret where it is (SPEC-011 §4.4)
    e.stopPropagation();
    const p = at(e);
    if (!readOnly && (tool === "move" || tool === "dimension")) {
      // A dimension's value: click it to type a new one.
      const r = svgWrap.current!.getBoundingClientRect();
      const [sx, sy] = [e.clientX - r.left, e.clientY - r.top];
      const label = shapes.find((s) => s.t === "label" && s.kind === "dim" && sx >= s.p[0] - 3 && sx <= s.p[0] + s.text.length * 7 + 3 && sy >= s.p[1] - 13 && sy <= s.p[1] + 4);
      const c = label && f.constraints.find((x) => x.id === label.ref);
      if (c) {
        editDimension(c, false);
        return;
      }
    }
    if (tool !== "move") {
      if (!readOnly) act(p);
      return;
    }
    const hit = hitTest(f, ev, p, tol)[0] ?? null;
    if (!readOnly && kindOf(hit ?? undefined) !== "point") {
      // A label (or a note): drag it somewhere easier to read.
      const r = svgWrap.current!.getBoundingClientRect();
      const [sx, sy] = [e.clientX - r.left, e.clientY - r.top];
      const label = shapes.find(
        (s) => s.t === "label" && s.ref && (!s.kind || s.kind === "note") && sx >= s.p[0] - 3 && sx <= s.p[0] + s.text.length * 7.5 + 3 && sy >= s.p[1] - 14 && sy <= s.p[1] + 4,
      );
      const owner = label && f.objects.find((x) => x.id === label.ref);
      if (owner) {
        try {
          e.currentTarget.setPointerCapture(e.pointerId);
        } catch {
          /* synthetic events have no pointer */
        }
        drag.current = { id: null, start: p, center: f.view.center, moved: false, hit: owner.id, label: { screen: [sx, sy], from: owner.labelAt ?? [0, 0] } };
        return;
      }
    }
    const o = f.objects.find((x) => x.id === hit);
    const draggable = !readOnly && o && ("free" in o.def || "on" in o.def);
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      /* synthetic events have no pointer */
    }
    drag.current = { id: draggable ? o!.id : null, start: p, center: f.view.center, moved: false, hit };
  };

  const move = (e: ReactPointerEvent<SVGSVGElement>) => {
    const p = at(e);
    const d = drag.current;
    if (!d) {
      setHover(hitTest(f, ev, p, tol)[0] ?? null);
      return;
    }
    if (!d.moved && Math.hypot(p[0] - d.start[0], p[1] - d.start[1]) * view.k < 3) return;
    d.moved = true;
    if (d.label && d.hit) {
      const r = svgWrap.current!.getBoundingClientRect();
      moveLabel(d.hit, [Math.round(d.label.from[0] + e.clientX - r.left - d.label.screen[0]), Math.round(d.label.from[1] + e.clientY - r.top - d.label.screen[1])]);
    } else if (d.id) {
      placePoint(d.id, p);
    } else {
      // Pan the view.
      const r = svgWrap.current!.getBoundingClientRect();
      const now = [e.clientX - r.left, e.clientY - r.top];
      const startScreen = [view.w / 2 + (d.start[0] - d.center[0]) * view.k, view.h / 2 - (d.start[1] - d.center[1]) * view.k];
      onChange({ ...f, view: { ...f.view, center: [d.center[0] - (now[0]! - startScreen[0]!) / view.k, d.center[1] + (now[1]! - startScreen[1]!) / view.k] } });
    }
  };

  /** Puts a part's label (and its note) `at` px from its usual place. */
  const moveLabel = (id: string, at: Vec) =>
    onChange({
      ...f,
      objects: f.objects.map((o) => {
        if (o.id !== id) return o;
        const { labelAt: _, ...rest } = o;
        return at[0] || at[1] ? { ...rest, labelAt: at } : rest;
      }),
    });

  /** Sets what is written at a part (its note, or its size). */
  const setNote = (id: string, change: { note?: string; showSize?: boolean }) =>
    onChange({
      ...f,
      objects: f.objects.map((o) => {
        if (o.id !== id) return o;
        const next: GeoObject = { ...o, ...change };
        if (!next.note?.trim()) delete next.note;
        else next.note = next.note.trim();
        if (!next.showSize) delete next.showSize;
        return next;
      }),
    });

  /** Moves a free point (or a point on a line or circle, along it) to `p`; with constraints, as
   *  near `p` as they allow, the rest of the figure moving to keep them. */
  const placePoint = (id: string, p: Vec) => {
    if (f.constraints.length) {
      const r = solve(f, { drag: { id, to: snapTo(p) }, prev: last.current });
      if (!r.ok) return;
      const gev = evaluate(r.figure, last.current);
      onChange({
        ...r.figure,
        objects: r.figure.objects.map((o) => ("intersect" in o.def && gev.branches.has(o.id) && gev.branches.get(o.id) !== o.def.branch ? { ...o, def: { ...o.def, branch: gev.branches.get(o.id)! } } : o)),
      });
      return;
    }
    const g: Figure = {
      ...f,
      objects: f.objects.map((o) => {
        if (o.id !== id) return o;
        if ("free" in o.def) return { ...o, def: { free: snapTo(p) } };
        if ("on" in o.def) {
          const host = ev.vals.get(o.def.on);
          const t = host ? paramOf(host, p) : null;
          return t === null ? o : { ...o, def: { on: o.def.on, t } };
        }
        return o;
      }),
    };
    // Crossings take the solution nearest where they were (continuity) and keep it.
    const gev = evaluate(g, last.current);
    onChange({
      ...g,
      objects: g.objects.map((o) => ("intersect" in o.def && gev.branches.has(o.id) && gev.branches.get(o.id) !== o.def.branch ? { ...o, def: { ...o.def, branch: gev.branches.get(o.id)! } } : o)),
    });
  };

  /** The keyboard (SPEC-011 §10): arrows walk the parts, Shift+arrows move a point, Enter puts
   *  the part in the line being written, M measures it, Delete deletes it, Escape lets go. */
  const keys = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (e.target !== e.currentTarget) return;
    const order = walkOrder(f);
    const say = (id: string | null, extra = "") => {
      setSelected(id);
      setSpoken(id ? `${speakPart(f, ev, id)}${extra}. ${order.indexOf(id) + 1} of ${order.length}.` : "Nothing selected.");
    };
    const i = selected ? order.indexOf(selected) : -1;
    const arrow = { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key] as Vec | undefined;
    if (arrow && e.altKey) {
      const o = f.objects.find((x) => x.id === selected);
      if (readOnly || !o) return;
      e.preventDefault();
      const at = o.labelAt ?? [0, 0];
      moveLabel(o.id, [at[0] + arrow[0] * 4, at[1] - arrow[1] * 4]);
      setSpoken(`Moved the label of ${nameOf(f, o.id)}.`);
      return;
    }
    if (arrow && e.shiftKey) {
      const o = f.objects.find((x) => x.id === selected);
      const v = selected ? ev.vals.get(selected) : undefined;
      if (readOnly || !o || !v || v.k !== "pt" || !("free" in o.def || "on" in o.def)) return;
      e.preventDefault();
      const step = e.ctrlKey ? 1 : SNAP;
      placePoint(o.id, [v.p[0] + arrow[0] * step, v.p[1] + arrow[1] * step]);
      return;
    }
    if (arrow && !e.ctrlKey && !e.altKey && !e.metaKey) {
      if (!order.length) return;
      e.preventDefault();
      const next = e.key === "ArrowRight" || e.key === "ArrowDown" ? (i + 1) % order.length : i <= 0 ? order.length - 1 : i - 1;
      say(order[next]!);
    } else if (e.key === "Home" || e.key === "End") {
      if (!order.length) return;
      e.preventDefault();
      say(order[e.key === "Home" ? 0 : order.length - 1]!);
    } else if (e.key === "Escape" && selected) {
      e.preventDefault();
      say(null);
    } else if (e.key === "Enter" && selected) {
      e.preventDefault();
      if (lastField?.isConnected) {
        lastField.focus();
        if (insert(selected)) return;
      }
      setSpoken("Put the caret in a calculation or a proof cell first, then come back and press Enter.");
    } else if ((e.key === "m" || e.key === "M") && selected && !readOnly && measureFor(f, selected)) {
      e.preventDefault();
      if (!f.measures.some((m) => m.of === selected)) onChange(withMeasure(f, selected));
      setSpoken(`Measured: ${measureFor(f, selected)!.name}.`);
    } else if ((e.key === "Delete" || e.key === "Backspace") && selected && !readOnly) {
      e.preventDefault();
      const name = nameOf(f, selected);
      onChange(removeObject(f, selected));
      setSelected(null);
      setSpoken(`Deleted ${name}.`);
    }
  };

  const up = () => {
    const d = drag.current;
    drag.current = null;
    if (!d || d.moved) return;
    if (d.hit && insert(d.hit)) return;
    setSelected(d.hit);
  };

  const zoom = (k: number) => onChange({ ...f, view: { ...f.view, scale: Math.min(20000, Math.max(100, f.view.scale * k)) } });
  const fit = () => {
    const pts = [...ev.vals.values()].flatMap((v) => (v.k === "pt" ? [v.p] : v.k === "circle" ? [[v.c[0] - v.r, v.c[1] - v.r] as Vec, [v.c[0] + v.r, v.c[1] + v.r] as Vec] : []));
    if (!pts.length) return;
    const xs = pts.map((p) => p[0]);
    const ys = pts.map((p) => p[1]);
    const [w, h] = [Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)];
    const k = Math.min((width - 60) / Math.max(w, 1e-6), (f.height - 60) / Math.max(h, 1e-6));
    const scale = Math.min(20000, Math.max(100, k * 26.458333));
    onChange({ ...f, view: { center: [(Math.max(...xs) + Math.min(...xs)) / 2, (Math.max(...ys) + Math.min(...ys)) / 2], scale } });
  };

  const sel = f.objects.find((o) => o.id === selected);
  const rename = (o: GeoObject, to: string) => {
    const label = to.trim();
    if (!label || label === o.label) return;
    const other = f.objects.find((x) => x.label === label);
    // Labels are unique: taking one that is in use swaps the two (SPEC-011 §2.3).
    onChange({
      ...f,
      objects: f.objects.map((x) => (x.id === o.id ? { ...x, label } : other && x.id === other.id ? { ...x, ...(o.label ? { label: o.label } : {}) } : x)),
    });
    if (o.label) onRename?.(o.label, label);
    setMessage(other ? `Swapped labels with the other ${label}.` : null);
  };

  const unit = f.units?.length[0];
  const hot = new Set([...(highlight ?? []), ...(hover ? [hover] : [])]);
  return (
    <div className="geometry-box">
      {!readOnly && (
        <div className="geo-tools" role="toolbar" aria-label="Figure tools">
          {TOOLS.map((t) => (
            <button
              key={t.id}
              className={`geo-tool tool-${t.id}${tool === t.id ? " on" : ""}`}
              title={t.name}
              aria-label={t.name}
              aria-pressed={tool === t.id}
              onPointerDown={(e) => e.preventDefault()}
              onClick={() => {
                setTool(t.id);
                setPicks([]);
                setMessage(null);
                setDimEdit(null);
              }}
            >
              {t.icon}
            </button>
          ))}
          <span className="geo-constraint-tools" role="group" aria-label="Constraints">
            {CONSTRAINT_TOOLS.map((t) => (
              <button
                key={t.id}
                className={`geo-tool tool-${t.id}${tool === t.id ? " on" : ""}`}
                title={t.name}
                aria-label={t.name}
                aria-pressed={tool === t.id}
                onPointerDown={(e) => e.preventDefault()}
                onClick={() => {
                  setTool(t.id);
                  setPicks([]);
                  setMessage(null);
                  setDimEdit(null);
                }}
              >
                {t.icon}
              </button>
            ))}
          </span>
          <span className="geo-zoom">
            <button title="Zoom in" aria-label="Zoom in" onPointerDown={(e) => e.preventDefault()} onClick={() => zoom(1.25)}>
              +
            </button>
            <button title="Zoom out" aria-label="Zoom out" onPointerDown={(e) => e.preventDefault()} onClick={() => zoom(0.8)}>
              −
            </button>
            <button title="Fit the figure in the box" onPointerDown={(e) => e.preventDefault()} onClick={fit}>
              Fit
            </button>
          </span>
        </div>
      )}
      <div
        ref={svgWrap}
        className={`geo-canvas tool-${tool}`}
        style={{ height: f.height }}
        tabIndex={0}
        role="application"
        aria-roledescription="figure"
        aria-label={`Figure. Arrow keys walk its parts${readOnly ? "" : ", Shift+arrows move a point, Alt+arrows move its label, M measures, Delete deletes"}, Enter writes the part in your line.`}
        aria-describedby={descId}
        onKeyDown={keys}
      >
        <svg
          className="geo-input"
          width={width}
          height={f.height}
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
          onPointerLeave={() => setHover(null)}
          onMouseDown={(e) => e.preventDefault()}
          aria-hidden="true"
        />
        <FigureSvg shapes={shapes} width={width} height={f.height} label={description} hot={hot} picked={new Set([...picks, ...(selected ? [selected] : [])])} />
      </div>
      <div className="geo-foot">
        <span className="geo-hint">
          {message ??
            (tool === "move"
              ? readOnly
                ? "Click a part to put it in the line you are writing."
                : "Drag a point; drag the background to pan. Click a part while writing a calculation or proof to put it there."
              : step.steps[Math.min(picks.length, step.steps.length - 1)])}
          {ev.undefined.size > 0 && <span className="geo-undefined"> · {[...ev.undefined].map((id) => nameOf(f, id)).join(", ")} undefined here</span>}
        </span>
        {sel && (
          <span className="geo-selected">
            {sel.type} <b>{nameOf(f, sel.id)}</b>
            {!readOnly && (sel.type === "point" || sel.type === "line" || sel.type === "circle") && (
              <input
                key={sel.id + (sel.label ?? "")}
                className="geo-rename"
                aria-label={`Rename ${nameOf(f, sel.id)}`}
                defaultValue={sel.label ?? ""}
                size={3}
                onKeyDown={(e) => e.key === "Enter" && rename(sel, e.currentTarget.value)}
                onBlur={(e) => rename(sel, e.currentTarget.value)}
              />
            )}
            {!readOnly && measureFor(f, sel.id) && (
              <>
                <input
                  key={`note-${sel.id}-${sel.note ?? ""}`}
                  className="geo-note"
                  aria-label={`Write at ${nameOf(f, sel.id)} (like ${sel.type === "angle" ? "50°" : "x"})`}
                  title={`Write at ${nameOf(f, sel.id)}: ${sel.type === "angle" ? "50 (becomes 50°)" : "x, 7 cm"}… Enter to write it`}
                  placeholder={sel.type === "angle" ? "50°" : "x"}
                  defaultValue={sel.note ?? ""}
                  size={6}
                  onKeyDown={(e) => e.key === "Enter" && setNote(sel.id, { note: e.currentTarget.value })}
                  onBlur={(e) => e.currentTarget.value !== (sel.note ?? "") && setNote(sel.id, { note: e.currentTarget.value })}
                />
                <label className="geo-show-size" title="Write its size on the figure (it follows a drag)">
                  <input type="checkbox" checked={!!sel.showSize} onChange={(e) => setNote(sel.id, { showSize: e.target.checked })} />
                  size
                </label>
              </>
            )}
            {!readOnly && sel.labelAt && (
              <button className="ghost" title="Put its label back in the usual place" onClick={() => moveLabel(sel.id, [0, 0])}>
                label back
              </button>
            )}
            {!readOnly && measureFor(f, sel.id) && !f.measures.some((m) => m.of === sel.id) && (
              <button className="ghost" onClick={() => onChange(withMeasure(f, sel.id))}>
                measure
              </button>
            )}
            {!readOnly && (
              <button
                className="ghost"
                onClick={() => {
                  onChange(removeObject(f, sel.id));
                  setSelected(null);
                }}
              >
                delete
              </button>
            )}
          </span>
        )}
      </div>
      {dimEdit && !readOnly && (
        <form
          className="geo-dimension"
          onSubmit={(e) => {
            e.preventDefault();
            applyDimension();
          }}
        >
          <label>
            {constraintText(f, { ...dimEdit.c, value: 0 }).replace(/ = .*$/, "")} =
            <input
              autoFocus
              className="geo-dimension-value"
              aria-label={`Value of ${constraintText(f, { ...dimEdit.c, value: 0 }).replace(/ = .*$/, "")}`}
              value={dimText}
              size={8}
              onChange={(e) => setDimText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") {
                  e.preventDefault();
                  setDimEdit(null);
                }
              }}
            />
          </label>
          <button type="submit">Set</button>
          <button type="button" className="ghost" onClick={() => setDimEdit(null)}>
            Cancel
          </button>
        </form>
      )}
      {f.constraints.length > 0 && (
        <div className="geo-constraints" aria-label="Constraints">
          {f.constraints.map((c) => (
            <span className="geo-constraint" key={c.id} onPointerEnter={() => setHover(c.id)} onPointerLeave={() => setHover(null)}>
              {c.value !== undefined && !readOnly ? (
                <button className="ghost geo-constraint-edit" title="Change the value" onClick={() => editDimension(c, false)}>
                  {constraintText(f, c)}
                </button>
              ) : (
                constraintText(f, c)
              )}
              {!readOnly && (
                <button className="ghost" aria-label={`Remove the constraint ${constraintText(f, c)}`} title="Remove this constraint" onClick={() => removeConstraint(c.id)}>
                  ×
                </button>
              )}
            </span>
          ))}
        </div>
      )}
      {f.measures.length > 0 && (
        <div className="geo-measures" aria-label="Measures">
          {f.measures.map((m) => {
            const x = measureValue(ev, m);
            const kind = measureFor(f, m.of)?.kind;
            const u = kind === "angle" ? "°" : unit ? ` ${unit}${kind === "area" ? "²" : ""}` : "";
            return (
              <span className="geo-measure" key={m.id}>
                <code>{m.name}</code> = {x === null ? "undefined" : `${fmt(x)}${u}`}
                {!readOnly && (
                  <button className="ghost" aria-label={`Remove the measure ${m.name}`} title="Remove this measure" onClick={() => onChange({ ...f, measures: f.measures.filter((y) => y.id !== m.id) })}>
                    ×
                  </button>
                )}
              </span>
            );
          })}
        </div>
      )}
      <p className="sr-only" id={descId}>
        {description}
      </p>
      <p className="sr-only" aria-live="polite">
        {spoken}
      </p>
      {!readOnly && (
        <div
          className="geo-resize"
          title="Drag to change the height"
          onPointerDown={(e) => {
            e.preventDefault();
            const y0 = e.clientY;
            const h0 = f.height;
            const onMove = (ev2: PointerEvent) => onChange({ ...f, height: Math.max(120, Math.min(1200, Math.round((h0 + ev2.clientY - y0) / 10) * 10)) });
            const onUp = () => {
              window.removeEventListener("pointermove", onMove);
              window.removeEventListener("pointerup", onUp);
            };
            window.addEventListener("pointermove", onMove);
            window.addEventListener("pointerup", onUp);
          }}
        />
      )}
    </div>
  );
}
