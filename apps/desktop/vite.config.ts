import { defineConfig } from "vitest/config";

// See https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
  // Keep the Rust errors of `tauri dev` on screen.
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "localhost",
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    // WebView2 on Windows 10 and 11 is evergreen Chromium.
    target: "chrome120",
    outDir: "dist",
  },
  test: {
    include: ["src/**/*.test.ts"],
    environment: "node",
  },
});
