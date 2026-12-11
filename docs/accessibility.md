# Accessibility audit (stage 38)

- **Date:** 2026-12-11
- **Standard:** WCAG 2.1, levels A and AA
- **Scope:** the app page. The playground (`MathForge Playground.html`) and the desktop app (`shell/tauri`, ADR-0008) are the same page, so this covers both. It covers every example, in light and dark colour schemes, and the menus, dialogs, Help, the Inputs panel, figures and proofs.
- **Not in scope:** exported documents (PDF, Word, LaTeX, HTML, Markdown). They carry figure descriptions as alt text (ADR-0007) and proofs as real tables; their own audit is a later task.

## How it was checked

1. **Automated rules.** [axe-core](https://github.com/dequelabs/axe-core) 4.14 runs the WCAG 2.1 A/AA rules, on the page as it really renders in a headless Chromium browser. axe-core is MPL-2.0 and a dev dependency only; it is never shipped. It runs in 36 states, 18 in each colour scheme:
   - each of the 8 examples;
   - the File, Teacher, palette and result menus open;
   - Help and the Inputs panel;
   - Engineer mode;
   - the teacher password dialog;
   - a checked proof with its feedback open;
   - a figure with a part selected.
2. **Keyboard paths.** A script works through every path below with real key events and checks where the focus goes and what screen readers are told. axe can't check any of this.
3. **Reading the code.** Every component was read for names, roles, states, focus order and live regions.

Run both checks with `npm run playground && npm run a11y` in `app/`. CI runs them on every push (the *App* job).

## What the audit found, and what changed

The baseline is the stage 36 page.

| Finding | WCAG | Fix |
|---|---|---|
| About 190 text/background pairs under 4.5:1. The worst were the box labels (1.6:1), comments (3.1:1), the accent on its soft background (4.1:1), white on the dark-mode accent (2.5:1), and units and muted text (4.0–4.3:1). | 1.4.3 | New colours, each the smallest change that reaches 4.5:1 on every background it is used on. There is a new `--on-accent` colour for text on the accent: white in light mode, dark in dark mode. Box labels are no longer faded. The grip and × appear on hover, on focus, or when the box is active. |
| Results and their buttons (▾, ▸ steps, 📈 plot) sat in an `aria-hidden` layer, so screen readers could not reach them while keyboard users could. | 4.1.2, 1.3.1 | Only the copy of the typed text is hidden now, because screen readers read the textarea itself. Each result says which line it belongs to ("Line 3: = 50 MPa"). Messages say "Error:", "Warning:" or "Note:" instead of only showing a coloured badge. |
| Menus had `role="menu"` but no menu items. Their buttons didn't say they open a menu. There were no arrow keys, and Escape didn't close the File, Teacher or palette menus. | 4.1.2, 2.1.1 | One menu pattern for all four menus (`app/src/menu.ts`): `aria-haspopup` and `aria-expanded` on the button; `menuitem` on the items; arrows, Home and End to move; Escape to close and return to the button; Enter or ArrowDown on the button to open the menu on its first item. |
| Help could not be scrolled from the keyboard. | 2.1.1 | Help is a labelled, focusable panel. |
| Text boxes could only be edited with a click. | 2.1.1 | They take the focus. Enter or F2 edits; Escape leaves. |
| Boxes could only be moved and resized by dragging. | 2.1.1 | The grip is a button: arrow keys move the box by 10 px, Shift by 100 px. The resize handle is a slider: ← and → change the width. |
| Results were silent: a screen reader heard the typed line, never its value. | 4.1.3 | A polite live region reads the result of the caret's line once typing pauses. |
| Figures were mouse-only. A screen reader got only the overall description. | 2.1.1, 1.1.1 | Figures can be walked by keyboard (see below). Each part is spoken with its size. |
| Dialogs didn't keep or return the focus. | 2.4.3 | Dialogs set `aria-modal`. The first field takes the focus, Tab stays inside, Escape cancels, and the focus returns to where it came from. |
| No way past the toolbars. | 2.4.1 | **Skip to the page** is the first Tab stop. |
| The toast appeared in a status region created at the same moment, which screen readers often miss. | 4.1.3 | The status region is always on the page. |
| Flashing results and transitions ignored *reduce motion*. | 2.3.3 (AAA, done anyway) | `prefers-reduced-motion` turns animations and transitions off. |
| Toggle buttons (Student/Engineer, Math/Text) didn't say which one is on. | 4.1.2 | `aria-pressed`. |
| Windows forced-colours mode lost the "on" state of toggles, which is drawn as a background. | 1.4.11 | Toggles use `Highlight` and `HighlightText` there. |

**Result:** axe finds no WCAG 2.1 A/AA violations in any of the 36 states, and all 27 keyboard checks pass (they include *reduce motion*).

## Keyboard

| Where | Keys |
|---|---|
| Anywhere | **Tab**/**Shift+Tab** move between controls. The first stop is **Skip to the page**. **Ctrl+Z**/**Ctrl+Y** undo and redo; **Ctrl+S**, **Ctrl+O** and **Ctrl+P** save, open and print. |
| Menus (File, Teacher, the palette, a result's ▾) | **Enter**, **Space** or **↓** opens the menu on its first item. **↑**/**↓**, **Home** and **End** move. **Enter** chooses. **Escape** closes and returns to the menu's button. |
| A calculation | Ordinary text editing. **Tab** jumps to the next empty box □. A screen reader hears each line's result once typing pauses. |
| A text box | **Enter** or **F2** edits it; **Escape** leaves it. |
| A box's grip ⠿ | Arrow keys move the box by 10 px; **Shift**+arrows move it by 100 px. |
| A box's right edge | **←**/**→** change the width. |
| A figure | Arrow keys walk its parts in build order, and **Home**/**End** jump to the first and last; each part is spoken ("segment AB, 4 cm. 5 of 10."). **Shift**+arrows move the selected point by 0.1 unit, **Ctrl+Shift**+arrows by 1 unit. **Enter** writes the part's name in the calculation line or proof cell you last wrote in, as a click does. **M** measures it, **Delete** deletes it, and **Escape** lets go. |
| A dialog | **Tab** stays inside it. **Enter** confirms and **Escape** cancels. |

## Not yet

These are known gaps. They are listed in TODO under *Accessibility, later*.

- **Testing with screen readers by people.** No one has yet tested with NVDA, JAWS, Narrator or VoiceOver. The automated checks prove names, roles and focus, not that the experience is good. This needs people, ideally screen-reader users.
- **Math speech.** Formulas are read as their typed text (`σ = F / A`), and results as Unicode text. Speech through MathCAT (BLUEPRINT §2.2) is still to come.
- **Building figures from the keyboard.** The keyboard can walk, move, measure, delete and insert parts, but making new points, segments and circles still needs a pointer. A "place at coordinates" entry is planned.
- **Plots.** There is no data-table view yet (BLUEPRINT §2.5). Panning is by dragging only; zoom and Fit are buttons. **Shift**+click markers have a keyboard path through **+ marker**.
- **Alt+drag scrubbing** has a keyboard path through the Inputs panel's fields and sliders, but none in the line itself.
- **Reflow at 400% zoom** (1.4.10) and **text spacing** (1.4.12) haven't been checked by a script. The page is a free canvas of boxes, so at 320 px width it scrolls in two directions, which 1.4.10 allows for content such as diagrams and worksheets.
- **The exported documents** (see Scope).
