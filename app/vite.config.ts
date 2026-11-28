import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// The app must run 100% offline (BLUEPRINT §1.5): no CDN imports, everything bundled.
export default defineConfig({
  plugins: [react()],
  build: { target: "es2022" },
});
