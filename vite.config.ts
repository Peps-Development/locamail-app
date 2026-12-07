import path from "node:path";
import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react-swc";
import { defineConfig } from "vite";

const dirname = path.dirname(fileURLToPath(import.meta.url));

const buildTarget: "chrome105" | "safari13" =
  process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13";
// Vite 8 bascule sur oxc/rolldown par défaut (esbuild n'est plus une dépendance
// implicite) — on utilise le minifieur natif "oxc" plutôt que d'ajouter esbuild.
const minify: "oxc" | false = !process.env.TAURI_ENV_DEBUG ? "oxc" : false;

// https://vite.dev/config/
// https://v2.tauri.app/start/frontend/vite/
export default defineConfig(() => ({
  plugins: [react()],
  resolve: {
    alias: {
      "@": path.resolve(dirname, "./src"),
    },
  },

  // Tauri attend un serveur fixe : port figé, échec si occupé (pas de fallback silencieux).
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: process.env.TAURI_DEV_HOST || false,
    watch: {
      // Ignore le crate Rust pour éviter les rebuilds front sur des changements Rust.
      ignored: ["**/src-tauri/**"],
    },
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: buildTarget,
    minify,
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
  },
}));
