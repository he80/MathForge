# SPEC-011 — Geometry Diagrams & Proofs

| Field | Value |
|-------|-------|
| Status | **Draft 0.1** |
| Date | 2026-11-28 |
| Owners | MATH (construction engine, validation), UX (sketch tool, proof UI), ARCH (data model, file format), QA/Education (theorem library, curriculum profiles) |
| Depends on | [SPEC-001](SPEC-001-math-document-model.md) (regions, math tree, ops, reading order) |
| Design summary | [BLUEPRINT §2.6](../BLUEPRINT.md#26-geometry-sketch--proof-module-g1g5) |
| License | CC BY 4.0 (spec and theorem library); code `MIT OR Apache-2.0` |

The key words **MUST**, **SHOULD**, **MAY** are used as in RFC 2119.

---

## 1. Principles

1. **Constructions, not coordinates.**
   - A diagram stores *how* each object is defined ("midpoint of A and B"), not just where it is drawn.
   - Dragging a free point updates everything that depends on it.
   - Validation can reason about structure, not only about pixels.
2. **Identity is separate from labels.**
   - Every object has a stable ID; its label (`A`, `ℓ`, `⊙O`) is a property.
   - Math and proofs reference objects by **ID**, so renaming `A → P` updates every statement that mentions it.
3. **Markup is data.**
   - Tick marks, angle arcs, right-angle squares and parallel arrows are *facts* (`AB ≅ CD`), not decoration.
   - They can populate a proof's **Given** list, and vice versa.
4. **Validation is honest.**
   - Every check has three outcomes: ✓ verified, **?** not checkable, ✗ definite problem.
   - The engine MUST NOT report ✗ unless the problem is certain. "Can't verify" is always an acceptable answer.
5. **Pedagogy first.**
   - Validation exists only in Student mode.
   - It is controlled by the teacher's policy and fully disabled in exam mode (SPEC-001 §7.8).

---

## 2. Diagram region (`kind: "geometry"`)

```json
{
  "id": "01JF…D1",
  "kind": "geometry",
  "anchor": { "flow": "a2" },
  "size": { "w": 12000, "h": 8000 },
  "view": { "center": [0, 0], "scale": 400 },
  "units": null,
  "objects": [ … ],
  "markup": [ … ],
  "authoring": { "locked": [], "draggable": null, "hidden": [] },
  "notation": "us-hs"
}
```

| Field | Meaning |
|-------|---------|
| `size` | Region box in lu (SPEC-001 §2.2) |
| `view` | Diagram-space center and lu per diagram unit |
| `units` | `null` = unitless diagram; or `{"length": ["cm"]}` so measurements become quantities with units in the calculator |
| `authoring.locked` | Object IDs students cannot move or delete |
| `authoring.draggable` | If set, only these free objects can be dragged |
| `authoring.hidden` | Construction aids hidden from students |
| `notation` | Notation profile (§4.3): `us-hs` (default), `uk`, `generic` |

### 2.1 Objects

Each object is `{ "id", "type", "def", "label"?, "style"?, "hidden"? }`. A `def` may reference only **earlier** objects, so the object list is a topologically ordered construction DAG.

| `type` | `def` forms |
|--------|-------------|
| `point` | `{"free": [x, y]}` · `{"on": obj, "t": param}` (glider) · `{"midpoint": [p, q]}` · `{"intersect": [a, b], "branch": 0\|1}` |
| `segment` | `{"through": [p, q]}` |
| `ray` | `{"from": p, "through": q}` |
| `line` | `{"through": [p, q]}` · `{"parallelTo": l, "through": p}` · `{"perpendicularTo": l, "through": p}` · `{"perpBisector": [p, q]}` · `{"angleBisector": angle}` |
| `circle` | `{"center": p, "through": q}` · `{"center": p, "radius": <math tree>}` · `{"through3": [p, q, r]}` |
| `polygon` | `{"vertices": [p, q, r, …]}`, plus `"sides": [s1, s2, …]`: side segments are real objects with their own IDs, so they can be marked and referenced |
| `angle` | `{"vertex": b, "arms": [a, c], "reflex": false}` (∠ABC) |

Later: reflection, rotation, translation, dilation, tangent lines, arcs as objects.

### 2.2 Evaluation

- **Order:** objects are evaluated in list order in f64 diagram coordinates.
- **Degenerate results** (parallel lines intersected, coincident points) mark the object and its dependents **undefined**. They are drawn hidden, with `W-GEO-UNDEFINED`, until a drag makes them defined again.
- **Intersection branches:** while dragging, each two-solution intersection (line–circle, circle–circle) picks the solution nearest to its previous position (continuity). The stored `branch` is updated on drag end. This prevents points flipping sides mid-drag.
- **Predicates:** side-of-line, collinearity and incidence tests use robust orientation predicates, with a tolerance of 10⁻⁹ × the diagram extent.
- **Measurements:**
  - `|AB|` is in diagram units, or a quantity in `units.length`.
  - `m∠ABC` is in degrees, as an angle quantity (SPEC-001 §6.5).
  - Areas are available to the calculator.

### 2.3 Labels

- **Automatic labels:** points `A, B, C, …` (skipping used letters, then `A₁, B₁, …`); lines `ℓ, m, n`; circles `⊙` + center label.
- **Angles:** named by vertex (`∠B`) when unambiguous, otherwise by three points (`∠ABC`). Numbered angles (`∠1`) come from `angleName` markup.
- **Placement:** labels avoid lines and other labels, and the user can drag them.
- **Uniqueness:** labels MUST be unique per diagram. Renaming to an existing label is refused, with an offer to swap the two.

---

## 3. Markup (Given annotations)

| `type` | Fields | Fact it asserts |
|--------|--------|-----------------|
| `ticks` | `targets: [seg…]`, `count: 1..4` | All targets with the same count are congruent: `AB ≅ CD` |
| `arcs` | `targets: [angle…]`, `count: 1..4` | Congruent angles |
| `right` | `target: angle` | `m∠ = 90°` (⊥ between its arms) |
| `parallel` | `targets: [line\|segment…]`, `count: 1..3` | Parallel: `AB ∥ CD` |
| `highlight` | `targets: […]`, `color: 0..7` | None (emphasis only) |
| `angleName` | `target: angle`, `name: "1"` | None (naming only: `∠1`) |

- **Facts are asserted, not enforced:** a figure may be drawn only approximately. Enforcing them is v1.x: an optional constraint solver adjusts free points so asserted facts hold exactly.
- **Two-way sync with a proof's Given list:**
  - Adding a fact-bearing markup offers "add to Given".
  - Adding a Given statement `AB ≅ CD` offers "mark the diagram".
  - Linked items carry `fromMarkup` / `markup` IDs, so deleting one side asks about the other.

---

## 4. Math-tree integration

### 4.1 Geometry reference template

A new SPEC-001 §4.2 template:

```json
{ "k": "geo", "ref": "01JF…D1#g7", "as": "seg" }
```

| `as` | Renders as (US-HS profile) | Meaning in the AST |
|------|---------------------------|--------------------|
| `point` | `A` | `GeoRef(point)` |
| `seg` | `\overline{AB}` (`AB` with an overline) | segment as a figure |
| `len` | `AB` | **measure**: length; evaluates to a number or quantity |
| `line` | `AB` with a double arrow over it, or `ℓ` | line |
| `ray` | `AB` with a right arrow over it | ray |
| `angle` | `∠ABC` / `∠B` / `∠1` | angle as a figure |
| `mangle` | `m∠ABC` | **measure**: angle in degrees |
| `tri` / `poly` | `△ABC` / `ABCD` | polygon |
| `circle` | `⊙O` | circle |
| `arc` | arc mark over `AB` | arc (v1.x) |

- **Rendering:** the label text comes from the diagram **at render time**. The tree never stores label text, so renames propagate.
- **Missing object:** if the referenced object is deleted, the reference renders in error style with `E-GEO-REF-MISSING`. Undo restores it.
- **Equivalent stored form:** a reference is one atom. Exporters and the text form (SPEC-008) write it as the current label, plus a link annotation where the format allows one.

### 4.2 New characters and relations

- **Character atoms** added to SPEC-001 §4.2: `∠` `△` `≅` `≇` `∼` `⊥` `∥` `∦` `⊙`.
- **Relations** at SPEC-001 §5.3 level 9: `≅` congruent, `≇`, `∼` similar, `∥` parallel, `∦`, `⊥` perpendicular.
- **AST nodes:** `Congruent(a, b)`, `Similar(a, b)`, `Parallel(a, b)`, `Perpendicular(a, b)`, `GeoRef(kind, region, object)`, `Measure(ref)`.
- **Evaluation:**
  - In ordinary math regions, `len` and `mangle` references are *values*. For example, `m∠ABC =` evaluates from the diagram and updates live when a point is dragged.
  - Geometric relations (`≅`, `∥`, …) are *propositions*. They are checked by §7 inside proofs and are not evaluated as booleans elsewhere in v1.
- **Typed text:** `AB`, `∠ABC` or `m∠1` typed as text is resolved to references against the nearest preceding diagram.
  - Matching follows the same editor-heuristics principle as SPEC-001 §1.1. The editor offers a "link to Diagram 1" chip, and the result is stored as a `geo` template.
  - Unlinked text remains plain identifiers.

### 4.3 Notation profiles

| Profile | Segment | Length | Congruence of segments | Angle measure |
|---------|---------|--------|------------------------|---------------|
| `us-hs` (default) | `AB` with an overline | `AB` | `AB ≅ CD` (overlined) | `m∠ABC` |
| `uk` | `AB` | `AB` | `AB = CD` | `∠ABC` (measure implied) |
| `generic` | `AB` with an overline | `|AB|` | `AB ≅ CD` | `∠ABC` |

### 4.4 Click-to-insert (diagram → active line)

The **active line** is the math region or proof cell that holds the caret. Taps on a diagram never move the caret away from it.

| Gesture on diagram | Inserted at caret |
|--------------------|-------------------|
| Tap a point | `point` reference |
| Tap a segment, side, line or ray | Context form: `len` if the previous atom is `=`, an arithmetic operator, or the row is a calculation; `seg` if the previous relation is `≅`, `∥` or `⊥`, or the row is a proof statement with no operator yet (profile-dependent); `line`/`ray` for those objects |
| Tap near an angle's vertex, inside its arms | `angle` (or `mangle` in calculation context) |
| Tap inside a polygon | `tri` / `poly` |
| Tap a circle | `circle` |
| **Shift**-tap (or a second tap on the same spot) | Cycles candidates (segment → line → endpoint) |
| Long-press / right-click | Candidate chooser popover with previews |
| Tap three points in sequence while holding **A** (or with the angle-reference tool) | `∠` of those points, in order |

- **Hit testing:** pen 6 px, touch 12 px, mouse 4 px. When several candidates fall within tolerance, a small chooser appears instead of guessing.
- **Keyboard parity (accessibility):** typing a label offers diagram completions. **Alt+Arrow** walks diagram objects, and **Enter** inserts the focused one.
- **Undo:** every insertion is an ordinary `Splice` (SPEC-001 §9), so it undoes like typing.

**Worked example.** Tap `AB`, type `≅`, tap `CD`. The tree becomes:

```json
[{"k":"geo","ref":"D1#s1","as":"seg"}, "≅", {"k":"geo","ref":"D1#s2","as":"seg"}]
```

It renders as `AB ≅ CD` (with overlines in the US profile).

---

## 5. Proof region (`kind: "proof"`)

```json
{
  "id": "01JF…P1",
  "kind": "proof",
  "diagram": "01JF…D1",
  "given": [
    { "id": "gv1", "tree": [ … "M is the midpoint of AB" … ], "markup": null },
    { "id": "gv2", "tree": [ … "AC ≅ BC" … ], "markup": "m1" }
  ],
  "prove": { "tree": [ … "△AMC ≅ △BMC" … ] },
  "layout": "two-column",
  "steps": [
    { "id": "st1", "statement": [ … ], "reason": { "given": "gv1" }, "uses": [] },
    { "id": "st2", "statement": [ … ], "reason": { "theorem": "def-midpoint" }, "uses": ["st1"] },
    { "id": "st3", "statement": [ … ], "reason": { "theorem": "reflexive-congruence" }, "uses": [] },
    { "id": "st4", "statement": [ … ], "reason": { "theorem": "sss" }, "uses": ["gv2", "st2", "st3"] }
  ],
  "paragraph": null,
  "policy": { "validation": "on-demand", "suggestReasons": false, "allowed": null }
}
```

- `statement`, `given[].tree` and `prove.tree` are math trees (SPEC-001 §4.2) and usually contain `geo` references.
- `given` items may also contain text runs ("M is the midpoint of AB"). The editor converts common phrasings into structured facts (`Midpoint(M, AB)`) and shows the structured reading.
- `reason` is one of:
  - `{"given": id}`;
  - `{"theorem": libraryId}`;
  - `{"step": id}` — "from step n", for restating;
  - `{"text": "…"}` — a free-text reason, never validated, always **?**.
- `uses` lists the premises a step relies on.
  - The UI pre-fills it with the earliest prior statements that match the theorem's premises, and the student can edit it.
  - In paragraph output it becomes "since … and …".
- `layout`: `two-column` (default) or `paragraph`.
  - **Two-column → paragraph:** prose is generated from the steps using each theorem's `prose` template. It stays *structured*: editing a statement edits the underlying step.
  - **Free-form paragraph:** if the student writes or edits prose freely, `paragraph` holds that content, which is *unstructured* and unvalidated (**?**). Switching back to two-column asks whether to keep the structured steps (prose discarded) or keep the prose (steps cleared).
- `policy`: set by the teacher. Defaults to `on-demand` (the student presses "Check"); the alternatives are `off` and `live`. The policy is ignored and forced to `off` in exam mode.
  - `suggestReasons` ranks matching theorems first in the dropdown.
  - `allowed` restricts the dropdown to the theorems taught so far.

---

## 6. Theorem library (`theorems.toml`, CC BY 4.0)

```toml
[[theorem]]
id = "vertical-angles"
name = "Vertical Angles Theorem"
aliases = ["vertical angles are congruent", "vertically opposite angles"]
category = "angles"
kind = "theorem"                     # definition | postulate | property | theorem
premises = []                        # facts that must be established earlier
config = ["vertical-pair(a, b)"]     # predicates checked on the diagram
conclusion = "Congruent(a, b)"       # with a, b angles
prose = "{a} and {b} are vertical angles, so {a} ≅ {b}"
levels = ["hs-geometry"]
names = { en-GB = "Vertically opposite angles are equal" }

[[theorem]]
id = "sas"
name = "SAS Congruence"
category = "triangle-congruence"
kind = "postulate"
premises = ["Congruent(seg(A,B), seg(D,E))", "Congruent(angle(A,B,C), angle(D,E,F))", "Congruent(seg(B,C), seg(E,F))"]
conclusion = "Congruent(tri(A,B,C), tri(D,E,F))"
prose = "{tri1} ≅ {tri2} by SAS"
```

- **Pattern variables** (`A`, `B`, …) unify with diagram objects.
- **Correspondence is part of the pattern.** In SAS the angle is the one *included* between the two sides, and vertex order in `△ABC ≅ △DEF` must correspond.
- **Configuration predicates (v1):**
  - `vertical-pair`, `linear-pair`, `adjacent`;
  - `included-angle(angle, seg, seg)`;
  - `alternate-interior(a, b, l1, l2, t)`, `alternate-exterior`, `corresponding`, `same-side-interior`;
  - `midpoint-of(M, seg)`, `on-segment(P, seg)`;
  - `bisects(ray, angle)`, `shared-side(seg, tri, tri)`.

**v1 categories (≈ 70 entries):**

| Category | Examples |
|----------|----------|
| Given | The proof's Given items, listed first, by statement |
| Properties of equality | Reflexive, Symmetric, Transitive, Substitution, Addition, Subtraction, Multiplication, Division |
| Properties of congruence | Reflexive, Symmetric, Transitive |
| Definitions | Midpoint, Segment bisector, Angle bisector, Perpendicular lines, Right angle, Congruent segments/angles, Complementary, Supplementary, Isosceles/Equilateral triangle |
| Postulates | Segment Addition, Angle Addition, Linear Pair |
| Angle theorems | Vertical Angles, All right angles are congruent, Congruent Supplements, Congruent Complements |
| Parallel lines | Corresponding Angles, Alternate Interior, Alternate Exterior, Same-Side Interior, and their converses |
| Triangle congruence | SSS, SAS, ASA, AAS, HL, CPCTC |
| Triangle theorems | Angle Sum, Exterior Angle, Third Angles, Isosceles (Base Angles) and Converse |
| Similarity | AA, SAS~, SSS~, corresponding sides proportional |
| *(v1.x)* Circles, quadrilaterals | Inscribed angle, tangent-radius, parallelogram properties, … |

**Curriculum profiles** (`profiles/*.toml`) decide:
- whether an entry is presented as a postulate or a theorem (this varies by textbook tradition; SAS is a postulate in some courses and a theorem in others);
- local names (en-US / en-GB / other locales);
- default `levels`.

Teachers pick a profile per worksheet. Names and descriptions are written by us; textbook wording MUST NOT be copied.

**Dropdown UI:**
- Fuzzy search over names and aliases; collapsible categories; Given items first; then "recently used".
- With `suggestReasons`, theorems whose conclusion pattern matches the current statement are shown at the top.
- Each item shows a one-line statement and a tiny schematic preview.

---

## 7. Validation (Student mode)

Each step is checked at up to five levels. A step's badge is the most severe outcome: ✗ > **?** > ✓.

| Level | Checks | Uses | Can say ✗? |
|-------|--------|------|-----------|
| V1 Form | The statement parses to a relation; the reason's conclusion **form** matches (SAS must conclude `△ ≅ △`; Definition of Midpoint must involve a midpoint) | AST, theorem `conclusion` | Yes |
| V2 Premises | Every theorem premise unifies with a `uses` item, Given, or earlier step, **with correct correspondence** (included angle, vertex order) | Object IDs from `geo` refs | Yes |
| V3 Configuration | `config` predicates hold in the construction: vertical pair = shared vertex + opposite rays; alternate interior = two lines + transversal, angles on opposite sides between the lines | Construction DAG + robust predicates | Only when the relevant objects are **constructed** (not approximate) |
| V4 Truth in figure | The statement is numerically true in the current drawing (lengths/angles within tolerance) | Diagram evaluation | Only if the figure **enforces** the givens (v1.x solver); otherwise **?** with "looks false in your drawing" |
| V5 Generic truth *(v1.x)* | The statement holds under random perturbations of free points that respect the givens, which separates "follows from the givens" from "true by accident of the drawing" | Constraint solver + sampling | Yes (statistical, many samples) |

**Why clicking matters.** Statements built with click-to-insert carry exact object IDs, so V2/V3 never guess which "AB" is meant. Statements typed as plain text are linked by §4.2 heuristics. Unresolved names make V2/V3 report **?**.

**Completion:**
- The proof is complete when the last step's statement matches **Prove**, up to symmetric forms.
- `△ABC ≅ △DEF` matches `△DEF ≅ △ABC` and `△BCA ≅ △EFD` (same correspondence), but not `△ABC ≅ △EDF`.

**Feedback ladder** (each level is shown only on request):
1. "Step 4 needs another look."
2. "SAS needs the angle *between* the two sides you used."
3. Highlight the involved objects on the diagram (∠C, versus the included ∠B).

The full answer is never shown. Teachers can turn the ladder off.

**Diagnostics** (these are pedagogical, so they never block evaluation):

| Code | Meaning |
|------|---------|
| `W-PROOF-REASON-FORM` | V1 failure |
| `W-PROOF-PREMISE-MISSING` | V2: a premise is not established (message names it) |
| `W-PROOF-CORRESPONDENCE` | V2: the premises exist but don't correspond (non-included angle, vertex order) |
| `W-PROOF-CONFIG` | V3: configuration does not hold |
| `W-PROOF-FALSE-IN-FIGURE` | V4 |
| `I-PROOF-UNCHECKED` | A level couldn't run (free-text reason, approximate figure, unresolved names) |
| `I-PROOF-COMPLETE` | Last step matches Prove and all steps ✓ |
| `E-GEO-REF-MISSING` | A `geo` reference points to a deleted object |
| `W-GEO-UNDEFINED` | Degenerate construction |

**Privacy:** validation runs locally, and no results leave the device. A teacher sees the results only if the student shares the file.

---

## 8. Teacher authoring

- **Problem block:** a group of a text region, a geometry region (with `authoring` locks) and a proof skeleton (Given/Prove filled in, steps empty, `policy` set).
- **Answer keys:** stored in a separate *key* proof region, flagged `"key": true`.
  - **Export → Student version** strips key regions.
  - Keys MUST NOT appear in student copies; because `.lemma` files are plain data, anything inside one is readable.
- **Worksheet controls:** profile, allowed theorems, validation policy, and whether figures enforce givens.

---

## 9. Export (BLUEPRINT §1.4)

| Element | PDF | DOCX | LaTeX |
|---------|-----|------|-------|
| Diagram + markup | Vector (same scene as screen) | SVG + PNG fallback | **TikZ** source (editable), or a vector PDF figure |
| Two-column proof | Table | Word table (equations as OMML) | `tabular` with numbered rows |
| Paragraph proof | Paragraph | Paragraph | Paragraph |

---

## 10. Accessibility

- **Auto-generated description** from the constructions: "Triangle ABC. M is the midpoint of AB. Segment CM is drawn."
- **Markup is never conveyed by color alone:** tick and arc *counts* carry the meaning.
- **Keyboard:** every object is reachable by keyboard and has a spoken name ("segment A B", "angle A B C").
- **Proof tables:** screen readers can navigate them as real tables.

---

## 11. Edit operations

These extend SPEC-001 §9.3. Every op is invertible.

| Op | Inverse |
|----|---------|
| `GeoAddObject(region, obj, index)` | `GeoRemoveObject` (also removes dependents; their snapshot is stored for undo) |
| `GeoSetDef(region, id, def)` (dragging a free point = a coalesced stream of these) | Previous def |
| `GeoSetLabel(region, id, label)` | Previous label |
| `GeoAddMarkup` / `GeoRemoveMarkup` / `GeoSetStyle` / `GeoSetAuthoring` | Symmetric |
| `ProofInsertStep` / `ProofRemoveStep` / `ProofMoveStep` / `ProofSetReason` / `ProofSetUses` / `ProofSetLayout` | Symmetric |

Statement and Given trees are edited with ordinary `Splice` on their cells.

---

## 12. Conformance cases (initial)

| # | Scenario | Expected |
|---|----------|----------|
| G1 | Rename point `A → P` | Every `geo` reference renders `P`; tree JSON unchanged |
| G2 | Drag `A` in a diagram with M = midpoint(A, B) | M stays the midpoint; `m∠…` results downstream update |
| G3 | Drag a point through the configuration where two circles' intersection flips | The intersection follows continuity, with no jump |
| G4 | Tap `AB`, type `≅`, tap `CD` | Tree = two `seg` refs around `≅` |
| G5 | Tap `AB` after `=` in a calculation | `len` ref; evaluates to the diagram length |
| G6 | Vertical angles step with constructed lines | ✓ |
| G7 | SAS citing a non-included angle | ✗ `W-PROOF-CORRESPONDENCE`, message names the included angle |
| G8 | Free-text reason | **?** `I-PROOF-UNCHECKED` |
| G9 | Statement false in an approximate (hand-drawn) figure | **?**, not ✗ |
| G10 | Last step `△BMC ≅ △AMC` vs Prove `△AMC ≅ △BMC` | Complete (symmetric form) |
| G11 | Delete a segment referenced by a step | `E-GEO-REF-MISSING`; undo restores |
| G12 | Export student version | No `"key": true` regions in the output |

---

## 13. Open questions

| # | Question | Proposed default |
|---|----------|------------------|
| Q1 | Ship the constraint solver (enforced givens, V4 ✗, V5) in 1.0? | No: v1.x. 1.0 does V1–V3, with V4 as **?** only |
| Q2 | Default notation profile | `us-hs`, auto-selected from locale, switchable per notebook |
| Q3 | Which curriculum profiles ship in 1.0 | `us-hs-common`, `uk-gcse`, `generic` |
| Q4 | Should typed (unlinked) names ever be validated? | Only after the user accepts the "link to diagram" chip |
