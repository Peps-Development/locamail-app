import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";

/**
 * Module virtuel `virtual:privacy-policy` (LOT-V2-16) : le texte de
 * `../PRIVACY.md`, source unique de la politique de confidentialité, exporté
 * en chaîne au build, en dev et en test.
 *
 * Plutôt qu'un import `../../../PRIVACY.md?raw`, que Vite refuse hors d'un
 * dossier autorisé (il faudrait ouvrir tout le dépôt au serveur de dev),
 * ce plugin ne lit que ce fichier-là.
 */
const VIRTUAL_ID = "virtual:privacy-policy";
const RESOLVED_ID = `\0${VIRTUAL_ID}`;
const POLICY_PATH = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../PRIVACY.md");

export function privacyPolicyPlugin(): Plugin {
  return {
    name: "locamail-privacy-policy",
    resolveId(id) {
      return id === VIRTUAL_ID ? RESOLVED_ID : null;
    },
    load(id) {
      if (id !== RESOLVED_ID) {
        return null;
      }
      this.addWatchFile(POLICY_PATH);
      return `export default ${JSON.stringify(readFileSync(POLICY_PATH, "utf8"))};`;
    },
  };
}
