// Page-wide undo/redo (BLUEPRINT M1 "undo/redo") as an op log (SPEC-001 §9): each change of the
// page is recorded as a transaction of notebook-level ops (create, delete, move, set props, a
// text splice, reorder), each with its inverse. Every change of the page is recorded in one
// place, whatever made it (typing, the Inputs panel, Alt+drag, plot settings, dragging,
// deleting, AI accepts …): the ops are the difference between the page before and after. Rapid
// changes to the same boxes merge into one transaction, as a typing burst or a drag is one
// thing to undo. Undo applies the inverse ops in reverse order to the page as it is.

/** How changes merge: same kind and boxes, less than `PAUSE_MS` apart, and a transaction
 *  lasting at most `STEP_MS` (moves merge however long the drag). */
export const PAUSE_MS = 1000;
export const STEP_MS = 4000;
const LIMIT = 200;

/** What the history needs of a box: an id, a place, a width and text; other fields are props. */
export interface BoxLike {
  id: string;
  x: number;
  y: number;
  w: number;
  text: string;
}

/** A notebook-level op (SPEC-001 §9.3). Each carries what its inverse needs. */
export type Op<T extends BoxLike> =
  /** CreateRegion(snapshot) at `index` in the page's list. */
  | { op: "create"; box: T; index: number }
  /** DeleteRegion(id) → snapshot, from `index`. */
  | { op: "delete"; box: T; index: number }
  /** MoveRegion(id, anchor) → old anchor (place and width). */
  | { op: "move"; id: string; from: Anchor; to: Anchor }
  /** SetRegionProps(id, patch) → old values (`undefined`: absent). */
  | { op: "props"; id: string; from: Record<string, unknown>; to: Record<string, unknown> }
  /** Splice of the box's text: `removed` at `start` replaced by `inserted`. */
  | { op: "splice"; id: string; start: number; removed: string; inserted: string }
  /** The page's list reordered (the order of ids). */
  | { op: "order"; from: string[]; to: string[] };

export interface Anchor {
  x: number;
  y: number;
  w: number;
}

/** The undo unit (SPEC-001 §9.3). */
export interface Transaction<T extends BoxLike> {
  txId: string;
  /** `user`, or `ai` when it adds an AI-drafted box (an MCP client's insert). */
  actor: "user" | "ai";
  time: number;
  /** What it did, for the Undo button: `typing`, `move`, `delete box` … */
  label: string;
  ops: Op<T>[];
}

export interface History<T extends BoxLike> {
  past: Transaction<T>[];
  future: Transaction<T>[];
  /** Kind and boxes of the transaction being extended. */
  key: string | null;
  firstAt: number;
  lastAt: number;
}

export const emptyHistory = <T extends BoxLike>(): History<T> => ({ past: [], future: [], key: null, firstAt: 0, lastAt: 0 });

const ANCHOR = ["x", "y", "w"] as const;
const OWN = new Set(["id", "x", "y", "w", "text"]);

/** Props of a box: every field but its id, place, width and text. */
function props(b: BoxLike): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(b)) if (!OWN.has(k)) out[k] = v;
  return out;
}

const same = (a: unknown, b: unknown) => a === b || JSON.stringify(a) === JSON.stringify(b);

/** The ops that turn `before` into `after`, in the order they apply. */
export function diff<T extends BoxLike>(before: T[], after: T[]): Op<T>[] {
  const ops: Op<T>[] = [];
  const now = new Map(after.map((b) => [b.id, b]));
  const old = new Map(before.map((b) => [b.id, b]));
  // Deletions, from the end, so each index is that of the list as it is then.
  for (let i = before.length - 1; i >= 0; i--) {
    const b = before[i]!;
    if (!now.has(b.id)) ops.push({ op: "delete", box: b, index: i });
  }
  // Changes to boxes on both.
  for (const b of after) {
    const o = old.get(b.id);
    if (!o || o === b) continue;
    if (ANCHOR.some((k) => o[k] !== b[k])) {
      ops.push({ op: "move", id: b.id, from: { x: o.x, y: o.y, w: o.w }, to: { x: b.x, y: b.y, w: b.w } });
    }
    if (o.text !== b.text) {
      let start = 0;
      while (start < o.text.length && start < b.text.length && o.text[start] === b.text[start]) start++;
      let end = 0;
      while (
        end < o.text.length - start &&
        end < b.text.length - start &&
        o.text[o.text.length - 1 - end] === b.text[b.text.length - 1 - end]
      ) {
        end++;
      }
      ops.push({
        op: "splice",
        id: b.id,
        start,
        removed: o.text.slice(start, o.text.length - end),
        inserted: b.text.slice(start, b.text.length - end),
      });
    }
    const [po, pb] = [props(o), props(b)];
    const from: Record<string, unknown> = {};
    const to: Record<string, unknown> = {};
    for (const k of new Set([...Object.keys(po), ...Object.keys(pb)])) {
      if (!same(po[k], pb[k])) {
        from[k] = po[k];
        to[k] = pb[k];
      }
    }
    if (Object.keys(to).length > 0) ops.push({ op: "props", id: b.id, from, to });
  }
  // The order of the boxes on both, if it changed.
  const kept = before.filter((b) => now.has(b.id)).map((b) => b.id);
  const order = after.filter((b) => old.has(b.id)).map((b) => b.id);
  if (kept.some((id, i) => id !== order[i])) ops.push({ op: "order", from: kept, to: order });
  // Creations, from the start, so each lands at its index in `after`.
  after.forEach((b, i) => {
    if (!old.has(b.id)) ops.push({ op: "create", box: b, index: i });
  });
  return ops;
}

/** The op that undoes `o`. */
export function inverse<T extends BoxLike>(o: Op<T>): Op<T> {
  switch (o.op) {
    case "create":
      return { op: "delete", box: o.box, index: o.index };
    case "delete":
      return { op: "create", box: o.box, index: o.index };
    case "move":
      return { op: "move", id: o.id, from: o.to, to: o.from };
    case "props":
      return { op: "props", id: o.id, from: o.to, to: o.from };
    case "splice":
      return { op: "splice", id: o.id, start: o.start, removed: o.inserted, inserted: o.removed };
    case "order":
      return { op: "order", from: o.to, to: o.from };
  }
}

/** Applies one op to a page (a new list; boxes it changes are new objects). */
export function apply<T extends BoxLike>(page: T[], o: Op<T>): T[] {
  const edit = (id: string, f: (b: T) => T) => page.map((b) => (b.id === id ? f(b) : b));
  switch (o.op) {
    case "create": {
      const out = page.slice();
      out.splice(Math.min(o.index, out.length), 0, o.box);
      return out;
    }
    case "delete":
      return page.filter((b) => b.id !== o.box.id);
    case "move":
      return edit(o.id, (b) => ({ ...b, ...o.to }));
    case "splice":
      return edit(o.id, (b) => ({
        ...b,
        text: b.text.slice(0, o.start) + o.inserted + b.text.slice(o.start + o.removed.length),
      }));
    case "props":
      return edit(o.id, (b) => {
        const out = { ...b } as Record<string, unknown>;
        for (const [k, v] of Object.entries(o.to)) {
          if (v === undefined) delete out[k];
          else out[k] = v;
        }
        return out as unknown as T;
      });
    case "order": {
      const byId = new Map(page.map((b) => [b.id, b]));
      const moved = new Set(o.to);
      const queue = o.to.map((id) => byId.get(id)).filter((b): b is T => b !== undefined);
      // The boxes in `to` take the places those boxes had, in their new order.
      return page.map((b) => (moved.has(b.id) ? queue.shift()! : b));
    }
  }
}

/** What a change is, for merging: `text:`, `move:` or `edit:` and the boxes. */
export function changeKey<T extends BoxLike>(ops: Op<T>[]): string {
  const ids = new Set<string>();
  for (const o of ops) {
    if (o.op === "create" || o.op === "delete") ids.add(o.box.id);
    else if (o.op !== "order") ids.add(o.id);
  }
  const list = [...ids].sort().join(",");
  if (ops.every((o) => o.op === "splice")) return `text:${list}`;
  if (ops.every((o) => o.op === "move")) return `move:${list}`;
  return `edit:${list}`;
}

/** What a transaction did, in a few words. */
function labelOf<T extends BoxLike>(ops: Op<T>[]): string {
  const kinds = new Set(ops.map((o) => o.op));
  if (kinds.size === 1) {
    const only = [...kinds][0]!;
    const n = ops.length;
    if (only === "splice") return "typing";
    if (only === "move") return "move";
    if (only === "create") return n > 1 ? `add ${n} boxes` : "add box";
    if (only === "delete") return n > 1 ? `delete ${n} boxes` : "delete box";
    if (only === "props") return "change";
    if (only === "order") return "reorder";
  }
  return "edit";
}

const isAi = (b: unknown) => (b as { origin?: { type?: string } }).origin?.type === "ai";

let counter = 0;
const txId = (now: number) => `${now.toString(36)}-${(counter++).toString(36)}`;

/** Records that the page changed from `before` to `after` at `now`: a transaction, or more ops
 *  in the one being extended. Returns false if nothing changed. */
export function record<T extends BoxLike>(h: History<T>, before: T[], after: T[], now: number, by?: "ai"): boolean {
  const ops = diff(before, after);
  if (ops.length === 0) return false;
  // A change an AI client sent (attached mode) is one step of its own.
  const key = by === "ai" ? `ai:${txId(now)}` : changeKey(ops);
  const last = h.past[h.past.length - 1];
  const merge =
    last !== undefined &&
    h.key === key &&
    now - h.lastAt < PAUSE_MS &&
    (key.startsWith("move:") || now - h.firstAt < STEP_MS);
  h.future = [];
  h.lastAt = now;
  const actor = by === "ai" || ops.some((o) => o.op === "create" && isAi(o.box)) ? "ai" : "user";
  if (merge) {
    last.ops.push(...ops);
    if (actor === "ai") last.actor = "ai";
    return true;
  }
  h.past.push({ txId: txId(now), actor, time: now, label: by === "ai" ? "AI edit" : labelOf(ops), ops });
  if (h.past.length > LIMIT) h.past.shift();
  h.key = key;
  h.firstAt = now;
  return true;
}

/** Steps back: the page with the last transaction undone, or null when there is none. */
export function undo<T extends BoxLike>(h: History<T>, current: T[]): T[] | null {
  const tx = h.past.pop();
  if (tx === undefined) return null;
  h.future.push(tx);
  h.key = null;
  return tx.ops.reduceRight((page, o) => apply(page, inverse(o)), current);
}

/** Steps forward again after an undo. */
export function redo<T extends BoxLike>(h: History<T>, current: T[]): T[] | null {
  const tx = h.future.pop();
  if (tx === undefined) return null;
  h.past.push(tx);
  h.key = null;
  return tx.ops.reduce((page, o) => apply(page, o), current);
}

/** The label of what Undo (or Redo) would do next. */
export const nextLabel = <T extends BoxLike>(list: Transaction<T>[]) => list[list.length - 1]?.label ?? null;

/** The first place where two texts differ (to put the caret after an undo). */
export function firstDifference(a: string, b: string): number {
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  return i;
}
