import { defineConfig } from "vite";
import { fileURLToPath } from "node:url";

const page = (name: string) => fileURLToPath(new URL(`./${name}.html`, import.meta.url));

// Três páginas, uma por janela do Tauri.
export default defineConfig({
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "es2022",
    rollupOptions: {
      input: {
        widget: page("widget"),
        pet: page("pet"),
        bubble: page("bubble"),
      },
    },
  },
});
