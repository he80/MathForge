// Attached mode (BLUEPRINT §1.6): `lemma mcp --attach` serves an AI client on stdio and the page
// open here over a WebSocket on 127.0.0.1. For each tool call the server asks for the page
// (`get`: the .lemma file) and, after a change, sends the changed file back (`set`). The change
// is applied as the difference between the page the client read and the page it sent, on top of
// the page as it is now, so typing done in between is kept. It is one undoable step, and each
// region the client wrote is an AI draft for the review queue.

/** What a review needs of a box. */
export interface DraftLike {
  id: string;
  text: string;
  origin?: { type: string; client?: string; accepted?: boolean; previous?: string };
}

/** Whether a box is an AI draft that has not been reviewed. */
export const isDraft = (b: DraftLike) => b.origin?.type === "ai" && b.origin.accepted === false;

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** `current` with what changed from `before` to `after`: boxes the client removed are removed,
 *  boxes it changed take its version, and boxes it added are added (after the box before them
 *  in its page, if that is here). */
export function mergeAi<T extends { id: string }>(current: T[], before: T[], after: T[]): T[] {
  const was = new Map(before.map((b) => [b.id, b]));
  const now = new Map(after.map((b) => [b.id, b]));
  let out = current.filter((b) => !(was.has(b.id) && !now.has(b.id)));
  out = out.map((b) => {
    const n = now.get(b.id);
    const w = was.get(b.id);
    return n && w && !same(n, w) ? n : b;
  });
  after.forEach((b, i) => {
    if (was.has(b.id) || out.some((o) => o.id === b.id)) return;
    const prev = i > 0 ? out.findIndex((o) => o.id === after[i - 1]!.id) : -1;
    out.splice(prev < 0 ? out.length : prev + 1, 0, b);
  });
  return out;
}

/** Accepting a draft: reviewed, and nothing to put back. */
export function accepted<T extends DraftLike>(b: T): T {
  const { previous: _, ...rest } = b.origin!;
  return { ...b, origin: { ...rest, accepted: true } };
}

/** Rejecting a draft: the text before the AI's edit, or `null` (remove it) for a box it added. */
export function rejected<T extends DraftLike>(b: T): T | null {
  const previous = b.origin?.previous;
  if (typeof previous !== "string") return null;
  const { origin: _, ...rest } = b;
  return { ...(rest as T), text: previous };
}

export function toBase64(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

export function fromBase64(text: string): Uint8Array {
  const bin = atob(text);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

export type LinkStatus = "connecting" | "connected" | "closed";

/** Connects the page to `lemma mcp --attach` at `url` (ws://127.0.0.1:…/?token=…). Returns a
 *  function that closes the link. */
export function connectAi(
  url: string,
  page: { get: () => Promise<Uint8Array>; set: (bytes: Uint8Array) => Promise<void> },
  onStatus: (status: LinkStatus, why?: string) => void,
): () => void {
  let ws: WebSocket;
  try {
    const u = new URL(url.trim());
    if (u.protocol !== "ws:" || !["127.0.0.1", "localhost", "[::1]"].includes(u.hostname)) {
      throw new Error("the address must be ws://127.0.0.1:… as lemma mcp --attach prints it");
    }
    ws = new WebSocket(u);
  } catch (e) {
    onStatus("closed", e instanceof Error ? e.message : String(e));
    return () => {};
  }
  onStatus("connecting");
  let opened = false;
  let closed = false;
  const fail = (why: string) => {
    if (closed) return;
    closed = true;
    clearTimeout(timer);
    onStatus("closed", why);
  };
  // A refused or blocked connection does not always end in a close event.
  const timer = setTimeout(() => {
    if (opened) return;
    ws.close();
    fail("could not connect: is lemma mcp --attach running, and is the address right?");
  }, 5000);
  // Requests are answered in order: a `set` waits for the `get` before it.
  let queue = Promise.resolve();
  ws.onopen = () => {
    opened = true;
    clearTimeout(timer);
    onStatus("connected");
  };
  ws.onclose = () => fail(opened ? "the AI client stopped" : "could not connect: is lemma mcp --attach running, and is the address right?");
  ws.onmessage = (e) => {
    queue = queue.then(async () => {
      let id: unknown = null;
      try {
        const msg = JSON.parse(String(e.data)) as { id?: unknown; op?: string; file?: string };
        id = msg.id;
        if (msg.op === "get") {
          ws.send(JSON.stringify({ id, file: toBase64(await page.get()) }));
        } else if (msg.op === "set" && typeof msg.file === "string") {
          await page.set(fromBase64(msg.file));
          ws.send(JSON.stringify({ id, ok: true }));
        } else {
          ws.send(JSON.stringify({ id, error: `unknown request ${String(msg.op)}` }));
        }
      } catch (err) {
        ws.send(JSON.stringify({ id, error: err instanceof Error ? err.message : String(err) }));
      }
    });
  };
  return () => ws.close();
}
