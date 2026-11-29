import { defineConfig } from "vite";

// Porta fixa: o Tauri aponta para ela em src-tauri/tauri.conf.json (devUrl).
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "es2022", // top-level await em src/main.js; WebView2 suporta
    outDir: "dist",
  },
});
