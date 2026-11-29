// One calculation box: a transparent textarea (native editing, selection, undo, paste) with a
// colored copy and inline results drawn exactly on top of it.
import { useEffect, useState, type KeyboardEvent } from "react";
import type { LineResult } from "./engine";
import { highlight, stripResultUnit } from "./highlight";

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
  text: string;
  results: LineResult[];
  onChange: (text: string) => void;
  onFocus: () => void;
  register: (el: HTMLTextAreaElement | null) => void;
}) {
  const { text, results, onChange, onFocus, register } = props;
  const [menuLine, setMenuLine] = useState<number | null>(null);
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

  return (
    <div className="editor">
      <textarea
        ref={register}
        value={text}
        spellCheck={false}
        wrap="off"
        aria-label="Calculation"
        placeholder="F = 12.5[kN]"
        style={{ height: `calc(${lines.length} * var(--row) + 2 * var(--pad))` }}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={onKeyDown}
        onFocus={onFocus}
      />
      <div className="overlay" aria-hidden="true">
        {lines.map((line, i) => {
          const r = results[i];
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
  );
}
