// A small DevTools-protocol driver shared by the browser tests: starts a headless Chromium-based
// browser (Edge or Chrome) on a page and gives `send`, `run` (evaluate a function in the page),
// key presses, and the page's errors.
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function findBrowser(explicit) {
  const candidates = [
    explicit,
    process.env.BROWSER,
    "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
  ].filter(Boolean);
  const browser = candidates.find((p) => existsSync(p));
  if (!browser) throw new Error("no Chromium-based browser found; pass its path as an argument");
  return browser;
}

/** Opens `url` in a fresh headless browser; resolves to a session. Call `close()` at the end. */
export async function open(browser, url, { width = 1500, height = 1000 } = {}) {
  const port = 9300 + Math.floor(Math.random() * 500);
  const profile = mkdtempSync(join(tmpdir(), "lemma-cdp-"));
  const proc = spawn(browser, [
    "--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check",
    `--window-size=${width},${height}`,
    ...(process.platform === "linux" && process.env.CI ? ["--no-sandbox"] : []),
    `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
    url,
  ], { stdio: "ignore" });
  let target;
  for (let i = 0; i < 300 && !target; i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((t) => t.type === "page" && t.url.startsWith(url.slice(0, 5)));
      if (!target && i === 50) await fetch(`http://127.0.0.1:${port}/json/new?${url}`, { method: "PUT" });
    } catch {
      /* still starting */
    }
  }
  if (!target) {
    proc.kill();
    throw new Error("browser did not open the page");
  }
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => ((ws.onopen = resolve), (ws.onerror = reject)));
  let id = 0;
  const pending = new Map();
  const problems = [];
  ws.onmessage = (event) => {
    const msg = JSON.parse(event.data);
    if (msg.id && pending.has(msg.id)) {
      pending.get(msg.id)(msg.result ?? { error: msg.error });
      pending.delete(msg.id);
    } else if (msg.method === "Page.javascriptDialogOpening") {
      ws.send(JSON.stringify({ id: ++id, method: "Page.handleJavaScriptDialog", params: { accept: true } }));
    } else if (msg.method === "Runtime.exceptionThrown") {
      problems.push(msg.params.exceptionDetails?.exception?.description ?? "exception");
    }
  };
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      pending.set(++id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });
  const run = async (fn, ...args) => {
    const r = await send("Runtime.evaluate", {
      expression: `(${fn})(...${JSON.stringify(args)})`,
      returnByValue: true,
      awaitPromise: true,
    });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? "evaluate failed");
    return r.result.value;
  };
  const KEYS = {
    Tab: 9, Enter: 13, Escape: 27, " ": 32, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40,
    Home: 36, End: 35, Delete: 46, F2: 113,
  };
  /** Presses a key as the keyboard would (focus moves on Tab, buttons click on Enter). */
  const press = async (key, modifiers = 0) => {
    const code = KEYS[key] ?? key.toUpperCase().charCodeAt(0);
    const text = key === "Enter" ? "\r" : key.length === 1 ? key : undefined;
    const base = { key, code: key.length === 1 ? `Key${key.toUpperCase()}` : key, windowsVirtualKeyCode: code, modifiers };
    await send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", ...base, ...(text ? { text } : {}) });
    await send("Input.dispatchKeyEvent", { type: "keyUp", ...base });
    await sleep(60);
  };
  await send("Runtime.enable");
  await send("Page.enable");
  const close = async () => {
    ws.close();
    proc.kill();
    await sleep(300);
    try {
      rmSync(profile, { recursive: true, force: true });
    } catch {
      /* the browser may still hold a file */
    }
  };
  return { send, run, press, problems, close };
}
