// Lemma Playground: a page of movable boxes (OneNote-style). Calculation boxes run the real
// engine live, with results inline; text boxes take Markdown. Calculation boxes are read top to
// bottom, then left to right (SPEC-001 §3), so a box can use names defined above or to its left.
// This is a preview of the calculation engine, not the notebook app (BLUEPRINT §3, M1–M3).
import { useEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode } from "react";
import {
  engineVersion,
  evaluateSheet,
  loadEngine,
  type LineResult,
  type Mode,
  type UnitSystem,
} from "./engine";
import { EXAMPLES, type BoxKind, type BoxSeed } from "./examples";
import { Markdown } from "./markdown";
import { CARET, MathEditor, lineWidth } from "./MathEditor";
import { SHELVES, type Item, type Menu } from "./palette";

const STORAGE_KEY = "lemma.playground.v3";
const ROW_TOLERANCE = 24; // px: boxes whose tops are this close count as one row
type PageStyle = "grid" | "lines" | "blank";

interface Box {
  id: string;
  kind: BoxKind;
  x: number;
  y: number;
  w: number;
  text: string;
}

interface Saved {
  boxes?: Box[];
  units?: UnitSystem;
  mode?: Mode;
  help?: boolean;
  page?: PageStyle;
}

let counter = 0;
const newId = () => `b${Date.now().toString(36)}${(counter++).toString(36)}`;
const fromSeeds = (seeds: BoxSeed[]): Box[] =>
  seeds.map((s) => ({ id: newId(), kind: s.kind, x: s.x, y: s.y, w: s.w ?? (s.kind === "math" ? 480 : 320), text: s.text }));
const snap = (v: number) => Math.max(0, Math.round(v / 10) * 10);

function loadSaved(): Saved {
  try {
    const v3 = localStorage.getItem(STORAGE_KEY);
    if (v3) return JSON.parse(v3) as Saved;
    // Migrate the single-sheet playground (v2) into one calculation box.
    const v2 = JSON.parse(localStorage.getItem("lemma.playground.v2") ?? "null") as
      | { text?: string; units?: UnitSystem; mode?: Mode }
      | null;
    if (v2?.text) {
      return { ...v2, boxes: fromSeeds([{ kind: "math", x: 40, y: 30, w: 560, text: v2.text }]) };
    }
  } catch {
    /* fall through to defaults */
  }
  return {};
}

/** SPEC-001 §3 reading order: rows by top edge (within a tolerance), left to right in a row. */
function readingOrder(boxes: Box[]): Box[] {
  const sorted = [...boxes].sort((a, b) => a.y - b.y || a.x - b.x);
  const rows: Box[][] = [];
  for (const b of sorted) {
    const row = rows[rows.length - 1];
    if (row && b.y <= row[0]!.y + ROW_TOLERANCE) row.push(b);
    else rows.push([b]);
  }
  return rows.flatMap((r) => r.sort((a, b) => a.x - b.x || a.y - b.y));
}

function estimateHeight(b: Box): number {
  const n = b.text.split("\n").length;
  return b.kind === "math" ? n * 34 + 52 : n * 24 + 60;
}

function Frame(props: {
  box: Box;
  label: string;
  active: boolean;
  width: string;
  onMove: (x: number, y: number) => void;
  onResize: (w: number) => void;
  onDelete: () => void;
  onActivate: () => void;
  children: ReactNode;
}) {
  const { box, label, active, width, onMove, onResize, onDelete, onActivate, children } = props;
  const drag = useRef<{ kind: "move" | "resize"; sx: number; sy: number; x0: number; y0: number; w0: number } | null>(null);
  const start = (kind: "move" | "resize") => (e: PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.stopPropagation();
    onActivate();
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      /* synthetic events (tests) have no active pointer */
    }
    drag.current = { kind, sx: e.clientX, sy: e.clientY, x0: box.x, y0: box.y, w0: box.w };
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d) return;
    const dx = e.clientX - d.sx;
    const dy = e.clientY - d.sy;
    if (d.kind === "move") onMove(snap(d.x0 + dx), snap(d.y0 + dy));
    else onResize(Math.max(200, snap(d.w0 + dx)));
  };
  const end = () => {
    drag.current = null;
  };
  return (
    <div
      className={`frame ${box.kind}${active ? " active" : ""}`}
      style={{ left: box.x, top: box.y, width }}
      data-box={box.id}
      onMouseDown={onActivate}
    >
      <div className="frame-bar" onPointerDown={start("move")} onPointerMove={move} onPointerUp={end} title="Drag to move">
        <span className="grip">⠿</span>
        <span className="frame-label">{label}</span>
        <button
          className="frame-close"
          title="Delete box"
          onPointerDown={(e) => e.stopPropagation()}
          onClick={onDelete}
        >
          ×
        </button>
      </div>
      <div className="frame-body">{children}</div>
      <div className="frame-resize" title="Drag to resize" onPointerDown={start("resize")} onPointerMove={move} onPointerUp={end} />
    </div>
  );
}

function TextBox(props: {
  text: string;
  editing: boolean;
  onEdit: () => void;
  onDone: () => void;
  onChange: (t: string) => void;
}) {
  const { text, editing, onEdit, onDone, onChange } = props;
  if (editing) {
    return (
      <textarea
        className="md-input"
        autoFocus
        value={text}
        rows={Math.max(3, text.split("\n").length + 1)}
        placeholder="Type text. Markdown: # heading, **bold**, *italic*, - list, `code`"
        onChange={(e) => onChange(e.target.value)}
        onBlur={onDone}
        onKeyDown={(e) => {
          if (e.key === "Escape") onDone();
        }}
      />
    );
  }
  return (
    <div className="md-view" onClick={onEdit} title="Click to edit">
      {text.trim() ? <Markdown source={text} /> : <span className="md-placeholder">Click to type text…</span>}
    </div>
  );
}

function PaletteMenu({ menu, onInsert }: { menu: Menu; onInsert: (item: Item) => void }) {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open) return;
    const close = () => setOpen(false);
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);
  return (
    <div className="pmenu" onMouseDown={(e) => e.stopPropagation()}>
      <button
        className={open ? "on" : ""}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => setOpen(!open)}
      >
        {menu.label} <span className="caret">▾</span>
      </button>
      {open && (
        <div className="pmenu-pop" role="menu" onMouseDown={(e) => e.preventDefault()}>
          <div className="pmenu-hint">{menu.hint}</div>
          {menu.sections.map((s, i) => (
            <div className="pmenu-section" key={i}>
              {s.label && <div className="pmenu-label">{s.label}</div>}
              <div className="pmenu-items">
                {s.items.map((item) => (
                  <button
                    key={item.label + item.insert}
                    title={item.title}
                    onClick={() => {
                      onInsert(item);
                      setOpen(false);
                    }}
                  >
                    {item.label}
                  </button>
                ))}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export function App() {
  const saved = useMemo(loadSaved, []);
  const [boxes, setBoxes] = useState<Box[]>(saved.boxes ?? fromSeeds(EXAMPLES[0]!.boxes));
  const [units, setUnits] = useState<UnitSystem>(saved.units ?? "SI");
  const [mode, setMode] = useState<Mode>(saved.mode ?? "student");
  const [help, setHelp] = useState(saved.help ?? false);
  const [page, setPage] = useState<PageStyle>(saved.page ?? "grid");
  const [ready, setReady] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [editingText, setEditingText] = useState<string | null>(null);
  const [deleted, setDeleted] = useState<{ box: Box; index: number } | null>(null);
  const editors = useRef(new Map<string, HTMLTextAreaElement>());

  useEffect(() => {
    loadEngine().then(
      () => setReady(true),
      (e: unknown) => setFailure(String(e)),
    );
  }, []);

  useEffect(() => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ boxes, units, mode, help, page }));
  }, [boxes, units, mode, help, page]);

  useEffect(() => {
    if (!deleted) return;
    const t = setTimeout(() => setDeleted(null), 8000);
    return () => clearTimeout(t);
  }, [deleted]);

  // Evaluate all calculation boxes as one sheet, in reading order, then hand results back.
  const order = useMemo(() => readingOrder(boxes.filter((b) => b.kind === "math")), [boxes]);
  const resultsByBox = useMemo(() => {
    const out = new Map<string, LineResult[]>();
    if (!ready) return out;
    const all = evaluateSheet(order.map((b) => b.text).join("\n"), units, mode);
    let offset = 0;
    for (const b of order) {
      const n = b.text.split("\n").length;
      out.set(b.id, all.slice(offset, offset + n));
      offset += n;
    }
    return out;
  }, [ready, order, units, mode]);

  const update = (id: string, patch: Partial<Box>) =>
    setBoxes((bs) => bs.map((b) => (b.id === id ? { ...b, ...patch } : b)));

  const addBox = (kind: BoxKind, at?: { x: number; y: number }) => {
    const bottom = boxes.reduce((m, b) => Math.max(m, b.y + estimateHeight(b)), 0);
    const box: Box = {
      id: newId(),
      kind,
      x: at ? snap(at.x) : 40,
      y: at ? snap(at.y) : snap(bottom + 30),
      w: kind === "math" ? 480 : 320,
      text: "",
    };
    setBoxes((bs) => [...bs, box]);
    setActiveId(box.id);
    if (kind === "text") setEditingText(box.id);
    else requestAnimationFrame(() => editors.current.get(box.id)?.focus());
    return box;
  };

  const removeBox = (id: string) => {
    const index = boxes.findIndex((b) => b.id === id);
    if (index < 0) return;
    setDeleted({ box: boxes[index]!, index });
    setBoxes((bs) => bs.filter((b) => b.id !== id));
  };

  const undoDelete = () => {
    if (!deleted) return;
    const { box, index } = deleted;
    setBoxes((bs) => [...bs.slice(0, index), box, ...bs.slice(index)]);
    setDeleted(null);
  };

  /** Inserts a palette item into the last-used calculation box (or a new one). */
  const insertItem = (item: Item) => {
    let target = boxes.find((b) => b.id === activeId && b.kind === "math") ?? order[0];
    if (!target) target = addBox("math");
    const id = target.id;
    const text = target.text;
    const el = editors.current.get(id);
    let s = el?.selectionStart ?? text.length;
    let e = el?.selectionEnd ?? text.length;
    let insert = item.insert;
    if (item.line) {
      const atLineStart = s === 0 || text[s - 1] === "\n";
      insert = `${atLineStart ? "" : "\n"}${insert}\n`;
      e = s;
    } else if (insert.includes(CARET) && e > s) {
      insert = insert.replace(CARET, text.slice(s, e));
    }
    const caretAt = insert.includes(CARET) ? insert.indexOf(CARET) : insert.length;
    insert = insert.replace(CARET, "");
    update(id, { text: text.slice(0, s) + insert + text.slice(e) });
    s += caretAt;
    requestAnimationFrame(() => {
      const target = editors.current.get(id);
      target?.focus();
      target?.setSelectionRange(s, s);
    });
  };

  const width = Math.max(1100, ...boxes.map((b) => b.x + b.w + 400));
  const height = Math.max(900, ...boxes.map((b) => b.y + estimateHeight(b) + 500));

  return (
    <div className="app">
      <header>
        <div className="brand">
          <span className="logo">∑</span>
          <span className="name">Lemma Playground</span>
          <span className="tag">pre-alpha</span>
        </div>
        <div className="controls">
          <div className="add">
            <button onClick={() => addBox("math")} title="Add a calculation box">+ Calculation</button>
            <button onClick={() => addBox("text")} title="Add a text box (Markdown)">+ Text</button>
          </div>
          <label>
            Units
            <select value={units} onChange={(e) => setUnits(e.target.value as UnitSystem)}>
              <option value="SI">SI</option>
              <option value="SI-mm">SI (mm, MPa)</option>
              <option value="US">US customary</option>
            </select>
          </label>
          <div className="segmented" role="group" aria-label="Mode">
            {(["student", "engineer"] as const).map((m) => (
              <button key={m} className={mode === m ? "on" : ""} onClick={() => setMode(m)}>
                {m === "student" ? "Student" : "Engineer"}
              </button>
            ))}
          </div>
          <label>
            Page
            <select value={page} onChange={(e) => setPage(e.target.value as PageStyle)}>
              <option value="grid">Grid</option>
              <option value="lines">Lines</option>
              <option value="blank">Blank</option>
            </select>
          </label>
          <label>
            Example
            <select
              value=""
              onChange={(e) => {
                const ex = EXAMPLES.find((x) => x.name === e.target.value);
                if (ex) setBoxes(fromSeeds(ex.boxes));
              }}
            >
              <option value="" disabled>
                Load…
              </option>
              {EXAMPLES.map((ex) => (
                <option key={ex.name}>{ex.name}</option>
              ))}
            </select>
          </label>
          <button className="ghost" onClick={() => setHelp(!help)}>
            {help ? "Hide help" : "Help"}
          </button>
        </div>
      </header>

      <nav className="palette" aria-label="Insert">
        {SHELVES.map((shelf) => (
          <div className="shelf" key={shelf.label}>
            <span className="shelf-label">{shelf.label}</span>
            {shelf.menus.map((m) => (
              <PaletteMenu key={m.label} menu={m} onInsert={insertItem} />
            ))}
          </div>
        ))}
      </nav>

      {failure && <div className="banner error">Engine failed to load: {failure}</div>}
      {!ready && !failure && <div className="banner">Loading engine…</div>}

      <main className={help ? "with-help" : ""}>
        <div className="scroller">
          <div
            className={`canvas page-${page}`}
            style={{ width: `max(100%, ${width}px)`, height }}
            onDoubleClick={(e) => {
              if (e.target !== e.currentTarget) return;
              const rect = e.currentTarget.getBoundingClientRect();
              addBox("math", { x: e.clientX - rect.left - 20, y: e.clientY - rect.top - 14 });
            }}
          >
            {boxes.length === 0 && (
              <div className="empty-hint">Double-click anywhere to add a calculation, or use + Calculation / + Text.</div>
            )}
            {boxes.map((b) => {
              const isMath = b.kind === "math";
              const results = resultsByBox.get(b.id) ?? [];
              const chars = isMath
                ? Math.max(...b.text.split("\n").map((l, i) => lineWidth(l, results[i])), 20)
                : 0;
              const label = isMath ? `Calculation ${order.findIndex((o) => o.id === b.id) + 1}` : "Text";
              return (
                <Frame
                  key={b.id}
                  box={b}
                  label={label}
                  active={activeId === b.id}
                  width={isMath ? `max(${b.w}px, calc(${chars}ch + 60px))` : `${b.w}px`}
                  onMove={(x, y) => update(b.id, { x, y })}
                  onResize={(w) => update(b.id, { w })}
                  onDelete={() => removeBox(b.id)}
                  onActivate={() => setActiveId(b.id)}
                >
                  {isMath ? (
                    <MathEditor
                      text={b.text}
                      results={results}
                      onChange={(text) => update(b.id, { text })}
                      onFocus={() => setActiveId(b.id)}
                      register={(el) => {
                        if (el) editors.current.set(b.id, el);
                        else editors.current.delete(b.id);
                      }}
                    />
                  ) : (
                    <TextBox
                      text={b.text}
                      editing={editingText === b.id}
                      onEdit={() => setEditingText(b.id)}
                      onDone={() => setEditingText(null)}
                      onChange={(text) => update(b.id, { text })}
                    />
                  )}
                </Frame>
              );
            })}
          </div>
        </div>

        {help && (
          <aside className="help">
            <h2>The page</h2>
            <ul>
              <li><b>+ Calculation</b> / <b>+ Text</b> add boxes; double-click the page for a calculation box.</li>
              <li>Drag a box by its top bar; drag its right edge to resize; <b>×</b> deletes (with Undo).</li>
              <li>Calculations are read top to bottom, then left to right, so a box can use names from boxes above or to its left.</li>
              <li>Text boxes use Markdown: <code># heading</code>, <code>**bold**</code>, <code>*italic*</code>, <code>- list</code>.</li>
            </ul>
            <h2>Writing calculations</h2>
            <table>
              <tbody>
                <tr><td><code>F = 12.5[kN]</code></td><td>define; units go in <b>[ ]</b></td></tr>
                <tr><td><code>σ = F / A</code></td><td>define with a formula</td></tr>
                <tr><td><code>F / A ==</code></td><td>show a result</td></tr>
                <tr><td><code>F / A == kPa</code></td><td>in a unit (or use ▾)</td></tr>
                <tr><td><code>F / A == 50 MPa</code></td><td>check an answer</td></tr>
                <tr><td><code>3 N</code></td><td>a unit right after a number</td></tr>
                <tr><td><code>x²</code>, <code>x₁</code></td><td>powers, subscripts</td></tr>
                <tr><td><code>f(x) = x² + 1</code></td><td>your own function</td></tr>
                <tr><td><code># note</code></td><td>a note line</td></tr>
              </tbody>
            </table>
            <h2>Good to know</h2>
            <ul>
              <li>Type <code>[</code> and <code>]</code> appears; select text and type <code>[</code> to wrap it.</li>
              <li>A name you defined wins over a unit: after <code>m = 3[kg]</code>, <code>2 m</code> means 2·m.</li>
              <li><code>gal</code>, <code>ton</code>, <code>BTU</code>, <code>hp</code>, <code>cal</code> need a choice: <code>galUS</code> / <code>galUK</code>, or set Units to US.</li>
              <li>Everything runs in this page; nothing is sent anywhere. Your page is kept in this browser.</li>
            </ul>
          </aside>
        )}
      </main>

      {deleted && (
        <div className="toast" role="status">
          Box deleted
          <button onClick={undoDelete}>Undo</button>
        </div>
      )}

      <footer>
        Preview of the Lemma calculation engine{ready ? ` v${engineVersion()}` : ""} · runs offline
        in your browser · free and open source
      </footer>
    </div>
  );
}
