/**
 * Types pour l'API JS globale `window.turnstile` (LOT-V2-13, REQ-039).
 *
 * Cloudflare charge ce global au chargement de
 * `https://challenges.cloudflare.com/turnstile/v0/api.js` (voir
 * `turnstileConfig.ts` et `loadTurnstileScript.ts`) — il n'existe aucun
 * paquet de types officiel léger pour ce script, d'où ces types locaux
 * minimaux (mêmes choix que `site/functions/types.ts`).
 */

export interface TurnstileRenderOptions {
  sitekey: string;
  /** Nom d'action, vérifié côté serveur (voir `site/functions/verify-turnstile.ts`). */
  action?: string;
  /**
   * `"interaction-only"` (retenu ici, voir `obtainTurnstileToken.ts`) : le
   * widget ne s'affiche QUE si Cloudflare exige une interaction du visiteur —
   * invisible dans le cas nominal, visible et cliquable sinon. `"execute"`
   * afficherait le widget (case « vérification ») dès l'exécution avec une
   * clé en mode Managed ; `"always"` (défaut Cloudflare) dès le rendu. Avec
   * une clé en mode **Invisible** (tableau de bord Cloudflare — checkpoint
   * humain), le widget n'est jamais affiché, quelle que soit cette option.
   */
  appearance?: "always" | "execute" | "interaction-only";
  /** `"execute"` : ne se déclenche pas automatiquement au rendu — seulement via `turnstile.execute()`. */
  execution?: "render" | "execute";
  callback?: (token: string) => void;
  "error-callback"?: (errorCode: string) => void;
  /** Le jeton obtenu a expiré (environ 300 s) sans avoir été utilisé. */
  "expired-callback"?: () => void;
  /** Un défi interactif présenté au visiteur n'a pas été résolu à temps. */
  "timeout-callback"?: () => void;
  /** Le défi va passer en mode interactif (le widget devient visible). */
  "before-interactive-callback"?: () => void;
  /** Le défi sort du mode interactif. */
  "after-interactive-callback"?: () => void;
  /** Navigateur non pris en charge par Turnstile. */
  "unsupported-callback"?: () => void;
}

export interface TurnstileApi {
  render: (container: HTMLElement | string, options: TurnstileRenderOptions) => string | undefined;
  execute: (container: HTMLElement | string, options?: Pick<TurnstileRenderOptions, "action">) => void;
  reset: (widgetIdOrContainer?: string | HTMLElement) => void;
  remove: (widgetIdOrContainer?: string | HTMLElement) => void;
}

declare global {
  interface Window {
    turnstile?: TurnstileApi;
  }
}
