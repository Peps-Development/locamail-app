import path from "node:path";
import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react-swc";
import { defineConfig } from "vitest/config";

const dirname = path.dirname(fileURLToPath(import.meta.url));

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      "@": path.resolve(dirname, "./src"),
    },
  },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./src/test/setup.ts"],
    css: true,
    // site/ (LOT-V2-12) : projet statique autonome, son propre
    // package.json/vitest.config.ts et son propre alias "@" → site/src —
    // exécuté par le job CI dédié `site`, jamais par ce test racine (sans
    // quoi "@/config" etc. se résoudraient dans ./src et casseraient).
    exclude: ["**/node_modules/**", "dist", "src-tauri", ".claude", "site"],
  },
});
