// Smoke test for the built desktop app (Windows): starts target/release/MathForge.exe with
// WebView2's DevTools port open, a fresh profile and the update check off, and checks that the
// page loads under the app's CSP, the engine computes, and the File System Access API is there.
//
//   node scripts/smoke.mjs [path-to-MathForge.exe]
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const exe = process.argv[2] ?? fileURLToPath(new URL("../target/release/MathForge.exe", import.meta.url));
if (!existsSync(exe)) throw new Error(`${exe} not found; run "npm run build" first`);
const port = 9800 + Math.floor(Math.random() * 100);
const profile = mkdtempSync(join(tmpdir(), "mathforge-desktop-"));
const proc = spawn(exe, [], {
  env: {
    ...process.env,
    MATHFORGE_NO_UPDATE: "1",
    WEBVIEW2_USER_DATA_FOLDER: profile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
  },
  stdio: "ignore",
});
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const failures = [];
const check = (ok, what) => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) failures.push(what);
};

try {
  let target;
  for (let i = 0; i < 300 && !target; i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((t) => t.type === "page");
    } catch {
      /* still starting */
    }
  }
  if (!target) throw new Error("the app's WebView did not answer on the DevTools port");
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => ((ws.onopen = resolve), (ws.onerror = reject)));
  let id = 0;
  const pending = new Map();
  const problems = [];
  ws.onmessage = (event) => {
    const msg = JSON.parse(event.data);
    if (msg.id && pending.has(msg.id)) {
      pending.get(msg.id)(msg.result);
      pending.delete(msg.id);
    } else if (msg.method === "Runtime.exceptionThrown") {
      problems.push(msg.params.exceptionDetails?.exception?.description ?? "exception");
    } else if (msg.method === "Runtime.consoleAPICalled" && msg.params.type === "error") {
      problems.push(msg.params.args.map((a) => a.value ?? a.description).join(" "));
    } else if (msg.method === "Log.entryAdded" && msg.params.entry.level === "error") {
      problems.push(msg.params.entry.text); // CSP violations arrive here
    }
  };
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      pending.set(++id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });
  const run = async (fn) => {
    const r = await send("Runtime.evaluate", { expression: `(${fn})()`, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? "evaluate failed");
    return r.result.value;
  };
  await send("Runtime.enable");
  await send("Log.enable");
  // The page may have loaded before we attached: load it again so every message is seen.
  await send("Page.enable");
  await send("Page.reload", { ignoreCache: true });

  let values = [];
  for (let i = 0; i < 100 && values.length === 0; i++) {
    await sleep(150);
    values = await run(`() => [...document.querySelectorAll('.res .value')].map(e => e.textContent)`);
  }
  console.log("results:", values);
  check(values.includes("= 50 MPa"), "the engine computes (= 50 MPa)");
  const env = await run(`() => ({ href: location.href, title: document.title,
    fsa: typeof window.showSaveFilePicker === "function" && typeof window.showOpenFilePicker === "function" })`);
  console.log("page:", env);
  check(env.fsa, "File System Access API is available (Save / Open)");
  check(/^(https?:\/\/tauri\.localhost|tauri:)/.test(env.href), "the page is served by the app, not the network");
  if (process.env.SCREENSHOT) {
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(process.env.SCREENSHOT, Buffer.from(shot.data, "base64"));
  }
  check(problems.length === 0, `no errors or CSP violations${problems.length ? `: ${problems.join(" | ")}` : ""}`);
  ws.close();
} finally {
  proc.kill();
  await sleep(500);
  try {
    rmSync(profile, { recursive: true, force: true });
  } catch {
    /* WebView2 may still hold a file for a moment */
  }
}
if (failures.length) {
  console.error(`${failures.length} check(s) failed`);
  process.exit(1);
}
console.log("desktop smoke test passed");
