import { describe, expect, it } from "vitest";
import { fr } from "@/lib/i18n";
import { connectFr } from "@/screens/connect/strings";
import { dashboardStrings } from "@/screens/dashboard/strings";
import { installFr } from "@/screens/install/strings";

/**
 * Vocabulaire grand public (hotfix LOT-V2-03b, constat utilisateur) :
 * « mini-simulation »/« simulation » et « verrou d'écriture » sont du jargon
 * interne que l'utilisateur non technique ne comprend pas — aucune des
 * chaînes FR réellement affichées à l'écran ne doit plus les contenir.
 *
 * Lecture statique des tables de chaînes plutôt que rendu de chaque écran
 * (autorisé par le brief du hotfix : « grep test or snapshot of strings ») —
 * plus robuste qu'un grep de fichier : une chaîne ajoutée demain dans ces
 * mêmes tables est couverte automatiquement, sans dépendre du nom du fichier
 * qui la déclare. Les identifiants internes non affichés (noms de fonctions
 * IPC comme `runMiniSimulation`, noms de fichiers/composants, data-testid,
 * commentaires de code) sont hors périmètre : ce ne sont pas des chaînes FR
 * de ces tables, donc jamais visités par la récursion ci-dessous.
 */
const FORBIDDEN = /simulation|verrou/i;

/** Visite récursivement les valeurs `string` d'un objet de chaînes FR. */
function collectStrings(value: unknown, out: string[] = []): string[] {
  if (typeof value === "string") {
    out.push(value);
  } else if (typeof value === "object" && value !== null) {
    for (const v of Object.values(value)) collectStrings(v, out);
  }
  // Les valeurs `function` (ex. `resultat(count)`) ne sont pas des chaînes
  // fixes : voir la note dédiée plus bas pour celles qui sont vérifiées.
  return out;
}

describe("Vocabulaire grand public — plus de « simulation »/« verrou » à l'écran (hotfix LOT-V2-03b)", () => {
  it.each([
    ["fr (lib/i18n.ts)", fr],
    ["connectFr", connectFr],
    ["dashboardStrings", dashboardStrings],
    ["installFr", installFr],
  ] as const)("%s ne contient aucune chaîne fixe interdite", (_name, table) => {
    const offending = collectStrings(table).filter((s) => FORBIDDEN.test(s));
    expect(offending).toEqual([]);
  });

  it("les gabarits de texte dynamique du tableau de bord ne produisent jamais ce jargon", () => {
    const samples = [
      dashboardStrings.resultat(1),
      dashboardStrings.resultat(2),
      dashboardStrings.compteur("Urgent", 3),
      dashboardStrings.progressionTexte(1, 2),
      dashboardStrings.correctionCategorie("Objet"),
      dashboardStrings.correctionOption("Urgent"),
      dashboardStrings.videBoite("À traiter"),
      dashboardStrings.toastDeplace("À garder"),
      dashboardStrings.pasSurQuestion,
    ];
    for (const text of samples) expect(text).not.toMatch(FORBIDDEN);
  });
});
