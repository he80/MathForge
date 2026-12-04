// What-if editing (BLUEPRINT §2.3 R1): the page's calculation lines in reading order, which
// lines a line depends on (upstream) and which depend on it (downstream), the plain inputs that
// can be changed with a field or slider, and the numbers in a line that can be scrubbed.
import type { LineResult } from "./engine";

/** One calculation line, anywhere on the page. */
export interface FlatLine {
  box: string;
  line: number;
  text: string;
  r: LineResult;
}

export const lineKey = (box: string, line: number) => `${box}:${line}`;

/** Every calculation line in reading order (the boxes in `order`). */
export function flatten(order: { id: string; text: string }[], results: Map<string, LineResult[]>): FlatLine[] {
  const out: FlatLine[] = [];
  for (const b of order) {
    const rs = results.get(b.id) ?? [];
    b.text.split("\n").forEach((text, line) => {
      const r = rs[line];
      if (r) out.push({ box: b.id, line, text, r });
    });
  }
  return out;
}

/** The line that defines `name` most recently before `before` (SPEC-001 §7.2), or -1. */
function definitionBefore(flat: FlatLine[], name: string, before: number): number {
  for (let k = before - 1; k >= 0; k--) if (flat[k]!.r.defines.includes(name)) return k;
  return -1;
}

/** Lines that `index` depends on, nearest first: the definitions of what it uses, recursively. */
export function upstream(flat: FlatLine[], index: number): number[] {
  const seen = new Set<number>();
  const queue = [index];
  while (queue.length) {
    const k = queue.shift()!;
    for (const name of flat[k]!.r.uses) {
      const d = definitionBefore(flat, name, k);
      if (d >= 0 && !seen.has(d)) {
        seen.add(d);
        queue.push(d);
      }
    }
  }
  return [...seen].sort((a, b) => a - b);
}

/** Lines that depend on `index`: they use a name it defines, or a name those lines define … until
 *  a name is defined again without depending on it. */
export function downstream(flat: FlatLine[], index: number): number[] {
  const live = new Set(flat[index]!.r.defines);
  const out: number[] = [];
  for (let k = index + 1; k < flat.length && live.size > 0; k++) {
    const { uses, defines } = flat[k]!.r;
    if (uses.some((u) => live.has(u))) {
      out.push(k);
      defines.forEach((d) => live.add(d));
    } else {
      defines.forEach((d) => live.delete(d));
    }
  }
  return out;
}

/** Marks for highlighting around the line at `index`. */
export function dependencyMarks(flat: FlatLine[], index: number): Map<string, "up" | "down"> {
  const marks = new Map<string, "up" | "down">();
  if (index < 0 || index >= flat.length) return marks;
  for (const k of upstream(flat, index)) marks.set(lineKey(flat[k]!.box, flat[k]!.line), "up");
  for (const k of downstream(flat, index)) marks.set(lineKey(flat[k]!.box, flat[k]!.line), "down");
  return marks;
}

/**
 * A number typed in a line: its place, its value, and its resolution as a number of decimals
 * (`2.50` → 2, `8.33e6` → −4). `exp` is the power of ten when it was written as `8.33e6`.
 */
export interface NumberToken {
  start: number;
  end: number;
  value: number;
  decimals: number;
  exp: number | null;
}

/** Numbers in a line that are values, not parts of names (`x₁`, `a2`) or exponents (`mm^4`). */
export function numbersIn(line: string): NumberToken[] {
  const out: NumberToken[] = [];
  const re = /\d+(?:\.\d+)?(?:[eE][−+-]?\d+)?/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(line))) {
    const prev = line[m.index - 1] ?? "";
    // Part of a name (`a2`, `x₁`), an exponent (`mm^4`) or a longer number: not a value.
    if (/[\p{L}\p{N}_₀-₉^′.]/u.test(prev)) continue;
    let start = m.index;
    let sign = 1;
    // A minus belongs to the number only where an operand starts: `= −3`, `(−3`, `, −3`.
    const before = line.slice(0, start).trimEnd();
    if (/[−-]$/.test(before) && /(^|[=(,])\s*$/.test(before.slice(0, -1))) {
      sign = -1;
      start = before.length - 1;
    }
    const text = m[0];
    const [mantissa, e] = text.split(/[eE]/) as [string, string | undefined];
    const exp = e === undefined ? null : Number(e.replace("−", "-"));
    const places = mantissa.includes(".") ? mantissa.split(".")[1]!.length : 0;
    out.push({
      start,
      end: m.index + text.length,
      value: sign * Number(text.replace("−", "-")),
      decimals: places - (exp ?? 0),
      exp,
    });
  }
  return out.filter((t) => Number.isFinite(t.value));
}

/** The number under column `col`, or, in a definition with a single number, that one. */
export function numberAt(line: string, col: number): NumberToken | null {
  const all = numbersIn(line);
  const hit = all.find((t) => col >= t.start && col <= t.end);
  if (hit) return hit;
  const eq = line.search(/(?<![=<>!:])=(?!=)/);
  const rhs = all.filter((t) => eq >= 0 && t.start > eq);
  return rhs.length === 1 ? rhs[0]! : null;
}

/**
 * `v` written to `decimals` places (and a real minus sign if the line used one); with `exp`,
 * as `8.34e6`, keeping the power of ten it was typed with.
 */
export function formatNumber(v: number, decimals: number, unicodeMinus: boolean, exp: number | null = null): string {
  const places = (d: number) => Math.max(0, Math.min(10, d));
  const s =
    exp !== null
      ? `${(v / 10 ** exp).toFixed(places(decimals + exp))}e${exp}`
      : Math.abs(v) >= 1e15
        ? v.toExponential(6)
        : v.toFixed(places(decimals));
  return unicodeMinus ? s.replaceAll("-", "−") : s;
}

/** `text` with characters `start…end` of line `line` replaced. */
export function replaceInLine(text: string, line: number, start: number, end: number, insert: string): string {
  const lines = text.split("\n");
  const l = lines[line] ?? "";
  lines[line] = l.slice(0, start) + insert + l.slice(end);
  return lines.join("\n");
}

/** A plain input of the page (`L = 2.5 m`) and where its number sits. */
export interface Input {
  key: string;
  box: string;
  line: number;
  name: string;
  number: NumberToken;
  /** The rest of the line after the number (unit and `== …`), for display. */
  unit: string;
}

/** Every plain input, in reading order. A name defined twice keeps its first definition. */
export function inputs(flat: FlatLine[]): Input[] {
  const out: Input[] = [];
  for (const f of flat) {
    const name = f.r.defines[0];
    if (!f.r.input || !name || out.some((i) => i.name === name)) continue;
    const eq = f.text.search(/(?<![=<>!:])(=|:=|≔)(?!=)/);
    const number = numbersIn(f.text).find((t) => t.start > eq);
    if (!number) continue;
    const unit = f.text
      .slice(number.end)
      .replace(/==.*$/, "")
      .replace(/[[\]]/g, "")
      .trim();
    out.push({ key: lineKey(f.box, f.line), box: f.box, line: f.line, name, number, unit });
  }
  return out;
}

/** A slider range around a value: 0 … 2v (or 2v … 0), with about 200 steps of a round size. */
export function sliderRange(v: number): { min: number; max: number; step: number } {
  if (v === 0) return { min: -1, max: 1, step: 0.01 };
  const [min, max] = v > 0 ? [0, 2 * v] : [2 * v, 0];
  const raw = (max - min) / 200;
  const step = 10 ** Math.floor(Math.log10(raw));
  return { min, max, step };
}

/** The decimals a step needs: 0.01 → 2, 1 → 0, 1e4 → −4 (counts for numbers typed as `8.33e6`). */
export const decimalsOf = (step: number) => -Math.floor(Math.log10(step) + 1e-9);
