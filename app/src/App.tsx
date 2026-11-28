// Lemma Playground: a live, unit-aware calculation notebook running the real engine in the page.
// One column: you type in a plain text area (so editing, selection, undo and paste are native),
// and a colored copy with the results is drawn exactly on top of it.
// This is a preview of the calculation engine, not the notebook app (BLUEPRINT §3, M1–M3).
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import {
  engineVersion,
  evaluateSheet,
  loadEngine,
  type LineResult,
  type Mode,
  type UnitSystem,
} from "./engine";
import { EXAMPLES } from "./examples";
import { highlight, stripResultUnit } from "./highlight";
import { TABS, type Item } from "./palette";

const STORAGE_KEY = "lemma.playground.v2";
const CARET = "‸";

interface Saved {
  text?: string;
  units?: UnitSystem;
  mode?: Mode;
  help?: boolean;
  tab?: string;
}

function loadSaved(): Saved {
  try {
    return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as Saved;
  } catch {
    return {};
  }
}

/** "E-DIM-ADD: cannot add …" → "cannot add …". */
function plain(message: string): string {
  const i = message.indexOf(": ");
  return i > 0 && /^[EWI]-/.test(message) ? message.slice(i + 2) : message;
}

function severity(r: LineResult): "error" | "warning" | "info" | null {
  if (r.diagnostics.some((c) => c.startsWith("E-"))) return "error";
  if (r.diagnostics.some((c) => c.startsWith("W-"))) return "warning";
  if (r.diagnostics.some((c) => c.startsWith("I-"))) return "info";
  return null;
}

function Result(props: {
  r: LineResult | undefined;
  open: boolean;
  onToggle: () => void;
  onPick: (unit: string | null) => void;
}) {
  const { r, open, onToggle, onPick } = props;
  if (!r || r.kind === "empty" || r.kind === "comment") return null;
  const sev = severity(r);
  const note = r.messages.map(plain).join(" · ");
  const value =
    r.display === null ? null : r.display.startsWith("≈") ? r.display : `= ${r.display}`;
  if (value === null && !sev) return null;
  return (
    <span className={`res ${r.kind}`}>
      {value !== null && (
        <span className="chip">
          <span className="value">{value}</span>
          {r.units.length > 0 && (
            <button
              className="unit-menu"
              title="Choose the result unit"
              onMouseDown={(e) => e.preventDefault()}
              onClick={onToggle}
            >
              ▾
            </button>
          )}
          {open && (
            <span className="menu" role="menu" onMouseDown={(e) => e.preventDefault()}>
              <button className="menu-item default" onClick={() => onPick(null)}>
                automatic
              </button>
              {r.units.map((u) => (
                <button key={u} className="menu-item" onClick={() => onPick(u)}>
                  {u}
                </button>
              ))}
            </span>
          )}
        </span>
      )}
      {sev && (
        <span className={`note ${sev}`} title={r.messages.join("\n")}>
          <span className="badge">{sev === "error" ? "✕" : sev === "warning" ? "!" : "i"}</span>
          {note.length > 90 ? `${note.slice(0, 88)}…` : note}
        </span>
      )}
    </span>
  );
}

export function App() {
  const saved = useMemo(loadSaved, []);
  const [text, setText] = useState(saved.text ?? EXAMPLES[0]!.text);
  const [units, setUnits] = useState<UnitSystem>(saved.units ?? "SI");
  const [mode, setMode] = useState<Mode>(saved.mode ?? "student");
  const [help, setHelp] = useState(saved.help ?? false);
  const [tab, setTab] = useState(saved.tab ?? TABS[0]!.name);
  const [ready, setReady] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const [menuLine, setMenuLine] = useState<number | null>(null);
  const editor = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    loadEngine().then(
      () => setReady(true),
      (e: unknown) => setFailure(String(e)),
    );
  }, []);

  useEffect(() => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ text, units, mode, help, tab }));
  }, [text, units, mode, help, tab]);

  useEffect(() => {
    if (menuLine === null) return;
    const close = () => setMenuLine(null);
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [menuLine]);

  const lines = text.split("\n");
  const evaluated = useMemo(
    () => (ready ? evaluateSheet(text, units, mode) : []),
    [ready, text, units, mode],
  );
  const longest = Math.max(40, ...lines.map((l) => Array.from(l).length));

  /** Replaces the selection with `insert` ("‸" marks the caret) and restores focus. */
  const replaceSelection = (insert: string, start?: number, end?: number) => {
    const el = editor.current;
    if (!el) return;
    const s = start ?? el.selectionStart;
    const e = end ?? el.selectionEnd;
    const caretAt = insert.includes(CARET) ? insert.indexOf(CARET) : insert.length;
    const clean = insert.replace(CARET, "");
    setText(text.slice(0, s) + clean + text.slice(e));
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(s + caretAt, s + caretAt);
    });
  };

  const insertItem = (item: Item) => {
    const el = editor.current;
    if (!el) return;
    if (item.line) {
      const s = el.selectionStart;
      const atLineStart = s === 0 || text[s - 1] === "\n";
      replaceSelection(`${atLineStart ? "" : "\n"}${item.insert}\n`, s, s);
      return;
    }
    const selected = text.slice(el.selectionStart, el.selectionEnd);
    replaceSelection(selected && item.insert.includes(CARET) ? item.insert.replace(CARET, selected) : item.insert);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    const el = e.currentTarget;
    const { selectionStart: s, selectionEnd: end } = el;
    if (e.key === "[") {
      // Unit brackets come in pairs: type [ and the ] is added; a selection is wrapped.
      e.preventDefault();
      replaceSelection(`[${text.slice(s, end)}${CARET}]`);
    } else if (e.key === "]" && s === end && text[s] === "]") {
      e.preventDefault();
      el.setSelectionRange(s + 1, s + 1);
    } else if (e.key === "Escape") {
      setMenuLine(null);
    }
  };

  const pickUnit = (lineIndex: number, unit: string | null) => {
    const next = lines.slice();
    const base = stripResultUnit(next[lineIndex] ?? "");
    next[lineIndex] = unit ? `${base} == ${unit}` : base;
    setText(next.join("\n"));
    setMenuLine(null);
  };

  const active = TABS.find((t) => t.name === tab) ?? TABS[0]!;

  return (
    <div className="app">
      <header>
        <div className="brand">
          <span className="logo">∑</span>
          <span className="name">Lemma Playground</span>
          <span className="tag">pre-alpha</span>
        </div>
        <div className="controls">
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
            Example
            <select
              value=""
              onChange={(e) => {
                const ex = EXAMPLES.find((x) => x.name === e.target.value);
                if (ex) setText(ex.text);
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
        <div className="tabs" role="tablist">
          {TABS.map((t) => (
            <button
              key={t.name}
              role="tab"
              aria-selected={t.name === active.name}
              className={t.name === active.name ? "on" : ""}
              onClick={() => setTab(t.name)}
            >
              {t.name}
            </button>
          ))}
          <span className="hint">{active.hint}</span>
        </div>
        <div className="groups">
          {active.groups.map((g, gi) => (
            <div className="group" key={gi}>
              {g.label && <span className="group-label">{g.label}</span>}
              <div className="items">
                {g.items.map((item) => (
                  <button
                    key={item.label + item.insert}
                    title={item.title}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => insertItem(item)}
                  >
                    {item.label}
                  </button>
                ))}
              </div>
            </div>
          ))}
        </div>
      </nav>

      <main className={help ? "with-help" : ""}>
        <section className="page">
          {failure && <div className="banner error">Engine failed to load: {failure}</div>}
          {!ready && !failure && <div className="banner">Loading engine…</div>}
          <div className="editor" style={{ minWidth: `calc(${longest + 30}ch)` }}>
            <textarea
              ref={editor}
              value={text}
              spellCheck={false}
              wrap="off"
              autoFocus
              aria-label="Calculation notebook"
              style={{ height: `calc(${lines.length} * var(--row) + 2 * var(--pad))` }}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={onKeyDown}
            />
            <div className="overlay" aria-hidden="true">
              {lines.map((line, i) => {
                const r = evaluated[i];
                return (
                  <div className="line" key={i}>
                    <span className="src">
                      {highlight(line, r?.unitSpans ?? []).map((seg, k) => (
                        <span key={k} className={seg.cls}>
                          {seg.text}
                        </span>
                      ))}
                    </span>
                    <Result
                      r={r}
                      open={menuLine === i}
                      onToggle={() => setMenuLine(menuLine === i ? null : i)}
                      onPick={(u) => pickUnit(i, u)}
                    />
                  </div>
                );
              })}
            </div>
          </div>
        </section>

        {help && (
          <aside className="help">
            <h2>How to write</h2>
            <table>
              <tbody>
                <tr><td><code>F = 12.5[kN]</code></td><td>define a value; units go in <b>[ ]</b></td></tr>
                <tr><td><code>σ = F / A</code></td><td>define with a formula (result shown)</td></tr>
                <tr><td><code>F / A ==</code></td><td>show a result</td></tr>
                <tr><td><code>F / A == kPa</code></td><td>show it in a unit (or use ▾)</td></tr>
                <tr><td><code>F / A == 50 MPa</code></td><td>check an answer (true / false)</td></tr>
                <tr><td><code>3 N</code></td><td>a unit right after a number needs no brackets</td></tr>
                <tr><td><code>x^2</code>, <code>x²</code></td><td>powers</td></tr>
                <tr><td><code>x₁</code>, <code>F_net</code></td><td>names with subscripts</td></tr>
                <tr><td><code>f(x) = x² + 1</code></td><td>your own function</td></tr>
                <tr><td><code># note</code></td><td>a text line</td></tr>
              </tbody>
            </table>
            <h2>Good to know</h2>
            <ul>
              <li>Type <code>[</code> and the closing <code>]</code> appears; select text and type <code>[</code> to wrap it.</li>
              <li>Units are colored, so you can see what the engine reads as a unit.</li>
              <li>A name you defined wins over a unit: after <code>m = 3[kg]</code>, <code>2 m</code> means 2·m. Write <code>2[m]</code> for metres.</li>
              <li><code>gal</code>, <code>ton</code>, <code>BTU</code>, <code>hp</code>, <code>cal</code> have several meanings: use <code>galUS</code> / <code>galUK</code>, or set Units to US.</li>
              <li><b>Engineer</b> mode is strict: some warnings become errors.</li>
              <li>Everything runs in this page; nothing is sent anywhere. Your notebook is kept in this browser.</li>
            </ul>
          </aside>
        )}
      </main>

      <footer>
        Preview of the Lemma calculation engine{ready ? ` v${engineVersion()}` : ""} · runs offline
        in your browser · free and open source
      </footer>
    </div>
  );
}
