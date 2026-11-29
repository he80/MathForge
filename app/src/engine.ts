// Loads the Rust engine (WebAssembly) and exposes typed calls.
import init, { engine_version, evaluate_sheet } from "./engine/pkg/lemma_wasm.js";
// In the single-file build this becomes a base64 data URL (vite.config.ts assetsInlineLimit).
import wasmUrl from "./engine/pkg/lemma_wasm_bg.wasm?url";

export type UnitSystem = "SI" | "SI-mm" | "US";
export type Mode = "student" | "engineer";
export type LineKind = "empty" | "comment" | "define" | "evaluate" | "error";

export interface LineResult {
  kind: LineKind;
  display: string | null;
  diagnostics: string[];
  messages: string[];
  units: string[];
  unitSpans: [number, number][];
  pretty: PrettyNode | null;
}

/** Textbook-style display tree from the engine (see crates/lemma-core/src/pretty.rs). */
export type PrettyNode =
  | { k: "num" | "id" | "unit" | "op" | "rel" | "fn" | "const" | "eq" | "hole"; s: string }
  | { row: PrettyNode[] }
  | { frac: [PrettyNode, PrettyNode] }
  | { sup: [PrettyNode, PrettyNode] }
  | { sub: [PrettyNode, PrettyNode] }
  | { sqrt: PrettyNode }
  | { paren: PrettyNode }
  | { abs: PrettyNode };

async function wasmBytes(url: string): Promise<Uint8Array | ArrayBuffer> {
  if (url.startsWith("data:")) {
    // Decode locally: works from file:// without any fetch.
    const binary = atob(url.slice(url.indexOf(",") + 1));
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    return bytes;
  }
  const response = await fetch(url);
  return response.arrayBuffer();
}

let loading: Promise<void> | undefined;

export function loadEngine(): Promise<void> {
  loading ??= wasmBytes(wasmUrl).then((bytes) => init({ module_or_path: bytes }).then(() => undefined));
  return loading;
}

export function evaluateSheet(text: string, units: UnitSystem, mode: Mode): LineResult[] {
  return JSON.parse(evaluate_sheet(text, units, mode)) as LineResult[];
}

export function engineVersion(): string {
  return engine_version();
}
