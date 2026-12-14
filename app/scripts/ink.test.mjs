// Handwriting (SPEC-001 §2.5, §10.4): `node --test scripts/ink.test.mjs`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { decodeStrokes, encodeStrokes, inkBands, pathOf, strokeNear } from "../src/ink.ts";

const LU = 26.458333;
const pen = (id, pts, extra = {}) => ({ id, tool: "pen", color: "#2f6fdb", width: 2.5, pts, ...extra });

test("the stroke stream: written and read back, in lu", () => {
  const strokes = [
    pen("01JDX6Z5K3V8Q4M2N7P9R0S1T2", [[10, 20], [12.5, 24], [30, 20.25], [8, 3]], { pressure: [0.2, 0.5, 1, 0] }),
    { id: "01JDX6Z5K3V8Q4M2N7P9R0S1T3", tool: "highlighter", color: "#f5d90a", width: 2.5, pts: [[100, 100]] },
  ];
  const bytes = encodeStrokes(strokes, LU);
  assert.deepEqual([...bytes.slice(0, 4)], [0x4c, 0x4d, 0x53, 0x54], "magic LMST");
  assert.equal(bytes[4] | (bytes[5] << 8), 1, "version 1");
  const back = decodeStrokes(bytes, LU);
  assert.equal(back.length, 2);
  assert.equal(back[0].id, strokes[0].id);
  assert.equal(back[1].id, strokes[1].id);
  assert.equal(back[1].tool, "highlighter");
  assert.equal(back[0].color, "#2f6fdb");
  for (let i = 0; i < 4; i++) {
    assert.ok(Math.abs(back[0].pts[i][0] - strokes[0].pts[i][0]) < 0.05 && Math.abs(back[0].pts[i][1] - strokes[0].pts[i][1]) < 0.05, `point ${i}`);
    assert.ok(Math.abs(back[0].pressure[i] - strokes[0].pressure[i]) < 0.001, `pressure ${i}`);
  }
  assert.ok(Math.abs(back[0].width - 2.5) < 0.05);
  assert.equal(back[1].pressure, undefined);
});

test("a stroke with channels this reader doesn't know is skipped by its length", () => {
  const bytes = encodeStrokes([pen("01JDX6Z5K3V8Q4M2N7P9R0S1T2", [[0, 0], [5, 5]]), pen("01JDX6Z5K3V8Q4M2N7P9R0S1T4", [[1, 1], [2, 2]])], LU);
  // The first stroke's channels byte: header (14) + tool (8) + ULID (16) + byteLen (4) + toolIndex (1) + count (1).
  const at = 14 + 8 + 16 + 4 + 2;
  assert.equal(bytes[at], 0);
  bytes[at] = 0x40;
  const back = decodeStrokes(bytes, LU);
  assert.deepEqual(back.map((s) => s.id), ["01JDX6Z5K3V8Q4M2N7P9R0S1T4"]);
  assert.throws(() => decodeStrokes(bytes.slice(0, 30), LU), /ends early/);
  assert.throws(() => decodeStrokes(new Uint8Array([1, 2, 3, 4, 5, 6]), LU), /not a stroke stream/);
});

test("ink for print and exports: bands by height; the eraser; smooth paths", () => {
  const a = pen("A", [[10, 10], [60, 20]]);
  const b = pen("B", [[200, 25], [260, 40]]);
  const c = pen("C", [[10, 300], [50, 310]]);
  const bands = inkBands([c, a, b]);
  assert.equal(bands.length, 2);
  assert.deepEqual(bands[0].strokes.map((s) => s.id), ["A", "B"]);
  assert.ok(bands[0].x < 10 && bands[0].x + bands[0].w > 260);
  assert.ok(strokeNear(a, [35, 16], 3));
  assert.ok(!strokeNear(a, [35, 40], 3));
  assert.match(pathOf([[0, 0], [10, 10], [20, 0]]), /^M0 0Q10 10 15 5L20 0$/);
  assert.match(pathOf([[5, 5]]), /^M5 5l0.01 0$/);
});
