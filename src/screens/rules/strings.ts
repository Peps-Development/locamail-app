/** Chaînes FR de l'écran Règles (LOT-23.10). */

/**
 * Longueur indicative affichée à l'utilisateur : le backend tronque le
 * texte de la règle à cette limite (`MAX_RULE_CHARS`,
 * `src-tauri/src/classify.rs`). Dupliquée ici car cette constante n'est
 * pas exposée par les bindings ts-rs (seuls les DTO le sont) — l'UI ne
 * fait qu'informer, la troncature réelle reste côté backend.
 */
export const MAX_RULE_CHARS = 500;

export const rulesStrings = {
  aideTitre: "Une aide, jamais une obligation",
  aideTexte:
    "Une règle guide le classement mais ne force jamais une catégorie ; le contenu de vos mails ne quitte pas ce Mac.",
  exemplePlaceholder: "Ex. : un client demande quelque chose avec une échéance",
  champLabel: (categorie: string) => `Règle pour la catégorie « ${categorie} »`,
  longueur: (n: number) => `${n} / ${MAX_RULE_CHARS} caractères`,
  enregistrer: "Enregistrer",
  enregistrementEnCours: "Enregistrement…",
  supprimer: "Supprimer",
  suppressionEnCours: "Suppression…",
} as const;
