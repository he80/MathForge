// Colors one sheet line. Colors only — never changes widths, because the colored copy is drawn
// exactly on top of the text you edit.

export interface Segment {
  text: string;
  cls: string;
}

const FUNCTIONS = new Set([
  "sin", "cos", "tan", "asin", "acos", "atan", "sinh", "cosh", "tanh", "ln", "log", "exp", "sqrt", "abs",
]);

const isLetter = (c: string) => /\p{L}/u.test(c);
const isDigit = (c: string) => c >= "0" && c <= "9";
const isNameChar = (c: string) => isLetter(c) || isDigit(c) || c === "_" || c === "′" || /[₀-₉]/u.test(c);

/** Splits a line into colored segments. `unitSpans` are code-point ranges from the engine. */
export function highlight(line: string, unitSpans: [number, number][]): Segment[] {
  const cs = Array.from(line);
  const cls: string[] = new Array(cs.length).fill("");
  const trimmed = line.trimStart();
  if (trimmed.startsWith("#") || trimmed.startsWith("//")) {
    return [{ text: line, cls: "t-comment" }];
  }

  for (let i = 0; i < cs.length; ) {
    const c = cs[i]!;
    if (isDigit(c) || (c === "." && isDigit(cs[i + 1] ?? ""))) {
      let j = i;
      while (j < cs.length && (isDigit(cs[j]!) || cs[j] === ".")) j++;
      if ((cs[j] === "e" || cs[j] === "E") && /[0-9+\-−]/.test(cs[j + 1] ?? "")) {
        j += 2;
        while (j < cs.length && isDigit(cs[j]!)) j++;
      }
      for (let k = i; k < j; k++) cls[k] = "t-num";
      i = j;
    } else if (isLetter(c)) {
      let j = i;
      while (j < cs.length && isNameChar(cs[j]!)) j++;
      const word = cs.slice(i, j).join("");
      const kind = FUNCTIONS.has(word) ? "t-fn" : word === "pi" || word === "π" ? "t-const" : "t-name";
      for (let k = i; k < j; k++) cls[k] = kind;
      i = j;
    } else if (c === "=" || c === ":" || c === "≔") {
      cls[i] = "t-eq";
      i++;
    } else if ("+−-·×*/÷^√!%<>≤≥≠⩵".includes(c)) {
      cls[i] = "t-op";
      i++;
    } else if (c === "□") {
      cls[i] = "t-hole";
      i++;
    } else if ("()".includes(c)) {
      cls[i] = "t-paren";
      i++;
    } else {
      i++;
    }
  }

  // Explicit units: [ … ]
  for (let i = 0; i < cs.length; i++) {
    if (cs[i] !== "[") continue;
    const close = cs.indexOf("]", i + 1);
    if (close < 0) break;
    cls[i] = "t-bracket";
    cls[close] = "t-bracket";
    for (let k = i + 1; k < close; k++) cls[k] = "t-unit";
    i = close;
  }
  // Units the engine recognized without brackets (9.81 m/s²).
  for (const [s, e] of unitSpans) for (let k = s; k < e && k < cs.length; k++) cls[k] = "t-unit";
  // Result unit after `==` or ` to ` (not a check value like `== 50 MPa`).
  const m = /(==|\bto)\s*([^\s=\d.[][^=]*)$/u.exec(line);
  if (m) {
    const startCp = Array.from(line.slice(0, m.index + m[0].length - m[2]!.length)).length;
    for (let k = startCp; k < cs.length; k++) if (cs[k] !== " ") cls[k] = "t-unit";
  }

  const out: Segment[] = [];
  for (let i = 0; i < cs.length; i++) {
    const last = out[out.length - 1];
    if (last && last.cls === cls[i]) last.text += cs[i];
    else out.push({ text: cs[i]!, cls: cls[i]! });
  }
  return out;
}

/** Removes a result-unit suffix (`== kPa`, `== [kPa]`, `==`, `= [kPa]`, ` to kPa`). */
export function stripResultUnit(line: string): string {
  return line
    .replace(/\s*==\s*\[[^\]]*\]\s*$/u, "")
    .replace(/\s*==\s*(?![\d.])[^=]*$/u, "")
    .replace(/\s*==\s*$/u, "")
    .replace(/(\S)\s*=\s*\[[^\]]*\]\s*$/u, "$1")
    .replace(/\s+to\s+[^=]+$/u, "");
}
