// Smoke test for the single-file playground: opens "Lemma Playground.html" from file:// in a
// headless Chromium-based browser (Edge or Chrome) over the DevTools protocol, waits for the
// engine to evaluate the default sheet, and checks the results.
//
//   node scripts/smoke-test.mjs [path-to-browser]
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const html = fileURLToPath(new URL("../../Lemma Playground.html", import.meta.url));
const candidates = [
  process.argv[2],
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
if (!existsSync(html)) throw new Error(`${html} not found; run "npm run playground" first`);

const port = 9300 + Math.floor(Math.random() * 500);
const profile = mkdtempSync(join(tmpdir(), "lemma-smoke-"));
const proc = spawn(browser, [
  "--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check",
  `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
  pathToFileURL(html).href,
], { stdio: "ignore" });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = false;
try {
  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((t) => t.type === "page" && t.url.startsWith("file:"));
    } catch {
      /* browser still starting */
    }
  }
  if (!target) throw new Error("browser did not open the page");

  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = reject;
  });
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
    }
  };
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      pending.set(++id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });
  await send("Runtime.enable");

  const probe = `JSON.stringify({
    values: [...document.querySelectorAll('.res .value')].map(e => e.textContent),
    banner: document.querySelector('.banner')?.textContent ?? null,
  })`;
  let state;
  for (let i = 0; i < 100; i++) {
    const r = await send("Runtime.evaluate", { expression: probe, returnByValue: true });
    state = JSON.parse(r.result.value);
    if (state.values.length > 0 || state.banner?.startsWith("Engine failed")) break;
    await sleep(150);
  }

  // The colored copy must sit exactly over the text being edited: measure every line in the
  // textarea's own font and compare with the drawn width.
  const alignment = await send("Runtime.evaluate", {
    returnByValue: true,
    expression: `(() => {
      const ta = document.querySelector('.editor textarea');
      const cs = getComputedStyle(ta);
      const ctx = document.createElement('canvas').getContext('2d');
      ctx.font = cs.font;
      const lines = ta.value.split('\\n');
      const srcs = [...document.querySelectorAll('.overlay .src')];
      let worst = 0;
      lines.forEach((l, i) => {
        const drawn = srcs[i]?.getBoundingClientRect().width ?? 0;
        worst = Math.max(worst, Math.abs(drawn - ctx.measureText(l).width));
      });
      return { lines: lines.length, drawnLines: srcs.length, worst };
    })()`,
  });
  const align = alignment.result.value;

  // Unit menu: open ▾ on the "σ = F / A" line, pick kPa, and check the line and its result.
  const menu = await send("Runtime.evaluate", {
    returnByValue: true,
    awaitPromise: true,
    expression: `(async () => {
      const wait = () => new Promise(r => setTimeout(r, 150));
      const ta = document.querySelector('.editor textarea');
      const i = ta.value.split('\\n').findIndex(l => l.trim() === 'σ = F / A');
      const line = document.querySelectorAll('.overlay .line')[i];
      line.querySelector('.unit-menu').click();
      await wait();
      const kpa = [...line.querySelectorAll('.menu-item')].find(b => b.textContent === 'kPa');
      kpa.click();
      await wait();
      return {
        text: ta.value.split('\\n')[i],
        value: document.querySelectorAll('.overlay .line')[i].querySelector('.value')?.textContent,
      };
    })()`,
  });
  const picked = menu.result.value;
  ws.close();

  console.log("results:", state.values);
  console.log("alignment:", align);
  console.log("unit menu:", picked);
  if (state.banner) console.log("banner:", state.banner);
  for (const p of problems) console.log("console error:", p);
  // The default sheet is the "Stress in a bar" example (the profile is fresh).
  const expected = ["= 12.5 kN", "= 250 mm²", "= 50 MPa", "≈ 7252 psi", "= 3000 kPa", "= true"];
  for (const e of expected) {
    if (!state.values.includes(e)) {
      console.error(`missing expected result ${e}`);
      failed = true;
    }
  }
  if (align.lines !== align.drawnLines || align.worst > 0.5) {
    console.error("overlay is not aligned with the text being edited");
    failed = true;
  }
  if (picked?.text !== "σ = F / A == kPa" || picked?.value !== "= 50000 kPa") {
    console.error("unit menu did not rewrite the line as expected");
    failed = true;
  }
  if (problems.length) failed = true;
} finally {
  proc.kill();
  await sleep(300);
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
}
if (failed) {
  console.error("smoke test FAILED");
  process.exit(1);
}
console.log("smoke test passed");
