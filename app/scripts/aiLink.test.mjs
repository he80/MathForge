// Attached mode (BLUEPRINT §1.6): `node --test scripts/aiLink.test.mjs`. An AI client's change is
// applied as what it changed, on top of the page as it is now; accept and reject; an AI change is
// one undo step of its own.
import { test } from "node:test";
import assert from "node:assert/strict";
import { accepted, fromBase64, isDraft, mergeAi, rejected, toBase64 } from "../src/aiLink.ts";
import { emptyHistory, record, undo } from "../src/history.ts";

const box = (id, text, extra = {}) => ({ id, x: 0, y: 0, w: 300, text, ...extra });
const ai = (previous) => ({ type: "ai", client: "test", accepted: false, ...(previous === undefined ? {} : { previous }) });

test("the client's change lands on the page as it is now", () => {
  const before = [box("a", "L = 2 m"), box("b", "q = 3 kN/m"), box("c", "old")];
  const after = [box("a", "L = 2 m"), box("b", "q = 4 kN/m", { origin: ai("q = 3 kN/m") }), box("n", "M = q·L²/8 ==", { origin: ai() })];
  // Meanwhile the user typed in `a` and added `u`.
  const current = [box("a", "L = 2.5 m"), box("b", "q = 3 kN/m"), box("c", "old"), box("u", "mine")];
  const out = mergeAi(current, before, after);
  assert.deepEqual(
    out.map((b) => [b.id, b.text]),
    [
      ["a", "L = 2.5 m"],
      ["b", "q = 4 kN/m"],
      ["n", "M = q·L²/8 =="],
      ["u", "mine"],
    ],
  );
  assert.deepEqual(out.filter(isDraft).map((b) => b.id), ["b", "n"]);
});

test("accept keeps a draft, reject removes it or puts the old text back", () => {
  const changed = box("b", "q = 4 kN/m", { origin: ai("q = 3 kN/m") });
  const added = box("n", "M ==", { origin: ai() });
  assert.deepEqual(accepted(changed).origin, { type: "ai", client: "test", accepted: true });
  assert.equal(isDraft(accepted(added)), false);
  const back = rejected(changed);
  assert.equal(back.text, "q = 3 kN/m");
  assert.equal(back.origin, undefined);
  assert.equal(rejected(added), null);
});

test("an AI change is one undo step, labelled as such", () => {
  const h = emptyHistory();
  const p0 = [box("a", "x = 1")];
  const p1 = [box("a", "x = 12")];
  const p2 = [box("a", "x = 12"), box("n", "y = x ==", { origin: ai() })];
  record(h, p0, p1, 1000);
  record(h, p1, p2, 1100, "ai");
  assert.equal(h.past.length, 2);
  assert.equal(h.past[1].actor, "ai");
  assert.equal(h.past[1].label, "AI edit");
  assert.deepEqual(undo(h, p2), p1);
});

test("base64 both ways", () => {
  const bytes = new Uint8Array(70000).map((_, i) => (i * 31) & 255);
  assert.deepEqual(fromBase64(toBase64(bytes)), bytes);
  assert.equal(toBase64(new TextEncoder().encode("foobar")), "Zm9vYmFy");
});
