// Smoke test for the single-file playground: opens "MathForge Playground.html" from file:// in a
// headless Chromium-based browser (Edge or Chrome) over the DevTools protocol and checks:
// results, overlay alignment, the unit menu, Markdown text boxes, dragging, adding boxes, and
// results flowing between boxes in reading order.
//
//   node scripts/smoke-test.mjs [path-to-browser]
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const html = fileURLToPath(new URL("../../MathForge Playground.html", import.meta.url));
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
const pageUrl = pathToFileURL(html).href;
const proc = spawn(browser, [
  "--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check",
  "--window-size=1500,1000",
  // CI runners (Linux containers) often can't start Chrome's sandbox.
  ...(process.platform === "linux" && process.env.CI ? ["--no-sandbox"] : []),
  `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
  pageUrl,
], { stdio: ["ignore", "ignore", "pipe"] });
// The browser's last words, shown if it never opens the page.
let browserLog = "";
let browserExit = null;
proc.stderr.on("data", (d) => (browserLog = (browserLog + d).slice(-4000)));
proc.on("exit", (code, signal) => (browserExit = signal ?? code));

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** The most recently built `lemma` binary (release or debug), so a stale one is never used. */
const newestLemma = () =>
  ["release", "debug"]
    .map((d) => fileURLToPath(new URL(`../../target/${d}/lemma${process.platform === "win32" ? ".exe" : ""}`, import.meta.url)))
    .filter((p) => existsSync(p))
    .sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
const failures = [];
const check = (ok, what) => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) failures.push(what);
};

try {
  let target;
  let seen = "nothing (DevTools did not answer)";
  let asked = false;
  // Newer Edge builds hand the browser to a child process and exit with 0: keep asking DevTools.
  for (let i = 0; i < 300 && !target && (browserExit === null || browserExit === 0); i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      seen = JSON.stringify(list.map((t) => `${t.type} ${t.url}`));
      target = list.find((t) => t.type === "page" && t.url.startsWith("file:"));
      // Up, but without the page (it can open a blank tab instead): open the page in a new one.
      if (!target && i >= 50 && !asked) {
        asked = true;
        await fetch(`http://127.0.0.1:${port}/json/new?${pageUrl}`, { method: "PUT" });
      }
    } catch {
      /* browser still starting */
    }
  }
  if (!target) {
    console.error(`browser: ${browser}\nexited: ${browserExit}\ntargets: ${seen}\nstderr:\n${browserLog}`);
    throw new Error("browser did not open the page");
  }

  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = reject;
  });
  let id = 0;
  const pending = new Map();
  const problems = [];
  const dialogs = [];
  ws.onmessage = (event) => {
    const msg = JSON.parse(event.data);
    if (msg.id && pending.has(msg.id)) {
      pending.get(msg.id)(msg.result);
      pending.delete(msg.id);
    } else if (msg.method === "Page.javascriptDialogOpening") {
      // "This page has changes…" confirmations: record and accept them.
      dialogs.push(msg.params.message);
      ws.send(JSON.stringify({ id: ++id, method: "Page.handleJavaScriptDialog", params: { accept: true } }));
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
  const run = async (fnSource) => {
    const r = await send("Runtime.evaluate", {
      expression: `(${fnSource})()`,
      returnByValue: true,
      awaitPromise: true,
    });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? "evaluate failed");
    return r.result.value;
  };
  await send("Runtime.enable");
  await send("Page.enable");

  // 1. Results of the default page ("Stress in a bar").
  let values = [];
  for (let i = 0; i < 100 && values.length === 0; i++) {
    values = await run(`() => [...document.querySelectorAll('.res .value')].map(e => e.textContent)`);
    if (values.length === 0) await sleep(150);
  }
  console.log("results:", values);
  if (process.env.SCREENSHOT) {
    // Optional: SCREENSHOT=path.png saves how the default page looks.
    const shot = await send("Page.captureScreenshot", { format: "png" });
    const { writeFileSync } = await import("node:fs");
    writeFileSync(process.env.SCREENSHOT, Buffer.from(shot.data, "base64"));
  }
  for (const e of ["= 50 MPa", "≈ 7252 psi", "= 3000 kPa", "= true"]) {
    check(values.includes(e), `result ${e}`);
  }
  check(!values.includes("= 12.5 kN") && !values.includes("= 250 mm²"), "Math view hides chips that repeat a typed value");

  // 2a. Math view: lines render as textbook math; the line holding the caret stays plain text.
  const math = await run(`async () => {
    const wait = () => new Promise(r => setTimeout(r, 150));
    const ed = [...document.querySelectorAll('.editor')].find(e => e.querySelector('textarea').value.includes('σ = F / A'));
    const ta = ed.querySelector('textarea');
    const lineOf = (text) => ed.querySelectorAll('.overlay .line')[ta.value.split('\\n').findIndex(l => l.trim() === text)];
    const sigma = lineOf('σ = F / A');
    const force = lineOf('F = 12.5[kN]');
    const r = sigma.getBoundingClientRect();
    return {
      frac: !!sigma.querySelector('.m-frac .m-numer .m-id'),
      unit: force.querySelector('.m-unit')?.textContent ?? null,
      italic: getComputedStyle(force.querySelector('.m-id')).fontStyle,
      clickX: r.left + 30,
      clickY: r.top + r.height / 2,
    };
  }`);
  // A real mouse click on the σ line (not a scripted focus): it should switch to plain text.
  for (const type of ["mousePressed", "mouseReleased"]) {
    await send("Input.dispatchMouseEvent", { type, x: math.clickX, y: math.clickY, button: "left", clickCount: 1 });
  }
  await sleep(200);
  const sigmaShown = `() => {
    const ed = [...document.querySelectorAll('.editor')].find(e => e.querySelector('textarea').value.includes('σ = F / A'));
    const ta = ed.querySelector('textarea');
    const line = ed.querySelectorAll('.overlay .line')[ta.value.split('\\n').findIndex(l => l.trim() === 'σ = F / A')];
    return !!line.querySelector('.pretty');
  }`;
  math.editing = !(await run(sigmaShown));
  await run(`() => document.activeElement.blur()`);
  await sleep(150);
  math.prettyAgain = await run(sigmaShown);
  console.log("math view:", math);
  check(math.frac && math.unit === "kN" && math.italic === "italic", "Math view draws fractions, upright units, italic names");
  check(math.editing && math.prettyAgain, "the line being edited shows plain text");

  // 2b. Text view: the colored copy sits exactly over the text being edited, in every box.
  await run(`async () => {
    [...document.querySelectorAll('.view-toggle button')].find(b => b.textContent === 'Text').click();
    await new Promise(r => setTimeout(r, 150));
  }`);
  const align = await run(`() => {
    let worst = 0, mismatched = 0;
    for (const ed of document.querySelectorAll('.editor')) {
      const ta = ed.querySelector('textarea');
      const ctx = document.createElement('canvas').getContext('2d');
      ctx.font = getComputedStyle(ta).font;
      const lines = ta.value.split('\\n');
      const srcs = [...ed.querySelectorAll('.overlay .src')];
      if (srcs.length !== lines.length) mismatched++;
      lines.forEach((l, i) => {
        worst = Math.max(worst, Math.abs((srcs[i]?.getBoundingClientRect().width ?? 0) - ctx.measureText(l).width));
      });
    }
    return { worst, mismatched };
  }`);
  console.log("alignment:", align);
  const textValues = await run(`() => [...document.querySelectorAll(".res .value")].map(e => e.textContent)`);
  check(textValues.includes("= 12.5 kN") && textValues.includes("= 250 mm²"), "Text view shows every result chip");
  check(align.mismatched === 0 && align.worst <= 0.5, "overlay aligned with the text");
  await run(`async () => {
    [...document.querySelectorAll(".view-toggle button")].find(b => b.textContent === "Math").click();
    await new Promise(r => setTimeout(r, 150));
  }`);

  // 2c. Templates: insert a fraction, type into its boxes with real key events, Tab between them.
  const sigmaBox = `[...document.querySelectorAll('.editor')].find(e => e.querySelector('textarea').value.includes('σ = F / A'))`;
  const typing = `() => {
    const ed = ${sigmaBox};
    const ta = ed.querySelector('textarea');
    const lines = ta.value.split('\\n');
    const line = ed.querySelectorAll('.overlay .line')[lines.length - 1];
    return {
      text: lines[lines.length - 1],
      selected: ta.value.slice(ta.selectionStart, ta.selectionEnd),
      previewFrac: !!line.querySelector('.live-preview .m-frac'),
      previewHoles: line.querySelectorAll('.live-preview .m-hole').length,
      note: line.querySelector('.note')?.textContent ?? null,
      value: line.querySelector('.value')?.textContent ?? null,
    };
  }`;
  await run(`() => {
    const ta = ${sigmaBox}.querySelector('textarea');
    ta.focus();
    ta.setSelectionRange(ta.value.length, ta.value.length);
  }`);
  await send("Input.insertText", { text: "\n" });
  await run(`async () => {
    const wait = () => new Promise(r => setTimeout(r, 150));
    [...document.querySelectorAll('.pmenu > button')].find(b => b.textContent.startsWith('Templates')).click();
    await wait();
    document.querySelector('.pmenu-pop button[aria-label="fraction"]').click();
    await wait();
  }`);
  const tmpl = { inserted: await run(typing) };
  await send("Input.insertText", { text: "F" });
  for (const type of ["keyDown", "keyUp"]) {
    await send("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
  }
  await sleep(100);
  tmpl.tabbed = await run(typing);
  if (process.env.SCREENSHOT) {
    const shot = await send("Page.captureScreenshot", { format: "png" });
    const { writeFileSync } = await import("node:fs");
    writeFileSync(process.env.SCREENSHOT.replace(/\.png$/, "-typing.png"), Buffer.from(shot.data, "base64"));
  }
  await send("Input.insertText", { text: "A" });
  // No boxes left: Tab steps out of the parentheses.
  for (const type of ["keyDown", "keyUp"]) {
    await send("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
  }
  await send("Input.insertText", { text: " ==" });
  await sleep(200);
  tmpl.done = await run(typing);
  await run(`() => document.activeElement.blur()`);
  console.log("templates:", tmpl);
  check(
    tmpl.inserted.text === "(□)/(□)" && tmpl.inserted.selected === "□" && tmpl.inserted.previewHoles === 2 && tmpl.inserted.note === null,
    "fraction template: first box selected, live preview with two boxes, no error while typing",
  );
  check(tmpl.tabbed.text === "(F)/(□)" && tmpl.tabbed.selected === "□", "Tab moves to the next box");
  check(tmpl.done.text === "(F)/(A) ==" && tmpl.done.previewFrac && tmpl.done.value === "= 50 MPa", "filled template computes");

  // 3. Unit menu rewrites the line.
  const picked = await run(`async () => {
    const wait = () => new Promise(r => setTimeout(r, 150));
    for (const ed of document.querySelectorAll('.editor')) {
      const ta = ed.querySelector('textarea');
      const i = ta.value.split('\\n').findIndex(l => l.trim() === 'σ = F / A');
      if (i < 0) continue;
      ed.querySelectorAll('.overlay .line')[i].querySelector('.unit-menu').click();
      await wait();
      [...ed.querySelectorAll('.menu-item')].find(b => b.textContent === 'kPa').click();
      await wait();
      return { text: ta.value.split('\\n')[i], value: ed.querySelectorAll('.overlay .line')[i].querySelector('.value')?.textContent };
    }
    return null;
  }`);
  console.log("unit menu:", picked);
  check(picked?.text === "σ = F / A == kPa" && picked?.value === "= 50000 kPa", "unit menu rewrites the line");

  // 4. Markdown text box renders.
  const heading = await run(`() => document.querySelector('.md h2')?.textContent ?? null`);
  check(heading === "Stress in a bar", "Markdown heading renders");

  // 5. Dragging a box by its top bar moves it (snapped to 10 px).
  const drag = await run(`async () => {
    const wait = () => new Promise(r => setTimeout(r, 100));
    const frame = document.querySelector('.frame.math');
    const bar = frame.querySelector('.frame-bar');
    const before = { x: parseFloat(frame.style.left), y: parseFloat(frame.style.top) };
    const r = bar.getBoundingClientRect();
    const opts = (x, y) => ({ bubbles: true, pointerId: 7, clientX: x, clientY: y, button: 0 });
    bar.dispatchEvent(new PointerEvent('pointerdown', opts(r.left + 30, r.top + 8)));
    bar.dispatchEvent(new PointerEvent('pointermove', opts(r.left + 130, r.top + 58)));
    bar.dispatchEvent(new PointerEvent('pointerup', opts(r.left + 130, r.top + 58)));
    await wait();
    const after = { x: parseFloat(frame.style.left), y: parseFloat(frame.style.top) };
    return { before, after };
  }`);
  console.log("drag:", drag);
  check(drag.after.x - drag.before.x === 100 && drag.after.y - drag.before.y === 50, "drag moves the box");

  // 6. "+ Text" adds a text box in edit mode.
  const added = await run(`async () => {
    const before = document.querySelectorAll('.frame').length;
    [...document.querySelectorAll('.add button')].find(b => b.textContent.includes('Text')).click();
    await new Promise(r => setTimeout(r, 150));
    return { before, after: document.querySelectorAll('.frame').length, editing: !!document.querySelector('.md-input') };
  }`);
  check(added.after === added.before + 1 && added.editing, "+ Text adds a text box");

  // 7. Results flow between boxes: the Results box uses the Inputs box to its left.
  const flow = await run(`async () => {
    const select = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.text === 'Cantilever deflection'));
    select.value = 'Cantilever deflection';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await new Promise(r => setTimeout(r, 300));
    return [...document.querySelectorAll('.res .value')].map(e => e.textContent);
  }`);
  console.log("cantilever:", flow);
  check(flow.includes("≈ 31.26 mm") && flow.includes("= 25 kN·m"), "results flow between boxes");
  check(dialogs.some((d) => d.includes("not saved")), "asks before replacing a changed page");

  // 7b. Plots: the deflection curve with units on both axes, a hover readout, a range that
  // follows L, and 📈 on a function line adding a plot under its box.
  const plotInfo = `() => [...document.querySelectorAll('.frame.plot')].map(box => ({
    labels: [...box.querySelectorAll('.plot-label')].map(e => e.textContent),
    ticks: [...box.querySelectorAll('.plot-tick')].map(e => e.textContent),
    lines: box.querySelectorAll('path.plot-line').length,
    fields: [...box.querySelectorAll('.plot-field input')].map(e => e.value),
    message: box.querySelector('.plot-message.error, .plot-message.warning')?.textContent ?? null,
    refs: [...box.querySelectorAll('.plot-ref-label')].map(e => e.textContent),
    marks: [...box.querySelectorAll('.plot-marker text')].map(e => e.textContent),
    notes: [...box.querySelectorAll('.plot-message.info')].map(e => e.textContent.trim()),
  }))`;
  const setL = (from, to) => run(`async () => {
    const ta = [...document.querySelectorAll('.editor textarea')].find(t => t.value.includes('${from}'));
    const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set;
    setter.call(ta, ta.value.replace('${from}', '${to}'));
    ta.dispatchEvent(new Event('input', { bubbles: true }));
    await new Promise(r => setTimeout(r, 250));
  }`);
  const plots = { first: (await run(plotInfo))[0] };
  const area = await run(`async () => {
    document.querySelector('.frame.plot').scrollIntoView({ block: 'center' });
    await new Promise(r => setTimeout(r, 100));
    const r = document.querySelector('.frame.plot .plot-area').getBoundingClientRect();
    return { x: r.right - 1, y: r.top + r.height / 2 };
  }`);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: area.x, y: area.y });
  await sleep(150);
  plots.readout = await run(`() => document.querySelector('.frame.plot .plot-readout text')?.textContent ?? null`);
  if (process.env.SCREENSHOT) {
    const shot = await send("Page.captureScreenshot", { format: "png" });
    const { writeFileSync } = await import("node:fs");
    writeFileSync(process.env.SCREENSHOT.replace(/\.png$/, "-plot.png"), Buffer.from(shot.data, "base64"));
  }
  await setL("L = 2.5[m]", "L = 3[m]");
  plots.longer = (await run(plotInfo))[0];
  await setL("L = 3[m]", "L = 2.5[m]");
  await run(`async () => {
    [...document.querySelectorAll('.plot-btn')][0].click();
    await new Promise(r => setTimeout(r, 250));
  }`);
  plots.after = await run(plotInfo);
  console.log("plots:", JSON.stringify(plots));
  check(
    plots.first?.lines === 1 && plots.first.message === null &&
      plots.first.labels.includes("w(x) (mm)") && plots.first.labels.includes("x (m)") && plots.first.ticks.includes("2.5"),
    "plot draws the deflection curve with units on both axes",
  );
  check(/x = 2\.5 m.*w\(x\) = 31\.26 mm/.test(plots.readout ?? ""), "hover readout shows values with units");
  check(plots.longer?.ticks.includes("3") && !plots.longer.ticks.includes("3.5"), "plot range follows L");
  check(
    plots.first?.refs.includes("limit L/250 = 10 mm") && plots.first.marks.includes("δ = 31.26 mm"),
    "limit line and marker show their values with units",
  );
  check(plots.longer?.refs.includes("limit L/250 = 12 mm"), "limit line follows L");
  check(
    /w\(x\) reaches limit L\/250 \(10 mm\) at x = 1\.266 m/.test(plots.first?.notes.join(" ") ?? ""),
    "plot reports where the curve reaches the limit",
  );
  check(
    plots.after.length === 2 && plots.after.every((p) => p.lines === 1) &&
      JSON.stringify(plots.after.map((p) => p.fields.slice(0, 4))).includes('["w(x)","x","0","L"]'),
    "📈 on a function line adds a plot of it",
  );

  // 8. Save → .lemma bytes → open again: same boxes and the same results.
  await run(`async () => {
    [...document.querySelectorAll(".view-toggle button")].find(b => b.textContent === "Text").click();
    await new Promise(r => setTimeout(r, 150));
  }`);
  const saved = await run(`async () => {
    const before = [...document.querySelectorAll('.res .value')].map(e => e.textContent);
    const labels = () => [...document.querySelectorAll('.plot-ref-label, .plot-marker text')].map(e => e.textContent).sort().join('|');
    const plotLabels = labels();
    const boxes = document.querySelectorAll('.frame').length;
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'roundtrip.lemma');
    await new Promise(r => setTimeout(r, 300));
    const after = [...document.querySelectorAll('.res .value')].map(e => e.textContent);
    return { b64, before, after, boxes, boxesAfter: document.querySelectorAll('.frame').length, plotLabels, plotLabelsAfter: labels() };
  }`);
  const bytes = Buffer.from(saved.b64, "base64");
  check(bytes.subarray(0, 2).toString() === "PK" && bytes.subarray(30, 38).toString() === "mimetype", ".lemma container: ZIP with mimetype first");
  check(JSON.stringify(saved.before) === JSON.stringify(saved.after) && saved.boxes === saved.boxesAfter, "save → open round trip keeps boxes and results");
  check(saved.plotLabels.includes("limit L/250") && saved.plotLabels === saved.plotLabelsAfter, "save → open keeps limit lines and markers");

  // 9. The CLI reads the browser's file and gets the same results (if a lemma binary is built).
  const { writeFileSync } = await import("node:fs");
  const fileOut = process.env.FIXTURE ?? join(profile, "roundtrip.lemma");
  writeFileSync(fileOut, bytes);
  const exe = newestLemma();
  if (exe) {
    const { execFileSync } = await import("node:child_process");
    const report = JSON.parse(execFileSync(exe, ["eval", "--json", fileOut], { encoding: "utf8" }));
    const cli = report.calculations.flatMap((c) => c.lines).map((l) => l.display).filter((d) => d !== null)
      .map((d) => (d.startsWith("≈") ? d : `= ${d}`));
    console.log("cli:", cli);
    check(JSON.stringify(cli) === JSON.stringify(saved.before), "CLI `lemma eval` matches the browser on the saved file");
    const html = execFileSync(exe, ["export", fileOut, "--to", "html", "-o", "-"], { encoding: "utf8" });
    const tex = execFileSync(exe, ["export", fileOut, "--to", "tex", "-o", "-"], { encoding: "utf8" });
    check(
      html.includes("<mfrac>") && html.includes("≈ 31.26 mm") && tex.includes("\\approx 31.26\\,\\mathrm{mm}") &&
        html.includes('<svg class="plot"') && tex.includes("\\addplot"),
      "CLI `lemma export` writes HTML and LaTeX (with the plots) from the browser's file",
    );
  } else {
    console.log("skip: no built lemma binary for the CLI cross-check");
  }

  // 10. Print / Save as PDF: the print stylesheet shows only the document view.
  await send("Emulation.setEmulatedMedia", { media: "print" });
  const printed = await run(`() => {
    const view = document.querySelector('.print-view');
    const shown = (el) => !!el && getComputedStyle(el).display !== 'none';
    return {
      view: shown(view),
      toolbar: shown(document.querySelector('.app > header')),
      title: view.querySelector('h1')?.textContent ?? null,
      math: view.querySelectorAll('.p-math .m-math').length,
      results: [...view.querySelectorAll('.p-result')].map(e => e.textContent),
    };
  }`);
  const pdf = Buffer.from((await send("Page.printToPDF", { printBackground: false })).data, "base64");
  await send("Emulation.setEmulatedMedia", { media: "" });
  if (process.env.SCREENSHOT) writeFileSync(process.env.SCREENSHOT.replace(/\.png$/, ".pdf"), pdf);
  console.log("print:", printed, `${pdf.length} bytes of PDF`);
  check(printed.view && !printed.toolbar && printed.math > 3, "print layout: document only, lines as math");
  check(printed.results.includes("≈ 31.26 mm") && printed.results.includes("= 25 kN·m"), "print layout shows results");
  check(pdf.subarray(0, 5).toString() === "%PDF-" && pdf.length > 5000, "Save as PDF produces a PDF");

  // 11. Log axes: the RC filter example is a log–log Bode plot; the scale menu switches back to
  // linear, and the scale survives save → open.
  const logPlot = await run(`async () => {
    const select = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.text === 'RC filter (log axes)'));
    select.value = 'RC filter (log axes)';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await new Promise(r => setTimeout(r, 400));
    const info = () => (${plotInfo})()[0];
    const scale = () => document.querySelector('.frame.plot .plot-field select');
    const first = { ...info(), minor: document.querySelectorAll('.frame.plot .plot-grid.minor').length, scale: scale().value };
    const set = async (v) => {
      const s = scale();
      Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(s, v);
      s.dispatchEvent(new Event('change', { bubbles: true }));
      await new Promise(r => setTimeout(r, 300));
    };
    await set('linear');
    const linear = info();
    await set('loglog');
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'bode.lemma');
    await new Promise(r => setTimeout(r, 400));
    return { first, linear, reopened: { ...info(), scale: scale().value } };
  }`);
  console.log("log axes:", JSON.stringify(logPlot));
  if (process.env.SCREENSHOT) {
    const r = await run(`async () => {
      document.querySelector('.frame.plot').scrollIntoView({ block: 'center' });
      await new Promise(r => setTimeout(r, 100));
      const r = document.querySelector('.frame.plot .plot-area').getBoundingClientRect();
      return { x: r.left + r.width * 0.6, y: r.top + r.height / 2 };
    }`);
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: r.x, y: r.y });
    await sleep(150);
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(process.env.SCREENSHOT.replace(/\.png$/, "-log.png"), Buffer.from(shot.data, "base64"));
  }
  check(
    logPlot.first.scale === "loglog" && logPlot.first.lines === 1 && logPlot.first.message === null &&
      logPlot.first.labels.includes("f (kHz)") && ["0.01", "0.1", "1", "10", "100"].every((t) => logPlot.first.ticks.includes(t)) &&
      logPlot.first.minor > 10,
    "log–log plot: decade ticks in kHz and a minor grid",
  );
  check(
    logPlot.first.refs.includes("−3 dB = 0.7071") && logPlot.first.refs.includes("f_c = 1.592 kHz"),
    "limit lines on log axes (−3 dB, corner frequency)",
  );
  check(logPlot.linear.ticks.includes("20") && !logPlot.linear.ticks.includes("0.01"), "scale menu switches to linear axes");
  check(logPlot.reopened.scale === "loglog" && logPlot.reopened.ticks.includes("0.01"), "save → open keeps log axes");

  // 12. Pan and zoom (real mouse input): drag moves the view, Ctrl+wheel and + zoom, the view is
  // saved, double-click goes back to the whole range.
  await run(`async () => {
    const select = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.text === 'Cantilever deflection'));
    select.value = 'Cantilever deflection';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await new Promise(r => setTimeout(r, 400));
    document.querySelector('.frame.plot').scrollIntoView({ block: 'center' });
    await new Promise(r => setTimeout(r, 100));
  }`);
  const axes = async () =>
    run(`() => {
      const box = document.querySelector('.frame.plot');
      const r = box.querySelector('.plot-area').getBoundingClientRect();
      return {
        x: [...box.querySelectorAll('.plot-tick[text-anchor="middle"]')].map(e => e.textContent),
        y: [...box.querySelectorAll('.plot-tick[text-anchor="end"]')].map(e => e.textContent),
        fit: !!box.querySelector('.plot-fit'),
        cx: r.left + r.width / 2, cy: r.top + r.height / 2,
      };
    }`);
  const mouse = (type, x, y, extra = {}) => send("Input.dispatchMouseEvent", { type, x, y, button: "left", ...extra });
  const pan = { before: await axes() };
  const { cx, cy } = pan.before;
  await mouse("mousePressed", cx, cy, { clickCount: 1 });
  for (let i = 1; i <= 5; i++) await mouse("mouseMoved", cx - 40 * i, cy, { buttons: 1 });
  await sleep(100);
  pan.during = await axes();
  await mouse("mouseReleased", cx - 200, cy, { clickCount: 1 });
  await sleep(300);
  pan.dragged = await axes();
  await send("Input.dispatchMouseEvent", { type: "mouseWheel", x: cx, y: cy, deltaX: 0, deltaY: -300, modifiers: 2 });
  await sleep(600);
  pan.wheeled = await axes();
  await run(`async () => {
    document.querySelector('.frame.plot .plot-zoom button').click();
    await new Promise(r => setTimeout(r, 300));
  }`);
  pan.plus = await axes();
  if (process.env.SCREENSHOT) {
    await mouse("mouseMoved", cx, cy);
    await sleep(150);
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(process.env.SCREENSHOT.replace(/[.]png$/, "-zoom.png"), Buffer.from(shot.data, "base64"));
  }
  pan.reopened = await run(`async () => {
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'zoomed.lemma');
    await new Promise(r => setTimeout(r, 400));
    document.querySelector('.frame.plot').scrollIntoView({ block: 'center' });
    await new Promise(r => setTimeout(r, 100));
  }`).then(axes);
  const again = pan.reopened;
  await mouse("mousePressed", again.cx, again.cy, { clickCount: 1 });
  await mouse("mouseReleased", again.cx, again.cy, { clickCount: 1 });
  await mouse("mousePressed", again.cx, again.cy, { clickCount: 2 });
  await mouse("mouseReleased", again.cx, again.cy, { clickCount: 2 });
  await sleep(300);
  pan.reset = await axes();
  console.log("pan/zoom:", JSON.stringify(pan));
  const last = (t) => parseFloat(t.at(-1).replace("−", "-"));
  check(
    !pan.before.fit && pan.during.x.join() !== pan.before.x.join() && pan.dragged.fit && last(pan.dragged.x) > last(pan.before.x),
    "dragging the plot pans the view (previewed while dragging, saved at the end)",
  );
  check(pan.wheeled.x.length > 0 && pan.wheeled.x.join() !== pan.dragged.x.join(), "Ctrl+wheel zooms");
  check(pan.plus.x.join() !== pan.wheeled.x.join(), "+ zooms in");
  check(pan.reopened.fit && pan.reopened.x.join() === pan.plus.x.join(), "save → open keeps the zoomed view");
  check(!pan.reset.fit && pan.reset.x.join() === pan.before.x.join() && pan.reset.y.join() === pan.before.y.join(), "double-click shows the whole range again");

  // 13. A second kind of value gets the right axis: deflection (mm) and moment (N·m) on one plot.
  const twoAxes = await run(`async () => {
    const box = () => document.querySelector('.frame.plot');
    const type = async (input, text) => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, text);
      input.dispatchEvent(new Event('input', { bubbles: true }));
      await new Promise(r => setTimeout(r, 300));
    };
    const info = () => ({
      labels: [...box().querySelectorAll('.plot-label')].map(e => e.textContent),
      right: [...box().querySelectorAll('.plot-tick.right')].map(e => e.textContent),
      legend: [...box().querySelectorAll('.plot-legend')].map(e => e.textContent),
      lines: box().querySelectorAll('path.plot-line').length,
      message: box().querySelector('.plot-message.error')?.textContent ?? null,
      fields: [...box().querySelectorAll('.plot-field')].map(f => f.querySelector('span').textContent),
    });
    await type(box().querySelector('.plot-field input'), 'w(x); P·(L − x)');
    const auto = info();
    const rightField = [...box().querySelectorAll('.plot-field')].find(f => f.querySelector('span').textContent === 'right');
    await type(rightField.querySelector('input'), 'kN·m');
    const kNm = info();
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'two-axes.lemma');
    await new Promise(r => setTimeout(r, 400));
    return { auto, kNm, reopened: info() };
  }`);
  console.log("two axes:", JSON.stringify(twoAxes));
  if (process.env.SCREENSHOT) {
    await run(`async () => {
      document.querySelector('.frame.plot').scrollIntoView({ block: 'center' });
      await new Promise(r => setTimeout(r, 150));
    }`);
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(process.env.SCREENSHOT.replace(/[.]png$/, "-two.png"), Buffer.from(shot.data, "base64"));
  }
  check(
    twoAxes.auto.lines === 2 && twoAxes.auto.message === null && twoAxes.auto.labels.includes("w(x) (mm)") &&
      twoAxes.auto.labels.some((l) => l.startsWith("P·(L − x) (")) && twoAxes.auto.right.length > 2 &&
      twoAxes.auto.legend.includes("P·(L − x) (right)"),
    "a curve of another kind of value goes on a right axis with its own unit",
  );
  check(twoAxes.kNm.labels.includes("P·(L − x) (kN·m)") && twoAxes.kNm.right.includes("25"), "the right axis takes a unit of its own");
  check(JSON.stringify(twoAxes.reopened.right) === JSON.stringify(twoAxes.kNm.right) && twoAxes.reopened.fields.includes("right"), "save → open keeps the right axis");

  // 14. Auto-plot: a new function typed into a box gets a plot under it (Undo removes it).
  const auto = await run(`async () => {
    const plots = () => document.querySelectorAll('.frame.plot').length;
    const before = plots();
    const area = document.querySelector('.frame textarea');
    area.focus();
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, area.value + '\\nh(t) = t² − 1');
    area.dispatchEvent(new Event('input', { bubbles: true }));
    await new Promise(r => setTimeout(r, 400));
    const soon = plots();
    await new Promise(r => setTimeout(r, 1500));
    const after = plots();
    const toast = document.querySelector('.toast')?.textContent ?? '';
    const focused = document.activeElement === area;
    const traces = [...document.querySelectorAll('.frame.plot')].map(f => f.querySelector('.plot-field input').value);
    [...document.querySelectorAll('.toast button')].find(b => b.textContent === 'Undo')?.click();
    await new Promise(r => setTimeout(r, 300));
    return { before, soon, after, undone: plots(), toast, focused, traces };
  }`);
  console.log("auto-plot:", JSON.stringify(auto));
  check(auto.soon === auto.before && auto.after === auto.before + 1 && auto.traces.includes("h(t)"), "a new function is plotted under its box after a pause");
  check(auto.focused && /Plotted h\(t\)/.test(auto.toast), "auto-plot keeps typing in the box and says what it did");
  check(auto.undone === auto.before, "Undo removes the automatic plot");

  // 15. Shift+click drops a marker; "define" makes its position a named value above the plot.
  const defined = await run(`async () => {
    const box = () => document.querySelector('.frame.plot');
    box().scrollIntoView({ block: 'center' });
    await new Promise(r => setTimeout(r, 100));
    const markers = () => box().querySelectorAll('.plot-extra.marker').length;
    const before = markers();
    const svg = box().querySelector('svg.plot-chart');
    const r = box().querySelector('.plot-area').getBoundingClientRect();
    const opts = { bubbles: true, clientX: r.left + r.width * 0.5, clientY: r.top + r.height / 2, button: 0, shiftKey: true, pointerId: 1 };
    svg.dispatchEvent(new PointerEvent('pointerdown', opts));
    svg.dispatchEvent(new PointerEvent('pointerup', opts));
    await new Promise(r => setTimeout(r, 300));
    const dropped = markers();
    const rows = [...box().querySelectorAll('.plot-extra.marker')];
    const at = rows.at(-1).querySelector('input').value;
    rows.at(-1).querySelector('.plot-define').click();
    await new Promise(r => setTimeout(r, 400));
    const texts = [...document.querySelectorAll('.frame textarea')].map(t => t.value).join('\\n');
    const atAfter = [...box().querySelectorAll('.plot-extra.marker')].at(-1).querySelector('input').value;
    const values = [...document.querySelectorAll('.res .value')].map(e => e.textContent);
    return { before, dropped, at, atAfter, defines: texts.split('\\n').filter(l => l.includes('x₁')), values };
  }`);
  console.log("define:", JSON.stringify(defined));
  check(defined.dropped === defined.before + 1 && /^1\.2\d*\[m\]$/.test(defined.at), "Shift+click drops a marker at a round position");
  check(
    defined.defines.some((l) => l.startsWith("x₁ = 1.2")) && defined.defines.includes("w(x₁) ==") && defined.atAfter === "x₁",
    "define puts x₁ and the curve's value into the calculation, and the marker follows x₁",
  );

  // 16. Solve & integrate: a solve block, root, integrals, a derivative and a sum, in both views.
  const solved = await run(`async () => {
    const select = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.text === 'Solve & integrate'));
    select.value = 'Solve & integrate';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await new Promise(r => setTimeout(r, 400));
    const read = () => ({
      values: [...document.querySelectorAll('.res .value')].map(e => e.textContent),
      errors: [...document.querySelectorAll('.res')].filter(e => e.querySelector('.badge') && /✕/.test(e.textContent)).length,
    });
    const text = read();
    [...document.querySelectorAll(".view-toggle button")].find(b => b.textContent === "Math").click();
    await new Promise(r => setTimeout(r, 300));
    const math = { ...read(), integrals: [...document.querySelectorAll('.m-math')].filter(e => e.textContent.includes('∫')).length };
    return { text, math };
  }`);
  console.log("solve:", JSON.stringify(solved));
  if (process.env.SCREENSHOT) {
    await run(`async () => { document.querySelector('.frame').scrollIntoView({ block: 'start' }); await new Promise(r => setTimeout(r, 150)); }`);
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(process.env.SCREENSHOT.replace(/[.]png$/, "-solve.png"), Buffer.from(shot.data, "base64"));
  }
  const v = solved.text.values.join(" | ");
  check(/a = 7\.81\d m\/s², t = 3\.2 s/.test(v) && v.includes("= 1.266 m"), "a solve block and root() give the braking and deflection answers");
  check(v.includes("= 5 kN") && v.includes("= 4.167 kN·m") && v.includes("= 0.01876") && v.includes("= 385"), "integrals, a derivative and a sum, with units");
  // The Math view leaves out chips that only repeat an input (`v₀ = 25 m/s`), so compare the computed ones.
  check(
    solved.text.errors === 0 && solved.math.errors === 0 && solved.math.integrals > 0 &&
      ["= 1.266 m", "= 5 kN", "= 385"].every((x) => solved.math.values.includes(x)) &&
      solved.math.values.some((x) => x.startsWith("a = 7.81")),
    "no errors, and the Math view draws the integral and shows the results",
  );

  // 18. What-if editing: the Inputs panel, flashing changed values, dependency marks, "why this
  // value?", Alt+drag scrubbing, and the speed budget (BLUEPRINT §2.3 R1).
  const whatIf = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const select = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.text === 'Cantilever deflection'));
    select.value = 'Cantilever deflection';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await wait(400);
    const inputsButton = [...document.querySelectorAll('header button')].find(b => b.textContent === 'Inputs');
    if (!document.querySelector('.inputs-panel')) inputsButton.click();
    await wait(200);
    const names = [...document.querySelectorAll('.inputs-panel [data-input]')].map(e => e.dataset.input);
    const frames = [...document.querySelectorAll('.frame.math')];
    const [inputsBox, resultsBox] = frames;
    const value = (frame, line) => frame.querySelector('[data-line="' + line + '"] .res .value')?.textContent ?? null;
    const field = document.querySelector('.inputs-panel [data-input="L"] .input-value');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(field, '3');
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await wait(250);
    const panel = {
      names,
      line: inputsBox.querySelector('textarea').value.split('\\n')[1],
      delta: value(resultsBox, 1),
      flashing: document.querySelectorAll('.res.changed').length,
      pill: document.querySelector('.changed-pill')?.textContent ?? null,
    };
    // Caret on L: what depends on it is marked; caret on δ: what δ depends on.
    const caret = async (frame, line) => {
      const area = frame.querySelector('textarea');
      area.focus();
      const at = area.value.split('\\n').slice(0, line).join('\\n').length + 3;
      area.setSelectionRange(at, at);
      await wait(150);
    };
    await caret(inputsBox, 1);
    const down = document.querySelectorAll('.line.dep-down').length;
    await caret(resultsBox, 1);
    const up = [...document.querySelectorAll('.line.dep-up')].map(l => l.closest('.frame') === inputsBox ? Number(l.dataset.line) : -1);
    // Why this value?
    resultsBox.querySelector('[data-line="1"] .unit-menu').click();
    await wait(100);
    resultsBox.querySelector('.menu-item.why').click();
    await wait(100);
    const why = [...resultsBox.querySelectorAll('.why-row code')].map(e => e.textContent);
    document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    // A value typed as 8.33e6 is shown, and stepped, in that form.
    const iField = document.querySelector('.inputs-panel [data-input="I"] .input-value');
    const iShown = iField.value;
    iField.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
    await wait(250);
    const iLine = inputsBox.querySelector('textarea').value.split('\\n')[4];
    panel.iShown = iShown;
    panel.iLine = iLine;
    return { panel, down, up, why };
  }`);
  console.log("what-if:", JSON.stringify(whatIf));
  check(
    ["L", "P", "E", "I"].every((n) => whatIf.panel.names.includes(n)) && whatIf.panel.line === "L = 3[m]" && whatIf.panel.delta === "≈ 54.02 mm",
    "Inputs panel: every input, and changing L updates the line and δ",
  );
  check(
    whatIf.panel.iShown === "8.33e6" && whatIf.panel.iLine === "I = 8.34e6[mm^4]",
    "Inputs panel keeps scientific notation: I = 8.33e6 shows and steps as 8.34e6",
  );
  check(whatIf.panel.flashing >= 3 && /values changed/.test(whatIf.panel.pill ?? ""), "changed results flash, and a pill counts them");
  check(whatIf.down >= 4 && [1, 2, 3, 4].every((l) => whatIf.up.includes(l)), "dependencies: what uses L, and what δ uses, are marked");
  check(["L = 3[m]", "P = 10[kN]", "E = 200[GPa]", "I = 8.33e6[mm^4]"].every((s) => whatIf.why.includes(s)), "Why this value? lists the definitions behind δ");

  // Alt+drag on the number in `L = 3[m]` (Text view, real mouse input).
  const scrubAt = await run(`async () => {
    [...document.querySelectorAll(".view-toggle button")].find(b => b.textContent === "Text").click();
    await new Promise(r => setTimeout(r, 200));
    const line = document.querySelector('.frame.math [data-line="1"] .src');
    line.scrollIntoView({ block: 'center' });
    await new Promise(r => setTimeout(r, 100));
    const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
    let node;
    while ((node = walker.nextNode()) && !/3/.test(node.textContent)) {}
    const range = document.createRange();
    const i = node.textContent.indexOf('3');
    range.setStart(node, i);
    range.setEnd(node, i + 1);
    const r = range.getBoundingClientRect();
    return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  }`);
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: scrubAt.x, y: scrubAt.y, button: "left", clickCount: 1, modifiers: 1 });
  await sleep(50);
  for (let k = 1; k <= 5; k++) {
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: scrubAt.x + 10 * k, y: scrubAt.y, button: "left", buttons: 1, modifiers: 1 });
    await sleep(30);
  }
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: scrubAt.x + 50, y: scrubAt.y, button: "left", clickCount: 1, modifiers: 1 });
  await sleep(200);
  const scrubbed = await run(`() => document.querySelector('.frame.math textarea').value.split('\\n')[1]`);
  console.log("scrubbed:", scrubbed);
  check(/^L = 3\.[1-9]\d*\[m\]$/.test(scrubbed), "Alt+drag on a number changes it live");

  // Speed: a 500-line sheet; change the top input, wait until the last dependent result is
  // repainted (budget: 100 ms p95, BLUEPRINT §2.3).
  const speed = await run(`async () => {
    [...document.querySelectorAll(".view-toggle button")].find(b => b.textContent === "Math").click();
    const frame = document.querySelector('.frame.math');
    const area = frame.querySelector('textarea');
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    let big = 'L = 2.5[m]\\nP = 10[kN]\\nE = 200[GPa]\\nI = 8.33e6[mm^4]';
    for (let i = 0; i < 124; i++) {
      big += '\\na' + i + ' = P·L^3/(3·E·I) + ' + i + '[mm]\\nb' + i + ' = a' + i + '/L == mm/m\\nc' + i + ' = sqrt(a' + i + '·L) == mm\\nd' + i + ' = P·(L − a' + i + ') == kN·m';
    }
    area.blur();
    set(big);
    await new Promise(r => setTimeout(r, 800));
    const last = () => frame.querySelector('[data-line="499"] .res .value')?.textContent ?? null;
    const times = [];
    for (let k = 1; k <= 10; k++) {
      const before = last();
      const t0 = performance.now();
      set(big.replace('L = 2.5[m]', 'L = ' + (2.5 + 0.1 * k).toFixed(1) + '[m]'));
      await new Promise((resolve) => {
        const tick = () => (last() !== before ? resolve() : requestAnimationFrame(tick));
        requestAnimationFrame(tick);
      });
      times.push(performance.now() - t0);
      await new Promise(r => setTimeout(r, 50));
    }
    times.sort((a, b) => a - b);
    return { lines: area.value.split('\\n').length, median: Math.round(times[5]), p95: Math.round(times[9]), last: last() };
  }`);
  console.log("speed:", JSON.stringify(speed));
  check(speed.lines === 500 && speed.last !== null && speed.p95 <= 100, `a top input change updates all 500 lines in ≤ 100 ms (p95 ${speed.p95} ms)`);

  // 19. Undo / redo for the whole page (real Ctrl+Z / Ctrl+Y key presses).
  const key = async (k, code, vk, modifiers) => {
    await send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code, windowsVirtualKeyCode: vk, modifiers });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk, modifiers });
    await sleep(250);
  };
  const pageState = `() => {
    const frames = [...document.querySelectorAll('.frame.math')];
    return {
      lines: frames[0]?.querySelector('textarea').value.split('\\n').slice(1, 3) ?? [],
      boxes: document.querySelectorAll('.frame').length,
      undo: !document.querySelector('.history-buttons button[aria-label="Undo"]').disabled,
      undoTitle: document.querySelector('.history-buttons button[aria-label="Undo"]').title,
      focused: document.activeElement === frames[0]?.querySelector('textarea'),
    };
  }`;
  const hist = { fresh: await run(`async () => {
    const select = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.text === 'Cantilever deflection'));
    select.value = 'Cantilever deflection';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await new Promise(r => setTimeout(r, 400));
    return (${pageState})();
  }`) };
  // Two edits a pause apart: typing in the box, then the Inputs panel.
  await run(`async () => {
    const area = document.querySelector('.frame.math textarea');
    area.focus();
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, area.value.replace('L = 2.5[m]', 'L = 4[m]'));
    area.dispatchEvent(new Event('input', { bubbles: true }));
    await new Promise(r => setTimeout(r, 1300));
    const field = document.querySelector('.inputs-panel [data-input="P"] .input-value');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(field, '20');
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await new Promise(r => setTimeout(r, 300));
    document.querySelector('.frame.math textarea').focus();
  }`);
  hist.edited = await run(pageState);
  await key("z", "KeyZ", 90, 2);
  hist.undo1 = await run(pageState);
  await key("z", "KeyZ", 90, 2);
  hist.undo2 = await run(pageState);
  await key("y", "KeyY", 89, 2);
  hist.redo = await run(pageState);
  await run(`async () => { document.querySelectorAll('.frame .frame-close')[2].click(); await new Promise(r => setTimeout(r, 200)); }`);
  hist.deleted = await run(pageState);
  await key("z", "KeyZ", 90, 2);
  hist.restored = await run(pageState);
  await run(`async () => {
    const select = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.text === 'Units & temperatures'));
    select.value = 'Units & temperatures';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await new Promise(r => setTimeout(r, 400));
  }`);
  hist.otherPage = await run(pageState);
  console.log("history:", JSON.stringify(hist));
  check(!hist.fresh.undo && hist.edited.undo, "a new page starts with nothing to undo; edits can be undone");
  check(
    JSON.stringify(hist.edited.lines) === '["L = 4[m]","P = 20[kN]"]' && JSON.stringify(hist.undo1.lines) === '["L = 4[m]","P = 10[kN]"]' &&
      JSON.stringify(hist.undo2.lines) === '["L = 2.5[m]","P = 10[kN]"]' && JSON.stringify(hist.redo.lines) === '["L = 4[m]","P = 10[kN]"]',
    "Ctrl+Z undoes the Inputs panel change, then the typing; Ctrl+Y redoes",
  );
  check(hist.undo1.focused, "after an undo the caret is back in the box that changed");
  check(hist.deleted.boxes === hist.redo.boxes - 1 && hist.restored.boxes === hist.redo.boxes, "Ctrl+Z brings a deleted box back");
  check(
    hist.edited.undoTitle === "Undo typing (Ctrl+Z)" && hist.deleted.undoTitle === "Undo delete box (Ctrl+Z)",
    "the Undo button says what it undoes (transactions of SPEC-001 §9 ops)",
  );
  check(!hist.otherPage.undo, "loading another page starts a fresh history");

  // 20. Engineer mode shows each result in a second unit system too (dual units).
  const dual = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const select = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.text === 'Cantilever deflection'));
    select.value = 'Cantilever deflection';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await wait(400);
    const second = () => [...document.querySelectorAll('.chip .secondary')].map(e => e.textContent);
    const student = second();
    [...document.querySelectorAll('[aria-label="Mode"] button')].find(b => b.textContent === 'Engineer').click();
    await wait(300);
    const engineer = second();
    const picker = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.value === 'none'));
    picker.value = 'none';
    picker.dispatchEvent(new Event('change', { bubbles: true }));
    await wait(300);
    const off = second();
    const b64 = await window.lemmaPlayground.exportFile();
    picker.value = 'auto';
    picker.dispatchEvent(new Event('change', { bubbles: true }));
    await wait(200);
    await window.lemmaPlayground.importFile(b64, 'dual.lemma');
    await wait(400);
    const reopened = { second: second(), choice: [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.value === 'none'))?.value };
    [...document.querySelectorAll('[aria-label="Mode"] button')].find(b => b.textContent === 'Student').click();
    await wait(300);
    return { student, engineer, off, reopened, back: second() };
  }`);
  console.log("dual units:", JSON.stringify(dual));
  check(dual.student.length === 0 && dual.engineer.includes("(1.231 in)") && dual.engineer.includes("(18.44 kip·ft)"), "Engineer mode adds the US reading: δ ≈ 31.26 mm (1.231 in)");
  check(dual.off.length === 0 && dual.reopened.choice === "none" && dual.reopened.second.length === 0, "dual units can be turned off, and that is saved");
  check(dual.back.length === 0, "Student mode shows one unit system");

  // 21. Student mode shows the substitution line under a formula; Engineer mode does not.
  const workingLines = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const select = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.text === 'Cantilever deflection'));
    select.value = 'Cantilever deflection';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await wait(400);
    document.activeElement?.blur();
    await wait(100);
    const lines = () => [...document.querySelectorAll('.working')].map(e => e.textContent);
    const student = lines();
    document.querySelectorAll('.frame.math')[1].scrollIntoView({ block: 'center' });
    await wait(100);
    return { student };
  }`);
  if (process.env.SCREENSHOT) {
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(process.env.SCREENSHOT.replace(/[.]png$/, "-working.png"), Buffer.from(shot.data, "base64"));
  }
  workingLines.engineer = await run(`async () => {
    [...document.querySelectorAll('[aria-label="Mode"] button')].find(b => b.textContent === 'Engineer').click();
    await new Promise(r => setTimeout(r, 300));
    const n = document.querySelectorAll('.working').length;
    [...document.querySelectorAll('[aria-label="Mode"] button')].find(b => b.textContent === 'Student').click();
    await new Promise(r => setTimeout(r, 200));
    return n;
  }`);
  console.log("working:", JSON.stringify(workingLines));
  check(
    workingLines.student.some((t) => t.includes("10kN") && t.includes("(2.5m)3") && t.includes("200GPa")),
    "Student mode shows δ's formula with its values: P·L³/(3·E·I) = 10 kN·(2.5 m)³/(3·200 GPa·…)",
  );
  check(workingLines.engineer === 0, "Engineer mode leaves the substitution lines out");

  // 22. Check my work: steps under a formula get ✓ or ✗ (with a hint), and the answer stays hidden.
  const checkWork = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = document.querySelectorAll('.frame.math')[0];
    const area = box.querySelector('textarea');
    const original = area.value;
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    set(original + '\\nσ = P/(250 mm²)\\n  = 10 kN / 250 mm²\\n  = 4 MPa');
    document.activeElement?.blur();
    await wait(400);
    const at = (n) => box.querySelector('[data-line="' + n + '"]');
    const head = at(5)?.querySelector('.res .value')?.textContent ?? null;
    const ok = !!at(6)?.querySelector('.check.ok');
    const no = at(7)?.querySelector('.check.no')?.textContent ?? null;
    const indented = at(6)?.classList.contains('step') ?? false;
    box.scrollIntoView({ block: 'center' });
    await wait(100);
    return { head, ok, no, indented };
  }`);
  if (process.env.SCREENSHOT) {
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(process.env.SCREENSHOT.replace(/[.]png$/, "-check.png"), Buffer.from(shot.data, "base64"));
  }
  checkWork.engineer = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const mode = (m) => [...document.querySelectorAll('[aria-label="Mode"] button')].find(b => b.textContent === m).click();
    mode('Engineer');
    await wait(300);
    const box = document.querySelectorAll('.frame.math')[0];
    const value = (n) => box.querySelector('[data-line="' + n + '"] .res .value')?.textContent ?? null;
    const out = { head: value(5), step: value(7), marks: box.querySelectorAll('.check').length };
    mode('Student');
    await wait(200);
    const area = box.querySelector('textarea');
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, area.value.split('\\n').slice(0, 5).join('\\n'));
    area.dispatchEvent(new Event('input', { bubbles: true }));
    await wait(300);
    return out;
  }`);
  console.log("check my work:", JSON.stringify(checkWork));
  check(
    checkWork.head === null && checkWork.ok && checkWork.indented && /✗.*10⁻¹ times/.test(checkWork.no ?? ""),
    "check my work: ✓ on a right step, ✗ with a hint on a wrong one, and the answer stays hidden",
  );
  check(
    checkWork.engineer.head === "= 40 MPa" && checkWork.engineer.step?.includes("4 MPa") && checkWork.engineer.marks === 0,
    "Engineer mode shows each step's value instead of marks",
  );

  // 23. Equation steps: each ⇔ line must have the same solutions as the line above.
  const equationSteps = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = document.querySelectorAll('.frame.math')[0];
    const area = box.querySelector('textarea');
    const original = area.value;
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    set(original + '\\n2x + 3 = 7\\n<=> 2x = 4\\n⇔ x = 3\\nx² = 3x\\n⇔ x = 3');
    document.activeElement?.blur();
    await wait(400);
    const at = (n) => box.querySelector('[data-line="' + n + '"]');
    const out = {
      headErrors: at(5)?.querySelectorAll('.note').length ?? -1,
      ok: !!at(6)?.querySelector('.check.ok'),
      wrong: at(7)?.querySelector('.check.no')?.textContent ?? null,
      lost: at(9)?.querySelector('.check.no')?.textContent ?? null,
    };
    set(original);
    await wait(300);
    return out;
  }`);
  // 24. Unit conversions are written out in Student mode: L == mm → 2.5 m · 1000 mm / 1 m.
  const conversion = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = document.querySelectorAll('.frame.math')[0];
    const area = box.querySelector('textarea');
    const original = area.value;
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    area.focus();
    set(original + '\\nL == mm');
    area.blur();
    await wait(500);
    const text = box.querySelector('[data-line="5"] .working')?.textContent ?? null;
    set(original);
    await wait(300);
    return text;
  }`);
  console.log("conversion chain:", JSON.stringify(conversion));
  check(/2\.5\s*m/.test(conversion ?? "") && /1000\s*mm/.test(conversion ?? ""), "Student mode writes out a unit conversion: L == mm shows 2.5 m · 1000 mm / 1 m");
  // 25. Exam mode: the helps are off, a banner says so, and it is saved with the page.
  const examMode = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = document.querySelectorAll('.frame.math')[0];
    const area = box.querySelector('textarea');
    const original = area.value;
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const toggle = () => document.querySelector('.exam-toggle').click();
    area.focus();
    set(original + '\\nL == mm\\nσ = P/(250 mm²)\\n= 10 kN / 250 mm²');
    area.blur();
    await wait(500);
    const before = { working: document.querySelectorAll('.working').length, checks: box.querySelectorAll('.check').length };
    toggle();
    await wait(500);
    const during = {
      working: document.querySelectorAll('.working').length,
      checks: box.querySelectorAll('.check').length,
      banner: !!document.querySelector('.exam-banner'),
      head: box.querySelector('[data-line="6"] .res .value')?.textContent ?? null,
      plain: box.querySelector('[data-line="5"] .res .value')?.textContent ?? null,
    };
    const b64 = await window.lemmaPlayground.exportFile();
    toggle();
    await wait(200);
    await window.lemmaPlayground.importFile(b64, 'exam.lemma');
    await wait(500);
    const reopened = !!document.querySelector('.exam-banner');
    toggle();
    await wait(200);
    const box2 = document.querySelectorAll('.frame.math')[0];
    const area2 = box2.querySelector('textarea');
    area2.focus();
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area2, original);
    area2.dispatchEvent(new Event('input', { bubbles: true }));
    area2.blur();
    await wait(300);
    return { before, during, reopened, after: !!document.querySelector('.exam-banner') };
  }`);
  console.log("exam mode:", JSON.stringify(examMode));
  check(examMode.before.working > 0 && examMode.before.checks > 0, "before the exam: working lines and checks show");
  check(
    examMode.during.working === 0 && examMode.during.checks === 0 && examMode.during.banner && examMode.during.head === null && examMode.during.plain === "= 2500 mm",
    "exam mode: no working, no ✓ / ✗, the continued formula's result hidden, a banner; plain results stay",
  );
  check(examMode.reopened && !examMode.after, "exam mode is saved in the file, and can be turned off");
  // 26. Messages: a note in Student mode with what to do, a short warning in Engineer mode
  // (§7.8), and the code is a link to its explanation in Help.
  const messages = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = document.querySelectorAll('.frame.math')[0];
    const area = box.querySelector('textarea');
    const original = area.value;
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const modeButton = (label) => [...document.querySelectorAll('[aria-label="Mode"] button')].find(b => b.textContent === label);
    const read = () => {
      const note = box.querySelector('[data-line="5"] .note');
      return note && { cls: note.className, code: note.querySelector('a.code')?.textContent ?? null, title: note.title };
    };
    area.focus();
    set(original + '\\nsin(1) ==');
    area.blur();
    await wait(500);
    const student = read();
    modeButton('Engineer').click();
    await wait(500);
    const engineer = read();
    const value = box.querySelector('[data-line="5"] .res .value')?.textContent ?? null;
    const helpOpen = !!document.querySelector('aside.help');
    box.querySelector('[data-line="5"] .note a.code').click();
    await wait(400);
    const row = document.getElementById('help-I-ANGLE-RAD-ASSUMED');
    const help = {
      open: !!document.querySelector('aside.help'),
      found: row?.classList.contains('found') ?? false,
      strict: row?.querySelector('.strict')?.textContent ?? null,
      codes: document.querySelectorAll('.help-codes tr').length,
    };
    if (!helpOpen) [...document.querySelectorAll('button')].find(b => b.textContent === 'Hide help')?.click();
    modeButton('Student').click();
    area.focus();
    set(original);
    area.blur();
    await wait(300);
    return { student, engineer, value, help };
  }`);
  console.log("messages:", JSON.stringify(messages));
  check(
    /\binfo\b/.test(messages.student?.cls ?? "") && /Write `30°` or `0\.5 rad`/.test(messages.student?.title ?? ""),
    "Student mode: sin(1) gets a note that says what to do",
  );
  check(
    /\bwarning\b/.test(messages.engineer?.cls ?? "") && messages.engineer?.code === "I-ANGLE-RAD-ASSUMED" &&
      !/Write `30°`/.test(messages.engineer?.title ?? "") && messages.value === "= 0.8415",
    "Engineer mode: the same value, a short coded warning",
  );
  check(
    messages.help.open && messages.help.found && messages.help.strict === "Engineer: warning" && messages.help.codes > 40,
    "the code opens Help at its explanation; Help lists every code",
  );
  // 27. A linear equation in an undefined name is solved on its line, with its steps: shown
  // next to the answer in Student mode, in the ▾ menu in Engineer mode.
  const lineSolve = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = document.querySelectorAll('.frame.math')[0];
    const area = box.querySelector('textarea');
    const original = area.value;
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const modeButton = (label) => [...document.querySelectorAll('[aria-label="Mode"] button')].find(b => b.textContent === label);
    const line = () => box.querySelector('[data-line="5"]');
    const rows = () => [...(line()?.querySelectorAll('.steps-panel .steps-row') ?? [])].map(r => r.querySelector('.steps-why')?.textContent);
    area.focus();
    set(original + '\\n2x + 3 = 7');
    area.blur();
    await wait(500);
    const value = line()?.querySelector('.res .value')?.textContent ?? null;
    const button = line()?.querySelector('.steps-btn');
    const closed = rows().length;
    button?.click();
    await wait(200);
    const student = rows();
    box.scrollIntoView({ block: 'center' });
    await wait(100);
    return { value, button: !!button, closed, student, original };
  }`);
  if (process.env.SCREENSHOT) {
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(process.env.SCREENSHOT.replace(/[.]png$/, "-steps.png"), Buffer.from(shot.data, "base64"));
  }
  Object.assign(lineSolve, await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = document.querySelectorAll('.frame.math')[0];
    const area = box.querySelector('textarea');
    const original = ${JSON.stringify(lineSolve.original)};
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const modeButton = (label) => [...document.querySelectorAll('[aria-label="Mode"] button')].find(b => b.textContent === label);
    const line = () => box.querySelector('[data-line="5"]');
    const rows = () => [...(line()?.querySelectorAll('.steps-panel .steps-row') ?? [])].map(r => r.querySelector('.steps-why')?.textContent);
    line()?.querySelector('.steps-btn')?.click();
    await wait(100);
    modeButton('Engineer').click();
    await wait(500);
    const engineerButton = !!line()?.querySelector('.steps-btn');
    line()?.querySelector('.unit-menu')?.click();
    await wait(200);
    [...(line()?.querySelectorAll('.menu-item') ?? [])].find(b => b.textContent === 'Show steps')?.click();
    await wait(200);
    const engineer = rows();
    modeButton('Student').click();
    area.focus();
    set(original);
    area.blur();
    await wait(300);
    return { engineerButton, engineer };
  }`));
  console.log("solved equation:", JSON.stringify(lineSolve));
  check(
    lineSolve.value === "x = 2" && lineSolve.button && lineSolve.closed === 0 &&
      lineSolve.student.length === 3 && lineSolve.student[0] === "subtract 3 from both sides",
    "2x + 3 = 7 is solved on its line (x = 2); ▸ steps opens its three steps",
  );
  check(
    !lineSolve.engineerButton && lineSolve.engineer.length === 3,
    "Engineer mode: the steps are in the result's ▾ menu",
  );
  // 28. A derivative has steps too: the rules one at a time, then the value.
  const derivSteps = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = document.querySelectorAll('.frame.math')[0];
    const area = box.querySelector('textarea');
    const original = area.value;
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const line = () => box.querySelector('[data-line="6"]');
    area.focus();
    set(original + '\\nx = 2\\nd/dx(x³ + 2x) ==');
    area.blur();
    await wait(500);
    const value = line()?.querySelector('.res .value')?.textContent ?? null;
    line()?.querySelector('.steps-btn')?.click();
    await wait(200);
    const why = [...(line()?.querySelectorAll('.steps-why') ?? [])].map(w => w.textContent);
    line()?.querySelector('.steps-btn')?.click();
    area.focus();
    set(original);
    area.blur();
    await wait(300);
    return { value, why };
  }`);
  console.log("derivative steps:", JSON.stringify(derivSteps));
  check(
    derivSteps.value === "= 14" && derivSteps.why[0] === "sum rule" && derivSteps.why.at(-1) === "at x = 2",
    "d/dx(x³ + 2x) shows its steps: sum rule … at x = 2",
  );
  // 29. A quadratic is solved on its line (factored, both roots, "or" between them), and a
  // one-equation solve block rearranges a formula for its unknown.
  const quadSteps = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = document.querySelectorAll('.frame.math')[0];
    const area = box.querySelector('textarea');
    const original = area.value;
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const line = (n) => box.querySelector('[data-line="' + n + '"]');
    area.focus();
    set(original + '\\nx² − 5x + 6 = 0\\nsolve A:\\n  σ = F/A');
    area.blur();
    await wait(500);
    const value = line(5)?.querySelector('.res .value')?.textContent ?? null;
    line(5)?.querySelector('.steps-btn')?.click();
    await wait(200);
    const why = [...(line(5)?.querySelectorAll('.steps-why') ?? [])].map(w => w.textContent);
    const or = line(5)?.querySelectorAll('.steps-panel .m-word').length ?? 0;
    line(5)?.querySelector('.steps-btn')?.click();
    const formula = line(6)?.querySelector('.res .value')?.textContent ?? null;
    const formulaSteps = !!line(6)?.querySelector('.steps-btn');
    area.focus();
    set(original);
    area.blur();
    await wait(300);
    return { value, why, or, formula, formulaSteps };
  }`);
  console.log("quadratic and rearranging:", JSON.stringify(quadSteps));
  check(
    quadSteps.value === "x = 2 or x = 3" && quadSteps.why[0] === "factor" && quadSteps.or >= 2 &&
      quadSteps.formula === "A = F/σ" && quadSteps.formulaSteps,
    "x² − 5x + 6 = 0 is factored (x = 2 or x = 3); solve A: σ = F/A gives A = F/σ with steps",
  );
  // 30. Subscripts: the subscript template (Tab between its boxes), engineering symbols in
  // Math ▾ Templates, and SMath's dot (`F.max`, `σ.y`).
  const subBox = `document.querySelectorAll('.frame.math')[0]`;
  const subOriginal = await run(`() => {
    const ta = ${subBox}.querySelector('textarea');
    ta.focus();
    ta.setSelectionRange(ta.value.length, ta.value.length);
    return ta.value;
  }`);
  await send("Input.insertText", { text: "\n" });
  const subMenu = await run(`async () => {
    const wait = () => new Promise(r => setTimeout(r, 150));
    [...document.querySelectorAll('.pmenu > button')].find(b => b.textContent.startsWith('Templates')).click();
    await wait();
    const pop = document.querySelector('.pmenu-pop');
    const symbols = ['σ_y', 'K_IC', 'ν', 'M', 'J'].every(l => pop?.querySelector('button[aria-label="' + l + '"]'));
    const drawn = !!pop?.querySelector('button[aria-label="σ_y"] .m-sub, button[aria-label="σ_y"] sub');
    const both = !!pop?.querySelector('button[aria-label="subscript and power"]');
    pop.querySelector('button[aria-label="subscript"]').click();
    await wait();
    const ta = ${subBox}.querySelector('textarea');
    return { symbols, drawn, both, selected: ta.value.slice(ta.selectionStart, ta.selectionEnd) };
  }`);
  await send("Input.insertText", { text: "σ" });
  for (const type of ["keyDown", "keyUp"]) {
    await send("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
  }
  await send("Input.insertText", { text: "y" });
  await run(`() => {
    const ta = ${subBox}.querySelector('textarea');
    ta.setSelectionRange(ta.value.length, ta.value.length);
  }`);
  await send("Input.insertText", { text: " = 250 MPa\nF.max = σ.y · 2 cm² ==" });
  await sleep(200);
  const subs = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = ${subBox};
    const ta = box.querySelector('textarea');
    ta.blur();
    await wait(400);
    const lines = ta.value.split('\\n');
    const n = lines.length;
    const line = (k) => box.querySelector('[data-line="' + k + '"]');
    const out = {
      defined: lines[n - 2],
      value: line(n - 2)?.querySelector('.res .value')?.textContent ?? null,
      force: line(n - 1)?.querySelector('.res .value')?.textContent ?? null,
      subscripts: line(n - 1)?.querySelectorAll('.m-sub').length ?? 0,
    };
    ta.focus();
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(ta, ${JSON.stringify(subOriginal)});
    ta.dispatchEvent(new Event('input', { bubbles: true }));
    ta.blur();
    await wait(300);
    return out;
  }`);
  console.log("subscripts:", JSON.stringify({ ...subMenu, ...subs }));
  check(
    subMenu.symbols && subMenu.both && subMenu.selected === "□" &&
      subs.defined === "σ_y = 250 MPa" && subs.force === "= 50 kN" && subs.subscripts >= 2,
    "subscript template σ_y; materials and mechanics symbols in Templates; F.max = σ.y · 2 cm² = 50 kN",
  );
  // 31. Solve blocks with steps: two and three linear equations by elimination, a quadratic
  // whose other root is named in a note, and a formula rearranged with a logarithm.
  const blockSteps = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const box = document.querySelectorAll('.frame.math')[0];
    const area = box.querySelector('textarea');
    const original = area.value;
    const n = original.split('\\n').length;
    const set = (t) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, t);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const line = (k) => box.querySelector('[data-line="' + k + '"]');
    const why = async (k) => {
      line(k)?.querySelector('.steps-btn')?.click();
      await wait(200);
      const w = [...(line(k)?.querySelectorAll('.steps-why') ?? [])].map(w => w.textContent);
      line(k)?.querySelector('.steps-btn')?.click();
      return w;
    };
    area.focus();
    set(original + '\\nsolve x, y:\\n  2x + 3y = 12\\n  x − y = 1\\nsolve s:\\n  s² − 5s + 6 = 0' +
      '\\nsolve u, v, w:\\n  u + v + w = 6\\n  2u − v + w = 3\\n  u + 2v − w = 2' +
      '\\nsolve t_c:\\n  θ = θ_0·e^(−t_c/τ_c)');
    area.blur();
    await wait(500);
    const out = {
      system: line(n)?.querySelector('.res .value')?.textContent ?? null,
      systemWhy: await why(n),
      quad: line(n + 3)?.querySelector('.res .value')?.textContent ?? null,
      quadWhy: await why(n + 3),
      note: line(n + 3)?.textContent.includes('I-SOLVE-OTHER-ROOT') ?? false,
      three: line(n + 5)?.querySelector('.res .value')?.textContent ?? null,
      threeWhy: await why(n + 5),
      log: line(n + 9)?.querySelector('.res .value')?.textContent ?? null,
      logWhy: await why(n + 9),
    };
    area.focus();
    set(original);
    area.blur();
    await wait(300);
    return out;
  }`);
  console.log("solve block steps:", JSON.stringify(blockSteps));
  check(
    /x = 3, y = 2/.test(blockSteps.system ?? "") && blockSteps.systemWhy[0]?.startsWith("multiply the second equation by 2") &&
      /s = 2/.test(blockSteps.quad ?? "") && blockSteps.quadWhy[0] === "factor" &&
      /u = 1, v = 2, w = 3/.test(blockSteps.three ?? "") && blockSteps.threeWhy.some((w) => w.endsWith("equation (5)")) &&
      /ln\(/.test(blockSteps.log ?? "") && blockSteps.logWhy.includes("take the natural logarithm (ln) of both sides"),
    "solve x, y and solve u, v, w have elimination steps (equations (4), (5)); a quadratic is factored; θ = θ₀·e^(−t/τ) is solved for t with ln",
  );
  console.log("equation steps:", JSON.stringify(equationSteps));
  check(
    equationSteps.headErrors === 0 && equationSteps.ok && equationSteps.wrong?.startsWith("✗") && /loses a solution/.test(equationSteps.lost ?? ""),
    "equation steps: 2x + 3 = 7 ⇔ 2x = 4 ✓, ⇔ x = 3 ✗, and dividing by x loses a solution",
  );

  // 32. Auto-plot is a notebook setting (`settings.autoPlot`): off, a new function gets no plot;
  // saved in the file and back on opening it; a new page starts with it on.
  const autoSetting = await run(`async () => {
    const item = () => [...document.querySelectorAll('[role="menuitemcheckbox"]')].find(b => /Auto-plot/.test(b.textContent));
    const toggle = async () => {
      [...document.querySelectorAll('.file > button')][0].click();
      await new Promise(r => setTimeout(r, 100));
      item().click();
      await new Promise(r => setTimeout(r, 100));
    };
    const checked = async () => {
      [...document.querySelectorAll('.file > button')][0].click();
      await new Promise(r => setTimeout(r, 100));
      const c = item().getAttribute('aria-checked');
      [...document.querySelectorAll('.file > button')][0].click();
      await new Promise(r => setTimeout(r, 100));
      return c;
    };
    const plots = () => document.querySelectorAll('.frame.plot').length;
    await toggle();
    const off = await checked();
    const before = plots();
    const area = document.querySelector('.frame.math textarea');
    area.focus();
    const old = area.value;
    const set = (v) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(area, v);
      area.dispatchEvent(new Event('input', { bubbles: true }));
    };
    set(old + '\\nq(s) = s + 1');
    await new Promise(r => setTimeout(r, 1800));
    const after = plots();
    set(old);
    await new Promise(r => setTimeout(r, 300));
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'no-auto-plot.lemma');
    await new Promise(r => setTimeout(r, 300));
    const reopened = await checked();
    await toggle();
    return { off, before, after, reopened, on: await checked() };
  }`);
  console.log("auto-plot setting:", JSON.stringify(autoSetting));
  check(autoSetting.off === "false" && autoSetting.after === autoSetting.before, "with Auto-plot off, a new function gets no plot");
  // Opening resets it to on unless the file says otherwise, so `reopened` comes from the file.
  check(autoSetting.reopened === "false" && autoSetting.on === "true", "Auto-plot is saved in the file (settings.autoPlot) and comes back on opening it");

  // 17. An AI client edits the file over MCP; the page shows its box as an AI draft until accepted.
  const lemmaExe = newestLemma();
  if (lemmaExe) {
    const { execFileSync } = await import("node:child_process");
    const { readFileSync } = await import("node:fs");
    const dir = mkdtempSync(join(tmpdir(), "lemma-mcp-smoke-"));
    const b64 = await run(`() => window.lemmaPlayground.exportFile()`);
    writeFileSync(join(dir, "page.lemma"), Buffer.from(b64, "base64"));
    const requests = [
      { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "smoke-ai", version: "1" } } },
      { jsonrpc: "2.0", method: "notifications/initialized" },
      { jsonrpc: "2.0", id: 2, method: "tools/call", params: { name: "region_insert", arguments: { path: "page.lemma", kind: "calculation", text: "check = 2 m · 3 m == m²" } } },
    ];
    const replies = execFileSync(lemmaExe, ["mcp", "--root", dir], { input: requests.map((r) => JSON.stringify(r)).join("\n") + "\n", encoding: "utf8" })
      .trim()
      .split("\n")
      .map((l) => JSON.parse(l));
    const inserted = replies.find((r) => r.id === 2)?.result?.structuredContent;
    const edited = readFileSync(join(dir, "page.lemma")).toString("base64");
    rmSync(dir, { recursive: true, force: true });
    const ai = await run(`async () => {
      await window.lemmaPlayground.importFile(${JSON.stringify(edited)}, 'page.lemma');
      await new Promise(r => setTimeout(r, 400));
      const draft = () => document.querySelector('.frame.ai-draft');
      const before = { draft: !!draft(), badge: draft()?.querySelector('.ai-badge')?.textContent ?? null, value: [...(draft()?.querySelectorAll('.res .value') ?? [])].map(e => e.textContent) };
      draft()?.querySelector('.ai-accept')?.click();
      await new Promise(r => setTimeout(r, 200));
      const accepted = !draft();
      const b64 = await window.lemmaPlayground.exportFile();
      await window.lemmaPlayground.importFile(b64, 'page.lemma');
      await new Promise(r => setTimeout(r, 300));
      return { before, accepted, reopened: !!draft() };
    }`);
    console.log("mcp edit:", JSON.stringify({ inserted, ai }));
    check(inserted?.results?.[0]?.result === "6 m²", "an MCP client inserts a calculation into a saved page and gets its result");
    check(ai.before.draft && ai.before.badge === "AI draft" && ai.before.value.includes("= 6 m²"), "the page shows the AI-written box as a draft, with its result");
    check(ai.accepted && !ai.reopened, "Accept marks it reviewed, and that is saved");
  } else {
    console.log("skip: no built lemma binary for the MCP check");
  }

  // 33. Attached mode (BLUEPRINT §1.6): an AI client edits the open page through `lemma mcp
  //     --attach`; its changes appear at once, are one undo step each, and wait in the review
  //     queue, where Reject puts back the text it replaced and Accept keeps a box it added.
  if (lemmaExe) {
    const child = spawn(lemmaExe, ["mcp", "--attach"], { stdio: ["pipe", "pipe", "pipe"] });
    const url = await new Promise((resolve, reject) => {
      let err = "";
      child.stderr.on("data", (d) => {
        err += d;
        const m = err.match(/ws:\/\/\S+/);
        if (m) resolve(m[0]);
      });
      setTimeout(() => reject(new Error(`lemma mcp --attach printed no address: ${err}`)), 10000);
    });
    let pending = "";
    const waiters = new Map();
    child.stdout.on("data", (d) => {
      pending += d;
      let i;
      while ((i = pending.indexOf("\n")) >= 0) {
        const msg = JSON.parse(pending.slice(0, i));
        pending = pending.slice(i + 1);
        waiters.get(msg.id)?.(msg);
      }
    });
    let nextId = 1;
    const rpc = (method, params) =>
      new Promise((resolve) => {
        const id = nextId++;
        waiters.set(id, resolve);
        child.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n");
      });
    const tool = async (name, args) => (await rpc("tools/call", { name, arguments: args })).result;
    const sources = (region) => region.lines.map((l) => l.source).join("\n");

    const connected = await run(`async () => {
      try { await window.lemmaPlayground.connectAi(${JSON.stringify(url)}); return true; } catch (e) { return String(e); }
    }`);
    await rpc("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "smoke-ai", version: "1" } });
    const read0 = (await tool("notebook_read", { path: "live.lemma" })).structuredContent;
    const target = read0?.pages?.[0]?.regions?.find((r) => r.kind === "calculation");
    const original = target ? sources(target) : "";
    const inserted = (await tool("region_insert", { path: "live.lemma", kind: "calculation", text: "z_ai = 6 m · 7 ==" })).structuredContent;
    const updated = await tool("region_update", { path: "live.lemma", region_id: target?.id ?? "", text: `${original}\n# checked by smoke-ai` });
    const onPage = await run(`async () => {
      await new Promise(r => setTimeout(r, 400));
      const panel = document.querySelector('.review-panel');
      return {
        panel: !!panel,
        drafts: [...document.querySelectorAll('.review-panel li.draft')].map(li => li.dataset.draft),
        framed: document.querySelectorAll('.frame.ai-draft').length,
        undo: document.querySelector('[aria-label="Undo"]')?.title ?? null,
        dot: !!document.querySelector('.review-toggle .ai-dot'),
        value: [...document.querySelectorAll('.frame.ai-draft .res .value')].map(e => e.textContent),
      };
    }`);
    const reviewed = await run(`async () => {
      document.querySelector('.review-panel li[data-draft="${target?.id}"] .ai-reject')?.click();
      await new Promise(r => setTimeout(r, 200));
      document.querySelector('.review-panel li[data-draft="${inserted?.region_id}"] .ai-accept')?.click();
      await new Promise(r => setTimeout(r, 200));
      return { left: document.querySelectorAll('.review-panel li.draft').length, framed: document.querySelectorAll('.frame.ai-draft').length };
    }`);
    const read1 = (await tool("notebook_read", { path: "live.lemma" })).structuredContent;
    const regions1 = read1?.pages?.[0]?.regions ?? [];
    const back = regions1.find((r) => r.id === target?.id);
    const kept = regions1.find((r) => r.id === inserted?.region_id);
    child.stdin.end();
    await new Promise((r) => child.once("exit", r));
    const after = await run(`async () => {
      await new Promise(r => setTimeout(r, 300));
      return { dot: !!document.querySelector('.review-toggle .ai-dot') };
    }`);
    console.log("attached:", JSON.stringify({ connected, onPage, reviewed, updated: updated?.isError, back: back && sources(back), kept: kept?.origin }));
    check(connected === true && onPage.dot, "the page connects to lemma mcp --attach with the address it prints");
    check(inserted?.results?.[0]?.result === "42 m" && updated?.isError === false, "the AI client inserts and edits regions of the open page");
    check(
      onPage.panel && onPage.drafts.length === 2 && onPage.drafts.includes(target?.id) && onPage.framed === 2 && onPage.value.includes("= 42 m"),
      "its changes appear at once, as drafts in the review queue",
    );
    check(onPage.undo === "Undo AI edit (Ctrl+Z)", "an AI change is an undo step of its own");
    check(reviewed.left === 0 && reviewed.framed === 0, "Accept and Reject clear the queue");
    check(back && sources(back) === original && !back.origin, "Reject puts back the text the AI replaced");
    check(kept?.origin?.type === "ai" && kept?.origin?.accepted === true && regions1.length === read0.pages[0].regions.length + 1, "Accept keeps the box it added, marked reviewed");
    check(!after.dot, "the page notices when the AI client stops");
  }

  // 34. Teacher tools (SPEC-011 §8): an answer box checks the student's value against a hashed
  //     answer (any unit of the right kind; a wrong kind is named; rounding is told apart), tries
  //     are counted, and Exam mode locked with a password stays on and hides the answer settings.
  const teacher = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const until = async (f, ms = 5000) => { const t = Date.now(); while (!f() && Date.now() - t < ms) await wait(50); return f(); };
    const setValue = (el, v) => {
      const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, v);
      el.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const before = new Set([...document.querySelectorAll('.frame.math')].map(f => f.dataset.box));
    [...document.querySelectorAll('.add button')].find(b => b.textContent.includes('Calculation')).click();
    await wait(200);
    const frame = [...document.querySelectorAll('.frame.math')].find(f => !before.has(f.dataset.box));
    const box = frame.dataset.box;
    const q = (s) => document.querySelector('[data-box="' + box + '"] ' + s);
    const typeIn = async (text) => { setValue(q('textarea'), text); await wait(300); };
    await typeIn('F_r = 2 kN · 5');
    frame.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    await wait(100);
    q('.set-answer').click();
    await until(() => document.querySelector('.modal'));
    const nameGuess = document.querySelector('.answer-name').value;
    setValue(document.querySelector('.answer-expected'), '10 kN');
    setValue(document.querySelector('.answer-attempts'), '5');
    document.querySelector('.modal .primary').click();
    await until(() => q('.answer-strip'));
    const verdicts = [];
    for (const t of ['F_r = 2 kN · 4', 'F_r = 10 m', 'F_r = 10.4 kN', 'F_r = 10000 N']) {
      await typeIn(t);
      const old = q('.answer-verdict')?.textContent;
      q('.answer-check').click();
      await until(() => q('.answer-check') && !q('.answer-check').disabled && q('.answer-verdict')?.textContent !== old);
      verdicts.push(q('.answer-verdict').textContent);
    }
    const left = q('.answer-left')?.textContent;
    // Lock Exam mode.
    const examBtn = () => document.querySelector('.exam-toggle');
    if (examBtn().getAttribute('aria-pressed') !== 'true') examBtn().click();
    await wait(100);
    document.querySelector('.lock-exam').click();
    await until(() => document.querySelector('.lock-password'));
    setValue(document.querySelector('.lock-password'), 'short');
    setValue(document.querySelector('.lock-again'), 'short');
    document.querySelector('.modal .primary').click();
    await wait(100);
    const weak = document.querySelector('.modal-error')?.textContent ?? null;
    setValue(document.querySelector('.lock-password'), 'correct horse battery staple');
    setValue(document.querySelector('.lock-again'), 'correct horse battery staple');
    document.querySelector('.modal .primary').click();
    await until(() => !document.querySelector('.modal'));
    const locked = { label: examBtn().textContent, answerEdit: !!q('.set-answer'), lockBtn: !!document.querySelector('.lock-exam') };
    // Saved and opened again: the answer box and the lock come back.
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'exam.lemma');
    await wait(400);
    const reopened = { strip: !!q('.answer-strip'), left: q('.answer-left')?.textContent, verdict: q('.answer-verdict')?.textContent, label: examBtn().textContent };
    // Unlocking needs the password.
    examBtn().click();
    await until(() => document.querySelector('.lock-password'));
    setValue(document.querySelector('.lock-password'), 'wrong password here');
    document.querySelector('.modal .primary').click();
    await until(() => document.querySelector('.modal-error'));
    const wrong = { error: document.querySelector('.modal-error')?.textContent, stillOn: examBtn().getAttribute('aria-pressed') };
    setValue(document.querySelector('.lock-password'), 'correct horse battery staple');
    document.querySelector('.modal .primary').click();
    await until(() => !document.querySelector('.modal'));
    const unlocked = { label: examBtn().textContent, on: examBtn().getAttribute('aria-pressed') };
    examBtn().click();
    await wait(100);
    return { nameGuess, verdicts, left, weak, locked, reopened, wrong, unlocked, exam: examBtn().getAttribute('aria-pressed') };
  }`);
  console.log("teacher tools:", JSON.stringify(teacher));
  check(teacher.nameGuess === "F_r", "the answer dialog suggests the name the box defines");
  check(
    teacher.verdicts[0] === "✗ Not right yet" &&
      teacher.verdicts[1] === "✗ Your answer is a length, expected a force" &&
      teacher.verdicts[2]?.startsWith("≈ Nearly") &&
      teacher.verdicts[3] === "✓ Correct",
    "Check marks a wrong value, names a wrong kind of quantity, tells rounding apart, and accepts any unit",
  );
  check(teacher.left === "1 try left", "tries are counted");
  check(teacher.weak === "Use at least 12 characters, or 4 words.", "a weak lock password is refused");
  check(teacher.locked.label === "Exam 🔒" && !teacher.locked.answerEdit && !teacher.locked.lockBtn, "locked: Exam mode shows the lock, and answer settings are hidden");
  check(teacher.reopened.strip && teacher.reopened.left === "1 try left" && teacher.reopened.verdict === "✓ Correct" && teacher.reopened.label === "Exam 🔒", "the answer box, its tries and the lock are saved in the file");
  check(teacher.wrong.error === "That is not the password." && teacher.wrong.stillOn === "true", "a wrong password does not unlock");
  check(teacher.unlocked.label === "Exam" && teacher.unlocked.on === "true" && teacher.exam === "false", "the password unlocks; Exam mode then turns off as usual");

  // 35. A symbolic line (`… ->`): the page has no Python, so it is marked I-SYMBOLIC (an info note
  //     linking to Help), not an error, and the lines after it still work.
  const symbolic = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const setValue = (el, v) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(el, v);
      el.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const before = new Set([...document.querySelectorAll('.frame.math')].map(f => f.dataset.box));
    [...document.querySelectorAll('.add button')].find(b => b.textContent.includes('Calculation')).click();
    await wait(200);
    const frame = [...document.querySelectorAll('.frame.math')].find(f => !before.has(f.dataset.box));
    setValue(frame.querySelector('textarea'), 'expand((x + 1)²) ->\\n2 m · 3 ==');
    await wait(400);
    const notes = [...frame.querySelectorAll('.note')].map(n => ({ cls: n.className, code: n.querySelector('.code')?.textContent }));
    const results = [...frame.querySelectorAll('.res')].map(r => r.textContent);
    return { notes, results };
  }`);
  console.log("symbolic line:", JSON.stringify(symbolic));
  check(
    symbolic.notes.length === 1 && symbolic.notes[0].cls.includes("info") && symbolic.notes[0].code === "I-SYMBOLIC",
    "a symbolic line is an info note (I-SYMBOLIC), not an error",
  );
  check(symbolic.results.some((t) => t.includes("6 m")), "the line after a symbolic line is evaluated");

  // 36. Teacher tools, second part (SPEC-011 §8.2–8.4): a formula answer (any equal formula) with a
  //     guided answer opened by a release code, a multiple-choice answer on a text box, Sign and
  //     lock (locked boxes refuse edits; the banner says signed), Submit, and all of it saved.
  const teacher2 = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const until = async (f, ms = 15000) => { const t = Date.now(); while (!f() && Date.now() - t < ms) await wait(50); return f(); };
    const setValue = (el, v) => {
      const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, v);
      el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }));
    };
    const modal = () => document.querySelector('.modal');
    const primary = () => document.querySelector('.modal .primary').click();
    const menu = async (label) => {
      document.querySelector('.teacher-menu > button').click();
      await wait(50);
      [...document.querySelectorAll('.teacher-menu .file-pop button')].find(b => b.textContent.includes(label)).click();
    };
    const signedIn = document.querySelector('.teacher-menu > button').textContent.includes('✓');
    const newFrame = async (kind, label) => {
      const before = new Set([...document.querySelectorAll('.frame')].map(f => f.dataset.box));
      [...document.querySelectorAll('.add button')].find(b => b.textContent.includes(label)).click();
      await wait(200);
      return [...document.querySelectorAll('.frame.' + kind)].find(f => !before.has(f.dataset.box));
    };
    const verdictAfter = async (q) => {
      const old = q('.answer-verdict')?.textContent;
      q('.answer-check').click();
      await until(() => q('.answer-verdict') && q('.answer-verdict').textContent !== old && !q('.answer-check').disabled);
      return q('.answer-verdict').textContent;
    };
    // 1. A formula answer, with a guided answer released by a code.
    const frame = await newFrame('math', 'Calculation');
    const box = frame.dataset.box;
    const q = (s) => document.querySelector('[data-box="' + box + '"] ' + s);
    const qa = (s) => document.querySelectorAll('[data-box="' + box + '"] ' + s);
    const typeIn = async (text) => { setValue(q('textarea'), text); await wait(300); };
    await typeIn('f(t) = t² + 2t + 1');
    frame.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    await wait(100);
    q('.set-answer').click();
    await until(modal);
    [...document.querySelectorAll('.answer-kind button')].find(b => b.textContent === 'A formula').click();
    await wait(50);
    const fname = document.querySelector('.answer-name').value;
    setValue(document.querySelector('.answer-params'), 'x');
    setValue(document.querySelector('.answer-expected'), '(x + 1)²');
    setValue(document.querySelector('.guide-steps'), 'Expand the square.\\n\\nCollect the terms.');
    setValue(document.querySelector('.guide-policy'), 'on-code');
    await wait(50);
    primary();
    await until(() => document.querySelector('.release-code-shown'));
    const code = document.querySelector('.release-code-shown').textContent;
    primary();
    await until(() => !modal());
    const formula = [await verdictAfter(q)];
    await typeIn('f(t) = t² + 1');
    formula.push(await verdictAfter(q));
    await typeIn('f(t) = t² + 2t + 1');
    // 2. Multiple choice on a text box.
    const tframe = await newFrame('text', 'Text');
    const tbox = tframe.dataset.box;
    const tq = (s) => document.querySelector('[data-box="' + tbox + '"] ' + s);
    setValue(tq('textarea'), 'Which number is prime?');
    tframe.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    await wait(100);
    tq('.set-answer').click();
    await until(modal);
    const onlyChoice = !document.querySelector('.answer-kind');
    setValue(document.querySelector('.answer-options'), '4\\n6\\n7');
    setValue(document.querySelector('.answer-correct'), '3');
    setValue(document.querySelector('.answer-attempts'), '3');
    primary();
    await until(() => tq('.answer-strip'));
    const radios = () => document.querySelectorAll('[data-box="' + tbox + '"] input[type=radio]');
    radios()[0].click();
    await wait(50);
    const choice = [await verdictAfter(tq)];
    radios()[2].click();
    await wait(50);
    choice.push(await verdictAfter(tq));
    // 3. Sign and lock, then sign out.
    await menu('Sign and lock');
    await until(() => modal()?.querySelector('h2')?.textContent === 'Signed and locked');
    primary();
    await until(() => document.querySelector('.sign-banner.ok'));
    const signed = document.querySelector('.sign-banner').textContent;
    await menu('Sign out');
    await wait(200);
    const lockedFrame = document.querySelector('.frame.math.locked');
    const lockedText = lockedFrame.querySelector('textarea').value;
    const locked = { badge: !!lockedFrame.querySelector('.lock-badge'), close: !!lockedFrame.querySelector('.frame-close'), readOnly: lockedFrame.querySelector('textarea').readOnly, answerBtn: !!q('.set-answer') };
    setValue(lockedFrame.querySelector('textarea'), 'L = 999 m');
    await wait(500);
    const stillSigned = !!document.querySelector('.sign-banner.ok');
    // 4. The student opens the guided answer with the code.
    const sealedBefore = !q('.guide-step') && !!q('.guide-code');
    q('.guide-code').click();
    await until(() => document.querySelector('.release-code'));
    setValue(document.querySelector('.release-code'), 'AAAA-BBBB-CCCC-DDDD');
    primary();
    await until(() => document.querySelector('.modal-error'));
    const wrongCode = document.querySelector('.modal-error').textContent;
    setValue(document.querySelector('.release-code'), code.toLowerCase());
    primary();
    await until(() => !modal() && q('.guide-next'));
    const firstHint = q('.guide-next').textContent;
    q('.guide-next').click();
    await wait(100);
    const shown = qa('.guide-step').length;
    // 5. Submit; a later change shows.
    document.querySelector('.submit-answers').click();
    await until(() => document.querySelector('.submit-banner'));
    const submitted = document.querySelector('.submit-banner').textContent;
    await typeIn('f(t) = (t + 1)²');
    await until(() => document.querySelector('.submit-banner.changed'));
    const after = document.querySelector('.submit-banner').textContent;
    // 6. Saved and opened again.
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'worksheet.lemma');
    await until(() => document.querySelector('.sign-banner.ok'));
    const reopened = {
      signed: !!document.querySelector('.sign-banner.ok'),
      locked: !!document.querySelector('.frame.math.locked .lock-badge'),
      lockedText: document.querySelector('.frame.math.locked textarea').value === lockedText,
      steps: qa('.guide-step').length,
      choice: tq('input[type=radio]:checked') === radios()[2],
      changedAfterSubmit: !!document.querySelector('.submit-banner.changed'),
      teacher: document.querySelector('.teacher-menu > button').textContent.includes('✓'),
    };
    return { signedIn, fname, code, formula, onlyChoice, choice, signed, locked, stillSigned, sealedBefore, wrongCode, firstHint, shown, submitted, after, reopened };
  }`);
  console.log("teacher tools 2:", JSON.stringify(teacher2));
  check(teacher2.signedIn, "unlocking Exam mode with the teacher password signs the teacher in");
  check(teacher2.fname === "f" && teacher2.formula[0] === "✓ Correct" && teacher2.formula[1] === "✗ Not equivalent to the expected formula", "a formula answer accepts an equal formula (t² + 2t + 1 for (x + 1)²) and refuses another");
  check(/^[0-9A-Z]{4}(-[0-9A-Z]{4}){3}$/.test(teacher2.code), "a guide released by code shows its code once saved");
  check(teacher2.onlyChoice && teacher2.choice[0] === "✗ Not right yet" && teacher2.choice[1] === "✓ Correct", "a text box holds a multiple-choice answer");
  check(teacher2.signed.includes("Signed by the teacher (your key)"), "Sign and lock: the banner says signed, with the teacher's own key");
  check(teacher2.locked.badge && !teacher2.locked.close && teacher2.locked.readOnly && !teacher2.locked.answerBtn && teacher2.stillSigned, "signed out: locked boxes can't be edited or deleted, answers can't be set, and typing changes nothing");
  check(teacher2.sealedBefore && teacher2.wrongCode === "That code does not open this guided answer." && teacher2.firstHint.startsWith("Show the first hint (2 left)") && teacher2.shown === 1, "the guide is sealed until the right code, then shows one step at a time");
  check(teacher2.submitted.startsWith("Submitted") && teacher2.after.includes("changed after submission"), "Submit records a snapshot, and a later change shows");
  check(Object.entries(teacher2.reopened).every(([k, v]) => (k === "teacher" ? v === false : v === true || v === 1)), "saved and opened again: signature, locks, the opened guide, the pick and the submission come back; the teacher is signed out");

  // 37. Geometry and proofs (SPEC-011 §2–§7): the "Triangle proof" example. Dragging C moves what
  //     is built on it and the measures in the calculation below; the proof is finished with
  //     click-to-insert and checked; renaming C renames it in the proof; a segment drawn with the
  //     tool makes its points; all of it is saved and opened again.
  const geo = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const until = async (f, ms = 15000) => { const t = Date.now(); while (!f() && Date.now() - t < ms) await wait(50); return f(); };
    const setValue = (el, v) => {
      const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, v);
      el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }));
    };
    window.confirm = () => true;
    const selectWith = (value) => [...document.querySelectorAll('select')].find(s => [...s.options].some(o => (o.value || o.textContent) === value));
    setValue(selectWith('Triangle proof'), 'Triangle proof');
    await until(() => document.querySelector('.geometry-box'));
    [...document.querySelectorAll('[aria-label=Mode] button')].find(b => b.textContent === 'Student').click();
    await wait(300);
    const frame = () => document.querySelector('.frame.geometry');
    const svg = () => frame().querySelector('.geo-input');
    const at = (x, y) => {
      const r = svg().getBoundingClientRect();
      const k = 1000 / 26.458333;
      return { clientX: r.left + r.width / 2 + x * k, clientY: r.top + r.height / 2 - (y - 1.4) * k };
    };
    const fire = (type, p) => svg().dispatchEvent(new PointerEvent(type, { ...p, bubbles: true, pointerId: 1, isPrimary: true, button: 0 }));
    const click = async (x, y) => { fire('pointerdown', at(x, y)); fire('pointerup', at(x, y)); await wait(120); };
    const calc = () => [...document.querySelectorAll('.frame.math')].find(f => f.querySelector('textarea').value.includes('CM'));
    const results = () => [...calc().querySelectorAll('.res')].map(x => x.textContent.replace(/^Line \\d+: /, ''));
    await until(() => results().length >= 3);
    const before = results();
    const dots = frame().querySelectorAll('.g-dot').length;
    const measures = [...frame().querySelectorAll('.geo-measure code')].map(m => m.textContent);
    // Drag C from (0, 4) down to (0, 3).
    fire('pointerdown', at(0, 4));
    fire('pointermove', at(0, 3.5));
    fire('pointermove', at(0, 3));
    fire('pointerup', at(0, 3));
    await until(() => results()[0] !== before[0]);
    const after = results();
    // M is still the midpoint: its dot halfway between A's and B's.
    const dot = (label) => {
      const t = [...frame().querySelectorAll('.g-label')].find(l => l.textContent === label);
      return [Number(t.getAttribute('x')) - 6, Number(t.getAttribute('y')) + 7];
    };
    const [A, B, M] = [dot('A'), dot('B'), dot('M')];
    const midpoint = Math.abs((A[0] + B[0]) / 2 - M[0]) < 0.01 && Math.abs((A[1] + B[1]) / 2 - M[1]) < 0.01;

    // Finish the proof.
    const proof = () => document.querySelector('.proof-box');
    const rows = () => [...proof().querySelectorAll('tbody tr')];
    const addStep = async (statement, reason) => {
      proof().querySelector('.add-step').click();
      await wait(100);
      const row = rows().at(-1);
      if (statement) setValue(row.querySelector('.step-cell'), statement);
      await wait(50);
      setValue(row.querySelector('.proof-reason'), reason);
      await wait(80);
      return row;
    };
    await addStep('AC ≅ BC', 'given:gv2');
    proof().querySelector('.add-step').click();
    await wait(100);
    const cell = rows().at(-1).querySelector('.step-cell');
    cell.focus();
    await click(0, 1.5); // segment CM, with the caret kept in the cell
    document.execCommand('insertText', false, ' ≅ ');
    await click(0, 1.0);
    const inserted = cell.value;
    const stillFocused = document.activeElement === cell;
    setValue(rows().at(-1).querySelector('.proof-reason'), 'theorem:reflexive');
    await wait(80);
    await addStep('△BMC ≅ △AMC', 'theorem:sss');
    proof().querySelector('.proof-check').click();
    await wait(200);
    const badges = [...proof().querySelectorAll('.proof-badge')].map(b => b.textContent).join('');
    const status = proof().querySelector('.proof-status').textContent;
    // A wrong reason is ✗, with a hint one click away.
    setValue(rows().at(-1).querySelector('.proof-reason'), 'theorem:vertical-angles');
    proof().querySelector('.proof-check').click();
    await wait(200);
    const wrong = proof().querySelector('.proof-badge.bad');
    wrong?.click();
    await wait(80);
    const feedback = proof().querySelector('.proof-feedback')?.textContent ?? '';
    setValue(rows().at(-1).querySelector('.proof-reason'), 'theorem:sss');
    await wait(80);

    // Rename C to P: the proof follows.
    cell.blur();
    await click(0, 3);
    const rename = frame().querySelector('.geo-rename');
    setValue(rename, 'P');
    rename.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await wait(200);
    const renamed = { given: proof().querySelector('.given-cell:nth-of-type(1)') ? [...proof().querySelectorAll('.given-cell')].map(i => i.value) : [], prove: proof().querySelector('.prove-cell').value, step: rows()[3].querySelector('.step-cell').value };

    // The segment tool makes its two points and the segment.
    frame().querySelector('.tool-segment').click();
    await wait(50);
    await click(-4, 5.5);
    await click(4, 5.5);
    const labels = [...frame().querySelectorAll('.g-label')].map(l => l.textContent).join(',');
    const segs = frame().querySelectorAll('.g-seg:not(.thin)').length;

    // Saved and opened again.
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'triangle.lemma');
    await until(() => document.querySelector('.geometry-box .g-label'));
    await wait(300);
    const reopened = {
      labels: [...frame().querySelectorAll('.g-label')].map(l => l.textContent).join(','),
      steps: rows().length,
      prove: proof().querySelector('.prove-cell').value,
      h: results()[0],
    };
    return { dots, measures, before, after, midpoint, inserted, stillFocused, badges, status, feedback, renamed, labels, segs, reopened };
  }`);
  console.log("geometry:", JSON.stringify(geo));
  check(geo.dots === 4 && geo.measures.join() === "CM,m∠ACB,AB", "the example figure draws its points and lists its measures");
  check(geo.before[0].startsWith("= 40 mm") && geo.after[0].startsWith("= 30 mm") && geo.after[1].startsWith("= 90°") && geo.midpoint, "dragging C moves what is built on it (M stays the midpoint) and the calculation using CM follows");
  check(geo.inserted === "CM ≅ CM" && geo.stillFocused, "clicking the figure while a proof cell has the caret writes the part's name there, and the caret stays");
  check(geo.badges === "✓✓✓✓✓" && geo.status.includes("Proof complete"), "the finished proof checks: every step ✓ and complete");
  check(geo.feedback.includes("needs another look") || geo.feedback.includes("Vertical Angles"), "a wrong reason is ✗ with feedback on request");
  check(geo.renamed.given[1] === "AP ≅ BP" && geo.renamed.prove === "△AMP ≅ △BMP" && geo.renamed.step === "PM ≅ PM", "renaming a point renames it in the proof");
  check(geo.labels.split(",").length === 6 && geo.segs === 6, "the segment tool makes its two points and the segment");
  check(geo.reopened.labels === geo.labels && geo.reopened.steps === 5 && geo.reopened.prove === "△AMP ≅ △BMP" && geo.reopened.h.startsWith("= 30 mm"), "saved and opened again: the figure, the proof and the measures come back");

  // 38. The page as paper (stage 39): click the empty page and type to start a calculation there;
  //     ▢ gives a box a frame (saved); a proof cell turns ~= into ≅ as you type; the palette's
  //     Geometry menu writes △ into the proof cell written in last.
  const paper = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const setValue = (el, v) => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v);
      el.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const canvas = document.querySelector('.canvas');
    const before = new Set([...document.querySelectorAll('.frame.math')].map(f => f.dataset.box));
    const r = canvas.getBoundingClientRect();
    const height = canvas.offsetHeight;
    canvas.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: r.left + 900, clientY: r.top + height - 200 }));
    await wait(80);
    const cursor = !!document.querySelector('.page-cursor');
    canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'q', bubbles: true }));
    await wait(200);
    const made = [...document.querySelectorAll('.frame.math')].find(f => !before.has(f.dataset.box));
    const typed = made?.querySelector('textarea').value;
    const at = made ? [parseFloat(made.style.left), parseFloat(made.style.top)] : null;
    const unframed = made ? getComputedStyle(made).backgroundColor : '';
    made?.querySelector('.frame-toggle').click();
    await wait(80);
    const framed = made?.classList.contains('framed');
    const id = made?.dataset.box;
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'paper.lemma');
    await wait(500);
    const reopened = document.querySelector('.frame[data-box="' + id + '"]')?.classList.contains('framed');
    // A proof cell: shortcuts become symbols.
    const cell = document.querySelector('.proof-box .step-cell');
    cell.focus();
    setValue(cell, 'CM ~=');
    await wait(80);
    const symbol = cell.value;
    // The Geometry palette writes into the proof cell written in last.
    const geoMenu = [...document.querySelectorAll('.pmenu > button')].find(b => b.textContent.startsWith('Geometry'));
    geoMenu.click();
    await wait(80);
    [...document.querySelectorAll('.pmenu-pop [role=menuitem]')].find(b => b.textContent === '△').click();
    await wait(80);
    return { cursor, typed, at, unframed, framed, reopened, symbol, palette: cell.value };
  }`);
  console.log("paper:", JSON.stringify(paper));
  check(paper.cursor && paper.typed === "q" && paper.at && paper.at[0] > 800, "click the empty page and type: a calculation starts where you clicked");
  check(paper.unframed === "rgba(0, 0, 0, 0)" && paper.framed && paper.reopened, "a calculation has no box by default; ▢ frames it, and that is saved");
  check(paper.symbol === "CM ≅" && paper.palette.endsWith("△"), "a proof cell turns ~= into ≅ as you type, and the Geometry palette writes △ into it");

  // 39. Constraints and dimensions (stage 40): fix A, keep AM level and CA = BC; the dimension
  //     tool sets CM to 5 cm (the calculation follows); clicking the value on the figure changes
  //     it; dragging B keeps every constraint; a conflicting one is refused; all of it is saved.
  const cons = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const until = async (f, ms = 15000) => { const t = Date.now(); while (!f() && Date.now() - t < ms) await wait(50); return f(); };
    const setValue = (el, v) => {
      const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, v);
      el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }));
    };
    window.confirm = () => true;
    const selectWith = (value) => [...document.querySelectorAll('select')].find(s => [...s.options].some(o => (o.value || o.textContent) === value));
    setValue(selectWith('Triangle proof'), 'Triangle proof');
    await until(() => document.querySelector('.geometry-box'));
    await wait(300);
    const frame = () => document.querySelector('.frame.geometry');
    const svg = () => frame().querySelector('.geo-input');
    const at = (x, y) => {
      const r = svg().getBoundingClientRect();
      const k = 1000 / 26.458333;
      return { clientX: r.left + r.width / 2 + x * k, clientY: r.top + r.height / 2 - (y - 1.4) * k };
    };
    const fire = (type, p) => svg().dispatchEvent(new PointerEvent(type, { ...p, bubbles: true, pointerId: 1, isPrimary: true, button: 0 }));
    const click = async (x, y) => { fire('pointerdown', at(x, y)); fire('pointerup', at(x, y)); await wait(150); };
    const tool = async (id) => { frame().querySelector('.tool-' + id).click(); await wait(60); };
    const chips = () => [...frame().querySelectorAll('.geo-constraint')].map(c => c.textContent.replace(/×$/, ''));
    const hint = () => frame().querySelector('.geo-hint').textContent;
    const calc = () => [...document.querySelectorAll('.frame.math')].find(f => f.querySelector('textarea').value.includes('CM'));
    const results = () => [...calc().querySelectorAll('.res')].map(x => x.textContent.replace(/^Line \\d+: /, ''));
    const dot = (label) => {
      const t = [...frame().querySelectorAll('.g-label')].find(l => l.textContent === label);
      return [Number(t.getAttribute('x')), Number(t.getAttribute('y'))];
    };
    await until(() => results().length >= 3);
    await tool('c-fixed');
    await click(-3, 0);
    await tool('c-horizontal');
    await click(-1.5, 0);
    await tool('c-equal');
    await click(-1.5, 2);
    await click(1.5, 2);
    const added = chips();
    const marks = [...frame().querySelectorAll('.g-label.g-constraint')].map(l => l.textContent).sort().join('');
    // The dimension tool on CM: the value to type starts at its size now.
    await tool('dimension');
    await click(0, 2);
    const input = await until(() => frame().querySelector('.geo-dimension-value'));
    const prefilled = input.value;
    setValue(input, '5 cm');
    frame().querySelector('.geo-dimension button[type=submit]').click();
    await until(() => results()[0]?.startsWith('= 50 mm'), 5000);
    const set5 = results()[0];
    const dimLabel = [...frame().querySelectorAll('.g-label.g-dim')].map(l => l.textContent).join();
    // Click the value on the figure to change it.
    await tool('move');
    const lab = [...frame().querySelectorAll('.g-label.g-dim')][0];
    const r = svg().getBoundingClientRect();
    const p = { clientX: r.left + Number(lab.getAttribute('x')) + 6, clientY: r.top + Number(lab.getAttribute('y')) - 4 };
    fire('pointerdown', p);
    fire('pointerup', p);
    const input2 = await until(() => frame().querySelector('.geo-dimension-value'));
    setValue(input2, '45 mm');
    input2.form.requestSubmit();
    await until(() => results()[0]?.startsWith('= 45 mm'), 5000);
    const set45 = results()[0];
    // Drag B up and right: A stays, B stays level with it, C stays on top.
    const A0 = dot('A');
    fire('pointerdown', at(3, 0));
    fire('pointermove', at(3.5, 0.5));
    fire('pointermove', at(4, 1));
    fire('pointerup', at(4, 1));
    await wait(300);
    const [A1, B1, C1, M1] = ['A', 'B', 'C', 'M'].map(dot);
    const dragged = { aStays: Math.abs(A1[0] - A0[0]) < 0.6 && Math.abs(A1[1] - A0[1]) < 0.6, level: Math.abs(A1[1] - B1[1]) < 0.6, moved: B1[0] > A0[0] + 200, above: Math.abs(C1[0] - M1[0]) < 0.6, cm: results()[0] };
    // A conflicting constraint is refused.
    await tool('c-vertical');
    await click(-1, 0);
    await wait(100);
    const refused = hint();
    const count = chips().length;
    // Saved and opened again.
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'constraints.lemma');
    await until(() => document.querySelector('.geometry-box .g-label'));
    await wait(300);
    return { added, marks, prefilled, set5, dimLabel, set45, dragged, refused, count, reopened: chips(), h: results()[0] };
  }`);
  console.log("constraints:", JSON.stringify(cons));
  check(cons.added.join("|") === "A fixed|AM horizontal|CA = BC" && cons.marks.includes("H") && cons.marks.includes("="), "constraint tools: fix a point, keep a segment level, keep two equal; their marks are drawn");
  check(cons.prefilled === "4 cm" && cons.set5.startsWith("= 50 mm") && cons.dimLabel === "5 cm", "the dimension tool sets CM to 5 cm by typing it; the figure and the calculation follow");
  check(cons.set45.startsWith("= 45 mm"), "clicking a dimension's value on the figure changes it (45 mm in a figure in cm)");
  check(cons.dragged.aStays && cons.dragged.level && cons.dragged.moved && cons.dragged.above && cons.dragged.cm.startsWith("= 45 mm"), "dragging B keeps every constraint: A fixed, AB level, C over M, CM = 4.5 cm");
  check(cons.refused === "Can't add AM vertical: it conflicts with AM horizontal." && cons.count === 4, "a constraint that conflicts is refused, saying with what");
  check(cons.reopened.join("|") === cons.added.concat(["CM = 4.5 cm"]).join("|") && cons.h.startsWith("= 45 mm"), "saved and opened again: the constraints and the dimension come back");

  // 40. Labels and notes (stage 41): write 50 at ∠ACB (it shows 50°), show CM's size, drag the
  //     label A off the line it sat on; all of it is saved.
  const notes = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const until = async (f, ms = 15000) => { const t = Date.now(); while (!f() && Date.now() - t < ms) await wait(50); return f(); };
    const setValue = (el, v) => {
      const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, v);
      el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }));
    };
    window.confirm = () => true;
    const selectWith = (value) => [...document.querySelectorAll('select')].find(s => [...s.options].some(o => (o.value || o.textContent) === value));
    setValue(selectWith('Triangle proof'), 'Triangle proof');
    await until(() => document.querySelector('.geometry-box'));
    await wait(300);
    document.activeElement?.blur?.();
    const frame = () => document.querySelector('.frame.geometry');
    const svg = () => frame().querySelector('.geo-input');
    const at = (x, y) => {
      const r = svg().getBoundingClientRect();
      const k = 1000 / 26.458333;
      return { clientX: r.left + r.width / 2 + x * k, clientY: r.top + r.height / 2 - (y - 1.4) * k };
    };
    const fire = (type, p) => svg().dispatchEvent(new PointerEvent(type, { ...p, bubbles: true, pointerId: 1, isPrimary: true, button: 0 }));
    const click = async (x, y) => { fire('pointerdown', at(x, y)); fire('pointerup', at(x, y)); await wait(150); };
    const noteLabels = () => [...frame().querySelectorAll('.g-label.g-note')].map(l => l.textContent);
    const label = (text) => [...frame().querySelectorAll('.g-label')].find(l => l.textContent === text && !l.classList.contains('g-note'));
    const xy = (el) => [Number(el.getAttribute('x')), Number(el.getAttribute('y'))];
    const dotOf = () => [...frame().querySelectorAll('.g-dot')].map(d => d.getAttribute('cx') + ',' + d.getAttribute('cy')).join(' ');
    // ∠ACB: click inside it, near C.
    await click(-0.25, 3.24);
    const selected = frame().querySelector('.geo-selected')?.textContent ?? '';
    const note = await until(() => frame().querySelector('.geo-note'));
    setValue(note, '50');
    note.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await wait(150);
    const angleNote = noteLabels();
    // CM: show its size.
    await click(0, 2);
    frame().querySelector('.geo-show-size input').click();
    await wait(150);
    const sizes = noteLabels();
    // Drag the label A up and to the right; the point stays.
    const dots = dotOf();
    const A0 = xy(label('A'));
    const r = svg().getBoundingClientRect();
    const p0 = { clientX: r.left + A0[0] + 3, clientY: r.top + A0[1] - 5 };
    fire('pointerdown', p0);
    fire('pointermove', { clientX: p0.clientX + 10, clientY: p0.clientY - 5 });
    fire('pointermove', { clientX: p0.clientX + 24, clientY: p0.clientY - 12 });
    fire('pointerup', { clientX: p0.clientX + 24, clientY: p0.clientY - 12 });
    await wait(150);
    const A1 = xy(label('A'));
    const pointStayed = dotOf() === dots;
    const b64 = await window.lemmaPlayground.exportFile();
    await window.lemmaPlayground.importFile(b64, 'notes.lemma');
    await until(() => document.querySelector('.geometry-box .g-label'));
    await wait(300);
    return { selected, angleNote, sizes, moved: [A1[0] - A0[0], A1[1] - A0[1]], pointStayed, reopened: { notes: noteLabels(), A: xy(label('A')) }, A1 };
  }`);
  console.log("notes:", JSON.stringify(notes));
  check(notes.selected.startsWith("angle") && notes.angleNote.includes("50°"), "a number written at an angle shows as degrees on the figure");
  check(notes.sizes.includes("4 cm") && notes.sizes.includes("50°"), "an angle's or segment's size can be written on the figure");
  check(notes.moved[0] === 24 && notes.moved[1] === -12 && notes.pointStayed, "a label drags away from the line it sat on; the point stays");
  check(notes.reopened.notes.join() === notes.sizes.join() && notes.reopened.A.join() === notes.A1.join(), "saved and opened again: notes, sizes and moved labels come back");

  // 41. Handwriting (stage 42): ✎ Write, two strokes and a highlight; the eraser takes one,
  //     Ctrl+Z brings it back; Esc stops writing (clicks reach the page again); saved as the
  //     stroke stream and opened again; the print view draws the ink.
  const ink = await run(`async () => {
    const wait = (ms) => new Promise(r => setTimeout(r, ms));
    const until = async (f, ms = 15000) => { const t = Date.now(); while (!f() && Date.now() - t < ms) await wait(50); return f(); };
    window.confirm = () => true;
    const layer = () => document.querySelector('.ink-layer');
    const write = [...document.querySelectorAll('button')].find(b => b.textContent.includes('Write'));
    write.click();
    await wait(100);
    const inking = layer().classList.contains('inking') && write.getAttribute('aria-pressed') === 'true';
    const r = () => layer().getBoundingClientRect();
    const fire = (type, x, y, id = 1) => layer().dispatchEvent(new PointerEvent(type, { clientX: r().left + x, clientY: r().top + y, bubbles: true, pointerId: id, isPrimary: true, button: 0, pointerType: 'mouse' }));
    const stroke = async (pts) => { fire('pointerdown', ...pts[0]); for (const p of pts.slice(1)) fire('pointermove', ...p); fire('pointerup', ...pts.at(-1)); await wait(80); };
    await stroke([[300, 1400], [320, 1420], [360, 1410], [400, 1440]]);
    await stroke([[300, 1500], [340, 1520], [380, 1500]]);
    [...document.querySelectorAll('.ink-tool')].find(b => b.textContent.includes('Highlighter')).click();
    await wait(50);
    await stroke([[280, 1600], [420, 1600]]);
    const drawn = document.querySelectorAll('.ink-layer .ink-stroke').length;
    const highlight = document.querySelectorAll('.ink-layer .ink-stroke.highlighter').length;
    [...document.querySelectorAll('.ink-tool')].find(b => b.textContent.includes('Eraser')).click();
    await wait(50);
    await stroke([[340, 1490], [340, 1530]]);
    const erased = document.querySelectorAll('.ink-layer .ink-stroke').length;
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true }));
    await wait(100);
    const undone = document.querySelectorAll('.ink-layer .ink-stroke').length;
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await wait(100);
    const stopped = !layer().classList.contains('inking') && !document.querySelector('.ink-bar') && getComputedStyle(layer()).pointerEvents === 'none';
    const label = layer().getAttribute('aria-label');
    const before = [...document.querySelectorAll('.ink-layer .ink-stroke')].map(p => p.getAttribute('d')).join('|');
    const b64 = await window.lemmaPlayground.exportFile();
    const bytes = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
    const hasStream = new TextDecoder('latin1').decode(bytes).includes('.strokes');
    await window.lemmaPlayground.importFile(b64, 'ink.lemma');
    await until(() => document.querySelectorAll('.ink-layer .ink-stroke').length === 3);
    await wait(200);
    const after = [...document.querySelectorAll('.ink-layer .ink-stroke')].map(p => p.getAttribute('d')).join('|');
    const printed = document.querySelectorAll('.print-view .p-ink .ink-stroke').length;
    return { inking, drawn, highlight, erased, undone, stopped, label, hasStream, same: before === after, printed };
  }`);
  console.log("ink:", JSON.stringify(ink));
  check(ink.inking && ink.drawn === 3 && ink.highlight === 1, "✎ Write: the pen and the highlighter draw on the page");
  check(ink.erased === 2 && ink.undone === 3, "the eraser takes a stroke away, and Ctrl+Z brings it back");
  check(ink.stopped && ink.label === "Handwriting: 3 strokes", "Esc stops writing; the page takes clicks again, and the ink is announced");
  check(ink.hasStream && ink.same, "saved as the stroke stream and opened again: the same strokes");
  check(ink.printed === 3, "the print view draws the handwriting");

  ws.close();
  for (const p of problems) console.log("console error:", p);
  check(problems.length === 0, "no console errors");
} finally {
  // Ask the browser to quit (all its processes, so the profile folder is released), then make sure.
  try {
    const { webSocketDebuggerUrl } = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
    const browserWs = new WebSocket(webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
      browserWs.onopen = resolve;
      browserWs.onerror = reject;
    });
    browserWs.send(JSON.stringify({ id: 1, method: "Browser.close" }));
    await new Promise((resolve) => proc.once("exit", resolve) && setTimeout(resolve, 3000));
  } catch {
    /* already gone */
  }
  proc.kill();
  await sleep(300);
  // The browser can hold its profile for a moment after it exits (Windows): a leftover temp
  // folder is not a test failure.
  try {
    rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  } catch (e) {
    console.log(`note: could not remove ${profile} (${e.code})`);
  }
}
if (failures.length) {
  console.error(`smoke test FAILED (${failures.length})`);
  process.exit(1);
}
console.log("smoke test passed");
