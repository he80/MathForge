// Lemma Playground: a live, unit-aware calc sheet running the real engine in the browser.
// This is a preview of the calculation engine, not the notebook app (BLUEPRINT §3, M1–M3).
import { useEffect, useMemo, useRef, useState } from "react";
import {
  engineVersion,
  evaluateSheet,
  loadEngine,
  type LineResult,
  type Mode,
  type UnitSystem,
} from "./engine";
import { EXAMPLES } from "./examples";

const STORAGE_KEY = "lemma.playground.v1";
const SYMBOLS = ["²", "³", "·", "√", "π", "°", "Δ", "μ", "Ω", "σ", "θ", "α", "β", "≤", "≥", "≠"];

interface Saved {
  text?: string;
  units?: UnitSystem;
  mode?: Mode;
  help?: boolean;
}

function loadSaved(): Saved {
  try {
    return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as Saved;
  } catch {
    return {};
  }
}

/** Strips the diagnostic code prefix ("E-DIM-ADD: cannot add …" → "cannot add …"). */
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

function ResultCell({ r }: { r: LineResult | undefined }) {
  if (!r || r.kind === "empty" || r.kind === "comment") return <div className="cell" />;
  const sev = severity(r);
  const note = r.messages.map(plain).join(" · ");
  return (
    <div className={`cell ${r.kind}`} title={r.messages.join("\n")}>
      {r.display !== null && (
        <span className="value">{r.display.startsWith("≈") ? r.display : `= ${r.display}`}</span>
      )}
      {sev && (
        <span className={`note ${sev}`}>
          <span className="badge">{sev === "error" ? "✕" : sev === "warning" ? "!" : "i"}</span>
          {note}
        </span>
      )}
    </div>
  );
}

export function App() {
  const saved = useMemo(loadSaved, []);
  const [text, setText] = useState(saved.text ?? EXAMPLES[0]!.text);
  const [units, setUnits] = useState<UnitSystem>(saved.units ?? "SI");
  const [mode, setMode] = useState<Mode>(saved.mode ?? "student");
  const [help, setHelp] = useState(saved.help ?? true);
  const [ready, setReady] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const editor = useRef<HTMLTextAreaElement>(null);
  const results = useRef<HTMLDivElement>(null);

  useEffect(() => {
    loadEngine().then(
      () => setReady(true),
      (e: unknown) => setFailure(String(e)),
    );
  }, []);

  useEffect(() => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ text, units, mode, help }));
  }, [text, units, mode, help]);

  const lines = text.split("\n");
  const evaluated = useMemo(
    () => (ready ? evaluateSheet(text, units, mode) : []),
    [ready, text, units, mode],
  );

  const insert = (symbol: string) => {
    const el = editor.current;
    if (!el) return;
    const { selectionStart: s, selectionEnd: e } = el;
    const next = text.slice(0, s) + symbol + text.slice(e);
    setText(next);
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(s + symbol.length, s + symbol.length);
    });
  };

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

      <div className="symbols" aria-label="Insert symbol">
        {SYMBOLS.map((s) => (
          <button key={s} onClick={() => insert(s)} title={`Insert ${s}`}>
            {s}
          </button>
        ))}
      </div>

      <main className={help ? "with-help" : ""}>
        <section className="sheet">
          {failure && <div className="banner error">Engine failed to load: {failure}</div>}
          {!ready && !failure && <div className="banner">Loading engine…</div>}
          <div className="panes">
            <textarea
              ref={editor}
              value={text}
              spellCheck={false}
              wrap="off"
              autoFocus
              aria-label="Calculation sheet"
              onChange={(e) => setText(e.target.value)}
              onScroll={(e) => {
                if (results.current) results.current.scrollTop = e.currentTarget.scrollTop;
              }}
            />
            <div className="results" ref={results} aria-live="polite">
              {lines.map((line, i) => (
                <ResultCell key={i} r={line.trim().startsWith("#") ? undefined : evaluated[i]} />
              ))}
            </div>
          </div>
        </section>

        {help && (
          <aside className="help">
            <h2>How to type</h2>
            <table>
              <tbody>
                <tr><td><code>F = 12.5 kN</code></td><td>define a value</td></tr>
                <tr><td><code>σ = F / A</code></td><td>calculate (updates live)</td></tr>
                <tr><td><code>σ to MPa</code></td><td>show in a unit</td></tr>
                <tr><td><code>σ = [MPa]</code></td><td>same, other style</td></tr>
                <tr><td><code>9.81 m/s²</code></td><td>units follow numbers</td></tr>
                <tr><td><code>x^2</code>, <code>x²</code></td><td>powers</td></tr>
                <tr><td><code>*</code> or <code>·</code></td><td>multiply</td></tr>
                <tr><td><code>sqrt(x)</code>, <code>sin(30°)</code></td><td>functions</td></tr>
                <tr><td><code>f(x) = x² + 1</code></td><td>your own function</td></tr>
                <tr><td><code># text</code></td><td>comment</td></tr>
              </tbody>
            </table>
            <h2>Good to know</h2>
            <ul>
              <li>Units: SI with prefixes (<code>kN</code>, <code>mm</code>, <code>MPa</code>), US (<code>in</code>, <code>ft</code>, <code>lbf</code>, <code>psi</code>, <code>°F</code>).</li>
              <li><code>gal</code>, <code>ton</code>, <code>BTU</code>, <code>hp</code>, <code>cal</code> have several meanings. Write <code>galUS</code> / <code>galUK</code>, or set Units to US.</li>
              <li>A name you defined wins over a unit: after <code>m = 3 kg</code>, <code>2 m</code> means 2·m.</li>
              <li><b>Engineer</b> mode is strict: some warnings become errors.</li>
              <li>Everything runs in this page. Nothing is sent anywhere; your sheet is kept in this browser.</li>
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
