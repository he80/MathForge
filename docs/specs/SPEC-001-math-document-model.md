# SPEC-001 — Math Document Model

| Field | Value |
|-------|-------|
| Status | **Draft 0.3** — adds solver modes (§7.8), plot auto-creation (§5.6), AI provenance (§2.4), new diagnostics (blueprint v0.3 scope update) |
| Date | 2026-11-27 |
| Owners | ARCH (structure, ops, serialization), MATH (lexing, dimensions, evaluation), UX (editor-facing rules), ML (HWR output contract) |
| Supersedes | The region/AST sketch in [BLUEPRINT §1.3](../BLUEPRINT.md) |
| License | CC BY 4.0 (spec text); reference implementation `MIT OR Apache-2.0` |

The key words **MUST**, **MUST NOT**, **SHOULD**, **MAY** are used as in RFC 2119.

---

## 1. Purpose & scope

This spec defines the one model that every pillar shares:

- the **keyboard editor** mutates it,
- the **handwriting recognizer** produces it,
- the **evaluator** computes on it,
- the **file format** stores it, and
- **exporters** read it.

It covers:

- document structure (§2);
- reading order (§3);
- the math tree and the semantic AST derived from it (§4);
- lexical and grammar rules (§5);
- the dimension and unit system (§6);
- evaluation semantics (§7);
- solve blocks (§8);
- the edit operation set (§9);
- serialization (§10);
- conformance tests (§11).

**Out of scope** (later specs):

| Spec | Topic |
|------|-------|
| SPEC-002 | Built-in function library |
| SPEC-003 | Unit database contents & unit systems (§6 defines only the mechanism) |
| SPEC-004 | Plots, tables |
| SPEC-005 | Programming constructs (piecewise, conditionals, loops) |
| SPEC-006 | HWR model I/O and confidence metadata beyond §4.5 |
| SPEC-007 | Sync / CRDT mapping (§9.4 gives only the constraints) |
| SPEC-008 | Linear syntax and the `.lemma.md` text form |
| SPEC-009 | CLI and MCP interface (tools, schemas, safety rules) |
| SPEC-010 | Steps engine: rule catalog, step format, verification |
| [SPEC-011](SPEC-011-geometry-and-proofs.md) | Geometry diagrams, markup, `geo` references, proofs, theorem library, proof validation |

### 1.1 Design principles (normative intent)

1. **Meaning lives in the tree, heuristics live in the editor.**
   - The parser is a pure function of the math tree. It never consults document scope, the unit database or user settings to decide *structure*.
   - Guesswork (is `m` a meter? is `xy` a product?) happens in the editor or recognizer. It is recorded *explicitly* in the tree (a `unit` template, an invisible-times atom).
   - Name resolution (§7.2) is the only scope-dependent step, and it is deterministic.
2. **Faithful storage.** The file stores what the user wrote: their units, parentheses and literal digits. Canonical forms exist only in derived caches.
3. **Determinism.**
   - The same file produces the same results on every platform: reading order uses stored anchors, not font metrics (§3), and the numeric policy is pinned (§7.6).
   - Results don't depend on async scheduling.
4. **Fail loudly on dimensions.** A dimensional inconsistency is always an error, never a silent coercion. Ambiguity produces a visible warning or hint (§6.8).
5. **Incomplete input is valid.** Any intermediate state the user can type MUST be representable and serializable, even when it doesn't parse.

---

## 2. Document structure

```
Notebook
 ├── settings (unit system, display defaults, locale-independent)
 ├── Section* (optional grouping, no semantics)
 │    └── Page+
 │         ├── kind: flow | canvas
 │         ├── template (background)
 │         ├── Region*        (math, text, solve, image, plot, table, ink-block)
 │         └── InkLayer       (strokes; canvas pages, or annotation strokes on flow pages)
 └── assets, globals cache, results cache
```

### 2.1 Identifiers

- Every notebook, section, page, region, stroke and stroke group has an **ID**: a ULID (128-bit, Crockford base32, 26 chars, time-sortable).
- IDs MUST be unique within the notebook and MUST NOT be reused after deletion.
- Copy/paste between notebooks MUST assign new IDs.

### 2.2 Coordinates

- Page geometry uses integer **layout units (lu)**: 1 lu = 10 µm. An A4 page is 21000 × 29700 lu.
- Strokes use the same unit (see §10.4).
- The y axis points down. The origin is the page's top-left corner.

### 2.3 Pages

| Field | Type | Notes |
|-------|------|-------|
| `id` | ULID | |
| `kind` | `"flow"` \| `"canvas"` | Fixed at creation (converting is an explicit op that rewrites anchors) |
| `size` | `{w, h}` in lu, or `"infinite"` | Canvas pages only; flow pages have `width` only |
| `template` | object | Procedural background, e.g. `{"type":"grid","spacing":500,"major":5,"color":"#c8d4e0"}`, or `{"type":"pdf","asset":"<sha256>","page":3}` |
| `scope` | `"continue"` (default) \| `"isolated"` | `isolated` starts a fresh scope for this page (§7.2). Useful for homework where each problem reuses `x` |
| `order` | fractional index key | Position among siblings (§9.4) |

### 2.4 Regions

All regions share:

| Field | Type | Notes |
|-------|------|-------|
| `id` | ULID | |
| `kind` | `math` \| `text` \| `solve` \| `image` \| `plot` \| `table` \| `ink-block` \| `geometry` \| `proof` \| `sheet` | `geometry` and `proof` are defined in SPEC-011; `sheet` is transitional (§2.6) |
| `anchor` | `{"flow": "<orderKey>"}` (flow pages) or `{"x": lu, "y": lu, "z": int}` (canvas pages) | For canvas regions the anchor is the **top-left of the region's box** |
| `props` | object | Kind-specific (display settings, result unit, disabled flag, …) |
| `origin` | optional `{type: "typed" \| "ink" \| "paste" \| "import" \| "ai", strokeGroup?, confidence?, client?, accepted?, previous?}` | Provenance, used by UI and QA. `type: "ai"` regions carry the client name and `accepted: false` until a human accepts them; the flag is cleared by an ordinary `SetRegionProps` op. When an AI client changed an existing region, `previous` holds its text before the first unreviewed AI edit, so rejecting the change puts it back (a region the AI added has none, and rejecting it removes it); accepting drops it |

A **math region** additionally has:

- `tree` (§4.2, the source of truth);
- optional `props.resultUnit` (a unit Row, §4.2) — the unit placeholder after `=`;
- optional `props.format` (overrides of §7.7);
- optional `props.symbolic` (§5.6);
- optional `props.disabled: true` (region is shown but not evaluated; Mathcad's "disable evaluation");
- optional `props.mode` (`"student"` | `"engineer"`) overriding the notebook mode for this region, and `props.steps: bool` to force steps on or off (§7.8).

### 2.5 Ink

- A stroke belongs to exactly one page ink layer, or to one `ink-block` region on flow pages.
- On flow pages, a stroke MAY instead be anchored to a region (annotation) with region-relative coordinates.
- A **stroke group** is a set of stroke IDs that the recognizer treats as one unit.
- A math region converted from ink records `origin.strokeGroup`.
- In **keep-ink mode** the region has `props.presentation: "ink"`: the strokes stay visible and the region's tree is the recognized meaning. That region's `anchor` equals the top-left of the group's bounding box.

### 2.6 Transitional regions written by the playground

Until the structured math editor exists, the playground saves its boxes as two region kinds. Readers MUST accept them; later editors convert `sheet` regions into `math` regions (one per line) via the linear syntax (SPEC-008).

| `kind` | Fields | Meaning |
|--------|--------|---------|
| `sheet` | `text`: linear-notation lines (`F = 12.5[kN]`, `σ == MPa`); `props.width` (lu) | A calculation box. Each line is one region in reading order; lines inside a box keep their order |
| `text` | `markdown`: Markdown source; `props.width` (lu) | A text box |

Both use canvas anchors (`{"x", "y", "z"}` in lu). The playground converts screen pixels at 96 dpi: 1 px = 26.458 lu.

Both may carry `props.framed: true`: the box is drawn with a frame and a background. Without it (the default since stage 39) the math or text sits on the page itself, over its grid or lines. It is a matter of looks only: it changes no value and no reading order.

---

## 3. Reading order (normative)

Evaluation order is the notebook's **reading order**: a total order over all evaluable regions.

1. Pages in notebook order (sections are flattened in order).
2. Within a **flow page**: by anchor order key.
3. Within a **canvas page**:
   1. Sort regions by `(anchor.y, anchor.x, id)`.
   2. Sweep in that order to form **rows**. A region joins the current row if `anchor.y ≤ rowTop + τ`, where `rowTop` is the `anchor.y` of the row's first region. Otherwise it starts a new row.
   3. Within a row, order by `(anchor.x, anchor.y, id)`.
   4. `τ` (`notebook.settings.rowTolerance`) defaults to **300 lu (3 mm)**.
4. Reading order uses **only stored anchors**, never laid-out sizes or baselines, so fonts and DPI can't change evaluation order.
5. The UI SHOULD show the reading order on demand (numbered badges) and SHOULD warn (`W-ORDER-NEAR-TIE`) when two regions in different rows are within 0.5 mm of the row threshold.

---

## 4. Math representation

### 4.1 Two layers

| Layer | Role | Stored? | Produced by |
|-------|------|---------|-------------|
| **Math tree** | Structural, presentation-faithful, may be incomplete | **Yes, source of truth** | Editor, HWR, paste/import |
| **Semantic AST** | Meaning: operators, quantities, definitions | Cached only (`cache.ast`) | Parser (§5), a pure function of the tree + `parserVersion` |

**Why the tree, not the AST, is the source of truth:**

- The user types through invalid states (`3 + □`, unbalanced fences). A tree holds them naturally; an AST would need error nodes everywhere.
- Round-trip display must be exact (the user's parentheses, `·` vs implicit multiplication, `a − b` not `a + (−b)`).
- Recognizers natively output layout structure (fractions, scripts), not semantics.
- When the meaning of a construct changes, it changes in one versioned place: the parser.

### 4.2 Math tree

**Row.** A Row is an ordered sequence of **atoms**. In JSON a Row is an array whose elements are either:

- a **string**: a run of character atoms, one atom per Unicode scalar value, NFC-normalized; or
- an **object**: one template atom.

Adjacent strings MAY be merged or split freely; `["ab","c"]` ≡ `["abc"]`. Writers SHOULD merge them.

**Character atoms** (allowed set; anything else is rejected at the API boundary):

| Class | Characters |
|-------|------------|
| Letters | Unicode `L*` categories (Latin, Greek, …). U+00B5 MICRO SIGN is normalized to U+03BC |
| Digits | `0`–`9`, and `.` as the decimal point (canonical; see §5.2 for locales) |
| Constants | `π` `∞` `ⅇ` (U+2147) `ⅈ` (U+2148) |
| Operators | `+` `−` (U+2212; ASCII `-` normalized to it) `±` `∓` `·` `×` `/` `÷` `!` `%` `′` (prime, U+2032; `'` normalized) `°` `∂` `∇` |
| Relations | `=` `≔` (define, U+2254) `≡` (global define) `→` (symbolic) `⩵` (equation, U+2A75) `<` `>` `≤` `≥` `≠` `≈` |
| Geometry | `∠` `△` `≅` `≇` `∼` `⊥` `∥` `∦` `⊙` (SPEC-011 §4.2) |
| Separators | `,` `;` `..` (one atom: U+2025 `‥`) |
| Invisible | U+2062 INVISIBLE TIMES (explicit implicit multiplication, rendered as a thin space) |

**Template atoms.** Every slot is a Row. An empty Row in a slot is a **placeholder** (rendered □).

| `k` | Slots / fields | Meaning in tree |
|-----|----------------|-----------------|
| `frac` | `n`, `d` | Fraction |
| `sup` | `e` | Superscript, postfix: attaches to the operand immediately before it in the Row |
| `sub` | `s`, `lit: true` | **Literal subscript**: part of the preceding identifier's name (`F_net`) |
| `idx` | `s` | **Index subscript**: element access (`v₂`, `M₁,₂`). Rendered like a subscript; visually distinguished by the UI |
| `sqrt` | `b`, optional `i` | Root (`i` = index; absent → square root) |
| `fence` | `o`, `c` (strings), `b` | Delimiters `()`, `[]`, `{}`, `\|\|`, `‖‖`, `⌊⌋`, `⌈⌉`; `o`/`c` may be `""` (invisible, e.g. from a deleted paren) |
| `mat` | `r`: array of arrays of Rows, `o`, `c` | Matrix/vector; all rows MUST have equal length (≥ 1) |
| `int` | `lo`, `hi`, `b`, `v` | Integral; `lo`/`hi` empty → indefinite. `v` = variable of integration |
| `sum` / `prod` | `v`, `lo`, `hi`, `b` | `Σ_{v=lo}^{hi} b` |
| `lim` | `v`, `to`, `b`, optional `dir: "+" \| "-"` | Limit |
| `deriv` | `b`, `v`, optional `n`, `partial: bool` | `dⁿ/dvⁿ b`. The editor rewrites a typed `d/dx` fraction into this template |
| `accent` | `a`: `vec` \| `hat` \| `bar` \| `dot` \| `ddot` \| `tilde`, `b` | Accent over its content. Part of an identifier when `b` is a single identifier |
| `unit` | `u` | **Unit expression.** Content is parsed with unit rules (§5.4). This template is how "m means meter" is recorded |
| `str` | `s` (JSON string) | String literal |
| `geo` | `ref` (`"<region id>#<object id>"`), `as` (`point` \| `seg` \| `len` \| `line` \| `ray` \| `angle` \| `mangle` \| `tri` \| `poly` \| `circle` \| `arc`) | Reference to a diagram object, rendered with its **current** label (SPEC-011 §4.1) |

**Example.** `σ_y ≔ 250 MPa` and `F = ? kN` (as typed):

```json
["σ", {"k":"sub","lit":true,"s":["y"]}, "≔250", {"k":"unit","u":["MPa"]}]
```
```json
{ "tree": ["F="], "props": { "resultUnit": ["kN"] } }
```

**Example.** `A ≔ π d²/4`:

```json
["A≔", {"k":"frac","n":["πd",{"k":"sup","e":["2"]}],"d":["4"]}]
```

### 4.3 Tree invariants

The editor op layer (§9) MUST maintain these:

1. `sup`, `sub`, `idx` MUST NOT be the first atom of a Row. The editor inserts an empty placeholder operand instead: a `fence` with `o: ""`, `c: ""` and an empty body.
2. A `sub` with `lit: true` MUST immediately follow a letter atom, an `accent`, or another `sub` (the last case is invalid; normalize by merging).
3. A `unit` template MUST NOT contain another `unit` template.
4. `mat.r` is rectangular, with at least 1×1.
5. Strings contain only allowed character atoms, NFC.

Violations found when reading a file are repaired by the loader, with a load warning.

### 4.4 Semantic AST (derived)

- **Encoding:** MathJSON-style S-expressions, `["Head", arg…]`.
- **Leaves:** symbols are strings; numbers are `{"num": "<decimal literal as typed>"}`; strings are `{"str": "…"}`.
- Every node carries an optional `span` (tree path range, §9.1) for diagnostics, omitted in caches.

Node catalog (v0):

| Group | Heads |
|-------|-------|
| Region-level | `Define(lhs, expr, show?)`, `DefineGlobal(lhs, expr, show?)`, `Evaluate(expr)`, `EvaluateSymbolic(expr, op)`, `Constraint(rel)` (solve blocks only), `Display(expr)` (math with no evaluation operator) |
| LHS forms | `Symbol`, `FunctionSignature(name, params[])` |
| Arithmetic | `Add`, `Subtract`, `Negate`, `Multiply(…, implicit?)`, `Divide`, `Power`, `Root(b, n)`, `Sqrt`, `PlusMinus`, `Factorial`, `Percent` |
| Quantities | `Quantity(number, unitExpr)`, `Unit(sym)`, `UnitMul`, `UnitDiv`, `UnitPow(u, rational)` |
| Application | `Apply(f, args…)`, `ApplyOrMultiply(name, args…)` (resolved in §7.2), `At(x, i, j?)` |
| Collections | `Matrix(rows)`, `List`, `Range(a, b, step?)` |
| Calculus | `Integrate(b, v, lo?, hi?)`, `Sum(b, v, lo, hi)`, `Product(b, v, lo, hi)`, `Limit(b, v, to, dir?)`, `Derivative(b, v, n)`, `PartialDerivative(b, v, n)` |
| Relations | `Equal`, `Less`, `LessEqual`, `Greater`, `GreaterEqual`, `NotEqual`, `Approx`, `And` (from chains) |
| Constants | `Pi`, `ExponentialE`, `ImaginaryUnit`, `Infinity` |
| Other | `Abs`, `Norm`, `Floor`, `Ceil`, `Accent(kind, x)`, `String`, `Error(code, span)` |

`Error` nodes let partial trees still produce partial ASTs. A region whose AST contains `Error` is not evaluated; it reports the parse diagnostic.

### 4.5 HWR output contract (summary)

The recognizer MUST emit math trees (§4.2), never ASTs or LaTeX. It is allowed to emit `unit` templates and U+2062 when its rescoring decided that structure (§2.1 of the blueprint).

Each emitted atom MAY carry, in a side table keyed by tree path, the stroke IDs it came from and up to 5 alternatives with scores. This is stored in `cache/hwr.json`, not in the tree. Full details are in SPEC-006.

---

## 5. Lexical & grammar rules

### 5.1 Tokens (from a Row)

The lexer scans character atoms left to right; templates are single tokens. Longest match wins, in this priority order:

1. **Number literal:**
   `digits [ "." digits ] [ ("e"|"E") ["+"|"−"] digits ]`, or `"." digits …`.
   - The exponent part only lexes if at least one digit follows (`2e` is the number `2` followed by identifier `e`).
   - **Imaginary suffix:** a number literal immediately followed by `i` or `j`, where the next atom is *not* a letter or digit, lexes as an imaginary literal (`3i`, `2.5j`). `3ix` lexes as `3` followed by the identifier `ix`.
2. **Identifier:** a letter, followed by letters, digits and `′`, plus an optional trailing literal `sub` template (and an `accent` wrapping a single identifier counts as a letter).
   - **Exceptions:** `π`, `∞`, `ⅇ`, `ⅈ`, `∂`, `∇` are always single tokens and never part of identifiers.
   - Examples: `F_net`, `σ_y`, `f′_c` (concrete strength), `Re`, `x2`, `ωt` (a single identifier — see §5.5), `v⃗`.
   - The canonical identifier name is the base characters plus `_` plus the subscript text, e.g. `"σ_y"`, `"f′_c"`. A literal subscript is limited to letters, digits and `,`. In linear text a subscript's comma is written `_`: `T_h_in` is T with the subscript `h,in` (hot inlet).
3. **Built-in prefix function names** (reserved; the full list is in SPEC-002): `sin cos tan cot sec csc asin acos atan sinh cosh tanh asinh acosh atanh ln log exp`. These lex as `Fn` tokens *only* when the whole identifier equals the name. `sinx` is an identifier; `sin x` is a function application.
4. **Operators and relations:** single atoms per §4.2.
5. **U+2062:** an explicit multiplication-by-juxtaposition token.

**Degree and percent:**
- `°` after a numeric operand lexes as the unit `deg` (an implicit `unit` template). `°C` and `°F` inside a `unit` template are units (§6.3).
- `%` is postfix ×1/100.

### 5.1a Square brackets in linear text

In the math tree, units are `unit` templates and matrices are `mat` templates, so brackets are never ambiguous there. In **linear text** (the playground, `lemma calc`, `.lemma.md`), `[` is read by what precedes it:

| `[` follows | Meaning | Example |
|-------------|---------|---------|
| a number, `)`, `]`, or a superscript | **unit** | `3[N]`, `(a+b)[m]`, `x²[m²]` |
| a name | **index** (element access) | `v[2]`, `M[1,2]` |
| anything else: start, an operator, `(`, `,` | **vector / matrix literal** | `[1, 2, 3]`, `[[1,2],[3,4]]` |

The editor converts each form into its template as it is typed; the playground currently implements the unit form only.

**A unit without brackets.** After a number, a run of unit symbols is read as its unit (`12 kN`, `9.81 m/s²`, `287 J/(kg·K)`; a bracketed denominator belongs to the unit). Against names defined earlier in the sheet:

| Written | Reading | Why |
|---------|---------|-----|
| `r = 50 m` after `m = 1500 kg` | 50 metres | A space between number and symbol is how quantities are written (SI Brochure §5.4.3, NIST SP 811 §7.2) |
| `A = 3L` after `L = 4 m` | 3·L | Written against the number, a defined name is a factor |
| `9.81 m/s²` after a mass `m` | the unit | In a compound the unit wins… |
| `5 m/s²` after a distance `s`, `800 N/m` after a mass `m`, `30 kN/g` after a gravity `g` | `E-UNIT-OR-NAME`, with both forms (`800[N/m]` for the unit, `(800 N)/m` for the name); dependents get `E-UPSTREAM` | …unless its last symbol is a defined name that is also a unit: either reading is plausible, so the user decides. Also when every symbol is a defined name and the product would evaluate (`5 m/s²` after `m` and `s` was silently 5·m/s²) |
| `25 m/s·t` after a time `t` | 25 m/s · t | A name multiplied on at the end is a factor |
| `25 K/R_tot`, `10 ms/τ`, `30 K/R` (`R` is not a unit; rankine is `°R`), `325 V/sqrt(2)` | (25 K)/R_tot, … | A name that is not a unit, or a function, divides |
| `100 mm·10 mm`, `50 N·m·0.95` | 100 mm · 10 mm, 50 N·m · 0.95 | A number never starts a unit symbol: it is a factor |
| `F_1²` | (F_1)² | A superscript after a subscript is a power, not part of the name |

Brackets (`2[m]`) always mean a unit. The planned editor chip ("meter or variable m?", BLUEPRINT §2.2) will offer the other reading; until then these rules decide.

**Empty slots in linear text.** `□` (U+25A1) is an empty slot, the linear form of a placeholder (§4.2): `(□)/(□)` is a fraction with both slots empty. It is an atomic operand, so a line with empty slots still parses and renders. Evaluating it gives `E-PARSE-EMPTY-SLOT` (“fill in the empty box”), the same code as an empty Row in the tree. Editors insert templates as text with slots and move between slots with Tab.

### 5.2 Locale independence

Trees store the canonical `.` decimal point and `,` list separator. In locales that use a decimal comma, the **editor** maps typed `,` → `.` and `;` → `,` on input, and maps them back for display and clipboard text. Files are therefore locale-independent.

### 5.3 Precedence (highest first)

| Level | Construct | Associativity / notes |
|-------|-----------|-----------------------|
| 1 | Atomic operands: number, identifier, constant, `fence`, `frac`, `sqrt`, `mat`, `int`/`sum`/`prod`/`lim`/`deriv`, `str` | — |
| 2 | Postfix: `sup` (power), `idx`, `!`, `%`, unit attachment (number followed by `unit`) | Power is right-associative by nesting (`2^3^2` = 2^(3^2)) |
| 3 | Function application: `Fn operand` (prefix built-in), `name fence(…)` | See §5.5 |
| 4 | Unary `+`, `−`, `±` | `−2²` = −(2²) = −4 |
| 5 | Implicit multiplication (juxtaposition, U+2062) | Left |
| 6 | Explicit `·`, `×`, inline `/`, `÷` | Left. Inline `/` followed by an implicit product emits `W-AMBIGUOUS-SLASH` |
| 7 | `+`, `−`, `±`, `∓` | Left |
| 8 | Range `‥` | Non-associative |
| 9 | Relations `< > ≤ ≥ ≠ ⩵ ≈`, and geometric `≅ ≇ ∼ ⊥ ∥ ∦` (SPEC-011) | Chains become `And` (`0 < x < 1`) |
| 10 | Region-level `≔`, `≡`, `=`, `→` | Top level only (§5.6) |

### 5.4 Unit expressions (inside `unit` templates)

```
unitExpr := unitTerm { ("·" | "/" | U+2062 | implicit) unitTerm }
unitTerm := unitSym [sup] | fence(unitExpr) [sup] | frac(unitExpr, unitExpr) | "1"   (only as a numerator)
```

- Exponents in `sup` must be integer or rational literals (e.g. `½`, `1/2`, `-2`).
- Implicit juxtaposition inside a unit is multiplication, with the same precedence as §5.3: `kg/m s` = kg/(m·s), plus `W-AMBIGUOUS-SLASH`.

**Unit symbol resolution** for a maximal letter run (including `°`, `Ω`, `μ`):

1. **Exact match** in the unit database (symbol or alias). `min` = minute, `cd` = candela, `Pa` = pascal.
2. Otherwise **prefix + symbol**, where the symbol is flagged `prefixable` (SI and SI-accepted units only). Longest prefix first, including `da`. `kN`, `mN`, `μm`, `kWh` (if `Wh` is defined), `GPa`.
3. Otherwise `E-UNIT-UNKNOWN`, with suggestions: an edit-distance list and split suggestions (`Nm` → "N·m?").
4. If more than one parse survives step 2 (shouldn't happen with a curated DB; CI checks for it): `E-UNIT-AMBIG`.
5. **Variant names** (`gal`, `ton`, `BTU`, `hp`, `cal`, `pt`, `qt`, …) are flagged `variantOf` in the DB:
   - In a `US`-system notebook they resolve to the US variant, with `I-UNIT-VARIANT`.
   - In any other system they produce `E-UNIT-AMBIG`. Its quick fixes ("US gallon" / "Imperial gallon") write the choice to `notebook.settings.unitVariants`, so the user is asked once per notebook.
   - Explicit names (`galUS`, `galUK`, `BTU_IT`, `BTU_th`, `hp_mech`, `hp_metric`) always work.

### 5.5 Juxtaposition & application rules

1. `NUMBER IDENT` → `Multiply(implicit)`: `2x`.
2. `IDENT IDENT` with no separator can't happen: letters merge into one identifier. `xy` is the identifier `xy`.
   - If `xy` is undefined at its position and both `x` and `y` are defined, the resolver emits `E-UNDEFINED` with the quick fix **"Split into x·y"**, which inserts U+2062.
   - The editor MAY suggest the split while typing, but MUST NOT silently restructure.
3. `IDENT fence(…)` → `ApplyOrMultiply(IDENT, args…)`. It resolves at §7.2 to `Apply` if `IDENT` names a function, and to `Multiply` otherwise. `a(b+c)` with `a ≔ 2` is a product.
4. `Fn operand` (prefix built-in without parentheses): the argument extends over the **following level-2-to-5 chain** (postfix ops, unary minus, implicit products). It stops at explicit level-6 operators, `+`/`−`, relations, or another `Fn` token.
   - `sin 2x` = sin(2x); `sin x²` = sin(x²); `sin x·y` = sin(x)·y; `sin x cos x` = sin(x)·cos(x).
5. **Constants:** `π` is always the constant.
   - `e` is Euler's number **unless** the user defines `e`; then the user's definition wins from that point on, with `W-SHADOW-BUILTIN`.
   - Bare `i` and `j` are ordinary identifiers. The imaginary unit is written as a number suffix (`1i`, `2j`) or as `ⅈ`.
6. **Subscripts:** `x_net` (literal `sub`) is part of a name; `x₂` (`idx`) is element access. They are never confused, because they are different templates.
   - **The SMath dot:** in linear text, a dot inside a name is a literal subscript, as SMath Studio writes it: `σ.y` is `σ_y` and `F.max` is `F_max`. A name starts with a letter that does not continue a number, so decimal points (`2.5`, `1.5e3`) are untouched; comment lines are left as written. The text keeps the dot; the name is `σ_y` everywhere (defining `σ.y` and using `σ_y` is the same name).
   - **Empty subscript boxes:** `□_□`, `σ_□` and `□_y` (the subscript templates before they are filled in) are empty slots, `E-PARSE-EMPTY-SLOT`.

### 5.6 Region-level grammar

```
region      := define | global | evaluate | symbolic | display
define      := lhs "≔" expr [ "=" ]          → Define(lhs, expr, show = has "=")
global      := lhs "≡" expr [ "=" ]          → DefineGlobal(...)
evaluate    := expr "="                      → Evaluate(expr)   (result + props.resultUnit are outputs/props, not tree content)
symbolic    := expr "→"                      → EvaluateSymbolic(expr, props.symbolic ?? {op:"simplify"})
display     := expr                          → Display(expr)    (rendered, type-checked, not evaluated)
lhs         := IDENT | IDENT fence("(" IDENT {"," IDENT} ")")
constraint  := relation                      (only inside solve blocks, §8)
```

- `props.symbolic`: `{op: "simplify" | "expand" | "factor" | "solve" | "diff" | "integrate" | "series" | "substitute", vars?: [...], extra?: {...}}`.
- **As built (stage 34), linear text:** a line ending in `->` or `→` is `symbolic`. With no `props.symbolic`, the operation is the outer call when it names one (`expand(e) ->`, `factor(e)`, `simplify(e)`, `diff(e, x)`, `integrate(e, x)`, `solve(a = b, x)`), else `simplify`. User functions defined above are put in before the backend sees the formula. The result is an output (not tree content), as for `=`; the reader marks the line `I-SYMBOLIC` and a reader that has a backend replaces that with the answer, or `W-SYMBOLIC`. Exam mode gives no symbolic results.
- **Editor convenience (not grammar):** typing `=` directly after an identifier that is undefined at that position converts the `=` into `≔`. Backspace reverts it.
- Inside solve-block constraint rows, typed `=` is inserted as `⩵`.
- **Function pattern:** typing `y = expr` where `y` is undefined and `expr` contains **exactly one** undefined name `x` (not a unit, not a built-in) converts the region to `y(x) ≔ expr`. Backspace reverts.
- **Auto-plot:** when a region becomes a single-parameter function definition and `settings.autoPlot` is true (default), the editor inserts a `plot` region directly after it in the same transaction. One undo removes the plot only; a second undo reverts the conversion. A writer MAY leave `autoPlot` out when it is true; a reader treats a missing value as true. The setting is the editor's: the engine and the command line ignore it.
- These are editor rules. The stored tree is always the converted form, so the parser stays scope-free (§1.1).
- A region containing `≔`, `≡`, `=` or `→` anywhere other than the top level is `E-PARSE-NESTED-ASSIGN`.

---

## 6. Dimensions & units

### 6.1 Dimension vector

```
Dim = { L, M, T, I, Θ, N, J, A ; ext: SortedMap<Name, Rat> }
```

- L, M, T, I, Θ, N, J are the seven SI base dimensions. `A` is the **plane-angle quasi-dimension** (§6.5).
- `ext` holds extension dimensions declared by the unit DB (e.g. `information`, `currency`). It is empty for most quantities.
- Exponents are reduced rationals with numerator ∈ [−127, 127] and denominator ∈ [1, 12]. Overflow → `E-DIM-EXP-RANGE`.

### 6.2 Quantity value

```
Quantity = { value: Number, dim: Dim, point: bool }
Number   = Exact(BigRational) | Float(f64) | Complex(f64, f64)
```

- `value` is always in **coherent SI** (base units, no prefixes).
- `point` is true only for quantities entered with an **affine** unit (§6.3) and their affine descendants.

### 6.3 Units

A unit converts to SI as **`SI = scale · x + shift`**:

- `scale` is an exact rational where the definition is exact; otherwise a float, marked `exact = false`.
- `shift` ≠ 0 only for affine units.

| Example | scale | shift | kind |
|---------|-------|-------|------|
| `in` | 254/10000 | 0 | absolute |
| `lbf` | 0.45359237 × 9.80665 (exact) | 0 | absolute |
| `°C` | 1 | 273.15 | **affine** |
| `°F` | 5/9 | 45967/180 (= 459.67 × 5/9) | **affine** |
| `Δ°C` / `Δ°F` | 1 / 5/9 | 0 | absolute (delta) |
| `psig` | psi | `notebook.settings.pressureReference` (default 101325 Pa) | **affine** |
| `deg` | π/180 (float) | 0 | absolute, dim A |

Unit DB records (format in SPEC-003): `symbol`, `aliases`, `definition` (an expression over other units, exact where possible), `prefixable`, `systems`, `kind`, `quantityKind` hint (e.g. `torque` vs `energy`), `source` (e.g. "NIST SP 811 B.8"), and `deprecated?`.

### 6.4 Affine (point) semantics

| Operation | Result | Diagnostic |
|-----------|--------|------------|
| Enter `20 °C` | point, value 293.15 K | — |
| Enter `20 Δ°C` | delta (not point), 20 K | — |
| point − point | delta | — |
| point ± delta | point | — |
| point + point | — | `E-AFFINE-ADD` |
| point × or ÷ scalar or other quantity | non-point, uses the absolute value | `W-AFFINE-SCALE` if the point came from a non-zero-shift unit ("2 × 20 °C uses 293.15 K") |
| point in a non-linear function (`ln T`, `T^4`) | non-point, absolute value | none (physically correct, e.g. radiation) |
| Affine unit inside a compound unit (`J/(kg·°C)`) | the °C there is read as Δ°C | `I-AFFINE-AS-DELTA` (info, once per region) |
| Display a delta in `°C` | no shift applied; shown as `Δ°C` | — |
| Display a point in `°C` | shift applied | — |
| `psig` → any pressure | adds the reference | `W-GAUGE-REF` shows the reference value |

### 6.5 Angles

- `A` is tracked for display and diagnostics but is **soft**: A^n is compatible with dimensionless in `+`, `−`, comparison and conversion. Dimension equality for compatibility ignores `A`; for display and unit choice it uses `A`.
- Trig functions take A¹ or dimensionless arguments. Any other dimension → `E-DIM-FN-ARG`. A dimensionless argument gets the hint `I-ANGLE-RAD-ASSUMED` (once per region, can be turned off).
- Converting `Hz` ↔ `rad/s` is allowed but emits `W-ANGLE-HZ` ("no factor of 2π is applied"). Only a frequency (apart from angle, exactly 1/time) gets it: a settling time `4/(ζ·ω_n)` in s/rad shown in s, a torque `P/n` or an energy `I·n²/2` from a speed in rpm do not.
- Steradian is A².

### 6.6 Static dimension checking (type inference)

This runs before evaluation, on every edit, for every region (including `Display` regions).

1. Each AST node gets a dimension **term**: a constant Dim, or a linear expression over dimension variables. The approach follows Kennedy-style units-of-measure types.
2. Rules:
   - `Add`, `Subtract` and relations unify their operands.
   - `Multiply` and `Divide` add or subtract exponent vectors.
   - `Power(x, n)` requires `n` dimensionless. If `x` is not dimensionless, `n` must be a **compile-time rational constant** (`E-DIM-POW-VAR` otherwise), and the result is `dim(x)·n`.
   - Transcendental functions require dimensionless arguments (§6.5 for trig).
   - `Integrate(b, v)` → `dim(b)·dim(v)`; `Derivative(b, v, n)` → `dim(b)·dim(v)^(−n)`.
   - `Sum` and `Product`: the body is unified per term; for `Product` with symbolic bounds, the body must be dimensionless.
3. **User functions are dimension-polymorphic.** `f(x) ≔ x² + 1` has type `∀d. d → d²` with the constraint `d² ~ 1`, so `d = 1`: only dimensionless arguments are allowed. The call `f(3 m)` → `E-DIM-ADD`, reported **at the call site** with a pointer to the definition.
4. Dimension variables are solved by Gaussian elimination over ℚ (exponent space). An inconsistent system gives the error named by the rule that introduced the conflict.
5. Errors never abort the pass. Each region collects all its dimension errors, and downstream regions that depend on an erroneous value get only `E-UPSTREAM` (no cascades).

### 6.7 Result unit selection (display only; never affects values)

1. If `props.resultUnit` is set: its dimension must equal the result's (ignoring A) → convert; otherwise `E-RESULT-UNIT-MISMATCH`.
2. Otherwise look up the **notebook unit system** (`SI`, `SI-mm`, `US`, `custom`). Each system maps Dim → a preferred unit (e.g. `SI-mm`: L→mm, force→N, stress→MPa).
   - Where a dimension has several common names (N·m vs J), the result's **quantity-kind provenance** decides: J only if an input carried an energy-kind unit, otherwise N·m.
3. If the dimension is not in the map: compose the system's base units in the canonical order `kg m s A K mol cd`, with negative exponents written as a denominator.
4. **Auto-prefix** (if the system enables it for that unit): choose the SI prefix (multiples of 10³ only) that puts the mantissa in `[1, 1000)`. Never for `kg` (prefix the gram instead), `°C`, or units flagged `noAutoPrefix`.

### 6.8 Diagnostic catalog (v0)

Severity: **E** error (region not evaluated), **W** warning (evaluated, flagged), **I** info.

| Code | Sev | Trigger |
|------|-----|---------|
| `E-PARSE` | E | Tree does not parse (sub-codes: `-EMPTY-SLOT`, `-NESTED-ASSIGN`, `-TRAILING-OP`, …) |
| `E-UNDEFINED` | E | Name not defined at this position (quick fixes: split, define, global) |
| `E-UPSTREAM` | E | Depends on a region in error |
| `E-DIM-ADD` | E | Incompatible dimensions in `+`, `−` |
| `E-DIM-COMPARE` | E | Incompatible dimensions in a relation |
| `E-DIM-FN-ARG` | E | Function requires a dimensionless (or angle) argument |
| `E-DIM-POW-EXP` | E | Exponent not dimensionless |
| `E-DIM-POW-VAR` | E | Non-constant exponent applied to a dimensional base |
| `E-DIM-EXP-RANGE` | E | Exponent overflow |
| `E-DIM-SOLVE-INCONSISTENT` | E | Solve-block equations imply contradictory dimensions |
| `E-UNIT-UNKNOWN` | E | Unknown unit symbol |
| `E-UNIT-AMBIG` | E | More than one unit parse, or a variant name (`gal`) in a non-US notebook with no stored choice |
| `E-UNIT-OR-NAME` | E | After a number, a unit whose last symbol is also a name defined above (`800 N/m` after a mass `m`); the message gives both bracketed forms (§5.1a) |
| `E-RESULT-UNIT-MISMATCH` | E | Requested result unit has the wrong dimension |
| `E-AFFINE-ADD` | E | point + point |
| `E-GLOBAL-DEPENDS-LOCAL` | E | `≡` definition uses a local (`≔`) name |
| `E-CYCLE` | E | Cycle among global definitions |
| `E-RECURSION` | E | Function calls itself (not supported in v0) |
| `E-DOMAIN` | E | Math domain error (e.g. `ln(−1)` in real-only mode, division by zero) |
| `E-SOLVE-NO-CONVERGE` | E | Solver failed; reports best residual |
| `E-SOLVE-COUNT` | E | A solve block has fewer equations than unknowns |
| `E-SOLVE-DEPENDENT` | E | Linear equations of a solve block are not independent: infinitely many solutions (§8) |
| `E-SOLVE-INCONSISTENT` | E | Linear equations of a solve block contradict each other: no solution (§8) |
| `E-DIM-LIMITS` | E | The two limits of an integral or a root search have different dimensions |
| `W-INTEGRAL-ACCURACY` | W | A numeric integral's error estimate is large (the integrand jumps or is singular) |
| `E-TIMEOUT` | E | Evaluation exceeded its budget (retry available) |
| `W-AFFINE-SCALE` | W | Multiplicative use of a °C/°F point |
| `W-GAUGE-REF` | W | Gauge pressure converted using the reference |
| `W-ANGLE-HZ` | W | Hz ↔ rad/s conversion |
| `W-AMBIGUOUS-SLASH` | W | Inline `/` followed by an implicit product |
| `W-SHADOW-BUILTIN` | W | User definition shadows a built-in name |
| `I-REDEFINE` | I | Name redefined (shown as a subtle marker, not a warning, since redefinition is normal) |
| `W-UNIT-DB-CHANGED` | W | A unit definition changed between DB versions and moved this result beyond display precision (§10.5) |
| `W-ILL-CONDITIONED` | W | Linear solve or inverse with condition estimate > 1e12 |
| `W-PRECISION-LOSS` | W | Catastrophic cancellation detected (relative result ≪ operand magnitudes, > 8 digits lost) |
| `W-UNIT-DEPRECATED` | W | E.g. US survey foot |
| `W-ORDER-NEAR-TIE` | W | Reading order near the row-tolerance boundary |
| `W-SOLVE-DEFAULT-GUESS` | W | Solve unknown had no guess |
| `I-ANGLE-RAD-ASSUMED` | I | Trig of a dimensionless argument |
| `I-AFFINE-AS-DELTA` | I | °C inside a compound unit read as Δ |
| `I-UNIT-VARIANT` | I | Ambiguous-name unit resolved to its default variant (e.g. `gal` → US gallon) |
| `I-SOLVE-OTHER-ROOT` | I | A one-equation solve block's quadratic has another real solution; the message gives a guess that leads to it |
| `I-COMPLEX-RESULT` | I | Real-looking input produced a complex result |
| `I-SYMBOLIC` | I | A symbolic line (`… →`) waiting for a symbolic backend (the reader has none) |
| `W-SYMBOLIC` | W | A symbolic line has no result: no backend (Python with SymPy), mixed kinds of quantity, Exam mode, or the answer failed the numeric check |
| `E-INK-UNCONFIRMED` | E | Handwritten region below the recognition-confidence gate, or top-2 candidates disagree; waits for a one-tap confirmation before evaluating |
| `E-PLOT-DIM-MISMATCH` | E | A plot's traces show more than two dimensions (the first goes on the left axis, the second on the right axis) |
| `E-PLOT-LOG` | E | A log axis would have to show zero or less (a range starting at 0), or uses a unit with a shifted zero (°C) |
| `W-PLOT-VIEW` | W | The plot's stored zoomed view does not fit its axis (wrong dimension, or zero or less on a log axis); the whole range is shown |
| `W-PLOT-ALIASING` | W | Function oscillates faster than the plot's sampling resolution |
| `I-PLOT-DOMAIN-GAP` | I | Part of the range is outside the function's real domain (drawn as a gap) |

Each diagnostic is `{code, severity, span: {path, start, end}, message, fixes?: [{label, ops}]}`. Fixes are op lists (§9), so applying a fix is undoable.

---

## 7. Evaluation semantics

### 7.1 Pipeline per region

```
tree ─parse─► AST ─resolve─► bound AST ─typecheck─► dims ─evaluate─► Value ─format─► display
```

Each stage is cached by a content hash of its inputs. The **evaluation key** is
`hash(AST, resolved input value hashes, engine version, numeric settings)`.
Display settings (unit system, sig figs) are **not** part of the evaluation key; they only affect `format`.

### 7.2 Scope & name resolution

At reading-order position *p* (inside an isolated page, only positions on that page count), a name *n* resolves in this order:

1. The **latest local definition** (`≔`, or a solve-block output) of *n* strictly before *p*.
2. Otherwise a **global definition** (`≡`) of *n* anywhere in scope.
3. Otherwise a **built-in** (constant, function, or unit-named constant such as `g` → standard gravity. Defined in SPEC-002 and reported in the tooltip).
4. Otherwise `E-UNDEFINED`.

Further rules:

- Each definition is an SSA version (`x#1`, `x#2`, …). Redefinition is legal and common.
- Globals are evaluated first, in their own reading order. They may reference other globals and built-ins only (`E-GLOBAL-DEPENDS-LOCAL`); cycles among them → `E-CYCLE`.
- **Functions** use lexical capture: free variables in a function body bind to the SSA versions visible **at the definition position**. Parameters shadow outer names inside the body. Recursion → `E-RECURSION` in v0.
- `ApplyOrMultiply(n, args)` becomes `Apply` if *n* resolves to a function value, and `Multiply` if it resolves to a non-function value. Multiple arguments with a non-function → `E-PARSE-ARGS`.

- **Figures (SPEC-011 §2.2, as built in stage 36).** A `geometry` region's measures are local definitions at the figure's reading-order position, as if it were a sheet of lines `AB = 4[cm]`, `m∠ABC = 56.31°` (from `measures[].value`). `∠` is a letter in names, so `m∠ABC` is one name. A measure can't be set from outside (`lemma set`: "measured from a figure").

### 7.3 Dependency graph & recomputation

- **Nodes:** regions. **Edges:** each resolved name use → the region defining that SSA version.
- Edges point backwards in reading order, except edges to globals, which are evaluated first. The graph is therefore acyclic by construction (global cycles are rejected).
- On any op that touches a region (tree, props or anchor change; anchor changes can alter reading order):
  1. reparse and re-resolve the affected regions;
  2. diff their edges;
  3. mark the region and all transitive dependents **dirty**;
  4. recompute dirty regions **in reading order**, skipping any whose evaluation key is unchanged (memo hit).
- A reading-order change (moving a canvas region) re-resolves every region at or after the earliest affected position.
- **Implementation (2026-12-09).** The engine does not store the graph. It keeps a memo of the last evaluation, per settings: each region with its result and the names it defined, keyed by its text, its result unit and its inputs (the bindings of the names it uses, functions by identity). Every region is visited in reading order; one whose key is unchanged takes its result from the memo and re-binds its names. Because a region's inputs are what the regions above left, this skips exactly the regions steps 1–3 would leave clean. Steps of working (`=`/`≈`/`⇔` lines) are always evaluated: they read the region above and the numbers typed above. A memo result is always identical to a fresh evaluation's.

### 7.4 Async, cancellation, determinism

- Each evaluation has a **cost class**: `instant` (plain numeric), `heavy` (solve blocks, numeric integrals over ~10⁴ evaluations, large matrices), or `external` (symbolic backend).
- `heavy` and `external` work runs off the edit path. Dependents of a pending region show **stale** (◌) with their previous value greyed out.
- A new edit cancels any in-flight evaluation whose evaluation key changed.
- Default budgets: `heavy` 2 s, `external` 5 s, then `E-TIMEOUT` with a retry offering 10× the budget.
- Results MUST be independent of scheduling. Concurrency only reorders *when* results arrive, never *what* they are.

### 7.5 Errors

- A region in error produces no value. Dependents report only `E-UPSTREAM`, linked to the root cause.
- `Display` regions are type-checked but produce no value and have no dependents.

### 7.6 Numeric policy (normative)

1. **Literals are exact.** A decimal literal becomes an exact rational (`0.1` = 1/10).
2. **Exact arithmetic** is used for `+ − × ÷`, integer powers (|n| ≤ 1024), and unit conversions with exact factors. A result switches to `Float` when its numerator or denominator exceeds 256 bits, or when any operand is `Float`.
3. **Transcendental and irrational operations** (`sqrt` of non-perfect squares, trig, `exp`, `ln`, `π`, non-integer powers) produce `Float`.
   - Exception: rational roots of perfect powers stay exact (`√(16/9)` = 4/3).
4. `Float` is IEEE-754 binary64. Elementary functions use one pinned **pure-Rust libm** on all platforms. Fused multiply-add contraction is not used. This is what makes results bit-identical across platforms.
5. **Complex numbers:** operations on reals that leave the real domain (`√(−4)`, `ln(−1)`) return complex results with `I-COMPLEX-RESULT`, unless `settings.realOnly = true` (then `E-DOMAIN`).
6. **Division by zero:** exact → `E-DOMAIN`. Float → `E-DOMAIN` as well (no IEEE `inf` surfaced to users in v0), except inside solvers, which handle it internally.
7. **Equality relations** on floats are evaluated with relative tolerance `settings.compareTol` (default 1e-12) and absolute floor `1e-300` in SI. Exact values compare exactly.

### 7.7 Display formatting (defaults)

| Setting | Default |
|---------|---------|
| `sigFigs` | **4** (trailing zeros trimmed). Applies to Float results and to exact results that don't terminate within `exactDigits` |
| `exactDigits` | **10**. An exact result whose decimal expansion terminates within 10 significant digits is shown **in full** (`293.15 K`, `98.0665 N`, `25.4 mm`), so exact inputs never look rounded |
| Full precision | Hover or select any result to see the full value (all exact digits, or the shortest round-trip float) with a copy button |
| `notation` | `engineering-prefix` (§6.7 auto-prefix); fallback `scientific` when no prefix applies and \|x\| ∉ [1e-3, 1e6) |
| `exact` display | Decimal; `fraction` mode MAY show `1/3` |
| Rounding | Apply round-half-away-from-zero to the **shortest round-trip decimal** of the value (so `0.15` displays `0.2` at 1 s.f., matching user intuition rather than binary artifacts) |
| Rounded marker | Show `≈` instead of `=` when the displayed value is a rounding of an exact value |
| Booleans | `true` / `false` |
| Complex | `a + bi` (or `j` per `settings.imaginaryUnit`) |
| Secondary units | If `settings.secondaryUnitSystem` is set (Engineer mode default: `US` when primary is SI, and vice versa), results also show `(…)` in that system |

### 7.8 Solver modes (normative)

`settings.mode` ∈ {`engineer` (default), `student`}, overridable per region (`props.mode`).

1. **Values are mode-independent.** The evaluation key (§7.1) MUST NOT include the mode. The same notebook produces identical `cache/results.json` values in both modes.
2. **Severity mapping.** In Engineer mode these diagnostics are promoted:

| Diagnostic | Standard / Student | Engineer (strict) |
|------------|--------------------|-------------------|
| `W-AFFINE-SCALE`, `W-ANGLE-HZ`, `W-AMBIGUOUS-SLASH`, `W-UNIT-DEPRECATED`, `W-SOLVE-DEFAULT-GUESS` | W | **E** (value withheld; quick fix offered) |
| `I-ANGLE-RAD-ASSUMED`, `I-UNIT-VARIANT` | I | **W** |

   A promoted error withholds the region's value (and its dependents get `E-UPSTREAM`). It never changes the value.
3. **Presentation:**
   - Student mode shows verified steps (SPEC-010), substitution lines and factor-label conversions.
   - Engineer mode shows results with secondary units.
   - Steps and substitution lines are derived output, cached in `cache/steps.json`, never stored as source.
4. **Exam mode** (`settings.exam: true`, typically admin-locked) disables steps, symbolic evaluation (`→`) and "check my work", whatever the mode.

---

## 8. Solve blocks

A `solve` region is a container:

```json
{
  "kind": "solve",
  "unknowns": [ { "name": "a", "guess": ["1", {"k":"unit","u":["m/s²"]}] } ],
  "constraints": [ ["F⩵m·a"] ],
  "props": { "method": "auto", "tolRel": "1e-10", "maxIter": 200 }
}
```

1. **Position:** the block is one region in reading order. Constraints see the outer scope at the block's position, plus the unknowns.
2. **Outputs:** the block **defines** each unknown at its position (SSA), exactly like `≔`. Later regions can use `a`.
3. **Guesses:**
   - from `unknowns[].guess` if non-empty;
   - otherwise from the latest preceding definition of the same name (Mathcad-compatible);
   - otherwise `1` in the inferred dimension's coherent SI unit, with `W-SOLVE-DEFAULT-GUESS`.
   - Two or more equations, all linear in the unknowns and independent, have one solution whatever the guess, so they get no `W-SOLVE-DEFAULT-GUESS`. Nor does one equation where the unknown appears once and every operation around it is undone one-to-one (`F = m·a` for a, `T = T_0·e^(−t/τ)` for t; not a square or another even power, which has a second root): cases 49 and 69.
4. **Dimension inference:**
   - Unknowns without a dimensional guess get dimension variables; constraints are unified (§6.6) and solved over ℚ.
   - Inconsistent → `E-DIM-SOLVE-INCONSISTENT`.
   - Under-determined: unresolved unknowns are dimensionless, with a warning.
   - A guess with the wrong dimension for the inferred one is an error.
5. **Method (`auto`):**
   - all constraints linear in the unknowns → LU;
   - a single polynomial unknown → companion-matrix roots, returning the root nearest the guess (`props.allRoots: true` returns a vector);
   - a single scalar unknown with a bracket → Brent;
   - otherwise → Newton with line search, falling back to Levenberg–Marquardt.
   - Unknowns are **nondimensionalized** by their guess magnitude (or unit scale) before solving.
   - **Linear equations, as many as unknowns,** are read as `Σ aⱼ·xⱼ + c = 0` (each evaluated at 0 and at 1 of each unknown's dimension, and checked to be linear at two more points). If they are not independent, the block is `E-SOLVE-DEPENDENT` (infinitely many solutions: `x + y = 3`, `2x + 2y = 6`) or `E-SOLVE-INCONSISTENT` (none: `x + y = 3`, `x + y = 4`), and no value is given.
   - **One equation whose unknown appears more than once,** linear or quadratic: a quadratic with two real roots still gives the root its guess leads to, with `I-SOLVE-OTHER-ROOT` naming the other and a guess for it (`solve x ≈ 3:`).
6. **Acceptance:** every constraint must satisfy `|lhs − rhs| ≤ tolRel · max(|lhs|, |rhs|, s)` in SI, where `s` is that constraint's characteristic scale (the largest term magnitude). The residuals are available in the result tooltip.
7. **Inequality constraints** (`<`, `≤`, …) are v1.x (they need an optimizer). In v0 they produce `E-PARSE-UNSUPPORTED`.

---

## 9. Edit operations

### 9.1 Paths & carets

- **Tree path:** an array of steps from the region's root Row. An integer means an atom index in the current Row. A string means a slot name in the current template.
  - Matrix cells: `["r", rowIndex, colIndex]`.
  - Example: `[3, "n", 0]` is atom 0 of the numerator of the fraction at atom 3.
- Atom indices count **atoms**, not JSON array elements. A string run of length k counts as k atoms.
- **Caret** = `(rowPath, offset)` with `0 ≤ offset ≤ len(row)`. **Selection** = `(rowPath, start, end)`, always within one Row. Selecting across Rows extends to the smallest enclosing template.

### 9.2 Primitive op

All tree edits reduce to one primitive:

```
Splice(region, rowPath, start, deleteCount, insert: Atom[]) → removed: Atom[]
inverse: Splice(region, rowPath, start, insert.length, removed)
```

Higher-level editor commands (wrap-in-fraction, unwrap, add matrix row, …) are **compositions of Splices** with a semantic `label`. Undo of a command is the reverse sequence of inverse Splices, so undo is exact by construction.

Examples:

| Command | Splice(s) |
|---------|-----------|
| Type `x` | `Splice(row, c, 0, ["x"])` |
| `/` after operand `[s, e)` | `Splice(row, s, e−s, [{frac, n: removed, d: []}])`; caret → `[s, "d", 0]` |
| Remove fraction, keeping both parts | `Splice(parent, i, 1, n ++ ["/"] ++ d)` |
| Add matrix row | `Splice(parent, i, 1, [matWithExtraRow])` (the template is replaced whole) |
| Accept "split xy" fix | `Splice(row, i+1, 0, ["⁢"])` |

### 9.3 Notebook-level ops

| Op | Inverse |
|----|---------|
| `CreateRegion(snapshot)` | `DeleteRegion(id)` |
| `DeleteRegion(id)` → snapshot | `CreateRegion(snapshot)` |
| `MoveRegion(id, newAnchor)` → old | `MoveRegion(id, old)` |
| `SetRegionProps(id, patch)` → old values | `SetRegionProps(id, oldPatch)` |
| `ReplaceTree(id, tree)` → old (used by HWR conversion, paste, migrations) | `ReplaceTree(id, old)` |
| `AddStrokes(page, strokes[])` | `RemoveStrokes(ids)` |
| `RemoveStrokes(ids)` → strokes | `AddStrokes` |
| `TransformStrokes(ids, matrix)` → old points | Restore old points (never inverts the matrix: floating-point round-off) |
| `CreatePage` / `DeletePage` / `MovePage` / `SetPageProps` | Symmetric |

- **Transaction** = `{txId: ULID, actor, time, label, ops[]}`. A transaction is the undo unit.
- Consecutive typing in one Row within 1 s coalesces into one transaction.
- The pixel eraser is `RemoveStrokes` + `AddStrokes` (the split halves) in one transaction.
- **Implementation (2026-12-09).** The playground (`app/src/history.ts`) records `CreateRegion`, `DeleteRegion`, `MoveRegion` (place and width), `SetRegionProps`, a reorder of its region list, and, for a box that holds text, a `Splice` of that text (the math tree comes with the structured editor). It derives the ops from the page before and after each change, so every way of editing is recorded. The 1 s coalescing applies to any change of the same kind to the same regions (moves however long the drag, typing at most 4 s); 200 transactions are kept.

### 9.4 Sync-readiness constraints

The CRDT mapping is decided in SPEC-007. This spec only fixes:

- Sibling order (pages, flow regions) uses **fractional index keys** (base-62 strings; insert between two keys by generating a key that sorts between them). They map onto any sequence CRDT.
- A math region's `tree` is one **last-writer-wins register** at the sync level. Concurrent edits to the same equation are rare; on conflict both versions are kept and the user resolves. Text regions use a text CRDT.
- Strokes form an add-wins set keyed by stroke ID. Stroke transforms are LWW per stroke.
- All ops are expressed in IDs, never positions in other regions.

---

## 10. Serialization (`.lemma`)

The container layout is in [BLUEPRINT §1.3](../BLUEPRINT.md#13-file-format-lemma). This section adds the normative details.

### 10.1 `manifest.json`

```json
{
  "format": "lemma",
  "formatVersion": "0.1.0",
  "parserVersion": 1,
  "unitDbVersion": "2026.1",
  "app": { "name": "MathForge", "version": "0.1.0" },
  "notebook": {
    "id": "01JDX5…",
    "title": "Beam calcs",
    "settings": {
      "unitSystem": "SI-mm",
      "rowTolerance": 300,
      "pressureReference": "101325",
      "realOnly": false,
      "imaginaryUnit": "i",
      "compareTol": "1e-12",
      "display": { "sigFigs": 4, "exactDigits": 10, "notation": "engineering-prefix" },
      "unitVariants": { "gal": "galUS" },
      "mode": "engineer",
      "secondaryUnitSystem": "US",
      "autoPlot": true,
      "exam": false
    }
  },
  "pages": [ { "id": "01JDX6…", "order": "a0" }, { "id": "01JDX7…", "order": "a1" } ],
  "requires": []
}
```

- Numeric settings are **strings** so that exact values survive JSON.
- `teacher` (optional): the teacher's keys and the signature of locked content (SPEC-011 §8.4, ADR-0006). `submissions` (optional): the student's Submit snapshots, `[{"at", "hash"}]`. A region's `props.locked: true` marks content the teacher locked: an editor MUST NOT change or delete it unless the teacher password was given, and SHOULD show when the signature no longer matches. `props.answer` (SPEC-011 §8.2) may be on a `sheet` or a `text` region.
- `examLock` (optional): Exam mode locked by a teacher's password, `{"kdf": "pbkdf2-sha256", "iterations": 600000, "salt": "<base64>", "verifier": "<base64>"}` (SPEC-011 §8.4, ADR-0004). An editor MUST NOT turn Exam mode off while it is present, until the password matches the verifier.
- `requires` lists optional plugins whose regions appear in the file (e.g. `"symbolic.giac"`). A reader without a plugin MUST still open the file, show cached output, and mark those regions read-only.

### 10.2 Page file `pages/<id>.json`

```json
{
  "id": "01JDX6…",
  "kind": "canvas",
  "size": { "w": 21000, "h": 29700 },
  "template": { "type": "grid", "spacing": 500, "major": 5, "color": "#c8d4e0" },
  "scope": "continue",
  "regions": [
    {
      "id": "01JDX8…",
      "kind": "math",
      "anchor": { "x": 2000, "y": 3000, "z": 0 },
      "tree": ["F≔12.5", {"k":"unit","u":["kN"]}],
      "origin": { "type": "typed" }
    },
    {
      "id": "01JDX9…",
      "kind": "math",
      "anchor": { "x": 2000, "y": 4200, "z": 0 },
      "tree": ["σ≔", {"k":"frac","n":["F"],"d":["A"]}, "="],
      "props": { "resultUnit": ["MPa"] }
    }
  ],
  "ink": "ink/01JDX6….strokes"
}
```

### 10.3 Caches (`cache/`)

- `cache/results.json` maps region ID → `{evalKey, value, diagnostics, display}`.
- **Values:**

```json
{ "t": "q", "v": "50000000", "exact": true, "dim": [-1,1,-2,0,0,0,0,0], "point": false }
{ "t": "q", "v": "4.4482216152605", "exact": true, "dim": [1,1,-2,0,0,0,0,0] }
{ "t": "q", "v": "0.7071067811865476", "exact": false, "dim": [0,0,0,0,0,0,0,0] }
{ "t": "c", "re": "0", "im": "2", "dim": [0,0,0,0,0,0,0,0] }
{ "t": "m", "rows": [[ {…}, {…} ], [ {…}, {…} ]] }
```

  - Exact values are stored as decimal strings when they terminate, otherwise as `"p/q"`.
  - Floats are stored as the **shortest round-trip decimal**.
  - `dim` order: `[L, M, T, I, Θ, N, J, A]`, with an optional `"ext": {…}`. Exponents are integers or `"p/q"` strings.
- `cache/ast.json` holds region ID → AST. `cache/render/` holds SVG snapshots. `cache/hwr.json` holds the §4.5 side table.
- Everything under `cache/` MAY be deleted. Readers MUST rebuild or tolerate its absence. Writers MUST NOT store any information *only* in the cache.

### 10.4 Stroke stream `ink/<page>.strokes` (binary, little-endian)

```
Header   : magic "LMST" | u16 version=1 | u16 flags | u32 strokeCount | u16 toolCount | Tool[toolCount]
Tool     : u8 type(0 pen,1 highlighter,2 shape) | u32 rgba | u16 baseWidth (lu) | u8 pressureCurveId
Stroke   : 16B ULID | varint toolIndex | varint pointCount | u8 channels(bitmask: P=1,TX=2,TY=4,TW=8,T=16)
           | i32 x0 | i32 y0 | u32 t0_ms_low | Point[pointCount-1]
Point    : zigzag-varint dx | zigzag-varint dy | [u16 pressure 0..4095] | [i8 tiltX] | [i8 tiltY]
           | [u16 twist] | [varint dt_ms]
```

- Coordinates are in lu (10 µm). Raw, unsmoothed digitizer points are kept; smoothing happens only in the renderer.
- Unknown `channels` bits MUST be skipped using a per-stroke byte length (version 1 adds `u32 byteLen` after the ULID; reserved now).

> **As built (stage 42, 2026-12-14).** The playground writes and reads this stream (`app/src/ink.ts`), and Rust reads and writes it (`lemma_format::ink`, `Notebook::page_ink`). Version 1 **has** the `u32 byteLen` after each ULID: the number of bytes that follow, to the end of the stroke, so a reader skips a stroke whose `channels` it doesn't know. Only channel P (pressure) is written, and only for a stylus that reports it; with P, the first point's `u16` pressure follows `t0_ms_low`, then each later point carries its own. `t0_ms_low` is 0 (not recorded) and `pressureCurveId` 0. Tool types written: 0 pen and 1 highlighter (drawn at six times the base width, 35 % opaque). The page's `ink` field names the part; strokes are page ink (§2.5) on canvas pages, with no stroke groups or recognition yet. Print and the flow exports place the ink in bands: strokes whose heights overlap (within 16 px) form one band, placed among the region rows by its top.

### 10.5 Versioning

- `formatVersion` is semver. Minor versions add optional fields only. Readers MUST ignore unknown fields **and preserve them on save**. Major versions require a migration.
- **`parserVersion`:**
  - If a later parser would read an existing tree differently, it MUST ship a migration that rewrites old trees (for example by inserting explicit U+2062 or a `fence`) so their meaning is preserved.
  - Golden tests compare `parse_old(tree)` against `parse_new(migrate(tree))`.
  - Silent meaning changes are a P0 bug.
- `unitDbVersion`: if a unit definition changes value (rare; e.g. a deprecation), files keep evaluating with the newer DB, but regions whose results change by more than display precision get a one-time `W-UNIT-DB-CHANGED`.

---

## 11. Conformance tests (first set)

These run in CI against the reference core. Linear notation is used for readability: `:=` is `≔`, `[u]` is a `unit` template, `a/b` is a `frac`, `^` is a `sup`, `_x` is a literal `sub`, and `⟦…⟧` marks a solve block. Defaults: unit system `SI`, `sigFigs` 4, `exactDigits` 10, mode `student` (standard severities). Cases 61–68 check the §7.8 severities in both modes: the value is the same, the severity is stricter in Engineer mode, and an error withholds the value.

| # | Input (regions in order) | Expected |
|---|--------------------------|----------|
| 1 | `2+3=` | `5` |
| 2 | `0.1+0.2=` | `0.3` (exact) |
| 3 | `1/3=` | `≈ 0.3333` (exact 1/3 doesn't terminate) |
| 4 | `x:=3` · `2x=` | `6` |
| 5 | `F:=12.5[kN]` · `A:=250[mm²]` · `σ:=F/A` · `σ=` | `50 MPa` |
| 6 | `5[m]+3[s]=` | `E-DIM-ADD` |
| 7 | `1[in]=` result unit `mm` | `25.4 mm` (exact) |
| 8 | `1[lbf]=` result unit `N` | `≈ 4.448 N` (exact 4.4482216152605 has 14 digits > `exactDigits`; full value on hover) |
| 9 | `20[°C]=` result unit `K` | `293.15 K` |
| 10 | `20[°C]+10[°C]=` | `E-AFFINE-ADD` |
| 11 | `30[°C]−20[°C]=` result unit `K` | `10 K` |
| 12 | `30[°C]−20[°C]=` result unit `°C` | `10 Δ°C` |
| 13 | `68[°F]=` result unit `°C` | `20 °C` |
| 14 | `2·20[°C]=` | `586.3 K` + `W-AFFINE-SCALE` |
| 15 | `sin(30°)=` | `0.5` |
| 16 | `sin(2[m])=` | `E-DIM-FN-ARG` |
| 17 | `sin(0.5)=` | `0.4794` + `I-ANGLE-RAD-ASSUMED` |
| 18 | `√(16[m²])=` | `4 m` |
| 19 | `(8[m³])^(1/3)=` | `2 m` |
| 20 | `2^(3[m])=` | `E-DIM-POW-EXP` |
| 21 | `ln(10[kPa]/1[kPa])=` | `2.303` |
| 22 | `ln(5[kPa])=` | `E-DIM-FN-ARG` |
| 23 | `x:=2` · `x:=x+1` · `x=` | `3` |
| 24 | `y=` · `y:=4` | first region `E-UNDEFINED` |
| 25 | `W:=10[kg]·g_n` · `W=` · `g_n≡9.80665[m/s²]` (global below) | `98.0665 N` |
| 26 | `f(x):=x²+1` · `f(3)=` | `10` |
| 27 | `f(x):=x²+1` · `f(3[m])=` | `E-DIM-ADD` at the call site |
| 28 | `g(x):=x²` · `g(3[m])=` | `9 m²` (polymorphic) |
| 29 | `a:=2` · `b:=1` · `c:=4` · `a(b+c)=` | `10` (resolved as a product) |
| 30 | `x:=2` · `y:=3` · `xy=` | `E-UNDEFINED` with quick fix "Split into x·y" |
| 31 | `2e3=` | `2000` |
| 32 | `2e=` | `5.437` |
| 33 | `\|3+4i\|=` | `5` |
| 34 | `i:=2` · `i²=` | `4` (`i` is an ordinary identifier) |
| 35 | `√(−4)=` | `2i` + `I-COMPLEX-RESULT` |
| 36 | `5!=` | `120` |
| 37 | `50%·80=` | `40` |
| 38 | `−2²=` | `−4` |
| 39 | `2^3^2=` (nested sup) | `512` |
| 40 | `x:=π/4` · `sin 2x=` | `1` |
| 41 | `x:=2` · `sin x cos x=` | `−0.3784` (= sin2·cos2) |
| 42 | `[[1,2],[3,4]]^−1=` | `[[−2, 1], [1.5, −0.5]]` (exact) |
| 43 | `[1[m], 2[s]] + [1[m], 1[m]]=` | `E-DIM-ADD` at element 2 |
| 44 | `∫_0^1 x² dx=` | `0.3333` |
| 45 | `∫_0^{2[s]} 3[m/s²]·t dt=` | `6 m` |
| 46 | `x:=2` · `d/dx(x³)=` | `12` |
| 47 | `Σ_{k=1}^{10} k=` | `55` |
| 48 | ⟦unknown `x` guess `1`; `x²⩵2`⟧ · `x=` | `1.414` |
| 49 | `F:=10[N]` · `m:=2[kg]` · ⟦unknown `a`, no guess; `F⩵m·a`⟧ · `a=` | `5 m/s²` (dimension inferred); no `W-SOLVE-DEFAULT-GUESS` (one solution) |
| 50 | `1[Hz]=` result unit `rad/s` | `1 rad/s` + `W-ANGLE-HZ` |
| 51 | `1[N·m]=` result unit `J` | `1 J` |
| 52 | `10[psig]=` result unit `kPa` | `≈ 170.3 kPa` + `W-GAUGE-REF` |
| 53 | `1[ftUS]=` result unit `m` | `≈ 0.3048 m` + `W-UNIT-DEPRECATED` (exact 1200/3937) |
| 54 | SI notebook: `1[gal]=` result unit `L` | `E-UNIT-AMBIG` with fixes US/Imperial; after choosing US → `3.785411784 L` (exact, 10 digits) |
| 54b | US notebook: `1[gal]=` result unit `L` | `3.785411784 L` + `I-UNIT-VARIANT` |
| 55 | `1[min]=` result unit `s` | `60 s` (exact match beats `m·in`) |
| 56 | `1[Nm]=` | `E-UNIT-UNKNOWN`, suggestion `N·m` |
| 57 | pasted linear `1 kg/m s` | parses as kg/(m·s) + `W-AMBIGUOUS-SLASH` |
| 58 | `x:=0.5` · `0<x<1=` | `true` |
| 59 | `x:=5[m]=` | defines `x` and shows `5 m` |
| 60 | `p:=3+` | `E-PARSE-TRAILING-OP`; tree saved and reloaded unchanged |
| 61 | `sin(1)=` | `0.8415` + `I-ANGLE-RAD-ASSUMED` (info) |
| 62 | Engineer: `sin(1)=` | `0.8415` + `I-ANGLE-RAD-ASSUMED` (**warning**) |
| 63 | US notebook: `1[gal]=` result unit `L` | `3.785411784 L` + `I-UNIT-VARIANT` (info) |
| 64 | Engineer, US notebook: `1[gal]=` result unit `L` | `3.785411784 L` + `I-UNIT-VARIANT` (**warning**) |
| 65 | `1[kg/m s]=` result unit `kg/(m·s)` | `1 kg/(m·s)` + `W-AMBIGUOUS-SLASH` (warning) |
| 66 | Engineer: `1[kg/m s]=` | no value; `W-AMBIGUOUS-SLASH` (**error**) |
| 67 | Engineer: `T:=20[°C]` · `k:=2T` · `k=` | `W-AFFINE-SCALE` (**error**) on `k:=2T`; `E-UPSTREAM` on `k=` |
| 68 | Engineer: `1[J/(kg·°C)]=` result unit `J/(kg·K)` | `1 J/(kg·K)` + `I-AFFINE-AS-DELTA` (stays info) |
| 69 | `E:=100[J]` · `m:=2[kg]` · ⟦unknown `v`, no guess; `E⩵m·v²/2`⟧ · `v=` | `10 m/s` + `W-SOLVE-DEFAULT-GUESS` (a square has two roots) |

**Editor and format invariants (property tests, not table rows):**

- **P1** For any random sequence of ≤ 500 editor commands: the tree invariants (§4.3) hold after every op; undoing everything restores the original tree byte-for-byte; serialize → deserialize is the identity.
- **P2** `parse` is deterministic and total: every tree yields an AST, possibly containing `Error` nodes, with no panics (fuzzed).
- **P3** Reading order is invariant under changes to font, DPI and zoom.
- **P4** Evaluating the same notebook in the native and WASM builds gives bit-identical `cache/results.json`.
- **P5** Every unit converts to SI and back with relative error ≤ 1e-15, or exactly for exact units.

The remaining ~40 cases (programming-free calculus edge cases, matrix units, locale round-trips, HWR-produced trees) are to be added during M0.

---

## 12. Decisions (resolved 2026-11-27)

These were open questions in Draft 0.1. The decisions below are normative; revisit them only with usability-test evidence (M2 alpha).

| # | Question | Decision | Rationale |
|---|----------|----------|-----------|
| Q1 | Default display precision | **4 significant figures, plus "exact stays exact"**: exact results that terminate within 10 digits are shown in full; full precision is always one hover away (§7.7) | 4 s.f. matches engineering reports and homework answers and keeps worksheets readable. It never hides information: exact inputs like `293.15 K` show in full, and hover shows everything. Values are never rounded internally |
| Q2 | Implicit multiplication tighter than inline `/` | **Yes**, plus `W-AMBIGUOUS-SLASH` | Matches how physics and engineering texts read `J/kg K`. Typed `/` creates a fraction template, so this only affects pasted linear text, and the warning makes it visible |
| Q3 | Imaginary unit | **Number suffix only** (`2i`, `2j`) or `ⅈ`; bare `i`/`j` are ordinary names | `i`, `j` are the most common index names; EE users write `1j` like in Python |
| Q4 | Ambiguous unit variants | **Follow the unit system**: US notebook → US variant (info hint); other systems → ask once (`E-UNIT-AMBIG`), stored per notebook (§5.4 step 5) | A silent wrong gallon (US vs Imperial differ by 20%) is exactly the error this product exists to prevent |
| Q5 | Ranges & vectorization | **Deferred to SPEC-005**; v0 `Range` evaluates to a column vector, no implicit vectorization | Avoids Mathcad's most confusing semantics until there's a design for it |
| Q6 | Recursion | **Not in v0** (`E-RECURSION`) | Needs conditionals (SPEC-005) to be useful anyway |
| Q7 | Warn on `rad + 1`? | **No** | Radians are dimensionless in SI; warning would be noise. Hz↔rad/s (the real bug source) still warns |
| Q8 | `e` constant vs user variable | **Duality**: `e` is Euler's number until the user defines `e`, with `W-SHADOW-BUILTIN` | Students expect `e^x`; engineers use `e` for eccentricity or strain. Both work, visibly |
| Q9 | `=` after an undefined name → `≔` | **Yes, on all page kinds**, with Backspace revert | Lowest-friction path for beginners; matches Mathcad muscle memory |

---

## Appendix A — Glossary

| Term | Meaning |
|------|---------|
| Atom | One element of a Row: a character or a template |
| Row | Ordered sequence of atoms; every template slot is a Row |
| Template | Structural atom with slots (fraction, superscript, matrix, unit, …) |
| Literal subscript | `sub` with `lit: true`; part of an identifier's name |
| Index subscript | `idx`; element access |
| Point (affine) | A quantity entered on an offset scale (°C, °F, psig) |
| SSA version | One specific definition of a name at one position |
| Reading order | The total evaluation order of regions (§3) |
| lu | Layout unit, 10 µm |
