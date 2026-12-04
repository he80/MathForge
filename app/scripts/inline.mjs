// Turns the Vite build (app/dist) into ONE self-contained HTML file in the project root,
// "MathForge Playground.html": script, styles and the wasm engine are all inlined, so it opens
// with a double-click (file://), works offline and needs no server.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const dist = new URL("../dist/", import.meta.url);
const read = (path) => readFileSync(new URL(path, dist), "utf8");
let html = read("index.html");

html = html.replace(
  /<script\b[^>]*\bsrc="\.\/(assets\/[^"]+\.js)"[^>]*><\/script>/,
  (_, file) => `<script type="module">${read(file).replace(/<\/script/gi, "<\\/script")}</script>`,
);
html = html.replace(
  /<link\b[^>]*\bhref="\.\/(assets\/[^"]+\.css)"[^>]*>/,
  (_, file) => `<style>${read(file)}</style>`,
);
if (/(src|href)="\.\/assets\//.test(html)) {
  throw new Error("inline: some assets were not inlined; the file would not work on its own");
}

const target = fileURLToPath(new URL("../../MathForge Playground.html", import.meta.url));
writeFileSync(target, html);
console.log(`wrote ${target} (${Math.round(html.length / 1024)} KB)`);
