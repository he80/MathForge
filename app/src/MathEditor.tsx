// One calculation box: a transparent textarea (native editing, selection, undo, paste) with a
// colored copy and inline results drawn exactly on top of it.
import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { worstSeverity, type LineResult } from "./engine";
import { highlight, stripResultUnit } from "./highlight";
import type { PrettyNode } from "./engine";
import { MathView } from "./MathView";
import { HOLE } from "./palette";
import { formatNumber, numberAt, replaceInLine } from "./whatIf";
import { focusFirstItem, menuKeyDown } from "./menu";

/** One step of a "why this value?" chain: a line the result depends on. */
export interface WhyRow {
  source: string;
  value: string | null;
}

/** Whether a tree has anything a plain line can't show (fraction, power, root, box…). */
function structured(p: PrettyNode): boolean {
  if ("k" in p) return p.k === "hole";
  if ("row" in p) return p.row.some(structured);
  if ("paren" in p) return structured(p.paren);
  return true;
}

/** Only empty boxes are wrong with this line: the user is still filling it in. */
function onlyHoles(r: LineResult): boolean {
  return r.diagnostics.length > 0 && r.diagnostics.every((c) => c === "E-PARSE-EMPTY-SLOT");
}

const SUPERSCRIPT: Record<string, string> = {
  "0": "⁰", "1": "¹", "2": "²", "3": "³", "4": "⁴", "5": "⁵", "6": "⁶", "7": "⁷", "8": "⁸", "9": "⁹", "−": "⁻", "-": "⁻",
};

/** Plain text of a display tree (`12.5 kN`, `8.33×10⁶ mm⁴`), for comparing with a result. */
function flat(p: PrettyNode): string {
  if ("k" in p) return p.s;
  if ("row" in p) return p.row.map(flat).join(" ");
  if ("sup" in p && "k" in p.sup[1] && /^[−-]?\d+$/.test(p.sup[1].s)) {
    return flat(p.sup[0]) + [...p.sup[1].s].map((c) => SUPERSCRIPT[c]).join("");
  }
  return "⟨structure⟩"; // other structures never match a plain result
}

/** A definition whose value is exactly what is written (`F = 12.5 kN`) needs no result chip. */
export function redundant(r: LineResult | undefined): boolean {
  if (!r || r.kind !== "define" || !r.display || !r.pretty || !("row" in r.pretty)) return false;
  const rhs = r.pretty.row[r.pretty.row.length - 1];
  const squash = (t: string) => t.replace(/\s+/g, "");
  return !!rhs && squash(flat(rhs)) === squash(r.display) && r.diagnostics.length === 0;
}

export const CARET = "‸";

/** "E-DIM-ADD: cannot add …" → "cannot add …". */
function plain(message: string): string {
  const i = message.indexOf(": ");
  return i > 0 && /^[EWI]-/.test(message) ? message.slice(i + 2) : message;
}

const severity = worstSeverity;

/** Opens Help at the explanation of a diagnostic code (App listens). */
export function showHelpFor(code: string) {
  window.dispatchEvent(new CustomEvent("mathforge-help", { detail: code }));
}

/** Approximate width of a display tree in characters (a fraction is as wide as its wider part). */
function treeWidth(p: PrettyNode): number {
  if ("k" in p) return p.s.length;
  if ("row" in p) return p.row.reduce((n, x) => n + treeWidth(x) + 1, 0);
  if ("frac" in p) return Math.max(treeWidth(p.frac[0]), treeWidth(p.frac[1])) + 1;
  if ("sup" in p) return treeWidth(p.sup[0]) + treeWidth(p.sup[1]);
  if ("sub" in p) return treeWidth(p.sub[0]) + treeWidth(p.sub[1]);
  if ("sqrt" in p) return treeWidth(p.sqrt) + 2;
  if ("paren" in p) return treeWidth(p.paren) + 2;
  return treeWidth(p.abs) + 2;
}

const DOES_NOT_FOLLOW = "does not follow from the line above";

/** Approximate width of a line plus its result, in characters (for sizing the box). */
export function lineWidth(line: string, r: LineResult | undefined): number {
  const result =
    (r?.display ? r.display.length + 6 + (r.secondary ? r.secondary.length + 3 : 0) : 0) +
    (r?.working ? treeWidth(r.working) + 3 : 0) +
    (r?.check?.follows === false ? Math.min(60, (r.check.hint ?? DOES_NOT_FOLLOW).length) + 6 : r?.check ? 4 : 0) +
    (r?.steps.length ? 9 : 0);
  const note = r && severity(r) ? Math.min(60, r.messages.join(" ").length) + 4 : 0;
  return Array.from(line).length + result + note;
}

function Result(props: {
  /** The line's index, for screen readers ("Line 3: = 50 MPa"). */
  line: number;
  r: LineResult | undefined;
  quiet?: boolean;
  editing?: boolean;
  open: boolean;
  /** The value just changed because something it depends on did. */
  changed?: boolean;
  onToggle: () => void;
  onPick: (unit: string | null) => void;
  why?: () => WhyRow[];
  /** Student mode: a solved equation offers its steps next to the answer (Engineer mode: in
   *  the ▾ menu). */
  showSteps?: boolean;
}) {
  const { line, r, open, onToggle, onPick, quiet, editing, changed, why, showSteps } = props;
  const [explaining, setExplaining] = useState(false);
  const [stepsOpen, setStepsOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement | null>(null);
  const menu = useRef<HTMLSpanElement | null>(null);
  const fromKeys = useRef(false);
  useEffect(() => {
    if (!open) setExplaining(false);
    else if (fromKeys.current) focusFirstItem(menu.current);
    fromKeys.current = false;
  }, [open]);
  if (quiet) return null;
  if (!r || r.kind === "empty" || r.kind === "comment") return null;
  if (editing && onlyHoles(r)) return null;
  const sev = severity(r);
  const note = r.messages.map(plain).join(" · ");
  // The code of the most serious diagnostic, as a link to its explanation in Help.
  const code = sev ? r.diagnostics[r.severities.indexOf(sev)] : undefined;
  // A solve block's result is already a sentence: `x = 1.414, y = 2 m`.
  const value =
    r.display === null ? null : r.kind === "solve" || r.display.startsWith("≈") ? r.display : `= ${r.display}`;
  const check = r.check && r.check.follows !== null ? r.check : null;
  if (value === null && !sev && !check) return null;
  const steps = r.steps.length > 0;
  const keep = (e: { preventDefault: () => void }) => e.preventDefault();
  return (
    <span className={`res ${r.kind}${changed ? " changed" : ""}`}>
      <span className="sr-only">{`Line ${line + 1}: `}</span>
      {check &&
        (check.follows ? (
          <span className="check ok" title="This step follows from the line above">
            ✓<span className="sr-only"> follows from the line above</span>
          </span>
        ) : (
          <span className="check no" title={check.hint ?? DOES_NOT_FOLLOW}>
            ✗ <span className="check-hint">{check.hint ?? DOES_NOT_FOLLOW}</span>
          </span>
        ))}
      {value !== null && (
        <span className="chip">
          <span className="value">{value}</span>
          {r.secondary && r.kind !== "solve" && <span className="secondary">({r.secondary})</span>}
          {steps && (showSteps || stepsOpen) && (
            <button
              className="steps-btn"
              aria-expanded={stepsOpen}
              title="The working that gets to this answer"
              onPointerDown={(e) => e.stopPropagation()}
              onMouseDown={keep}
              onClick={() => setStepsOpen(!stepsOpen)}
            >
              {stepsOpen ? "▾" : "▸"} steps
            </button>
          )}
          {((r.units.length > 0 && r.kind !== "solve") || (why && r.uses.length > 0) || (steps && !showSteps)) && (
            <button
              ref={trigger}
              className="unit-menu"
              title="Choose the result unit, or see why it has this value"
              aria-label={`Unit and details of the result on line ${line + 1}`}
              aria-haspopup="menu"
              aria-expanded={open}
              onPointerDown={(e) => e.stopPropagation()}
              onMouseDown={(e) => e.preventDefault()}
              onClick={(e) => {
                fromKeys.current = e.detail === 0;
                onToggle();
              }}
            >
              ▾
            </button>
          )}
          {open && (
            <span
              ref={menu}
              className="menu"
              role="menu"
              aria-label={`Result on line ${line + 1}`}
              onKeyDown={(e) =>
                menuKeyDown(e, (refocus) => {
                  onToggle();
                  if (refocus) trigger.current?.focus();
                })
              }
              onPointerDown={(e) => e.stopPropagation()}
              onMouseDown={(e) => {
                e.preventDefault();
                e.stopPropagation();
              }}
            >
              {r.units.length > 0 && r.kind !== "solve" && (
                <>
                  <button role="menuitem" className="menu-item default" onClick={() => onPick(null)}>
                    automatic
                  </button>
                  {r.units.map((u) => (
                    <button role="menuitem" key={u} className="menu-item" onClick={() => onPick(u)}>
                      {u}
                    </button>
                  ))}
                </>
              )}
              {steps && !showSteps && (
                <button
                  role="menuitem"
                  className="menu-item why"
                  onClick={() => {
                    setStepsOpen(!stepsOpen);
                    onToggle();
                  }}
                >
                  {stepsOpen ? "Hide steps" : "Show steps"}
                </button>
              )}
              {why && r.uses.length > 0 && (
                <button role="menuitem" aria-expanded={explaining} className="menu-item why" onClick={() => setExplaining(!explaining)}>
                  Why this value?
                </button>
              )}
              {explaining && why && (
                <span className="why-list" role="group" aria-label="What this value depends on">
                  {why().length === 0 ? (
                    <span className="why-row">Nothing defined above: only numbers and built-ins.</span>
                  ) : (
                    why().map((w, k) => (
                      <span className="why-row" key={k}>
                        <code>{w.source.trim()}</code>
                        {w.value !== null && <span className="why-value">{w.value}</span>}
                      </span>
                    ))
                  )}
                </span>
              )}
            </span>
          )}
          {stepsOpen && steps && (
            <span className="steps-panel" role="list" aria-label="Steps" onPointerDown={(e) => e.stopPropagation()}>
              {r.steps.map((s, k) => (
                <span className="steps-row" role="listitem" key={k}>
                  <MathView tree={s.pretty} />
                  <span className="steps-why">{s.why}</span>
                </span>
              ))}
            </span>
          )}
        </span>
      )}
      {sev && (
        <span className={`note ${sev}`} title={r.messages.join("\n")}>
          <span className="badge" aria-hidden="true">{sev === "error" ? "✕" : sev === "warning" ? "!" : "i"}</span>
          <span className="sr-only">{sev === "error" ? "Error: " : sev === "warning" ? "Warning: " : "Note: "}</span>
          {code && (
            <a
              className="code"
              href={`#help-${code}`}
              title="What this means (Help)"
              onMouseDown={(e) => e.preventDefault()}
              onClick={(e) => {
                e.preventDefault();
                e.stopPropagation();
                showHelpFor(code);
              }}
            >
              {code}
            </a>
          )}
          {note.length > 90 ? `${note.slice(0, 88)}…` : note}
        </span>
      )}
    </span>
  );
}

/** `w(x) = …`: a function of one variable that can be plotted → [name, variable]. */
export function plottable(line: string, r: LineResult | undefined): [string, string] | null {
  if (!r || r.kind !== "define" || r.severities.includes("error")) return null;
  const m = /^\s*(\p{L}[\p{L}\p{N}_′₀-₉]*)\s*\(\s*(\p{L}[\p{L}\p{N}_₀-₉]*)\s*\)\s*(?::=|≔|=(?!=))/u.exec(line);
  return m ? [m[1]!, m[2]!] : null;
}

export function MathEditor(props: {
  view: "math" | "text";
  text: string;
  results: LineResult[];
  onChange: (text: string) => void;
  onFocus: () => void;
  onPlot?: (name: string, variable: string) => void;
  register: (el: HTMLTextAreaElement | null) => void;
  /** Lines this one depends on (`up`) or that depend on it (`down`), for the line with the caret. */
  marks?: Map<number, "up" | "down">;
  /** Lines whose result just changed. */
  flashing?: Set<number>;
  /** The line holding the caret (null when the box loses focus). */
  onActiveLine?: (line: number | null) => void;
  /** The lines a result depends on. */
  why?: (line: number) => WhyRow[];
  /** Student mode: solved equations offer their steps next to the answer. */
  showSteps?: boolean;
  /** Locked by the teacher (SPEC-011 §8.1): shown and selectable, not editable. */
  readOnly?: boolean;
}) {
  const { view, text, results, onChange: change, onFocus, onPlot, register, marks, flashing, onActiveLine, why, showSteps, readOnly } =
    props;
  const onChange = (t: string) => {
    if (!readOnly) change(t);
  };
  const [menuLine, setMenuLine] = useState<number | null>(null);
  const [activeLine, setActiveLine] = useState<number | null>(null);
  const textarea = useRef<HTMLTextAreaElement | null>(null);
  // Last tree that parsed on the line being typed, so the preview doesn't flicker away while
  // the line is briefly incomplete (`F / `).
  const lastPreview = useRef<{ line: number; tree: PrettyNode } | null>(null);
  if (lastPreview.current && lastPreview.current.line !== activeLine) lastPreview.current = null;

  // Follow the caret whatever moves it (click, arrows, IME, scripts): the browser's own
  // selectionchange event is more reliable than framework select events.
  useEffect(() => {
    const onSelectionChange = () => {
      const el = textarea.current;
      if (el && document.activeElement === el) {
        setActiveLine(el.value.slice(0, el.selectionStart).split("\n").length - 1);
      }
    };
    document.addEventListener("selectionchange", onSelectionChange);
    return () => document.removeEventListener("selectionchange", onSelectionChange);
  }, []);
  const lines = text.split("\n");
  // Long boxes draw typeset math only near the visible part of the page (results are always
  // drawn): a change at the top of a 500-line sheet then repaints quickly (BLUEPRINT §2.3).
  const root = useRef<HTMLDivElement | null>(null);
  const [visible, setVisible] = useState<[number, number] | null>(null);
  const windowed = lines.length > 60;
  useEffect(() => {
    const el = root.current;
    if (!el || !windowed) {
      setVisible(null);
      return;
    }
    const scroller = el.closest(".scroller");
    let frame = 0;
    const measure = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const row = parseFloat(getComputedStyle(el).getPropertyValue("--row")) || 34;
        const box = el.getBoundingClientRect();
        const view = scroller ? scroller.getBoundingClientRect() : { top: 0, bottom: window.innerHeight };
        const first = Math.max(0, Math.floor((view.top - box.top) / row) - 20);
        const last = Math.ceil((view.bottom - box.top) / row) + 20;
        setVisible((v) => (v && v[0] === first && v[1] === last ? v : [first, last]));
      });
    };
    measure();
    scroller?.addEventListener("scroll", measure, { passive: true });
    window.addEventListener("resize", measure);
    return () => {
      cancelAnimationFrame(frame);
      scroller?.removeEventListener("scroll", measure);
      window.removeEventListener("resize", measure);
    };
  }, [windowed]);
  const [spoken, setSpoken] = useState("");
  const activeResult = activeLine === null ? undefined : results[activeLine];
  const toSay =
    activeLine === null || !activeResult || activeResult.kind === "empty" || activeResult.kind === "comment"
      ? ""
      : [
          activeResult.display === null ? "" : activeResult.kind === "solve" || activeResult.display.startsWith("≈") ? activeResult.display : `= ${activeResult.display}`,
          ...activeResult.messages.map(plain),
        ]
          .filter(Boolean)
          .join(". ");
  useEffect(() => {
    const t = window.setTimeout(() => setSpoken(toSay), 700);
    return () => window.clearTimeout(t);
  }, [toSay]);
  const reportLine = useRef(onActiveLine);
  reportLine.current = onActiveLine;
  useEffect(() => reportLine.current?.(activeLine), [activeLine]);

  // Alt+drag on a number scrubs it (BLUEPRINT §2.3 R1): the caret lands where the pointer is
  // pressed; dragging right or left then changes that number, about 1% of its size per pixel.
  const scrub = useRef<{ line: number; start: number; end: number; v0: number; decimals: number; exp: number | null; minus: boolean; base: number; x0: number; text: string } | null>(null);
  const [scrubbing, setScrubbing] = useState(false);
  const onPointerDown = (e: PointerEvent<HTMLTextAreaElement>) => {
    if (!e.altKey || e.button !== 0) return;
    const el = e.currentTarget;
    const x0 = e.clientX;
    // Let the browser place the caret first, then read where it went.
    window.setTimeout(() => {
      const at = el.selectionStart;
      const before = el.value.slice(0, at);
      const line = before.split("\n").length - 1;
      const col = at - (before.lastIndexOf("\n") + 1);
      const src = el.value.split("\n")[line] ?? "";
      const tok = numberAt(src, col);
      if (!tok) return;
      const mag = tok.value === 0 ? 1 : Math.abs(tok.value);
      const base = 10 ** (Math.floor(Math.log10(mag)) - 2);
      scrub.current = {
        line,
        start: tok.start,
        end: tok.end,
        v0: tok.value,
        decimals: Math.max(tok.decimals, -Math.floor(Math.log10(base) + 1e-9)),
        exp: tok.exp,
        minus: src.slice(tok.start, tok.end).includes("−"),
        base,
        x0,
        text: el.value,
      };
      setScrubbing(true);
    }, 0);
  };
  useEffect(() => {
    if (!scrubbing) return;
    const move = (e: globalThis.PointerEvent) => {
      const s = scrub.current;
      const el = textarea.current;
      if (!s || !el) return;
      const v = s.v0 + Math.round(e.clientX - s.x0) * s.base;
      const insert = formatNumber(v, s.decimals, s.minus, s.exp);
      const next = replaceInLine(s.text, s.line, s.start, s.end, insert);
      onChangeRef.current(next);
      const lineStart = next.split("\n").slice(0, s.line).join("\n").length + (s.line > 0 ? 1 : 0);
      const caret = lineStart + s.start + insert.length;
      requestAnimationFrame(() => el.setSelectionRange(caret, caret));
    };
    const up = () => {
      scrub.current = null;
      setScrubbing(false);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    return () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
  }, [scrubbing]);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  useEffect(() => {
    if (menuLine === null) return;
    const close = () => setMenuLine(null);
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [menuLine]);

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    const el = e.currentTarget;
    const { selectionStart: s, selectionEnd: end } = el;
    if (e.key === "[") {
      // Unit brackets come in pairs: type [ and the ] is added; a selection is wrapped.
      e.preventDefault();
      const selected = text.slice(s, end);
      onChange(`${text.slice(0, s)}[${selected}]${text.slice(end)}`);
      const caret = s + 1 + selected.length;
      requestAnimationFrame(() => el.setSelectionRange(caret, caret));
    } else if (e.key === "]" && s === end && text[s] === "]") {
      e.preventDefault();
      el.setSelectionRange(s + 1, s + 1);
    } else if (e.key === "Tab" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      // Tab / Shift+Tab: next / previous empty box □ on this line.
      const lineStart = text.lastIndexOf("\n", s - 1) + 1;
      const nl = text.indexOf("\n", s);
      const lineEnd = nl < 0 ? text.length : nl;
      const inLine = (k: number) => k >= lineStart && k < lineEnd;
      let at = -1;
      if (e.shiftKey) {
        at = s > lineStart ? text.lastIndexOf(HOLE, s - 1) : -1;
        if (!inLine(at)) at = text.lastIndexOf(HOLE, lineEnd - 1);
      } else {
        at = text.indexOf(HOLE, end);
        if (!inLine(at)) at = text.indexOf(HOLE, lineStart);
      }
      const current = end - s === 1 && text[s] === HOLE && at === s;
      if (inLine(at) && !current) {
        e.preventDefault();
        el.setSelectionRange(at, at + 1);
      } else if (!e.shiftKey && text[end] === ")" && inLine(end)) {
        // No boxes left: Tab steps out of the parentheses, like leaving a template slot.
        e.preventDefault();
        el.setSelectionRange(end + 1, end + 1);
      }
    } else if (e.key === "Escape") {
      setMenuLine(null);
    }
  };

  const pickUnit = (lineIndex: number, unit: string | null) => {
    const next = lines.slice();
    const base = stripResultUnit(next[lineIndex] ?? "");
    next[lineIndex] = unit ? `${base} == ${unit}` : base;
    onChange(next.join("\n"));
    setMenuLine(null);
  };

  // The line holding the caret is shown as plain text (so typing is exact); in Math view every
  // other line is drawn as textbook math.
  const trackCaret = (el: HTMLTextAreaElement) => {
    setActiveLine(el.value.slice(0, el.selectionStart).split("\n").length - 1);
  };

  return (
    <div ref={root} className={`editor${view === "math" ? " math-view" : ""}${scrubbing ? " scrubbing" : ""}`}>
      <textarea
        ref={(el) => {
          textarea.current = el;
          register(el);
        }}
        value={text}
        readOnly={readOnly}
        spellCheck={false}
        wrap="off"
        aria-label="Calculation"
        placeholder="F = 12.5[kN]"
        style={{ height: `calc(${lines.length} * var(--row) + 2 * var(--pad))` }}
        onChange={(e) => {
          onChange(e.target.value);
          trackCaret(e.target);
        }}
        onKeyDown={onKeyDown}
        onPointerDown={onPointerDown}
        onKeyUp={(e) => trackCaret(e.currentTarget)}
        onSelect={(e) => trackCaret(e.currentTarget)}
        onFocus={(e) => {
          trackCaret(e.currentTarget);
          onFocus();
        }}
        onBlur={() => setActiveLine(null)}
      />
      <span className="sr-only" aria-live="polite">
        {spoken}
      </span>
      {/* Results and their buttons are read and reached here; the copies of the typed text are
          hidden from screen readers, which read the textarea itself. */}
      <div className="overlay">
        {lines.map((line, i) => {
          const r = results[i];
          const trimmed = line.trim();
          const comment = trimmed.startsWith("#") || trimmed.startsWith("//");
          const near = !visible || (i >= visible[0] && i <= visible[1]);
          const asMath = view === "math" && i !== activeLine && near;
          // The line being typed: a live textbook preview underneath (only when it shows more
          // than the plain text does).
          let preview: PrettyNode | null = null;
          let stale = false;
          if (view === "math" && i === activeLine) {
            if (r?.pretty) {
              lastPreview.current = { line: i, tree: r.pretty };
              preview = r.pretty;
            } else if (lastPreview.current) {
              preview = lastPreview.current.tree;
              stale = true;
            }
            if (preview && !structured(preview)) preview = null;
          }
          return (
            <div
              className={`line${asMath ? " as-math" : ""}${r?.kind === "step" ? " step" : ""}${marks?.get(i) ? ` dep-${marks.get(i)}` : ""}`}
              key={i}
              data-line={i}
            >
              {asMath && r?.pretty ? (
                <span className="src pretty" aria-hidden="true">
                  <MathView tree={r.pretty} />
                  {r.working && (
                    <span className="working" title="The formula with the values it uses">
                      <span className="m-eq">=</span>
                      <MathView tree={r.working} />
                    </span>
                  )}
                </span>
              ) : asMath && comment ? (
                <span className="src note-text" aria-hidden="true">{trimmed.replace(/^(#+|\/\/)\s?/, "")}</span>
              ) : (
                <span className="src" aria-hidden="true">
                  {highlight(line, r?.unitSpans ?? []).map((seg, k) => (
                    <span key={k} className={seg.cls}>
                      {seg.text}
                    </span>
                  ))}
                </span>
              )}
              {preview && (
                <span className={`live-preview${stale ? " stale" : ""}`} aria-hidden="true">
                  <MathView tree={preview} />
                </span>
              )}
              <Result
                line={i}
                r={r}
                quiet={asMath && redundant(r)}
                editing={i === activeLine}
                open={menuLine === i}
                changed={flashing?.has(i)}
                onToggle={() => setMenuLine(menuLine === i ? null : i)}
                onPick={(u) => pickUnit(i, u)}
                why={why ? () => why(i) : undefined}
                showSteps={showSteps}
              />
              {onPlot && plottable(line, r) && (
                <button
                  className="plot-btn"
                  title="Plot this function under the box"
                  aria-label={`Plot ${plottable(line, r)![0]} under the box`}
                  onPointerDown={(e) => e.stopPropagation()}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => {
                    const f = plottable(line, r);
                    if (f) onPlot(f[0], f[1]);
                  }}
                >
                  📈 plot
                </button>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
