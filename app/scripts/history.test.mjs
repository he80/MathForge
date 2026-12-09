// Undo as an op log (SPEC-001 §9): `node --test scripts/history.test.mjs` (Node strips the types
// from src/history.ts). Random changes of a page: the ops recorded for each turn the page
// before into the page after; undoing every transaction returns to each earlier page in turn,
// and redoing them returns to the last.
import assert from "node:assert/strict";
import { test } from "node:test";

import { PAUSE_MS, apply, diff, emptyHistory, inverse, record, redo, undo } from "../src/history.ts";

let seed = 12345;
const rand = (n) => {
  seed = (seed * 1103515245 + 12345) % 2147483648;
  return seed % n;
};
const pick = (a) => a[rand(a.length)];
let nextId = 0;
const box = () => ({
  id: `b${nextId++}`,
  kind: pick(["math", "text", "plot"]),
  x: rand(500),
  y: rand(900),
  w: 200 + rand(300),
  text: pick(["", "L = 2.5 m", "σ = F/A", "# note", "x² + 1"]),
});

/** One random change: what typing, the Inputs panel, dragging, deleting, pasting … do. */
function change(page) {
  const p = page.slice();
  const k = rand(8);
  const i = p.length ? rand(p.length) : 0;
  const b = p[i];
  if (k === 0 || !b) p.splice(rand(p.length + 1), 0, box());
  else if (k === 1) p.splice(i, 1);
  else if (k === 2) p[i] = { ...b, x: b.x + rand(40) - 20, y: b.y + rand(40) };
  else if (k === 3) {
    const at = rand(b.text.length + 1);
    p[i] = { ...b, text: b.text.slice(0, at) + pick(["a", "²", " = ", "·"]) + b.text.slice(at + rand(3)) };
  } else if (k === 4) p[i] = { ...b, origin: rand(2) ? { type: "ai", client: "test", accepted: rand(2) === 1 } : undefined };
  else if (k === 5) {
    // Several things at once: a paste of two boxes and a deletion.
    p.splice(i, 1);
    p.push(box(), box());
  } else if (k === 6 && p.length > 1) {
    // Reordered.
    const [x] = p.splice(i, 1);
    p.splice(rand(p.length + 1), 0, x);
  } else p[i] = { ...b, w: b.w + 10, text: b.text + "1", kind: pick(["math", "text"]) };
  // `origin: undefined` and no origin are the same page.
  return p.map((x) => (x.origin === undefined && "origin" in x ? (({ origin, ...rest }) => rest)(x) : x));
}

const plain = (page) => JSON.parse(JSON.stringify(page));

test("the ops of a change turn the page before into the page after, and back", () => {
  let page = [box(), box(), box()];
  for (let n = 0; n < 1000; n++) {
    const next = change(page);
    const ops = diff(page, next);
    const forward = ops.reduce(apply, page);
    assert.deepEqual(plain(forward), plain(next));
    const back = ops.reduceRight((p, o) => apply(p, inverse(o)), next);
    assert.deepEqual(plain(back), plain(page));
    page = next;
  }
});

test("undo returns to each earlier page; redo to the last", () => {
  for (let run = 0; run < 50; run++) {
    const h = emptyHistory();
    let page = [box(), box()];
    const pages = [page];
    let now = 0;
    for (let n = 0; n < 40; n++) {
      const next = change(page);
      now += PAUSE_MS * 2; // apart: one transaction each
      if (record(h, page, next, now)) pages.push(next);
      page = next;
    }
    assert.equal(h.past.length, pages.length - 1);
    let shown = page;
    for (let k = pages.length - 2; k >= 0; k--) {
      shown = undo(h, shown);
      assert.deepEqual(plain(shown), plain(pages[k]));
    }
    assert.equal(undo(h, shown), null);
    for (let k = 1; k < pages.length; k++) {
      shown = redo(h, shown);
      assert.deepEqual(plain(shown), plain(pages[k]));
    }
    assert.equal(redo(h, shown), null);
  }
});

test("a typing burst is one transaction; a pause starts another", () => {
  const h = emptyHistory();
  const a = { id: "a", kind: "math", x: 0, y: 0, w: 300, text: "" };
  let page = [a];
  let now = 1000;
  for (const t of ["L", "L ", "L =", "L = 2", "L = 25"]) {
    const next = [{ ...page[0], text: t }];
    record(h, page, next, (now += 100));
    page = next;
  }
  assert.equal(h.past.length, 1);
  assert.equal(h.past[0].label, "typing");
  assert.equal(h.past[0].actor, "user");
  const later = [{ ...page[0], text: "L = 2.5 m" }];
  record(h, page, later, now + PAUSE_MS + 1);
  assert.equal(h.past.length, 2);
  assert.deepEqual(plain(undo(h, later)), plain(page));
  // Undo, then a new change: the redo is gone.
  record(h, page, [{ ...page[0], text: "L = 3" }], now + 5 * PAUSE_MS);
  assert.equal(h.future.length, 0);
});

test("labels, actors and an unchanged page", () => {
  const h = emptyHistory();
  const a = { id: "a", kind: "math", x: 0, y: 0, w: 300, text: "x = 1" };
  assert.equal(record(h, [a], [a], 0), false);
  const ai = { id: "b", kind: "math", x: 0, y: 50, w: 300, text: "y = 2", origin: { type: "ai", client: "test", accepted: false } };
  record(h, [a], [a, ai], 10_000);
  assert.deepEqual([h.past[0].label, h.past[0].actor], ["add box", "ai"]);
  const accepted = { ...ai, origin: { ...ai.origin, accepted: true } };
  record(h, [a, ai], [a, accepted], 20_000);
  assert.deepEqual([h.past[1].label, h.past[1].actor], ["change", "user"]);
  record(h, [a, accepted], [{ ...a, x: 40 }, accepted], 30_000);
  assert.equal(h.past[2].label, "move");
  record(h, [{ ...a, x: 40 }, accepted], [accepted], 40_000);
  assert.equal(h.past[3].label, "delete box");
});
