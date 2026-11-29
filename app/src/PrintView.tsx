// Print layout (File ▾ Print / Save as PDF, or Ctrl+P): the page as a clean document in reading
// order. Boxes that sit side by side on the canvas stay side by side; there is no toolbar, grid,
// or editing chrome. Hidden on screen; shown only by the print stylesheet.
import type { LineResult } from "./engine";
import { Markdown } from "./markdown";
import { MathView } from "./MathView";
import { redundant } from "./MathEditor";

export interface PrintBox {
  id: string;
  kind: "math" | "text";
  x: number;
  w: number;
  text: string;
}

function resultText(r: LineResult): string | null {
  if (r.display === null || redundant(r)) return null;
  return r.display.startsWith("≈") ? r.display : `= ${r.display}`;
}

function plain(message: string): string {
  const i = message.indexOf(": ");
  return i > 0 && /^[EWI]-/.test(message) ? message.slice(i + 2) : message;
}

function MathBox({ text, results }: { text: string; results: LineResult[] }) {
  return (
    <div className="p-calc">
      {text.split("\n").map((line, i) => {
        const r = results[i];
        const t = line.trim();
        if (!t) return <div className="p-gap" key={i} />;
        if (t.startsWith("#") || t.startsWith("//")) {
          return (
            <div className="p-note" key={i}>
              {t.replace(/^(#+|\/\/)\s?/, "")}
            </div>
          );
        }
        const errors = r?.diagnostics.some((c) => c.startsWith("E-")) ?? false;
        const result = r ? resultText(r) : null;
        return (
          <div className="p-line" key={i}>
            <span className="p-math">{r?.pretty ? <MathView tree={r.pretty} /> : <code>{line}</code>}</span>
            {result && <span className="p-result">{result}</span>}
            {errors && <span className="p-error">{r!.messages.map(plain).join(" · ")}</span>}
          </div>
        );
      })}
    </div>
  );
}

export function PrintView(props: {
  title: string;
  rows: PrintBox[][];
  results: Map<string, LineResult[]>;
  units: string;
  mode: string;
  version: string;
}) {
  const { title, rows, results, units, mode, version } = props;
  const all = rows.flat();
  const left = Math.min(...all.map((b) => b.x));
  const span = Math.max(600, ...all.map((b) => b.x + b.w)) - left;
  const date = new Date().toISOString().slice(0, 10);
  return (
    <div className="print-view" aria-hidden="true">
      <div className="p-head">
        <h1>{title || "Untitled"}</h1>
        <div className="p-meta">
          Units: {units} · {mode === "engineer" ? "Engineer" : "Student"} mode · {date}
        </div>
      </div>
      {rows.map((row, k) => (
        <div className="p-row" key={k}>
          {row.map((b) => (
            <div className={`p-box ${b.kind}`} key={b.id} style={{ flexBasis: row.length === 1 ? "100%" : `${Math.min(100, (b.w / span) * 100)}%` }}>
              {b.kind === "math" ? (
                <MathBox text={b.text} results={results.get(b.id) ?? []} />
              ) : (
                b.text.trim() && <Markdown source={b.text} />
              )}
            </div>
          ))}
        </div>
      ))}
      <div className="p-foot">
        Calculated with Lemma{version ? ` (engine ${version})` : ""}, free and open source.
      </div>
    </div>
  );
}
