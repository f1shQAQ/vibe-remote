import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5183, strictPort: true, host: "127.0.0.1", watch: { ignored: ["**/target/**", "**/src-tauri/**", "**/crates/**"] } },
  build: { target: "es2022", rollupOptions: { input: ["index.html", "overlay.html"] } },
});
