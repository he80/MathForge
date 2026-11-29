// One calculation box: a transparent textarea (native editing, selection, undo, paste) with a
// colored copy and inline results drawn exactly on top of it.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import type { LineResult } from "./engine";
import { highlight, stripResultUnit } from "./highlight";
import type { PrettyNode } from "./engine";
import { MathView } from "./MathView";

/** Plain text of a display tree (`12.5 kN`), for comparing with a result. */
function flat(p: PrettyNode): string {
  if ("k" in p) return p.s;
  if ("row" in p) return p.row.map(flat).join(" ");
  return "0000"; // structured parts never match a plain result
}

/** A definition whose value is exactly what is written (`F = 12.5 kN`) needs no result chip. */
function redundant(r: LineResult | undefined): boolean {
  if (!r || r.kind !== "define" || !r.display || !r.pretty || !("row" in r.pretty)) return false;
  const rhs = r.pretty.row[r.pretty.row.length - 1];
  return !!rhs && flat(rhs) === r.display && r.diagnostics.length === 0;
}

export const CARET = "‸";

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

/** Approximate width of a line plus its result, in characters (for sizing the box). */
export function lineWidth(line: string, r: LineResult | undefined): number {
  const result = r?.display ? r.display.length + 6 : 0;
  const note = r && severity(r) ? Math.min(60, r.messages.join(" ").length) + 4 : 0;
  return Array.from(line).length + result + note;
}

function Result(props: {
  r: LineResult | undefined;
  quiet?: boolean;
  open: boolean;
  onToggle: () => void;
  onPick: (unit: string | null) => void;
}) {
  const { r, open, onToggle, onPick, quiet } = props;
  if (quiet) return null;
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
              onPointerDown={(e) => e.stopPropagation()}
              onMouseDown={(e) => e.preventDefault()}
              onClick={onToggle}
            >
              ▾
            </button>
          )}
          {open && (
            <span
              className="menu"
              role="menu"
              onPointerDown={(e) => e.stopPropagation()}
              onMouseDown={(e) => {
                e.preventDefault();
                e.stopPropagation();
              }}
            >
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

export function MathEditor(props: {
  view: "math" | "text";
  text: string;
  results: LineResult[];
  onChange: (text: string) => void;
  onFocus: () => void;
  register: (el: HTMLTextAreaElement | null) => void;
}) {
  const { view, text, results, onChange, onFocus, register } = props;
  const [menuLine, setMenuLine] = useState<number | null>(null);
  const [activeLine, setActiveLine] = useState<number | null>(null);
  const textarea = useRef<HTMLTextAreaElement | null>(null);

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
    <div className={`editor${view === "math" ? " math-view" : ""}`}>
      <textarea
        ref={(el) => {
          textarea.current = el;
          register(el);
        }}
        value={text}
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
        onKeyUp={(e) => trackCaret(e.currentTarget)}
        onSelect={(e) => trackCaret(e.currentTarget)}
        onFocus={(e) => {
          trackCaret(e.currentTarget);
          onFocus();
        }}
        onBlur={() => setActiveLine(null)}
      />
      <div className="overlay" aria-hidden="true">
        {lines.map((line, i) => {
          const r = results[i];
          const trimmed = line.trim();
          const comment = trimmed.startsWith("#") || trimmed.startsWith("//");
          const asMath = view === "math" && i !== activeLine;
          return (
            <div className={`line${asMath ? " as-math" : ""}`} key={i}>
              {asMath && r?.pretty ? (
                <span className="src pretty">
                  <MathView tree={r.pretty} />
                </span>
              ) : asMath && comment ? (
                <span className="src note-text">{trimmed.replace(/^(#+|\/\/)\s?/, "")}</span>
              ) : (
                <span className="src">
                  {highlight(line, r?.unitSpans ?? []).map((seg, k) => (
                    <span key={k} className={seg.cls}>
                      {seg.text}
                    </span>
                  ))}
                </span>
              )}
              <Result
                r={r}
                quiet={asMath && redundant(r)}
                open={menuLine === i}
                onToggle={() => setMenuLine(menuLine === i ? null : i)}
                onPick={(u) => pickUnit(i, u)}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
}
