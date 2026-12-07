/// <reference types="vite/client" />

/**
 * Augmente `ImportMetaEnv` (sinon typée avec un index `[key: string]: any`
 * par `vite/client` — on évite `any`, cf. `.claude/rules/code-quality.md`).
 */
interface ImportMetaEnv {
  /**
   * Clé de site Turnstile (publique par construction) — LOT-V2-13, REQ-039.
   * Variable de build (paquet OVH, scripts/build-site-ovh.sh) ; absente en dev (repli sur la clé de
   * test officielle, voir `src/download/turnstileConfig.ts`).
   */
  readonly VITE_TURNSTILE_SITE_KEY?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

/** Texte de `PRIVACY.md` (LOT-V2-16) — voir `privacyPolicyPlugin.ts`. */
declare module "virtual:privacy-policy" {
  const policy: string;
  export default policy;
}
