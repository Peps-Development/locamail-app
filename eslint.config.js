import js from "@eslint/js";
import reactHooks from "eslint-plugin-react-hooks";
import reactRefresh from "eslint-plugin-react-refresh";
import globals from "globals";
import tseslint from "typescript-eslint";

export default tseslint.config(
  {
    // .claude/ = outillage Metamorphosia (scripts standalone, pas du code applicatif) ;
    // dist/target/node_modules = build artifacts.
    // site/ (LOT-V2-12) = projet statique autonome, son propre package.json et
    // son propre eslint.config.js (site/eslint.config.js) — lint via le job CI
    // dédié, jamais via ce lint racine (évite un double linting incohérent).
    ignores: ["dist", "src-tauri/target", "node_modules", ".claude/**", "site/**"],
  },
  {
    extends: [js.configs.recommended, ...tseslint.configs.recommended],
    files: ["**/*.{ts,tsx}"],
    languageOptions: {
      ecmaVersion: 2022,
      globals: globals.browser,
    },
    plugins: {
      "react-hooks": reactHooks,
      "react-refresh": reactRefresh,
    },
    rules: {
      ...reactHooks.configs.recommended.rules,
      "react-refresh/only-export-components": ["warn", { allowConstantExport: true }],
      "@typescript-eslint/no-unused-vars": ["warn", { argsIgnorePattern: "^_" }],
    },
  },
  {
    // Primitives shadcn/ui vendorisées : le pattern "component + variants export"
    // est celui du générateur officiel, pas du code applicatif à faire évoluer ici.
    files: ["src/components/ui/**/*.{ts,tsx}"],
    rules: {
      "react-refresh/only-export-components": "off",
    },
  },
);
