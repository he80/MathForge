# Related tools

Other tools for engineering calculations with live math and units. They are useful references
for what engineers and students expect. MathForge is its own design: we study what these tools do
well, but we do not copy their interface, artwork, file formats or code.

Facts below were checked on 2026-12-04. Licenses and products change; check the links before
relying on them.

| Tool | License | Runs on | Engine |
|------|---------|---------|--------|
| [PTC Mathcad Prime](https://www.ptc.com/en/products/mathcad) | Proprietary, paid (free *Mathcad Express* tier) | Windows desktop | Proprietary |
| [EngineeringPaper.xyz](https://engineeringpaper.xyz) ([source](https://github.com/mgreminger/EngineeringPaper.xyz)) | MIT | Web browser | SymPy (Python) running in the browser through Pyodide |
| [Calcpad](https://en.wikipedia.org/wiki/Calcpad) / [CalcpadCE](https://github.com/imartincei/CalcpadCE) | Calcpad: MIT until 7.6.2, then closed source. CalcpadCE: MIT | Windows desktop; CalcpadCE also a web editor and a VS Code extension | .NET |

## PTC Mathcad Prime

The best-known engineering calculation worksheet: math typed as 2D notation on a page, live
results, units checked through every formula, and documents that read like a hand calculation.
*Mathcad Express* is a free, limited version: the full feature set for 30 days, then a subset,
with a watermark and in-product messages.

- **What we learn from it:** worksheet reading order, results next to the formula, calculation
  reports that engineers hand in for checking. Many engineers already know its habits, so the
  editor design notes in [BLUEPRINT §2.2](BLUEPRINT.md) mention where we follow them.
- **Where MathForge differs:** free and open source with no paid tier, runs offline in a browser
  as well as on the desktop, a command line and an MCP server for AI clients, and a plain-text
  form (`.lemma.md`) that works with git. Importing Mathcad Prime `.mcdx` files is a later, best-effort
  item ([BLUEPRINT §1.3](BLUEPRINT.md)).

## EngineeringPaper.xyz

A free, open-source web app for creating, saving and sharing engineering calculations: math
cells with automatic unit conversion and checking, plots, systems of equations, and fluid
properties through CoolProp. It is built with Svelte, MathLive, Plotly and Math.js, and its
calculations run in SymPy inside the browser.

- **What we learn from it:** that a full calculation tool can run in a browser with nothing
  installed, sharing a calculation as a link, and symbolic solving next to units.
- **Where MathForge differs:** the engine is written in Rust and compiled to WebAssembly (about
  410 KB, no Python runtime in the page), so the same engine runs in the browser, in the
  `lemma` command and in the MCP server. Student mode checks a student's own working, and
  Engineer mode shows dual units. Sharing by link is not built yet.

## Calcpad and CalcpadCE

Calcpad, by Ned Ganchovski (Proektsoft), writes calculations as plain text with a simple syntax
and shows them as formatted math (HTML) as you type. It was MIT-licensed until version 7.6.2
(March 2026); development then moved to a closed-source model and the public repository was
taken offline. **CalcpadCE** (Community Edition) is an MIT-licensed fork of that last open
release, with a desktop app, a web editor and a VS Code extension.

- **What we learn from it:** plain-text source with formatted output is fast to write, easy to
  diff and easy to review, much like our calc-sheet syntax and the `.lemma.md` text form.
- **Where MathForge differs:** a page of movable boxes as well as plain text, inline plots with
  units on the axes, what-if inputs and dependency marks, and Student-mode working checks.

## Licensing note

MathForge is MIT/Apache-2.0 ([ADR-0001](adr/0001-license-mit-apache.md)). Code from an
MIT-licensed project could be reused with its copyright notice kept, and it would be recorded in
`LICENSES/` and `REUSE.toml`. Nothing has been taken from these projects so far. Mathcad is
proprietary: we use only its public documentation, never its code or files.
