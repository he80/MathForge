// Print layout (File ▾ Print / Save as PDF, or Ctrl+P): the page as a clean document in reading
// order. Boxes that sit side by side on the canvas stay side by side; there is no toolbar, grid,
// or editing chrome. Hidden on screen; shown only by the print stylesheet.
import type { LineResult, PlotResult } from "./engine";
import type { BoxKind } from "./examples";
import { PlotChart, parseSpec } from "./PlotBox";
import { Markdown } from "./markdown";
import { MathView } from "./MathView";
import { redundant } from "./MathEditor";
import { FigureSvg } from "./GeometryBox";
import { ProofTable } from "./ProofBox";
import { describe, draw, evaluate, parseFigure } from "./geometry/figure";
import { parseProof } from "./geometry/proof";
import { InkPaths } from "./InkLayer";
import { inkBands, type InkStroke } from "./ink";

export interface PrintBox {
  id: string;
  kind: BoxKind;
  x: number;
  /** Top on the page (px): handwriting bands go between rows by it. */
  y?: number;
  w: number;
  text: string;
}

function resultText(r: LineResult): string | null {
  if (r.display === null || redundant(r)) return null;
  // A solved equation's answer is a sentence: `2x + 3 = 7 ⇒ x = 2`.
  const value = r.solvedFor ? `⇒ ${r.display}` : r.display.startsWith("≈") ? r.display : `= ${r.display}`;
  return r.secondary ? `${value} (${r.secondary})` : value;
}

function plain(message: string): string {
  const i = message.indexOf(": ");
  return i > 0 && /^[EWI]-/.test(message) ? message.slice(i + 2) : message;
}

function MathBox({ text, results, showSteps }: { text: string; results: LineResult[]; showSteps: boolean }) {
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
        const errors = r?.severities.includes("error") ?? false;
        const result = r ? resultText(r) : null;
        return (
          <div className={`p-line${r?.kind === "step" ? " p-step" : ""}`} key={i}>
            <span className="p-math">
              {r?.pretty ? <MathView tree={r.pretty} /> : <code>{line}</code>}
              {r?.working && (
                <>
                  {" = "}
                  <MathView tree={r.working} />
                </>
              )}
            </span>
            {result && <span className="p-result">{result}</span>}
            {r?.check?.follows === true && <span className="p-check ok">✓</span>}
            {r?.check?.follows === false && (
              <span className="p-check no">✗ {r.check.hint ?? "does not follow from the line above"}</span>
            )}
            {errors && <span className="p-error">{r!.messages.map(plain).join(" · ")}</span>}
            {showSteps &&
              r?.steps.map((s, k) => (
                <div className="p-deriv" key={k}>
                  <MathView tree={s.pretty} />
                  <span className="p-why">{s.why}</span>
                </div>
              ))}
          </div>
        );
      })}
    </div>
  );
}

function PrintFigure({ text, width }: { text: string; width: number }) {
  const f = parseFigure(text);
  return <FigureSvg shapes={draw(f, evaluate(f), width)} width={width} height={f.height} label={describe(f)} className="figure-svg p-figure" />;
}

function PrintPlot({ spec, result, width }: { spec: string; result: PlotResult | undefined; width: number }) {
  if (!result) return null;
  if ("error" in result) return <div className="p-error">{result.error.message}</div>;
  return <PlotChart data={result} spec={parseSpec(spec)} width={width} interactive={false} />;
}

export function PrintView(props: {
  title: string;
  rows: PrintBox[][];
  results: Map<string, LineResult[]>;
  plots: Map<string, PlotResult>;
  units: string;
  mode: string;
  version: string;
  /** Handwriting: printed in bands, each where its top falls among the rows. */
  ink?: InkStroke[];
}) {
  const { title, rows, results, plots, units, mode, version } = props;
  const bands = inkBands(props.ink ?? []);
  const flow: ({ y: number; row: PrintBox[] } | { y: number; band: (typeof bands)[number] })[] = [
    ...rows.map((row) => ({ y: Math.min(...row.map((b) => b.y ?? 0)), row })),
    ...bands.map((band) => ({ y: band.y, band })),
  ].sort((a, b) => a.y - b.y);
  const all = rows.flat();
  const left = Math.min(...all.map((b) => b.x));
  const span = Math.max(600, ...all.map((b) => b.x + b.w)) - left;
  const date = new Date().toISOString().slice(0, 10);
  return (
    <div className="print-view" aria-hidden="true">
      <div className="p-head">
        <h1>{title || "Untitled"}</h1>
        <div className="p-meta">
          Units: {units} · {mode.startsWith("engineer") ? "Engineer" : "Student"} mode{mode.endsWith("+exam") ? " · exam" : ""} · {date}
        </div>
      </div>
      {flow.map((item, k) =>
        "band" in item ? (
          <div className="p-row" key={k}>
            <div className="p-box ink" style={{ flexBasis: "100%" }}>
              <svg className="p-ink" viewBox={`${item.band.x} ${item.band.y} ${item.band.w} ${item.band.h}`} width={item.band.w} style={{ maxWidth: "100%" }} role="img" aria-label="Handwriting">
                <InkPaths strokes={item.band.strokes} />
              </svg>
            </div>
          </div>
        ) : (
        <div className="p-row" key={k}>
          {item.row.map((b) => (
            <div className={`p-box ${b.kind}`} key={b.id} style={{ flexBasis: item.row.length === 1 ? "100%" : `${Math.min(100, (b.w / span) * 100)}%` }}>
              {b.kind === "math" ? (
                <MathBox text={b.text} results={results.get(b.id) ?? []} showSteps={mode === "student"} />
              ) : b.kind === "plot" ? (
                <PrintPlot spec={b.text} result={plots.get(b.id)} width={b.w} />
              ) : b.kind === "geometry" ? (
                <PrintFigure text={b.text} width={b.w} />
              ) : b.kind === "proof" ? (
                <ProofTable proof={parseProof(b.text)} />
              ) : (
                b.text.trim() && <Markdown source={b.text} />
              )}
            </div>
          ))}
        </div>
        ),
      )}
      <div className="p-foot">
        Calculated with MathForge{version ? ` (engine ${version})` : ""}, free and open source.
      </div>
    </div>
  );
}
