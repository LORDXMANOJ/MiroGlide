import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
// @ts-expect-error no @types/node in this project
import process from "node:process";

const host = process.env.TAURI_DEV_HOST;

// Tauri expects a fixed port and must not have Rust errors hidden by Vite.
export default defineConfig(() => ({
  plugins: [react()],
  // The main window, and the full-screen desktop (src/desk).
  build: { rollupOptions: { input: ["index.html", "desk.html"] } },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**", "**/glide-core/**", "**/android-companion/**"] },
  },
}));
