/**
 * Constantes et résolution de configuration Turnstile côté client (LOT-V2-13,
 * REQ-039). Fichier disjoint sous `src/download/` (même convention que
 * `site/README.md` § Flux de données : chaque donnée/fonction future reste
 * dans son propre fichier, jamais mêlée aux pages existantes).
 *
 * Contrairement à `src/config.ts` (qui ne centralise plus que l'URL de dépôt
 * source, publique par nature), la clé Turnstile vit ici : c'est une clé
 * **publique** par construction (un site key Turnstile est fait pour être lu
 * côté client — seul le secret, lu uniquement dans
 * `site/functions/verify-turnstile.ts`, doit rester privé).
 */

/** Seul tiers chargé par ce module — jamais sur l'accueil (voir Download.tsx). */
export const TURNSTILE_SCRIPT_SRC = "https://challenges.cloudflare.com/turnstile/v0/api.js";

/** Vérifié côté serveur (`verify-turnstile.ts`) — doit rester identique ici et là-bas. */
export const TURNSTILE_ACTION = "download";

/** Chemin de la Pages Function qui vérifie le jeton (même origine, cookieless). */
export const TURNSTILE_VERIFY_ENDPOINT = "/verify-turnstile";

/**
 * Clé de test officielle Cloudflare « passe toujours » (widget visible,
 * mode Managed) — https://developers.cloudflare.com/turnstile/troubleshooting/testing/.
 * UNIQUEMENT comme repli en développement (`import.meta.env.DEV`), jamais en
 * production : voir README § Déploiement — Turnstile pour la clé réelle à
 * créer (checkpoint humain, mode **Invisible** sur le tableau de bord
 * Cloudflare).
 */
const TURNSTILE_TEST_SITE_KEY_TOUJOURS_VALIDE = "1x00000000000000000000AA";

/**
 * Résout la clé de site à utiliser pour `turnstile.render()`.
 * - Production : `VITE_TURNSTILE_SITE_KEY` (variable de build Cloudflare
 *   Pages) — `undefined` si absente, ce qui fait échouer proprement le
 *   téléchargement côté client plutôt que d'utiliser une clé de test en
 *   production (fail-closed, cf. `useGatedDownload.ts`).
 * - Développement : la clé de test ci-dessus si `VITE_TURNSTILE_SITE_KEY`
 *   n'est pas renseignée.
 */
export function getTurnstileSiteKey(): string | undefined {
  const configured = import.meta.env.VITE_TURNSTILE_SITE_KEY;
  if (configured) {
    return configured;
  }
  if (import.meta.env.DEV) {
    return TURNSTILE_TEST_SITE_KEY_TOUJOURS_VALIDE;
  }
  return undefined;
}
