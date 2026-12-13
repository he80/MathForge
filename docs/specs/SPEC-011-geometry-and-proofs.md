# SPEC-011 — Geometry Diagrams & Proofs

| Field | Value |
|-------|-------|
| Status | **Draft 0.2** — adds CAD-style constraints and dimensions (§2.4); answer boxes, auto-check, guided answers and worksheet protection (§8) |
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
   - In constrained figures a mark can be **enforced**, which turns it into a constraint (§2.4).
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

### 2.4 Constraints and dimensions (CAD mode)

A diagram has `"mode": "free" | "constrained"`, switchable at any time:
- **Free** (default for students): §2.1 constructions; free points move freely.
- **Constrained** (default when a teacher authors): like a CAD sketch. Objects carry geometric **constraints** and **dimensions**, and a solver keeps them satisfied while you drag or change a value.

Modes combine: constructions are evaluated, then constraints are solved for the remaining free parameters (point coordinates, radii, glider parameters).

**Constraint record:**

```json
{ "id": "c4", "type": "length", "refs": ["s1"], "value": ["5", {"k":"unit","u":["cm"]}],
  "driving": true, "display": { "visible": true, "label": "value", "offset": 300 } }
```

**Geometric constraints:**

| `type` | `refs` | Equations |
|--------|--------|-----------|
| `fix` | point | 2 |
| `coincident` | point, point | 2 |
| `on` | point, line / segment / circle | 1 |
| `horizontal` / `vertical` | segment (or two points) | 1 |
| `parallel` / `perpendicular` | line, line | 1 |
| `equal` | segment, segment · circle, circle (radius) · angle, angle | 1 |
| `midpoint` | point, segment | 2 |
| `tangent` | line, circle · circle, circle | 1 |
| `concentric` | circle, circle | 2 |
| `symmetric` | point, point, line | 2 |

**Dimensions** (constraints with a `value`):

| `type` | `refs` | `value` |
|--------|--------|---------|
| `distance` | point, point · point, line | length |
| `length` | segment | length |
| `radius` / `diameter` | circle | length |
| `angle` | line, line · angle | angle |

- **`value` is a math tree:** a quantity (`5 cm`), a notebook variable (`L`), or an expression (`L/2`, `2x + 3`). The constraint is a node in the dependency graph (SPEC-001 §7.3), so **changing `L` in the notebook re-solves the figure**.
- **Driving vs. reference:**
  - `driving: true` enforces the value.
  - `driving: false` is a *reference* dimension: measured and shown in parentheses, not enforced. Its value can be read from math as a measurement.
- **Display** (`display`):
  - `visible`: hidden dimensions still constrain.
  - `label`: `value` (`5 cm`), `name` (show a variable such as `x` instead of the number), or `custom` (a math tree such as `2x + 3`).
  - `offset`: where the dimension line is placed.
- **Visibility controls:**
  - Diagram-level `showDimensions`: `all` | `none` | `chosen`.
  - Teachers can hide individual dimensions in the student view (for example the length to be found), or show them as `?` or a variable.

**Solver behavior (normative):**
- **Unknowns and method:** the unknowns are free point coordinates, radii and glider parameters. Solving uses damped Gauss–Newton (Levenberg–Marquardt), starting from the current positions, so the figure changes as little as possible.
- **Drag:** the dragged point starts at the pointer and the solver restores the constraints. A fully constrained point does not move.
- **Degrees-of-freedom analysis** (Jacobian rank at the solution) gives the status, drawn with the usual CAD conventions:

| Status | Meaning | Display |
|--------|---------|---------|
| `under` (n DOF) | Some points can still move | Movable objects drawn in the "free" color, DOF count shown |
| `full` | Fully determined | Normal ink color |
| `redundant` | Consistent, but more equations than needed | `W-GEO-REDUNDANT`, listing the redundant constraints |
| `conflict` | Cannot be satisfied | `E-GEO-CONFLICT`: the last edit is rejected, and the smallest conflicting set is highlighted |

- **Convergence failure:** `W-GEO-SOLVER-NOCONVERGE`, and the figure keeps its last good state.
- **Scale and appearance:**
  - `units.length` makes dimensions real. **Fit** (and on load) scales the view so the figure fills its region with margins.
  - A scale bar is optional.
  - A diagram can be flagged **"not to scale"** (common in geometry problems); validation V4 then ignores measurements.
- **Markup ↔ constraints:** in constrained mode, any fact-bearing mark can be **enforced** — ticks → `equal`, arcs → equal angle, right-angle mark → `perpendicular`, parallel arrows → `parallel`. Enforced givens let V4 report ✗ and make V5 sampling possible (§7).
- **Implementation:** our own solver in `lemma-geometry`. Existing CAD sketch solvers (SolveSpace, FreeCAD's PlaneGCS) are GPL/LGPL and can't be linked under our license policy (BLUEPRINT §3.2).

> **As built (stage 40, 2026-12-14).** Constraints and dimensions work in every figure: there is no `mode` switch yet, a figure without constraints behaves as free mode. The solver is in the app (`app/src/geometry/constrain.ts`, TypeScript), not in `lemma-geometry`: Levenberg–Marquardt with a numeric Jacobian, in two phases (soft: a dragged point pulled toward the pointer, the constraints weighted 100×, every unknown held lightly where it was; then exact: the constraints alone, to 1e-7). The unknowns are free points' coordinates and gliders' `t`; constructed points follow by evaluation. Stored as `constraints: [{id, type, of, value?}]` in the `geometry` region: `of` holds object ids (not `refs`), `value` is a plain number in the figure's `units.length` (degrees for `angle`), not a math tree, and every dimension is driving. Types built: `horizontal`, `vertical` (a segment, ray or line), `parallel`, `perpendicular`, `equal` (two segments), `fixed` (a free point or a glider; the spec's `fix`), and the dimensions `length` (segment), `distance` (two points), `radius` (circle), `angle` (an angle object). A typed value may carry another length unit (`25 mm` in a figure in cm is 2.5). A constraint that can't hold with the others is refused with the ones it conflicts with (`E-GEO-CONFLICT` in words; the smallest conflicting set isn't computed); a drag that can't keep them all is ignored. The marks are drawn into the stored `drawing` (`kind: "constraint"`: H, V, ∥, ⊥, = beside the parts, numbered when there are several pairs, a pin under a fixed point; `kind: "dim"`: an offset dimension line with its value, `r = …` for a radius, the angle's value inside it), so every export shows them. Not yet: `coincident`, `on`, `midpoint`, `tangent`, `concentric`, `symmetric`, `diameter`, values as variables or expressions, reference dimensions, `display` and `showDimensions`, the DOF status, enforced markup, and constraints as facts for the proof checker (V4 ✗, V5).

> **As built (stage 41, 2026-12-14).** Three optional fields on objects: `labelAt: [dx, dy]` moves the object's label (and its note) by that many px of the box (y down) from the usual place, so a label can be dragged out from under a line; `note` is text written at a segment (beside its middle, outside the figure), angle (inside it, along the bisector), circle (above it) or polygon (in the middle), and a bare number at an angle is shown with `°`; `showSize: true` writes the part's size there (3 significant digits; `note = size` when both). Notes are drawn into the stored `drawing` as labels with `kind: "note"`; they are annotations only, not facts the proof checker uses.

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

- **Facts are asserted unless enforced:** in free mode a figure may be drawn only approximately. In constrained mode a mark can be enforced as a constraint (§2.4).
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
| V4 Truth in figure | The statement is numerically true in the current drawing (lengths/angles within tolerance) | Diagram evaluation | Only if the figure **enforces** the givens (constrained mode, §2.4) and is not flagged "not to scale"; otherwise **?** with "looks false in your drawing" |
| V5 Generic truth *(1.0 stretch, constrained figures only)* | The statement holds under random perturbations of free points that respect the givens, which separates "follows from the givens" from "true by accident of the drawing" | Constraint solver + sampling | Yes (statistical, many samples) |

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

## 8. Teacher authoring, answers and protection

### 8.1 Problem blocks

- **Problem block:** a group of a text region, a geometry region (with `authoring` locks) and a proof skeleton (Given/Prove filled in, steps empty, `policy` set).
- **Worksheet controls:** profile, allowed theorems, validation policy, whether figures enforce givens, and which dimensions students see.

### 8.2 Answer boxes and auto-check

A teacher can mark any math region or proof as an **answer box**:

```json
"props": { "answer": {
  "id": "ans1", "kind": "value", "attempts": 3, "feedback": "immediate",
  "check": { "commit": "<commitment, §8.4>", "canon": { "dim": [1,1,-2,0,0,0,0,0], "sig": 3 }, "units": "any" }
} }
```

| `kind` | Checks | Feedback the student can get |
|--------|--------|------------------------------|
| `value` | Quantity within tolerance (significant figures, relative, or ± absolute). `units: "any"` accepts any compatible unit and converts; `units: "<unit>"` requires that unit | ✓ · ✗ · "≈ right value, check significant figures" · "your answer is a **length**, expected a **force**" (dimension mismatch is always reported precisely) |
| `expression` | Equivalence by evaluating at sample points, with units | ✓ · ✗. *(v1.x: required form, e.g. "factored")* |
| `choice` | Multiple choice / true–false | ✓ · ✗ |
| `proof` | SPEC-011 §7: last step matches Prove and every step ✓ | ✓ · list of steps to revisit |

- **As built (stage 33, `value` only):** `{"id", "kind": "value", "name": <the name the student defines>, "sig": 3, "attempts"?, "used"?, "last"?: "correct" | "close" | "wrong" | "dimension", "check": {"kdf": "pbkdf2-sha256", "iterations", "salt", "commit", "near", "quantity": "a force", "dim": "1,1,-2,0,0,0,0,0"}}`. `commit` is the commitment of the canonical form at `sig` figures, `near` at `sig − 1` (for "≈ check the rounding"); the canonical form is `<mantissa>e<exponent>|<dimension exponents>` of the value in coherent SI (`125e2|1,1,-2,0,0,0,0,0` for 12.5 kN at 3 s.f.). See ADR-0004 for the hash.
- **As built (stage 35), more kinds:**
  - `{"kind": "expression", "name": "f", "params": 1, "units": "m", "check": {"kdf", "iterations", "salt", "commit", "quantity"}}`: the canonical form is `<number of parameters>|<value>;<value>;…`, the function's values at five fixed sample points (0.37, 0.81, 1.23, 1.69, 2.41, with further parameters shifted along the list), each parameter in its unit, each value in coherent SI at 6 significant figures with its dimension (`-` where the function has no value).
  - `{"kind": "choice", "options": ["4", "6", "7"], "picked"?: 2, "check": {"kdf", "iterations", "salt", "commit"}}`: the canonical form is `choice|<index>`. A choice may be on a text region.
  - `feedback: "on-submit"` and `guide` (§8.3) apply to every kind.
- `feedback`: `immediate`, or `on-submit` (checked only when the student presses Submit).
- `attempts`: an optional limit; attempts are counted in the file.
- Auto-check works offline, **without the answer being stored in readable form** (§8.4).

### 8.3 Guided answers

- **The teacher writes a guided solution:** ordered steps, each with hint text, worked math, and optional diagram highlights (`geo` references to highlight).
- **Release policy** per guide:
  - `always`;
  - `after-attempts: n`;
  - `after-correct`;
  - `on-code`: the teacher hands out a **release code** that unlocks it;
  - `never`: teacher copy only.
- **Students reveal one step at a time** ("Show next hint"). Revealed step IDs are recorded (`revealed`), so the teacher can see how much help was used.
- **Date-based release is not offered.** Offline devices' clocks can be changed, so release codes are used instead.
- **As built (stage 35):** `answer.guide = {"policy", "after"?, "steps"?: [markdown…], "sealed"?: {"iv", "data"}, "keys"?: {"teacher"?: {"iv", "data"}, "code"?: {"salt", "iterations", "iv", "data"}, "answer"?: {…}}, "code"?: {"iv", "data"}, "revealed"?: n}`. `always` and `after-attempts` keep `steps` in clear. `after-correct`, `on-code` and `never` keep them only `sealed` (AES-256-GCM, a random content key); the content key is sealed under the teacher's key, under a key from the release code (PBKDF2-SHA-256, 300 000 iterations; the code is 16 Crockford base-32 characters, 80 bits, case, dashes and O/0, I/L/1 ignored), or under a key from the right answer's canonical form. Once a code or a right answer opens a guide, its `steps` are written into that student's file. No diagram highlights yet (no diagrams yet). See ADR-0006.

### 8.4 Protection model (normative)

`.lemma` files are open, local, and editable with any tool, and the app is open source. A password prompt in the app alone **cannot** stop someone from reading or editing a file with another program. Protection therefore uses cryptography, and each promise is stated precisely:

| Goal | Mechanism | What is guaranteed |
|------|-----------|--------------------|
| Students can't read the answer key or guided answers before release | Teacher password → Argon2id key → XChaCha20-Poly1305 encryption of key and guide regions (`"sealed": {…}`). Each guide's release code is its own key | Confidential unless the password or code is known. Weak passwords are refused (minimum 12 characters or a 4-word passphrase) |
| The app can auto-check answers without revealing them | Per answer: a random salt, and commitment = Argon2id(salt, canonical answer). Canonical forms: SI value rounded to the tolerance + dimension; expression values at the sample points; choice ID | The answer is never stored in readable form. **But small answer spaces (multiple choice, small integers) can be found by trying values.** Slow hashing (~50 ms per guess) and in-app attempt limits stop casual guessing, not a determined script. The UI tells teachers this when they create such an answer |
| Detect changes to locked content (problem text, diagram, givens, answer settings) | The teacher signs locked regions with Ed25519. The signing key lives in the teacher's app profile, encrypted with their password | Changes are **detected, not prevented**: the app shows "⚠ changed since the teacher locked it", and the teacher's app re-verifies every collected file |
| The teacher can edit locked content later | Unlock with the password (decrypts the signing key and sealed regions) | — |
| A student's **Submit** freezes their answers | A submission snapshot (hash of the answer regions + time) is appended to the op log; later edits show as post-submission changes | Tamper-evident relative to the snapshot. There are no student keys or accounts in v1 |

- **Tolerance edges:** a value is canonicalized to SI and rounded to the teacher's precision (default 3 s.f.). The checker probes the student's value rounded down, nearest and up (three commitments), so answers near a rounding boundary aren't wrongly marked ✗.
- **Strongest option:** **Export → Student version** can drop sealed regions entirely, so the answers simply aren't in the student's file. Auto-check then relies on commitments only.
- **No accounts, no server:** keys live on the teacher's device. Losing the password means sealed content can't be recovered, so the app offers a printable recovery key when the first lock is created.
- **Crypto libraries:** RustCrypto `argon2`, `chacha20poly1305`, `ed25519-dalek`, `blake3` (MIT / Apache / BSD / CC0; all pass the license policy).
- **As built (stage 35), in the browser (ADR-0006):** PBKDF2-SHA-256 instead of Argon2id, AES-256-GCM instead of XChaCha20-Poly1305, SHA-256 instead of BLAKE3, and Ed25519, all from WebCrypto. The setting `teacher` = `{"kdf": "pbkdf2-sha256", "iterations": 600000, "salt", "verifier", "keySalt", "publicKey": <Ed25519 raw, base64>, "signingKey"?: {"iv", "data"}, "signature"?: {"at", "parts": [["box:<id>" | "answer:<id>" | "exam", <SHA-256 hex>]…], "sig"}}`. A box part hashes `{kind, text}` of a region with `props.locked: true`; an answer part hashes the answer without `used`, `last`, `picked`, the guide's `revealed`, `keys.teacher`, `code`, released steps, or a `never` guide; the exam part hashes `{exam, examLock}`. The signature is Ed25519 over the canonical JSON (sorted keys) of `parts`. The Exam lock is the teacher verifier. `submissions` = `[{"at", "hash"}]`, the hash being SHA-256 of the canonical JSON of the answer regions' `{id, text, picked}` sorted by id. No recovery key yet: the dialog says the password can't be recovered.

---

> **As built (stage 36, 2026-12-10).** Free mode only (§2.4 constrained mode not yet). Object types and `def` forms of §2.1 except `angleBisector`, `radius` circles and gliders' `t` on polygons; markup `ticks`, `arcs`, `right`, `parallel`. A `geometry` region also stores `measures: [{id, of, name, value}]` (the value as engine text: `4[cm]`, `56.31°`), `drawing: {w, h, shapes}` (px of the box, y down) and `description` (§10), so readers without the construction engine can use and draw it (ADR-0007). Measure names: `AB` (length), `m∠ABC` (angle, degrees; `∠` is a letter in names), `r_O`, `area_ABC`. Proof statements, Given items and Prove are stored as **text** (`given: [{id, text}]`, `prove: {text}`, `steps[].statement`), not math trees with `geo` references (§4.1): a label rename rewrites them (G1 holds for the user). Steps carry `reasonText`; `uses` is computed (the earliest earlier facts that match), not stored; `policy.validation` is `on-demand` or `live`. Conformance cases G2–G10 are tested (`app/scripts/geometry.test.mjs`, smoke step 37); G11–G18 wait for references and constrained mode.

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

**As built (stage 38).** A figure takes the focus (`role="application"`, described by its description):
- Arrows, Home and End walk the visible parts in build order. Each is spoken with its size through a live region ("point M, the midpoint of AB, at (2, 0). 4 of 10.", "segment AB, 4 cm", "angle ∠ACB, 90°").
- Shift+arrows move a free point, or a point along its line or circle, by 0.1 unit; Ctrl+Shift+arrows by 1 unit.
- Enter writes the part into the calculation line or proof cell last written in, as a click does.
- M measures the part, Delete deletes it, and Escape lets go of it.

Making new objects still needs a pointer (docs/accessibility.md).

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
| `GeoAddConstraint` / `GeoRemoveConstraint` / `GeoSetConstraintValue` / `GeoSetDimensionDisplay` / `GeoSetMode` | Symmetric (a solve after each op is derived, not stored) |
| `SetAnswer` / `RevealGuideStep` / `Submit` | `SetAnswer` symmetric; `RevealGuideStep` and `Submit` are append-only records |
| `SealRegions` / `UnsealRegions` / `SignRegions` | Require the teacher password; symmetric for the teacher |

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
| G13 | Rectangle: fix one corner, 2 horizontal + 2 vertical, width and height | Status `full`, 0 DOF |
| G14 | Add a fifth, consistent constraint to G13 | Status `redundant`, the extra constraint is named |
| G15 | Two distance dimensions 1 cm and 2 cm on the same pair of points | `E-GEO-CONFLICT`; the last edit is rejected |
| G16 | Drag a corner of an under-constrained triangle with a fixed base length | The base length still holds; only free DOF move |
| G17 | Dimension value `L`; change `L` in the notebook | The figure re-solves; downstream `m∠…` updates |
| G18 | Hidden driving dimension | Not drawn in the student view, still enforced |
| G19 | Value answer `12.5 kN`, student enters `12500 N` | ✓ (units `any`) |
| G20 | Value answer is a force, student enters `12.5 m` | ✗ with "expected a force" |
| G21 | Sealed guide without its release code | Content not readable from the file |
| G22 | Locked region edited with an external text editor | "⚠ changed since the teacher locked it" |

---

## 13. Open questions

| # | Question | Proposed default |
|---|----------|------------------|
| Q1 | Ship the constraint solver (enforced givens, V4 ✗, V5) in 1.0? | **Yes** (decided in Draft 0.2: CAD mode, §2.4). V5 remains a 1.0 stretch goal |
| Q2 | Default notation profile | `us-hs`, auto-selected from locale, switchable per notebook |
| Q3 | Which curriculum profiles ship in 1.0 | `us-hs-common`, `uk-gcse`, `generic` |
| Q4 | Should typed (unlinked) names ever be validated? | Only after the user accepts the "link to diagram" chip |
