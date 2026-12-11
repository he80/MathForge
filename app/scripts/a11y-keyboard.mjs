// The keyboard paths of the accessibility test (scripts/a11y-test.mjs): everything a mouse does
// on the page can be done from the keyboard, the focus never gets lost, and screen readers hear
// results and figure parts. See docs/accessibility.md.
import { sleep } from "./cdp.mjs";

const SHIFT = 8;
const CTRL = 2;

export async function keyboard(page, { check, loadExample, examples }) {
  const { run, press, send } = page;
  const focus = (selector, index = 0) =>
    run(
      (sel, i) => {
        const el = document.querySelectorAll(sel)[i];
        if (!el) throw new Error(`no ${sel}`);
        el.focus();
      },
      selector,
      index,
    );
  const active = () =>
    run(() => {
      const a = document.activeElement;
      return { tag: a?.tagName, cls: String(a?.className ?? ""), role: a?.getAttribute("role"), text: a?.textContent?.trim().slice(0, 40), label: a?.getAttribute("aria-label") };
    });
  const exists = (selector) => run((sel) => !!document.querySelector(sel), selector);

  await loadExample(examples[0]);

  // Skip link: the first Tab stop, and it lands in the page.
  const firstStop = await run(() => {
    const all = [...document.querySelectorAll("a[href], button, input, select, textarea, [tabindex]")];
    const first = all.find((e) => e.tabIndex >= 0 && !e.disabled && !e.hidden);
    return String(first?.className ?? first?.tagName);
  });
  check(firstStop.includes("skip-link"), `the first Tab stop is "Skip to the page" (got ${firstStop})`);
  await focus(".skip-link");
  check(await run(() => getComputedStyle(document.activeElement).top !== "-40px"), "the skip link shows when it has the focus");
  await press("Enter");
  check(await run(() => !!document.activeElement?.closest(".canvas")), "Skip to the page puts the focus on the page");

  let a;
  // File menu: Enter opens it on its first item, arrows move, Escape closes and returns.
  await focus("header .file > button");
  await press("Enter");
  a = await active();
  check(a.role === "menuitem" && a.text?.startsWith("New page"), `Enter on File focuses its first item (got ${a.text})`);
  await press("ArrowDown");
  a = await active();
  check(a.text?.startsWith("Open"), `ArrowDown moves to the next item (got ${a.text})`);
  await press("End");
  a = await active();
  check(a.text?.startsWith("Print"), `End moves to the last item (got ${a.text})`);
  await press("Escape");
  a = await active();
  check(!(await exists(".file-menu")) && a.text?.startsWith("File"), "Escape closes the File menu and returns to its button");
  check(await run(() => document.querySelector("header .file > button").getAttribute("aria-expanded") === "false"), "the File button says the menu is closed");

  // A palette menu opens with ArrowDown.
  await focus(".pmenu > button");
  await press("ArrowDown");
  a = await active();
  check(a.role === "menuitem" && (await run(() => !!document.activeElement.closest(".pmenu-pop"))), "ArrowDown on a palette menu opens it on its first item");
  await press("Escape");
  check(!(await exists(".pmenu-pop")) && (await run(() => document.activeElement.closest(".pmenu") !== null)), "Escape closes the palette menu and returns to its button");

  // A result's ▾ menu.
  await focus(".unit-menu");
  await press("Enter");
  a = await active();
  check(a.role === "menuitem", `Enter on a result's ▾ focuses its first item (got ${a.role} ${a.text})`);
  await press("Escape");
  a = await active();
  check(!(await exists(".res .menu")) && a.cls.includes("unit-menu"), "Escape closes the result menu and returns to ▾");

  // Results are spoken: the caret's line, a moment after it stops moving.
  await run(() => {
    const t = document.querySelector(".frame.math textarea");
    t.focus();
    const at = t.value.split("\n").slice(0, 3).join("\n").length; // end of the third line (σ = F / A)
    t.setSelectionRange(at, at);
  });
  await sleep(1100);
  const spoken = await run(() => document.querySelector(".frame.math .editor > [aria-live]")?.textContent ?? "");
  check(spoken.includes("50 MPa"), `the caret's line is announced ("${spoken}")`);
  check(await run(() => [...document.querySelectorAll(".res .sr-only")].some((e) => e.textContent.startsWith("Line "))), "each result is labelled with its line");

  // A text box opens for editing with Enter and closes with Escape.
  await focus(".md-view");
  await press("Enter");
  a = await active();
  check(a.cls.includes("md-input"), `Enter on a text box edits it (got ${a.cls})`);
  await press("Escape");
  check(await exists(".md-view"), "Escape leaves the text box");

  // Moving and resizing a box from the keyboard.
  const left = () => run(() => parseFloat(document.querySelector(".frame").style.left));
  const x0 = await left();
  await focus(".frame .grip");
  await press("ArrowRight");
  await press("ArrowRight", SHIFT);
  check((await left()) === x0 + 110, `arrow keys on the grip move the box (${x0} → ${await left()})`);
  const width = () => run(() => Number(document.querySelector(".frame-resize").getAttribute("aria-valuenow")));
  const w0 = await width();
  await focus(".frame-resize");
  await press("ArrowRight");
  check((await width()) === w0 + 10, `arrow keys on the resize handle change the width (${w0} → ${await width()})`);

  // A dialog: focus inside, Tab stays inside, Escape returns to where it came from.
  await focus(".teacher-menu > button");
  await press("Enter");
  await press("Enter"); // "Set a teacher password…"
  check(await run(() => !!document.activeElement?.closest(".modal")), "a dialog takes the focus");
  for (let i = 0; i < 6; i++) await press("Tab");
  check(await run(() => !!document.activeElement?.closest(".modal")), "Tab stays inside the dialog");
  await press("Escape");
  a = await active();
  check(!(await exists(".modal")) && a.text?.startsWith("Teacher"), `Escape closes the dialog and returns to the Teacher button (got ${a.text})`);

  // Figures: walk the parts, hear them, move a point, measure, write a part into a line.
  await loadExample("Triangle proof");
  const said = () => run(() => document.querySelector(".geometry-box [aria-live]")?.textContent ?? "");
  await focus(".geo-canvas");
  await press("Home");
  const first = await said();
  check(/^point \S+.*1 of \d+\.$/.test(first), `Home on a figure says its first part ("${first}")`);
  let seg = "";
  for (let i = 0; i < 20 && !seg.startsWith("segment"); i++) {
    await press("ArrowRight");
    seg = await said();
  }
  check(/^segment \S+, [\d.]+ (mm|cm|m|in)/.test(seg), `walking reaches a segment with its length ("${seg}")`);
  // Back to the first point, then move it.
  await press("Home");
  const measures = () => run(() => [...document.querySelectorAll(".geo-measure")].map((e) => e.textContent).join(" "));
  const m0 = await measures();
  await press("ArrowRight", SHIFT | CTRL);
  await press("ArrowUp", SHIFT | CTRL);
  check((await measures()) !== m0, "Shift+arrows move the selected point, and the measures follow");
  // Write a segment's name into the calculation: caret at the end of a new line, then Enter on it.
  await run(() => {
    const t = document.querySelector(".frame.math textarea");
    t.focus();
    t.setSelectionRange(t.value.length, t.value.length);
  });
  await press("Enter");
  await focus(".geo-canvas");
  await press("Home");
  seg = "";
  for (let i = 0; i < 20 && !seg.startsWith("segment"); i++) {
    await press("ArrowRight");
    seg = await said();
  }
  const name = seg.split(/[ ,]/)[1];
  await press("Enter");
  await sleep(200);
  const last = await run(() => document.querySelector(".frame.math textarea").value.split("\n").pop());
  check(last.trim() === name, `Enter writes the part into the line being written ("${last}" for ${name})`);
  check(await run(() => document.activeElement?.closest(".frame.math") !== null), "after Enter the focus is back in the calculation");

  // Less motion when asked.
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  const dur = await run(() => parseFloat(getComputedStyle(document.querySelector(".frame .grip")).transitionDuration));
  check(dur < 0.001, `prefers-reduced-motion turns transitions off (${dur}s)`);
  await send("Emulation.setEmulatedMedia", { features: [] });
}
