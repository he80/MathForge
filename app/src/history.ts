// Page-wide undo/redo (BLUEPRINT M1 "undo/redo"): snapshots of the page's boxes. Every change of
// the page is recorded in one place, whatever made it (typing, the Inputs panel, Alt+drag,
// plot settings, dragging, deleting, AI accepts …). Rapid changes to the same boxes merge into
// one step, as a typing burst or a drag is one thing to undo.

/** How changes merge: same kind and boxes, less than `PAUSE_MS` apart, and a step lasting at
 *  most `STEP_MS` (moves merge however long the drag). */
export const PAUSE_MS = 1000;
export const STEP_MS = 4000;
const LIMIT = 200;

export interface History<T> {
  past: T[];
  future: T[];
  /** Kind and boxes of the step being extended. */
  key: string | null;
  firstAt: number;
  lastAt: number;
}

export const emptyHistory = <T,>(): History<T> => ({ past: [], future: [], key: null, firstAt: 0, lastAt: 0 });

/** Records that the page changed from `before`, a change described by `key`, at `now`. */
export function record<T>(h: History<T>, before: T, key: string, now: number): void {
  const merge =
    h.key === key && now - h.lastAt < PAUSE_MS && (key.startsWith("move:") || now - h.firstAt < STEP_MS);
  h.future = [];
  h.lastAt = now;
  if (merge) return; // the snapshot from the start of this step is already saved
  h.past.push(before);
  if (h.past.length > LIMIT) h.past.shift();
  h.key = key;
  h.firstAt = now;
}

/** Steps back: returns the page to show, or null when there is nothing to undo. */
export function undo<T>(h: History<T>, current: T): T | null {
  const prev = h.past.pop();
  if (prev === undefined) return null;
  h.future.push(current);
  h.key = null;
  return prev;
}

/** Steps forward again after an undo. */
export function redo<T>(h: History<T>, current: T): T | null {
  const next = h.future.pop();
  if (next === undefined) return null;
  h.past.push(current);
  h.key = null;
  return next;
}

interface BoxLike {
  id: string;
  x: number;
  y: number;
  w: number;
  text: string;
}

/** What changed between two versions of the page: `text:`, `move:` or `edit:` and the boxes. */
export function changeKey(before: BoxLike[], after: BoxLike[]): string {
  const old = new Map(before.map((b) => [b.id, b]));
  const ids = new Set([...before.map((b) => b.id), ...after.map((b) => b.id)]);
  if (before.length !== after.length || after.some((b) => !old.has(b.id))) {
    return `edit:${[...ids].sort().join(",")}`;
  }
  const changed = after.filter((b) => old.get(b.id) !== b);
  const textOnly = changed.every((b) => {
    const o = old.get(b.id)!;
    return o.x === b.x && o.y === b.y && o.w === b.w && o.text !== b.text;
  });
  const moveOnly = changed.every((b) => {
    const o = old.get(b.id)!;
    return o.text === b.text;
  });
  const kind = textOnly ? "text" : moveOnly ? "move" : "edit";
  return `${kind}:${changed.map((b) => b.id).sort().join(",")}`;
}

/** The first place where two texts differ (to put the caret after an undo). */
export function firstDifference(a: string, b: string): number {
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  return i;
}
