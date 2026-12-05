// Builds the Rust engine to WebAssembly and generates the browser bindings into
// app/src/engine/pkg (git-ignored). Needs Rust and `wasm-bindgen` (cargo install
// wasm-bindgen-cli --version <same as Cargo.lock>).
import { execFileSync } from "node:child_process";
import { readFileSync, statSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";

const root = fileURLToPath(new URL("../../", import.meta.url));
const out = fileURLToPath(new URL("../src/engine/pkg/", import.meta.url));
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, stdio: "inherit" });

run("cargo", ["build", "-p", "lemma-wasm", "--target", "wasm32-unknown-unknown", "--profile", "wasm-release"]);
run("wasm-bindgen", [
  "--target", "web",
  "--out-dir", out,
  "--out-name", "lemma_wasm",
  join(root, "target", "wasm32-unknown-unknown", "wasm-release", "lemma_wasm.wasm"),
]);

// Shrink the shipped wasm with Binaryen's wasm-opt (npm "binaryen", Apache-2.0), then enforce
// the size budget on the file that actually ships (ADR-0002: 460 KB since 2026-12-05).
const wasmPath = join(out, "lemma_wasm_bg.wasm");
const wasmOpt = fileURLToPath(new URL("../node_modules/binaryen/bin/wasm-opt", import.meta.url));
execFileSync(process.execPath, [
  wasmOpt, "-Oz", "--converge", "--strip-producers",
  "--enable-bulk-memory", "--enable-nontrapping-float-to-int", "--enable-sign-ext",
  "--enable-mutable-globals", "--enable-multivalue", "--enable-reference-types",
  wasmPath, "-o", wasmPath,
], { stdio: "inherit" });
const BUDGET = 460_000; // ADR-0002 (revised 2026-12-05, pending the owner's confirmation)
const size = statSync(wasmPath).size;
console.log(`engine wasm: ${size} bytes (budget ${BUDGET})`);
if (size > BUDGET) {
  console.error(`engine wasm is over the ${BUDGET}-byte budget`);
  process.exit(1);
}

// The app always passes the wasm bytes to init(). Remove the glue's default
// `new URL(... import.meta.url)` fallback so the bundler doesn't embed the wasm twice.
const gluePath = join(out, "lemma_wasm.js");
const glue = readFileSync(gluePath, "utf8");
const patched = glue.replace(
  /new URL\(['"]lemma_wasm_bg\.wasm['"], import\.meta\.url\)/g,
  '(() => { throw new Error("pass the wasm bytes to init()"); })()',
);
if (patched === glue) {
  console.warn("build-engine: default wasm URL not found in glue (wasm-bindgen output changed?)");
}
writeFileSync(gluePath, patched);
console.log("engine built →", out);
