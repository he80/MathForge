// Handwriting on the page (SPEC-001 §2.5, §10.4): strokes drawn with a pen or a highlighter,
// kept as the raw points (smoothing happens only when drawing), saved as the binary stroke
// stream `ink/<page>.strokes`. Nothing here recognizes handwriting: it is ink, as on paper.

export type InkTool = "pen" | "highlighter";

export interface InkStroke {
  /** ULID. */
  id: string;
  tool: InkTool;
  /** `#rrggbb`. */
  color: string;
  /** Base width, px. */
  width: number;
  /** Points on the page, px (y down), as the digitizer gave them. */
  pts: [number, number][];
  /** Pen pressure per point (0–1), when the pen reports it. */
  pressure?: number[];
}

export const PEN_COLORS = [
  { name: "Black", value: "#1b2330" },
  { name: "Blue", value: "#2f6fdb" },
  { name: "Red", value: "#d0312d" },
  { name: "Green", value: "#2e8b57" },
];
export const HIGHLIGHTER_COLOR = "#f5d90a";
export const PEN_WIDTHS = [
  { name: "Fine", value: 1.5 },
  { name: "Medium", value: 2.5 },
  { name: "Thick", value: 4 },
];
/** How opaque a highlighter stroke is drawn. */
export const HIGHLIGHTER_OPACITY = 0.35;

// ---------------------------------------------------------------- drawing

/** A stroke as an SVG path: quadratic curves through the midpoints, so raw points draw smooth. */
export function pathOf(pts: [number, number][]): string {
  const f = (n: number) => String(Math.round(n * 10) / 10);
  if (!pts.length) return "";
  const [x0, y0] = pts[0]!;
  if (pts.length === 1) return `M${f(x0)} ${f(y0)}l0.01 0`;
  if (pts.length === 2) return `M${f(x0)} ${f(y0)}L${f(pts[1]![0])} ${f(pts[1]![1])}`;
  let d = `M${f(x0)} ${f(y0)}`;
  for (let i = 1; i < pts.length - 1; i++) {
    const [x, y] = pts[i]!;
    const [nx, ny] = pts[i + 1]!;
    d += `Q${f(x)} ${f(y)} ${f((x + nx) / 2)} ${f((y + ny) / 2)}`;
  }
  const [lx, ly] = pts[pts.length - 1]!;
  return `${d}L${f(lx)} ${f(ly)}`;
}

/** The width a stroke is drawn with: the pen's pressure thickens it a little. */
export function drawnWidth(s: InkStroke): number {
  if (s.tool === "highlighter") return s.width * 6;
  if (!s.pressure?.length) return s.width;
  const mean = s.pressure.reduce((a, b) => a + b, 0) / s.pressure.length;
  return s.width * (0.6 + 0.8 * mean);
}

/** Whether `p` is within `r` px of the stroke (the eraser). */
export function strokeNear(s: InkStroke, p: [number, number], r: number): boolean {
  const reach = r + drawnWidth(s) / 2;
  const pts = s.pts;
  for (let i = 0; i < pts.length; i++) {
    const a = pts[i]!;
    const b = pts[Math.min(i + 1, pts.length - 1)]!;
    const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    const len2 = dx * dx + dy * dy;
    const t = len2 ? Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2)) : 0;
    if (Math.hypot(a[0] + t * dx - p[0], a[1] + t * dy - p[1]) <= reach) return true;
  }
  return false;
}

export interface InkBand {
  x: number;
  y: number;
  w: number;
  h: number;
  strokes: InkStroke[];
}

/**
 * The page's ink as bands for print and exports, which flow top to bottom: strokes whose heights
 * overlap (or nearly) form one band, placed by its top among the boxes. `pad` px around each.
 */
export function inkBands(strokes: InkStroke[], gap = 16, pad = 6): InkBand[] {
  const boxes = strokes
    .filter((s) => s.pts.length)
    .map((s) => {
      const half = drawnWidth(s) / 2;
      const xs = s.pts.map((p) => p[0]);
      const ys = s.pts.map((p) => p[1]);
      return { s, x0: Math.min(...xs) - half, x1: Math.max(...xs) + half, y0: Math.min(...ys) - half, y1: Math.max(...ys) + half };
    })
    .sort((a, b) => a.y0 - b.y0);
  const bands: { x0: number; x1: number; y0: number; y1: number; strokes: InkStroke[] }[] = [];
  for (const b of boxes) {
    const last = bands[bands.length - 1];
    if (last && b.y0 <= last.y1 + gap) {
      last.x0 = Math.min(last.x0, b.x0);
      last.x1 = Math.max(last.x1, b.x1);
      last.y1 = Math.max(last.y1, b.y1);
      last.strokes.push(b.s);
    } else bands.push({ x0: b.x0, x1: b.x1, y0: b.y0, y1: b.y1, strokes: [b.s] });
  }
  return bands.map((b) => ({ x: b.x0 - pad, y: b.y0 - pad, w: b.x1 - b.x0 + 2 * pad, h: b.y1 - b.y0 + 2 * pad, strokes: b.strokes }));
}

// ---------------------------------------------------------------- the stroke stream (SPEC-001 §10.4)

const CROCKFORD = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const MAGIC = [0x4c, 0x4d, 0x53, 0x54]; // "LMST"
const P = 1; // channel: pressure
const KNOWN_CHANNELS = P;

function ulidBytes(id: string): Uint8Array {
  let n = 0n;
  for (const c of id.toUpperCase().padStart(26, "0").slice(-26)) n = n * 32n + BigInt(Math.max(0, CROCKFORD.indexOf(c)));
  const out = new Uint8Array(16);
  for (let i = 15; i >= 0; i--) {
    out[i] = Number(n & 0xffn);
    n >>= 8n;
  }
  return out;
}

function ulidText(b: Uint8Array): string {
  let n = 0n;
  for (const x of b) n = (n << 8n) | BigInt(x);
  let s = "";
  for (let i = 0; i < 26; i++) {
    s = CROCKFORD[Number(n & 31n)]! + s;
    n >>= 5n;
  }
  return s;
}

class Out {
  bytes: number[] = [];
  u8(v: number) {
    this.bytes.push(v & 0xff);
  }
  u16(v: number) {
    this.u8(v);
    this.u8(v >>> 8);
  }
  u32(v: number) {
    this.u16(v & 0xffff);
    this.u16((v >>> 16) & 0xffff);
  }
  i32(v: number) {
    this.u32(v | 0);
  }
  varint(v: number) {
    let n = Math.max(0, Math.floor(v));
    while (n >= 0x80) {
      this.u8((n & 0x7f) | 0x80);
      n = Math.floor(n / 128);
    }
    this.u8(n);
  }
  zigzag(v: number) {
    this.varint(v >= 0 ? 2 * v : -2 * v - 1);
  }
}

class In {
  at = 0;
  b: Uint8Array;
  constructor(b: Uint8Array) {
    this.b = b;
  }
  need(n: number) {
    if (this.at + n > this.b.length) throw new Error("the stroke stream ends early");
  }
  u8() {
    this.need(1);
    return this.b[this.at++]!;
  }
  u16() {
    return this.u8() | (this.u8() << 8);
  }
  u32() {
    return (this.u16() | (this.u16() << 16)) >>> 0;
  }
  i32() {
    return this.u32() | 0;
  }
  varint() {
    let n = 0;
    let k = 1;
    for (let i = 0; i < 8; i++) {
      const x = this.u8();
      n += (x & 0x7f) * k;
      if (!(x & 0x80)) return n;
      k *= 128;
    }
    throw new Error("a number in the stroke stream is too long");
  }
  zigzag() {
    const n = this.varint();
    return n % 2 ? -(n + 1) / 2 : n / 2;
  }
  bytes(n: number) {
    this.need(n);
    const out = this.b.slice(this.at, this.at + n);
    this.at += n;
    return out;
  }
}

const rgbaOf = (hex: string) => ((parseInt(hex.slice(1, 7), 16) << 8) | 0xff) >>> 0;
const hexOf = (rgba: number) => `#${(rgba >>> 8).toString(16).padStart(6, "0")}`;

/**
 * Strokes (px) as the stroke stream: coordinates in lu (`luPerPx` per px). As built: version 1
 * with the per-stroke `u32 byteLen` after the ULID (the bytes that follow, to the stroke's end);
 * with channel P the first point's pressure follows `t0_ms_low`; `t0_ms_low` is 0 (not recorded).
 */
export function encodeStrokes(strokes: InkStroke[], luPerPx: number): Uint8Array {
  const tools: string[] = [];
  const toolKey = (s: InkStroke) => `${s.tool}|${s.color}|${Math.round(s.width * luPerPx)}`;
  for (const s of strokes) if (!tools.includes(toolKey(s))) tools.push(toolKey(s));
  const o = new Out();
  MAGIC.forEach((m) => o.u8(m));
  o.u16(1); // version
  o.u16(0); // flags
  o.u32(strokes.length);
  o.u16(tools.length);
  for (const t of tools) {
    const [kind, color, width] = t.split("|") as [InkTool, string, string];
    o.u8(kind === "highlighter" ? 1 : 0);
    o.u32(rgbaOf(color));
    o.u16(Math.min(0xffff, Number(width)));
    o.u8(0); // pressure curve
  }
  for (const s of strokes) {
    ulidBytes(s.id).forEach((b) => o.u8(b));
    const body = new Out();
    const lu = s.pts.map(([x, y]) => [Math.round(x * luPerPx), Math.round(y * luPerPx)] as const);
    const pressure = s.pressure && s.pressure.length === s.pts.length ? s.pressure : null;
    body.varint(tools.indexOf(toolKey(s)));
    body.varint(lu.length);
    body.u8(pressure ? P : 0);
    body.i32(lu[0]?.[0] ?? 0);
    body.i32(lu[0]?.[1] ?? 0);
    body.u32(0);
    const pr = (i: number) => body.u16(Math.round(Math.max(0, Math.min(1, pressure![i]!)) * 4095));
    if (pressure) pr(0);
    for (let i = 1; i < lu.length; i++) {
      body.zigzag(lu[i]![0] - lu[i - 1]![0]);
      body.zigzag(lu[i]![1] - lu[i - 1]![1]);
      if (pressure) pr(i);
    }
    o.u32(body.bytes.length);
    o.bytes.push(...body.bytes);
  }
  return new Uint8Array(o.bytes);
}

/** The strokes of a stroke stream, in px. Strokes with channels this reader doesn't know are
 *  skipped (by their byte length); a damaged stream throws. */
export function decodeStrokes(bytes: Uint8Array, luPerPx: number): InkStroke[] {
  const r = new In(bytes);
  if (!MAGIC.every((m) => r.u8() === m)) throw new Error("not a stroke stream");
  const version = r.u16();
  if (version !== 1) throw new Error(`stroke stream version ${version} is not supported`);
  r.u16(); // flags
  const count = r.u32();
  const toolCount = r.u16();
  const tools: { tool: InkTool; color: string; width: number }[] = [];
  for (let i = 0; i < toolCount; i++) {
    const kind = r.u8();
    const rgba = r.u32();
    const width = r.u16();
    r.u8();
    tools.push({ tool: kind === 1 ? "highlighter" : "pen", color: hexOf(rgba), width: width / luPerPx });
  }
  const out: InkStroke[] = [];
  for (let k = 0; k < count; k++) {
    const id = ulidText(r.bytes(16));
    const len = r.u32();
    const s = new In(r.bytes(len));
    const tool = tools[s.varint()];
    const n = s.varint();
    const channels = s.u8();
    if (!tool || channels & ~KNOWN_CHANNELS) continue;
    let [x, y] = [s.i32(), s.i32()];
    s.u32();
    const px = (v: number) => Math.round((v / luPerPx) * 100) / 100;
    const pts: [number, number][] = [[px(x), px(y)]];
    const pressure: number[] = [];
    if (channels & P) pressure.push(s.u16() / 4095);
    for (let i = 1; i < n; i++) {
      x += s.zigzag();
      y += s.zigzag();
      pts.push([px(x), px(y)]);
      if (channels & P) pressure.push(s.u16() / 4095);
    }
    out.push({ id, ...tool, pts, ...(channels & P ? { pressure } : {}) });
  }
  return out;
}
