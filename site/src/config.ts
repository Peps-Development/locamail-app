/**
 * Point d'entrée UNIQUE pour les URL externes PUBLIQUES du site (REQ-038,
 * REQ-042 — LOT-V2-12 ; révisé LOT-V2-13, puis LOT-33 / D-030).
 *
 * Le lien « Code source » vise le dépôt public dédié
 * `Peps-Development/locamail-app` (D-030) ; le contact est l'adresse de
 * l'éditeur chez peps-development.com (la boîte locamail.fr n'existe plus).
 * `isDeploymentPlaceholder` reste disponible : si l'URL du dépôt redevenait
 * un placeholder sur le domaine réservé `.invalid` (RFC 2606 §2), les liens
 * « Code source » disparaîtraient plutôt que de pointer vers un lien mort.
 *
 * ## Pourquoi il n'y a PAS de `downloadArtifactUrl` ici (LOT-V2-13, révisé D-032)
 *
 * Une URL de fichier dans `SITE_CONFIG` finirait dans le bundle client (ce
 * fichier est importé par des composants React), lisible par n'importe qui
 * sans résoudre l'épreuve de calcul : la protection serait cosmétique. Le
 * client ne connaît donc que le dépôt public (`sourceRepoUrl`) ; l'adresse du
 * `.dmg` (Release GitHub de ce dépôt) est rendue par `site/php/altcha.php`
 * seulement à une solution valable, et le client ne navigue que vers un
 * fichier de la dernière Release de ce même dépôt
 * (`src/download/altchaConfig.ts`). Voir `site/README.md`.
 */

export const SITE_CONFIG = {
  /** Nom public du produit (titres de page, libellés de lien). */
  productName: "LocaMail",

  /** Version publiée de l'app (identique à `package.json` / `tauri.conf.json`). */
  appVersion: "0.1.0",

  /**
   * Éditeur et contact — mêmes valeurs que `../PRIVACY.md` § « Qui est
   * responsable » (la politique reste la source juridique ; garder les deux
   * alignés). Affichés dans le pied de page et les mentions légales.
   */
  publisherName: "Aleksander Brogowski",
  contactEmail: "aleksander@peps-development.com",

  /**
   * Lien « Code source » : dépôt public dédié (D-030), qui ne contient que le
   * code de l'app et du site. Seule valeur à modifier pour propager un
   * changement à tout le site.
   */
  sourceRepoUrl: "https://github.com/Peps-Development/locamail-app",
} as const;

export type SiteConfig = typeof SITE_CONFIG;

/** Vrai tant que l'URL n'a pas été renseignée au déploiement (domaine `.invalid`). */
export function isDeploymentPlaceholder(url: string): boolean {
  return url.includes(".invalid/");
}
