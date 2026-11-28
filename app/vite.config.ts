import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// The app must run 100% offline (BLUEPRINT §1.5): no CDN imports, everything bundled.
// Everything (including the wasm engine) is inlined into one bundle so scripts/inline.mjs
// can produce a single double-clickable HTML file.
export default defineConfig({
  base: "./",
  plugins: [react()],
  build: {
    target: "es2022",
    assetsInlineLimit: 100_000_000,
    cssCodeSplit: false,
    modulePreload: false,
    // One chunk on purpose: the playground is a single file.
    chunkSizeWarningLimit: 4096,
    rolldownOptions: { output: { codeSplitting: false } },
  },
});
