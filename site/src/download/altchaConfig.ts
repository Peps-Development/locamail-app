/**
 * Constantes de l'épreuve de calcul avant téléchargement (LOT-34, D-032,
 * REQ-039). L'épreuve est servie par le site lui-même (`site/php/altcha.php`,
 * même origine, sans cookie) : plus aucun tiers n'est contacté.
 */

import { SITE_CONFIG } from "@/config";

/** Point d'entrée PHP (réécrit vers `altcha.php` par `.htaccess`) : GET = épreuve, POST = solution. */
export const ALTCHA_ENDPOINT = "/altcha";

/**
 * Délai maximal côté client pour résoudre l'épreuve. Le serveur ne rend le
 * lien qu'à une solution valable ; ce délai garantit que le bouton ne reste
 * jamais bloqué sur un calcul qui n'aboutit pas.
 */
export const ALTCHA_DEADLINE_MS = 60_000;

/**
 * Seul préfixe vers lequel le client accepte de naviguer après une solution
 * valable : les téléchargements de la dernière Release du dépôt public dédié
 * (D-030, D-032). Une réponse qui désignerait autre chose est refusée.
 */
export const DOWNLOAD_URL_PREFIX = `${SITE_CONFIG.sourceRepoUrl}/releases/latest/download/`;

/** Vrai si `value` est une URL https d'un fichier de la dernière Release du dépôt public. */
export function isAllowedDownloadUrl(value: unknown): value is string {
  if (typeof value !== "string" || !value.startsWith(DOWNLOAD_URL_PREFIX)) {
    return false;
  }
  try {
    const parsed = new URL(value);
    return parsed.protocol === "https:" && parsed.search === "" && parsed.hash === "" && parsed.username === "";
  } catch {
    return false;
  }
}
