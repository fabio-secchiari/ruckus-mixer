import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// La UI vive in ui/, il risultato in dist/ (letto da Tauri).
export default defineConfig({
  root: "ui",
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { outDir: "../dist", emptyOutDir: true, target: "es2022" },
});
