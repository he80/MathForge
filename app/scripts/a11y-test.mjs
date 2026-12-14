// Accessibility test of the single-file playground (WCAG 2.1 A and AA): runs axe-core (MPL-2.0,
// a dev dependency, never shipped) on the page in many states, light and dark, and checks the
// keyboard paths that axe can't see. See docs/accessibility.md.
//
//   node scripts/a11y-test.mjs [path-to-browser]
import { readFileSync, existsSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import { findBrowser, open, sleep } from "./cdp.mjs";

const html = fileURLToPath(new URL("../../MathForge Playground.html", import.meta.url));
if (!existsSync(html)) throw new Error(`${html} not found; run "npm run playground" first`);
const axeSource = readFileSync(fileURLToPath(new URL("../node_modules/axe-core/axe.min.js", import.meta.url)), "utf8");
const KEYBOARD_ONLY = process.env.A11Y_KEYBOARD_ONLY === "1";

const failures = [];
const check = (ok, what) => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) failures.push(what);
};

const page = await open(findBrowser(process.argv[2]), pathToFileURL(html).href);
const { run, press, send } = page;
try {
  // Wait for the engine.
  for (let i = 0; i < 100; i++) {
    if (await run(() => document.querySelectorAll(".res .value").length > 0)) break;
    await sleep(150);
  }
  await send("Runtime.evaluate", { expression: axeSource });

  /** axe on the page as it is now; returns the violations, also printed. */
  const violations = new Map();
  const audit = async (state) => {
    if (KEYBOARD_ONLY) return;
    const found = await run(async () => {
      const r = await window.axe.run(document, {
        runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"] },
        resultTypes: ["violations"],
      });
      return r.violations.map((v) => ({
        id: v.id,
        impact: v.impact,
        help: v.help,
        nodes: v.nodes.map((n) => `${n.target.join(" ")}${n.any[0]?.message ? ` (${n.any[0].message})` : ""}`),
      }));
    });
    for (const v of found) {
      const key = v.id;
      const seen = violations.get(key) ?? { ...v, nodes: new Set(), states: new Set() };
      v.nodes.forEach((n) => seen.nodes.add(n));
      seen.states.add(state);
      violations.set(key, seen);
    }
    console.log(`axe: ${state}: ${found.length ? found.map((v) => `${v.id} (${v.nodes.length})`).join(", ") : "no violations"}`);
  };

  const click = (selector, text) =>
    run(
      (sel, t) => {
        const el = [...document.querySelectorAll(sel)].find((e) => !t || e.textContent.includes(t));
        if (!el) throw new Error(`no ${sel} ${t ?? ""}`);
        el.click();
      },
      selector,
      text ?? null,
    );
  const loadExample = async (name) => {
    await run((n) => {
      const s = [...document.querySelectorAll("select")].find((x) => [...x.options].some((o) => o.value === n));
      s.value = n;
      s.dispatchEvent(new Event("change", { bubbles: true }));
    }, name);
    await sleep(700);
  };
  const examples = await run(() =>
    [...[...document.querySelectorAll("select")].find((x) => x.closest("label")?.textContent.includes("Example")).options]
      .map((o) => o.value)
      .filter(Boolean),
  );

  // ---------------------------------------------------------------- axe, state by state
  for (const scheme of ["light", "dark"]) {
    await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
    for (const ex of examples) {
      await loadExample(ex);
      await audit(`${scheme} · example ${ex}`);
    }
    await loadExample(examples[0]);
    await click("header .file > button", "File");
    await audit(`${scheme} · File menu`);
    await press("Escape");
    await click(".teacher-menu > button");
    await audit(`${scheme} · Teacher menu`);
    await press("Escape");
    await click(".pmenu > button");
    await audit(`${scheme} · palette menu`);
    await press("Escape");
    await click(".unit-menu");
    await audit(`${scheme} · result menu`);
    await press("Escape");
    await click("header button", "Help");
    await audit(`${scheme} · Help`);
    await click("header button", "Hide help");
    await click("header button", "Inputs");
    await audit(`${scheme} · Inputs`);
    await click("header button", "Inputs");
    await click("[aria-label=Mode] button", "Engineer");
    await audit(`${scheme} · Engineer mode`);
    await click("[aria-label=Mode] button", "Student");
    await click(".teacher-menu > button");
    await click(".file-pop [role=menuitem]");
    await sleep(200);
    await audit(`${scheme} · teacher password dialog`);
    await press("Escape");
    await loadExample("Triangle proof");
    await click(".proof-check");
    await sleep(300);
    await run(() => document.querySelector(".proof-badge")?.click());
    await sleep(200);
    await audit(`${scheme} · checked proof with feedback`);
    await run(() => document.querySelector(".geo-canvas").focus());
    await press("ArrowRight");
    await audit(`${scheme} · figure with a part selected`);
    // Handwriting: the tools open, a stroke on the page.
    await run(async () => {
      [...document.querySelectorAll("button")].find((b) => b.textContent.includes("Write")).click();
      await new Promise((r) => setTimeout(r, 100));
      const layer = document.querySelector(".ink-layer");
      const r = layer.getBoundingClientRect();
      const fire = (type, x, y) => layer.dispatchEvent(new PointerEvent(type, { clientX: r.left + x, clientY: r.top + y, bubbles: true, pointerId: 7, isPrimary: true, button: 0, pointerType: "mouse" }));
      fire("pointerdown", 300, 200);
      fire("pointermove", 340, 230);
      fire("pointerup", 380, 210);
      await new Promise((r) => setTimeout(r, 100));
    });
    await audit(`${scheme} · handwriting tools`);
    await run(() => [...document.querySelectorAll(".ink-bar button")].find((b) => b.textContent.trim() === "Done").click());
  }
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });

  for (const [id, v] of violations) {
    console.log(`\n${v.impact?.toUpperCase() ?? "?"} ${id}: ${v.help}\n  in: ${[...v.states].slice(0, 4).join("; ")}${v.states.size > 4 ? ` (+${v.states.size - 4})` : ""}`);
    for (const n of [...v.nodes].slice(0, 6)) console.log(`  - ${n}`);
    if (v.nodes.size > 6) console.log(`  … and ${v.nodes.size - 6} more`);
  }
  check(violations.size === 0, `axe: no WCAG 2.1 A/AA violations in ${examples.length} examples, menus, dialogs, Help, Inputs, figures, proofs and handwriting, both color schemes`);

  // ---------------------------------------------------------------- keyboard paths
  if (process.env.A11Y_AXE_ONLY !== "1") {
    const { keyboard } = await import("./a11y-keyboard.mjs");
    await keyboard(page, { check, loadExample, examples });
  }
  check(page.problems.length === 0, `no page errors${page.problems.length ? `: ${page.problems.join(" | ")}` : ""}`);
} finally {
  await page.close();
}
if (failures.length) {
  console.error(`${failures.length} check(s) failed`);
  process.exit(1);
}
console.log("accessibility test passed");
