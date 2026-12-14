// Reading and writing `.lemma` files in the browser (SPEC-001 §10, §2.6).
// The ZIP container is built here with the browser's own deflate (CompressionStream), so the
// engine bundle doesn't grow; the CLI reads the same files with the Rust `lemma-format` crate.

import type { BoxKind } from "./examples";
import { answerOf, lockOf, type Answer, type ExamLock } from "./answers";
import { submissionsOf, teacherOf, type Submission, type Teacher } from "./teacher";
import { viewOf, parseSpec, specText } from "./PlotBox";
import { describe, draw, evaluate, figureOf, figureText, measureText, parseFigure, type Shape } from "./geometry/figure";
import { paragraphOf, parseProof, proofOf, proofText, reasonText } from "./geometry/proof";
import { decodeStrokes, encodeStrokes, type InkStroke } from "./ink";

export const MIME_TYPE = "application/vnd.lemma+zip";
export const FORMAT_VERSION = "0.1.0";
export const LU_PER_PX = 26.458333; // 1 lu = 10 µm; CSS px at 96 dpi
export const ROW_TOLERANCE_LU = 300; // SPEC-001 §3

export type PageStyle = "grid" | "lines" | "blank";

export interface PageBox {
  id: string;
  kind: BoxKind;
  x: number; // px
  y: number; // px
  w: number; // px
  text: string;
  /** SPEC-001 §2.4 provenance: `{type: "ai", client, accepted: false}` for an AI-drafted region. */
  origin?: { type: string; client?: string; accepted?: boolean; previous?: string };
  /** SPEC-011 §8.2: an answer box (`props.answer`): a calculation (value, expression) or a text
   *  box (choice). */
  answer?: Answer;
  /** SPEC-011 §8.1: the teacher locked it (`props.locked`); the app keeps it read-only. */
  locked?: boolean;
  /** A calculation or text box drawn with a frame and a background (`props.framed`); without it
   *  the math sits on the page itself (SPEC-001 §2.6). */
  framed?: boolean;
}

export interface PageState {
  title: string;
  boxes: PageBox[];
  units: string;
  mode: string;
  /** Dual units (`US`, `SI`, `SI-mm`, `none`); absent: automatic (on in Engineer mode). */
  secondary?: string;
  /** Exam mode (setting `examMode`): the helps are off. */
  exam?: boolean;
  /** Plot a new one-variable function under its box (setting `autoPlot`, default on). */
  autoPlot?: boolean;
  /** Exam mode locked with a teacher's password (setting `examLock`, SPEC-011 §8.4). */
  examLock?: ExamLock;
  /** The teacher's keys and signature (setting `teacher`, SPEC-011 §8.4). */
  teacher?: Teacher;
  /** The student's Submit snapshots (setting `submissions`). */
  submissions?: Submission[];
  page: PageStyle;
  /** Handwriting on the page (SPEC-001 §2.5), saved as `ink/<page>.strokes` (§10.4). */
  ink?: InkStroke[];
}

// ---------------------------------------------------------------- ULIDs (SPEC-001 §2.1)

const CROCKFORD = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/** A ULID: 48-bit millisecond time + 80 random bits, Crockford base32 (26 chars). */
export function ulid(now = Date.now()): string {
  let time = "";
  let t = now;
  for (let i = 0; i < 10; i++) {
    time = CROCKFORD[t % 32]! + time;
    t = Math.floor(t / 32);
  }
  const random = crypto.getRandomValues(new Uint8Array(16));
  let rand = "";
  for (let i = 0; i < 16; i++) rand += CROCKFORD[random[i]! % 32];
  return time + rand;
}

// ---------------------------------------------------------------- minimal ZIP

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(data: Uint8Array): number {
  let c = 0xffffffff;
  for (let i = 0; i < data.length; i++) c = CRC_TABLE[(c ^ data[i]!) & 0xff]! ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

async function pipe(data: Uint8Array, stream: TransformStream<BufferSource, Uint8Array>): Promise<Uint8Array> {
  const out = new Blob([data as BlobPart]).stream().pipeThrough(stream);
  return new Uint8Array(await new Response(out).arrayBuffer());
}

const deflate = (d: Uint8Array) => pipe(d, new CompressionStream("deflate-raw"));
const inflate = (d: Uint8Array) => pipe(d, new DecompressionStream("deflate-raw"));

function dosDateTime(d: Date): [number, number] {
  const time = (d.getHours() << 11) | (d.getMinutes() << 5) | Math.floor(d.getSeconds() / 2);
  const date = ((d.getFullYear() - 1980) << 9) | ((d.getMonth() + 1) << 5) | d.getDate();
  return [time, date];
}

export async function zip(entries: { name: string; data: Uint8Array; store?: boolean }[]): Promise<Uint8Array> {
  const enc = new TextEncoder();
  const [time, date] = dosDateTime(new Date());
  const locals: Uint8Array[] = [];
  const centrals: Uint8Array[] = [];
  let offset = 0;
  for (const e of entries) {
    const name = enc.encode(e.name);
    const body = e.store ? e.data : await deflate(e.data);
    const method = e.store ? 0 : 8;
    const crc = crc32(e.data);
    const local = new Uint8Array(30 + name.length);
    const lv = new DataView(local.buffer);
    lv.setUint32(0, 0x04034b50, true);
    lv.setUint16(4, 20, true);
    lv.setUint16(6, 0x0800, true); // UTF-8 names
    lv.setUint16(8, method, true);
    lv.setUint16(10, time, true);
    lv.setUint16(12, date, true);
    lv.setUint32(14, crc, true);
    lv.setUint32(18, body.length, true);
    lv.setUint32(22, e.data.length, true);
    lv.setUint16(26, name.length, true);
    local.set(name, 30);
    const central = new Uint8Array(46 + name.length);
    const cv = new DataView(central.buffer);
    cv.setUint32(0, 0x02014b50, true);
    cv.setUint16(4, 20, true);
    cv.setUint16(6, 20, true);
    cv.setUint16(8, 0x0800, true);
    cv.setUint16(10, method, true);
    cv.setUint16(12, time, true);
    cv.setUint16(14, date, true);
    cv.setUint32(16, crc, true);
    cv.setUint32(20, body.length, true);
    cv.setUint32(24, e.data.length, true);
    cv.setUint16(28, name.length, true);
    cv.setUint32(42, offset, true);
    central.set(name, 46);
    locals.push(local, body);
    centrals.push(central);
    offset += local.length + body.length;
  }
  const centralSize = centrals.reduce((n, c) => n + c.length, 0);
  const end = new Uint8Array(22);
  const ev = new DataView(end.buffer);
  ev.setUint32(0, 0x06054b50, true);
  ev.setUint16(8, entries.length, true);
  ev.setUint16(10, entries.length, true);
  ev.setUint32(12, centralSize, true);
  ev.setUint32(16, offset, true);
  const out = new Uint8Array(offset + centralSize + 22);
  let p = 0;
  for (const part of [...locals, ...centrals, end]) {
    out.set(part, p);
    p += part.length;
  }
  return out;
}

export async function unzip(bytes: Uint8Array): Promise<Map<string, Uint8Array>> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let eocd = -1;
  for (let i = bytes.length - 22; i >= Math.max(0, bytes.length - 65557); i--) {
    if (view.getUint32(i, true) === 0x06054b50) {
      eocd = i;
      break;
    }
  }
  if (eocd < 0) throw new Error("not a ZIP file");
  const count = view.getUint16(eocd + 10, true);
  let p = view.getUint32(eocd + 16, true);
  const dec = new TextDecoder();
  const files = new Map<string, Uint8Array>();
  for (let n = 0; n < count; n++) {
    if (view.getUint32(p, true) !== 0x02014b50) throw new Error("damaged ZIP directory");
    const method = view.getUint16(p + 10, true);
    const crc = view.getUint32(p + 16, true);
    const size = view.getUint32(p + 20, true);
    const nameLen = view.getUint16(p + 28, true);
    const extraLen = view.getUint16(p + 30, true);
    const commentLen = view.getUint16(p + 32, true);
    const local = view.getUint32(p + 42, true);
    const name = dec.decode(bytes.subarray(p + 46, p + 46 + nameLen));
    p += 46 + nameLen + extraLen + commentLen;
    if (name.endsWith("/")) continue;
    const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
    const raw = bytes.subarray(start, start + size);
    let data: Uint8Array;
    if (method === 0) data = raw.slice();
    else if (method === 8) data = await inflate(raw);
    else throw new Error(`unsupported compression in ${name}`);
    if (crc32(data) !== crc) throw new Error(`damaged file: ${name} fails its checksum`);
    files.set(name, data);
  }
  return files;
}

// ---------------------------------------------------------------- page ↔ .lemma

const toLu = (px: number) => Math.round(px * LU_PER_PX);
const toPx = (lu: number) => Math.round(lu / LU_PER_PX / 10) * 10;

type Json = Record<string, unknown>;

/** Everything from an opened file that this app doesn't edit; written back unchanged on save
 *  (SPEC-001 §10.5: unknown fields and parts are preserved). */
export interface Carry {
  notebookId: string;
  pageId: string;
  pageRefs: { id: string; order: string }[];
  manifestExtra: Json;
  notebookExtra: Json;
  settingsExtra: Json;
  pageExtra: Json;
  otherRegions: unknown[];
  /** Plot, figure and proof regions as read, so fields this app does not edit yet (markers,
   *  scale, a figure's constraints, a proof's policy…) survive. */
  plotRegions: Map<string, Json>;
  otherParts: Map<string, Uint8Array>;
}

export function freshCarry(): Carry {
  const pageId = ulid();
  return {
    notebookId: ulid(),
    pageId,
    pageRefs: [{ id: pageId, order: "a0" }],
    manifestExtra: {},
    notebookExtra: {},
    settingsExtra: {},
    pageExtra: {},
    otherRegions: [],
    plotRegions: new Map(),
    otherParts: new Map(),
  };
}

/** A plot box as a SPEC-001 `plot` region (BLUEPRINT §2.5); `orig` is the region as read. */
function plotRegion(text: string, orig: Json | undefined): Json {
  const s = parseSpec(text);
  const axis = (old: unknown, unit: string, range: unknown, log: boolean): Json => {
    const a: Json = { ...((old as Json | undefined) ?? {}), range, scale: log ? "log" : "linear" };
    if (unit.trim()) a.unit = [unit.trim()];
    else delete a.unit;
    return a;
  };
  return {
    ...orig,
    refLines: s.refLines
      .filter((r) => r.value.trim())
      .map((r) => ({ axis: r.axis, value: [r.value.trim()], ...(r.label.trim() ? { label: r.label.trim() } : {}) })),
    markers: s.markers
      .filter((m) => m.at.trim())
      .map((m) => ({ at: [m.at.trim()], ...(m.label.trim() ? { label: m.label.trim() } : {}) })),
    traces: s.traces.filter((t) => t.trim()).map((t) => ({ y: [t.trim()], x: s.var })),
    view: s.view
      ? {
          ...(s.view.x ? { x: [`${s.view.x[0]} ‥ ${s.view.x[1]}`] } : {}),
          ...(s.view.y ? { y: [`${s.view.y[0]} ‥ ${s.view.y[1]}`] } : {}),
          ...(s.view.y2 ? { y2: [`${s.view.y2[0]} ‥ ${s.view.y2[1]}`] } : {}),
        }
      : null,
    ...(s.y2Unit.trim() || orig?.y2
      ? { y2: axis(orig?.y2, s.y2Unit, (orig?.y2 as Json | undefined)?.range ?? "auto", s.yLog) }
      : {}),
    x: axis(orig?.x, s.xUnit, [`${s.from} ‥ ${s.to}`], s.xLog),
    y: axis(orig?.y, s.yUnit, (orig?.y as Json | undefined)?.range ?? "auto", s.yLog),
  };
}

/** Reads a SPEC-001 `plot` region into a plot box spec. */
function plotSpecOf(r: Json): string {
  const traces = Array.isArray(r.traces) ? (r.traces as Json[]) : [];
  const x = (r.x ?? {}) as Json;
  const y = (r.y ?? {}) as Json;
  const range = Array.isArray(x.range) && typeof x.range[0] === "string" ? x.range[0] : "0 ‥ 1";
  const [from, to] = range.includes("‥") ? range.split("‥").map((t: string) => t.trim()) : ["0", range];
  const unit = (a: Json) => (Array.isArray(a.unit) && typeof a.unit[0] === "string" ? a.unit[0] : "");
  return specText({
    traces: traces.map((t) => (Array.isArray(t.y) && typeof t.y[0] === "string" ? t.y[0] : "")).filter(Boolean),
    var: typeof traces[0]?.x === "string" ? traces[0].x : "x",
    from: from ?? "0",
    to: to ?? "1",
    xUnit: unit(x),
    yUnit: unit(y),
    y2Unit: unit((r.y2 ?? {}) as Json),
    refLines: (Array.isArray(r.refLines) ? (r.refLines as Json[]) : []).map((l) => ({
      axis: l.axis === "x" ? "x" : "y",
      value: Array.isArray(l.value) && typeof l.value[0] === "string" ? l.value[0] : "",
      label: typeof l.label === "string" ? l.label : "",
    })),
    markers: (Array.isArray(r.markers) ? (r.markers as Json[]) : []).map((m) => ({
      at: Array.isArray(m.at) && typeof m.at[0] === "string" ? m.at[0] : "",
      label: typeof m.label === "string" ? m.label : "",
    })),
    xLog: x.scale === "log",
    yLog: y.scale === "log",
    view: viewOf(
      Object.fromEntries(
        (["x", "y", "y2"] as const).map((k) => {
          const t = ((r.view ?? {}) as Json)[k];
          const text = Array.isArray(t) && typeof t[0] === "string" ? t[0] : "";
          return [k, text.includes("‥") ? text.split("‥").map((p: string) => p.trim()) : null];
        }),
      ),
    ),
  });
}

const r2 = (v: number) => Math.round(v * 100) / 100;
const roundShape = (s: Shape): Shape => {
  const P = (p: [number, number]): [number, number] => [r2(p[0]), r2(p[1])];
  switch (s.t) {
    case "seg":
      return { ...s, a: P(s.a), b: P(s.b) };
    case "path":
      return { ...s, pts: s.pts.map(P) };
    case "circle":
      return { ...s, c: P(s.c), r: r2(s.r) };
    case "dot":
    case "label":
      return { ...s, p: P(s.p) };
  }
};

/**
 * A figure box as a SPEC-011 `geometry` region. Besides the constructions it keeps what readers
 * that don't run them need: each measure's value for the calculator, the drawing (in px of the
 * box, y down) and a spoken description.
 */
function geometryRegion(text: string, width: number, orig: Json | undefined): Json {
  const f = parseFigure(text);
  const ev = evaluate(f);
  return {
    ...orig,
    size: { w: toLu(width), h: toLu(f.height) },
    view: f.view,
    units: f.units,
    objects: f.objects,
    markup: f.markup,
    ...(f.constraints.length ? { constraints: f.constraints } : {}),
    measures: f.measures.map((m) => ({ ...m, value: measureText(f, ev, m) })),
    drawing: { w: width, h: f.height, shapes: draw(f, ev, width).map(roundShape) },
    description: describe(f),
  };
}

/** A proof box as a SPEC-011 `proof` region; each step also carries its reason in words. */
function proofRegion(text: string, orig: Json | undefined): Json {
  const p = parseProof(text);
  return {
    ...orig,
    diagram: p.diagram,
    given: p.given,
    prove: { text: p.prove },
    steps: p.steps.map((s) => ({ ...s, reasonText: reasonText(p, s.reason) })),
    layout: p.layout,
    paragraph: p.layout === "paragraph" ? paragraphOf(p) : null,
    policy: { ...((orig?.policy as Json | undefined) ?? {}), validation: p.validation },
  };
}

const omit = (obj: Json | undefined, keys: string[]): Json =>
  Object.fromEntries(Object.entries(obj ?? {}).filter(([k]) => !keys.includes(k)));

export async function saveLemma(state: PageState, carry: Carry, appVersion: string): Promise<Uint8Array> {
  const enc = new TextEncoder();
  const json = (v: unknown) => enc.encode(JSON.stringify(v, null, 2));
  const manifest = {
    ...carry.manifestExtra,
    format: "lemma",
    formatVersion: FORMAT_VERSION,
    parserVersion: 1,
    app: { name: "MathForge Playground", version: appVersion },
    notebook: {
      ...carry.notebookExtra,
      id: carry.notebookId,
      title: state.title,
      settings: {
        ...carry.settingsExtra,
        unitSystem: state.units,
        mode: state.mode,
        ...(state.secondary && state.secondary !== "auto" ? { secondaryUnitSystem: state.secondary } : {}),
        ...(state.exam ? { examMode: true } : {}),
        ...(state.autoPlot === false ? { autoPlot: false } : {}),
        ...(state.examLock ? { examLock: state.examLock } : {}),
        ...(state.teacher ? { teacher: state.teacher } : {}),
        ...(state.submissions?.length ? { submissions: state.submissions } : {}),
        rowTolerance: ROW_TOLERANCE_LU,
      },
    },
    pages: carry.pageRefs,
    requires: [],
  };
  const inkName = `ink/${carry.pageId}.strokes`;
  const page = {
    ...carry.pageExtra,
    id: carry.pageId,
    kind: "canvas",
    size: "infinite",
    template: state.page === "blank" ? { type: "blank" } : state.page === "lines" ? { type: "lined", spacing: 900 } : { type: "grid", spacing: 529, major: 5 },
    scope: "continue",
    ...(state.ink?.length ? { ink: inkName } : {}),
    regions: [
      ...state.boxes.map((b, z) => {
        const anchor = { x: toLu(b.x), y: toLu(b.y), z };
        if (b.kind === "plot") {
          const orig = carry.plotRegions.get(b.id);
          const props = { ...((orig?.props as Json | undefined) ?? {}), width: toLu(b.w) };
          return { ...plotRegion(b.text, orig), id: b.id, kind: "plot", anchor, props };
        }
        if (b.kind === "geometry" || b.kind === "proof") {
          const orig = carry.plotRegions.get(b.id);
          const props = { ...((orig?.props as Json | undefined) ?? {}), width: toLu(b.w), ...(b.locked ? { locked: true } : {}) };
          if (!b.locked) delete props.locked;
          const body = b.kind === "geometry" ? geometryRegion(b.text, b.w, orig) : proofRegion(b.text, orig);
          return { ...body, id: b.id, kind: b.kind, anchor, props, ...(b.origin ? { origin: b.origin } : {}) };
        }
        return {
          id: b.id,
          kind: b.kind === "math" ? "sheet" : "text",
          anchor,
          props: { width: toLu(b.w), ...(b.answer ? { answer: b.answer } : {}), ...(b.locked ? { locked: true } : {}), ...(b.framed ? { framed: true } : {}) },
          ...(b.kind === "math" ? { text: b.text } : { markdown: b.text }),
          ...(b.origin ? { origin: b.origin } : {}),
        };
      }),
      ...carry.otherRegions,
    ],
  };
  return zip([
    { name: "mimetype", data: enc.encode(MIME_TYPE), store: true },
    { name: "manifest.json", data: json(manifest) },
    { name: `pages/${carry.pageId}.json`, data: json(page) },
    ...(state.ink?.length ? [{ name: inkName, data: encodeStrokes(state.ink, LU_PER_PX) }] : []),
    ...[...carry.otherParts].filter(([name]) => name !== inkName).map(([name, data]) => ({ name, data })),
  ]);
}

interface RawRegion {
  id?: string;
  kind?: string;
  anchor?: { x?: number; y?: number; z?: number; flow?: string };
  props?: { width?: number; answer?: unknown; locked?: unknown; framed?: unknown };
  text?: string;
  markdown?: string;
  origin?: { type?: unknown; client?: unknown; accepted?: unknown; previous?: unknown };
}

/** A region's provenance, if it says where it came from. */
function originOf(r: RawRegion): PageBox["origin"] {
  const o = r.origin;
  if (!o || typeof o.type !== "string") return undefined;
  return {
    type: o.type,
    ...(typeof o.client === "string" ? { client: o.client } : {}),
    ...(typeof o.accepted === "boolean" ? { accepted: o.accepted } : {}),
    ...(typeof o.previous === "string" ? { previous: o.previous } : {}),
  };
}

export async function openLemma(bytes: Uint8Array, fallbackTitle: string): Promise<{ state: PageState; carry: Carry; skipped: number }> {
  const files = await unzip(bytes);
  const dec = new TextDecoder();
  const text = (name: string) => {
    const f = files.get(name);
    if (!f) throw new Error(`missing ${name}`);
    return dec.decode(f);
  };
  if (text("mimetype").trim() !== MIME_TYPE) throw new Error("this is not a .lemma file");
  const manifest = JSON.parse(text("manifest.json"));
  const pageRef = [...(manifest.pages ?? [])].sort((a, b) => String(a.order).localeCompare(String(b.order)))[0];
  if (!pageRef) throw new Error("the file has no pages");
  const pageName = `pages/${pageRef.id}.json`;
  const page = JSON.parse(text(pageName));
  const boxes: PageBox[] = [];
  const otherRegions: unknown[] = [];
  const plotRegions = new Map<string, Json>();
  for (const r of (page.regions ?? []) as RawRegion[]) {
    const canvas = r.anchor && typeof r.anchor.x === "number" && typeof r.anchor.y === "number";
    if (canvas && r.id && (r.kind === "sheet" || r.kind === "text")) {
      boxes.push({
        id: r.id,
        kind: r.kind === "sheet" ? "math" : "text",
        x: toPx(r.anchor!.x!),
        y: toPx(r.anchor!.y!),
        w: toPx(r.props?.width ?? toLu(r.kind === "sheet" ? 480 : 320)),
        text: (r.kind === "sheet" ? r.text : r.markdown) ?? "",
        ...(originOf(r) ? { origin: originOf(r) } : {}),
        ...(answerOf(r.props?.answer) ? { answer: answerOf(r.props?.answer) } : {}),
        ...(r.props?.locked === true ? { locked: true } : {}),
        ...(r.props?.framed === true ? { framed: true } : {}),
      });
    } else if (canvas && r.id && r.kind === "plot") {
      plotRegions.set(r.id, r as Json);
      boxes.push({
        id: r.id,
        kind: "plot",
        x: toPx(r.anchor!.x!),
        y: toPx(r.anchor!.y!),
        w: toPx(r.props?.width ?? toLu(560)),
        text: plotSpecOf(r as Json),
      });
    } else if (canvas && r.id && (r.kind === "geometry" || r.kind === "proof")) {
      const raw = r as Json;
      plotRegions.set(r.id, raw);
      const size = (raw.size ?? {}) as Json;
      boxes.push({
        id: r.id,
        kind: r.kind,
        x: toPx(r.anchor!.x!),
        y: toPx(r.anchor!.y!),
        w: toPx(r.props?.width ?? (typeof size.w === "number" ? size.w : toLu(560))),
        text:
          r.kind === "geometry"
            ? figureText(figureOf({ ...raw, height: typeof size.h === "number" ? Math.round(size.h / LU_PER_PX) : undefined }))
            : proofText(proofOf(raw)),
        ...(originOf(r) ? { origin: originOf(r) } : {}),
        ...(r.props?.locked === true ? { locked: true } : {}),
      });
    } else {
      otherRegions.push(r); // kept untouched and written back on save
    }
  }
  const notebook = (manifest.notebook ?? {}) as Json;
  const settings = (notebook.settings ?? {}) as Json;
  const t = page.template?.type;
  // The page's handwriting; a stream this reader can't read is kept as it is (and the page's
  // `ink` with it), so saving doesn't lose it.
  const inkPart = typeof page.ink === "string" ? page.ink : null;
  let ink: InkStroke[] = [];
  let inkRead = false;
  if (inkPart && files.has(inkPart)) {
    try {
      ink = decodeStrokes(files.get(inkPart)!, LU_PER_PX);
      inkRead = true;
    } catch {
      /* kept below as another part */
    }
  }
  const otherParts = new Map([...files].filter(([n]) => n !== "mimetype" && n !== "manifest.json" && n !== pageName && !(inkRead && n === inkPart)));
  return {
    state: {
      title: (typeof notebook.title === "string" && notebook.title) || fallbackTitle,
      boxes,
      units: typeof settings.unitSystem === "string" ? settings.unitSystem : "SI",
      mode: typeof settings.mode === "string" ? settings.mode : "student",
      secondary: typeof settings.secondaryUnitSystem === "string" ? settings.secondaryUnitSystem : "auto",
      exam: settings.examMode === true || settings.examMode === "true",
      autoPlot: !(settings.autoPlot === false || settings.autoPlot === "false"),
      ...(lockOf(settings.examLock) ? { examLock: lockOf(settings.examLock) } : {}),
      ...(teacherOf(settings.teacher) ? { teacher: teacherOf(settings.teacher) } : {}),
      ...(submissionsOf(settings.submissions) ? { submissions: submissionsOf(settings.submissions) } : {}),
      page: t === "blank" ? "blank" : t === "lined" ? "lines" : "grid",
      ...(ink.length ? { ink } : {}),
    },
    carry: {
      notebookId: typeof notebook.id === "string" ? notebook.id : ulid(),
      pageId: pageRef.id,
      pageRefs: manifest.pages,
      manifestExtra: omit(manifest, ["format", "formatVersion", "parserVersion", "app", "notebook", "pages", "requires"]),
      notebookExtra: omit(notebook, ["id", "title", "settings"]),
      settingsExtra: omit(settings, ["unitSystem", "mode", "secondaryUnitSystem", "examMode", "autoPlot", "examLock", "teacher", "submissions", "rowTolerance"]),
      pageExtra: omit(page, ["id", "kind", "size", "template", "scope", "regions", ...(inkRead ? ["ink"] : [])]),
      otherRegions,
      plotRegions,
      otherParts,
    },
    skipped: otherRegions.length + Math.max(0, (manifest.pages?.length ?? 1) - 1),
  };
}
