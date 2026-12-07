import path from "node:path";
import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react-swc";
import { defineConfig } from "vite";

import { privacyPolicyPlugin } from "./privacyPolicyPlugin";

const dirname = path.dirname(fileURLToPath(import.meta.url));

// Site statique autonome (locamail.fr) — projet séparé de l'app desktop
// (cf. ../vite.config.ts) : pas de contrainte de port fixe Tauri, pas de watch
// ignoré sur src-tauri (n'existe pas ici).
export default defineConfig({
  plugins: [react(), privacyPolicyPlugin()],
  resolve: {
    alias: {
      "@": path.resolve(dirname, "./src"),
    },
  },
  build: {
    sourcemap: false,
  },
});
