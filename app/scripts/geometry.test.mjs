// Geometry sketch and proofs (SPEC-011 §2–§7, conformance cases G1–G10):
// `node --test scripts/geometry.test.mjs`.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  describe as describeFigure,
  draw,
  emptyFigure,
  evaluate,
  figureOf,
  hitTest,
  measureFor,
  measureLines,
  nameOf,
  nextPointLabel,
  removeObject,
  speakPart,
  walkOrder,
} from "../src/geometry/figure.ts";
import { checkProof, emptyProof, normalize, paragraphOf, proofOf, readStatement, typedSymbols } from "../src/geometry/proof.ts";

const pt = (id, label, x, y) => ({ id, type: "point", label, def: { free: [x, y] } });
const seg = (id, p, q) => ({ id, type: "segment", def: { through: [p, q] } });

/** Triangle ABC with M the midpoint of AB and the median CM. */
function isosceles() {
  const f = emptyFigure();
  f.objects = [
    pt("a", "A", 0, 0),
    pt("b", "B", 4, 0),
    pt("c", "C", 2, 3),
    { id: "m", type: "point", label: "M", def: { midpoint: ["a", "b"] } },
    seg("ab", "a", "b"),
    seg("bc", "b", "c"),
    seg("ca", "c", "a"),
    seg("cm", "c", "m"),
    { id: "t", type: "polygon", def: { vertices: ["a", "b", "c"] }, sides: ["ab", "bc", "ca"] },
  ];
  return f;
}

test("constructions follow a drag; dependents go with their parent (G2)", () => {
  const f = isosceles();
  f.measures = [{ id: "m1", of: "cm", name: "CM" }];
  assert.deepEqual(measureLines(f), ["CM = 3[cm]"]);
  f.objects[0] = pt("a", "A", -2, 0);
  const ev = evaluate(f);
  assert.deepEqual(ev.vals.get("m"), { k: "pt", p: [1, 0] });
  assert.match(measureLines(f, ev)[0], /^CM = 3\.16227766\d*\[cm\]$/);
  const g = removeObject(f, "c");
  assert.deepEqual(g.objects.map((o) => o.id), ["a", "b", "m", "ab"]);
  assert.equal(g.measures.length, 0);
  assert.equal(nextPointLabel(f), "D");
  assert.equal(nameOf(f, "t"), "△ABC");
  assert.deepEqual(measureFor(f, "t"), { kind: "area", name: "area_ABC" });
});

test("an angle measure reads as m∠ABC in degrees", () => {
  const f = isosceles();
  f.objects.push({ id: "g", type: "angle", def: { vertex: "a", arms: ["b", "c"] } });
  f.measures = [{ id: "m1", of: "g", name: measureFor(f, "g").name }];
  assert.match(measureLines(f)[0], /^m∠BAC = 56\.30993247\d*°$/);
  f.units = null;
  f.measures.push({ id: "m2", of: "ab", name: "AB" });
  assert.equal(measureLines(f)[1], "AB = 4");
});

test("a crossing keeps its side while dragging, not flipping with the branch order (G3)", () => {
  const f = emptyFigure();
  f.objects = [
    pt("o", "O", 0, 0),
    pt("r", "R", 2, 0),
    { id: "c1", type: "circle", def: { center: "o", through: "r" } },
    pt("a", "A", -3, 1),
    pt("b", "B", 3, 1),
    { id: "l", type: "line", def: { through: ["a", "b"] } },
    { id: "x", type: "point", label: "X", def: { intersect: ["l", "c1"], branch: 0 } },
  ];
  let ev = evaluate(f);
  const start = ev.vals.get("x").p;
  assert.ok(start[0] < 0);
  // A passes B: the line's direction turns round, and with it the order of the two solutions.
  for (const x of [0, 2.9, 3.1, 5]) {
    f.objects[3] = pt("a", "A", x, 1);
    ev = evaluate(f, ev.vals);
    assert.ok(ev.vals.get("x").p[0] < 0, `X jumped at A = ${x}`);
  }
  assert.equal(ev.branches.get("x"), 1);
  // Without continuity the stored branch decides, so the jump is what you'd get.
  assert.ok(evaluate({ ...f, objects: f.objects.map((o) => (o.id === "x" ? { ...o, def: { ...o.def, branch: 0 } } : o)) }).vals.get("x").p[0] > 0);
  // Circles that don't meet: undefined (W-GEO-UNDEFINED), not an error.
  f.objects[4] = pt("b", "B", 9, 5);
  f.objects[3] = pt("a", "A", 8, 5);
  assert.ok(evaluate(f).undefined.has("x"));
});

test("drawing, hit testing, description and stored form", () => {
  const f = isosceles();
  f.markup = [{ id: "k1", type: "ticks", targets: ["ca", "bc"], count: 1 }];
  const ev = evaluate(f);
  const shapes = draw(f, ev, 400);
  assert.equal(shapes.filter((s) => s.t === "dot").length, 4);
  assert.equal(shapes.filter((s) => s.t === "seg" && s.thin).length, 2);
  assert.deepEqual(shapes.filter((s) => s.t === "label").map((s) => s.text), ["A", "B", "C", "M"]);
  assert.deepEqual(hitTest(f, ev, [0.05, 0.02], 0.2)[0], "a");
  assert.deepEqual(hitTest(f, ev, [1, 1.5], 0.1), ["ca", "t"]);
  assert.equal(
    describeFigure(f),
    "M is the midpoint of AB. Segment CM. Triangle ABC. CA, BC are marked congruent.",
  );
  const back = figureOf(JSON.parse(JSON.stringify(f)));
  assert.deepEqual(back, f);
  // A reference to an object that isn't there drops the object, not the figure.
  const broken = figureOf({ objects: [...f.objects, seg("zz", "a", "nope")] });
  assert.equal(broken.objects.length, f.objects.length);
});

const step = (id, statement, reason) => ({ id, statement, reason });

test("a complete SSS proof, last step in a symmetric form (G10)", () => {
  const p = {
    ...emptyProof(),
    given: [
      { id: "g1", text: "M is the midpoint of AB" },
      { id: "g2", text: "AC ≅ BC" },
    ],
    prove: "△AMC ≅ △BMC",
    steps: [
      step("s1", "M is the midpoint of AB", { given: "g1" }),
      step("s2", "AM ≅ MB", { theorem: "def-midpoint" }),
      step("s3", "AC ≅ BC", { given: "g2" }),
      step("s4", "CM ≅ CM", { theorem: "reflexive" }),
      step("s5", "triangle BMC ~= triangle AMC", { theorem: "sss" }),
    ],
  };
  const c = checkProof(p, isosceles());
  assert.deepEqual(c.steps.map((s) => s.badge), ["ok", "ok", "ok", "ok", "ok"]);
  assert.deepEqual(c.steps[4].uses, ["2", "4", "Given 2"]);
  assert.ok(c.complete, c.status);
  assert.equal(c.status, "Proof complete.");
  assert.match(paragraphOf(p, c), /^We are given that M is the midpoint of AB\. Since given 1, AM ≅ MB by Definition of midpoint\./);
  // And CPCTC from there.
  p.steps.push(step("s6", "∠ACM ≅ ∠BCM", { theorem: "cpctc" }));
  assert.equal(checkProof(p, isosceles()).steps[5].badge, "ok");
  assert.deepEqual(proofOf(JSON.parse(JSON.stringify(p))), p);
});

test("SAS with a non-included angle names the included one (G7)", () => {
  const f = isosceles();
  const p = {
    ...emptyProof(),
    given: [
      { id: "g1", text: "AM ≅ BM" },
      { id: "g2", text: "∠MAC ≅ ∠MBC" },
    ],
    steps: [step("s1", "MC ≅ MC", { theorem: "reflexive" }), step("s2", "△AMC ≅ △BMC", { theorem: "sas" })],
  };
  const c = checkProof(p, f);
  assert.equal(c.steps[1].badge, "bad");
  assert.equal(c.steps[1].code, "W-PROOF-CORRESPONDENCE");
  assert.match(c.steps[1].hint, /SAS needs the angle between the two sides: ∠AMC/);
  // A reason that is the wrong shape for the statement (V1).
  p.steps[1].reason = { theorem: "vertical-angles" };
  assert.equal(checkProof(p, f).steps[1].code, "W-PROOF-REASON-FORM");
});

test("free text is unchecked, a false statement in a hand-drawn figure is ?, not ✗ (G8, G9)", () => {
  const f = isosceles();
  f.objects[2] = pt("c", "C", 3, 3); // AC and BC no longer equal in the drawing
  const p = {
    ...emptyProof(),
    given: [{ id: "g1", text: "AC ≅ BC" }],
    steps: [step("s1", "AC ≅ BC", { given: "g1" }), step("s2", "CM ⊥ AB", { text: "it looks like it" })],
  };
  const c = checkProof(p, f);
  assert.equal(c.steps[0].badge, "unknown");
  assert.match(c.steps[0].message, /Looks false in your drawing/);
  assert.equal(c.steps[1].badge, "unknown");
  assert.equal(c.steps[1].code, "I-PROOF-UNCHECKED");
  // A name that isn't in the figure: ?, naming it.
  p.steps[0].statement = "AZ ≅ BC";
  assert.match(checkProof(p, f).steps[0].message, /Z isn't in the figure/);
});

test("vertical angles with constructed lines; alternate interior angles (G6)", () => {
  const f = emptyFigure();
  f.objects = [
    pt("a", "A", -2, -1),
    pt("b", "B", 2, 1),
    pt("c", "C", -2, 1),
    pt("d", "D", 2, -1),
    seg("ab", "a", "b"),
    seg("cd", "c", "d"),
    { id: "e", type: "point", label: "E", def: { intersect: ["ab", "cd"], branch: 0 } },
  ];
  const p = { ...emptyProof(), steps: [step("s1", "∠AEC ≅ ∠BED", { theorem: "vertical-angles" })] };
  assert.equal(checkProof(p, f).steps[0].badge, "ok");
  p.steps[0].statement = "∠AEC ≅ ∠AED";
  const c = checkProof(p, f);
  assert.equal(c.steps[0].badge, "bad");
  assert.equal(c.steps[0].code, "W-PROOF-CONFIG");

  // Parallel lines AB ∥ CD cut by transversal through P (on AB) and Q (on CD).
  const g = emptyFigure();
  g.objects = [
    pt("a", "A", 0, 0),
    pt("b", "B", 4, 0),
    pt("c", "C", 0, 2),
    { id: "ab", type: "line", def: { through: ["a", "b"] } },
    { id: "cd", type: "line", label: "ℓ", def: { parallelTo: "ab", through: "c" } },
    pt("s", "S", 1, -1),
    pt("t", "T", 3, 3),
    { id: "st", type: "line", def: { through: ["s", "t"] } },
    { id: "p", type: "point", label: "P", def: { intersect: ["st", "ab"], branch: 0 } },
    { id: "q", type: "point", label: "Q", def: { intersect: ["st", "cd"], branch: 0 } },
    pt("d", "D", 4, 2),
  ];
  const q = {
    ...emptyProof(),
    given: [{ id: "g1", text: "AB || CD" }],
    steps: [step("s1", "AB ∥ CD", { given: "g1" }), step("s2", "∠APQ ≅ ∠DQP", { theorem: "alt-interior" })],
  };
  const r = checkProof(q, g);
  assert.deepEqual(r.steps.map((s) => s.badge), ["ok", "ok"], JSON.stringify(r.steps));
  q.steps[1].statement = "∠BPQ ≅ ∠DQP";
  assert.equal(checkProof(q, g).steps[1].code, "W-PROOF-CONFIG");
  q.steps[1] = step("s2", "∠BPQ ≅ ∠DQT", { theorem: "corresponding" });
  assert.equal(checkProof(q, g).steps[1].badge, "ok");
});

test("statements: typed forms read as symbols; unreadable is ?", () => {
  assert.equal(normalize("m<ABC = 90 degrees"), "m∠ABC = 90");
  assert.equal(normalize("angle ABC ~= angle DEF"), "∠ABC ≅ ∠DEF");
  const f = isosceles();
  assert.deepEqual(readStatement(f, "m∠ACB = 90°"), { fact: { k: "right", a: ["a", "c", "b"] } });
  assert.deepEqual(readStatement(f, "this is obvious"), { unreadable: true });
  assert.equal(checkProof({ ...emptyProof(), steps: [step("s", "x", { theorem: "sss" })] }, f).steps[0].badge, "unknown");
});

test("keyboard walking: every visible part in build order, each said with its size (SPEC-011 §10)", () => {
  const f = isosceles();
  f.units = { length: ["cm"] };
  f.objects.push({ id: "h", type: "point", label: "H", hidden: true, def: { free: [9, 9] } });
  f.objects.push({ id: "g", type: "angle", def: { vertex: "m", arms: ["a", "c"] } });
  const ev = evaluate(f);
  const order = walkOrder(f);
  assert.equal(order.length, f.objects.length - 1, "hidden parts are skipped");
  assert.deepEqual(order.slice(0, 4), ["a", "b", "c", "m"]);
  assert.equal(speakPart(f, ev, "a"), "point A, at (0, 0)");
  assert.equal(speakPart(f, ev, "m"), "point M, the midpoint of AB, at (2, 0)");
  assert.equal(speakPart(f, ev, "ab"), "segment AB, 4 cm");
  assert.equal(speakPart(f, ev, "t"), "triangle △ABC, area 6 cm²");
  assert.equal(speakPart(f, ev, "g"), "angle ∠AMC, 90°");
});

test("proof cells: shortcuts become symbols as they are typed", () => {
  const cases = [
    ["AB ~=", "AB ≅"],
    ["AB ||", "AB ∥"],
    ["AB _|_", "AB ⊥"],
    ["<A", "∠A"],
    ["m<A", "m∠A"],
    ["AB ≅ <D", "AB ≅ ∠D"],
    ["angle A", "∠A"],
    ["tri A", "△A"],
    ["Triangle D", "△D"],
    ["is 90 deg", "is 90°"],
  ];
  for (const [typed, want] of cases) assert.equal(typedSymbols(typed), want, typed);
  // Not shortcuts: a comparison after a name, a word that only contains "tri", lower case.
  for (const same of ["x<A", "metric A", "angle a", "AB"]) assert.equal(typedSymbols(same), same, same);
});
