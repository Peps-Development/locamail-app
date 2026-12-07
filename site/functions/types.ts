/**
 * Types minimaux locaux pour les Cloudflare Pages Functions (LOT-V2-13).
 *
 * Choix documenté dans `outputs/lots-v2/LOT-V2-13/HANDOFF.md` § Key Decisions :
 * types locaux plutôt que la dépendance `@cloudflare/workers-types` — ce
 * dossier n'utilise que trois formes (le binding R2 en lecture, le contexte
 * d'une Pages Function, l'alias `PagesFunction`), pas la surface complète du
 * runtime Workers. `Request`/`Response`/`Headers`/`ReadableStream`/
 * `AbortSignal` viennent du lib "DOM" déjà configuré dans `site/tsconfig.json`
 * (le Fetch API standard, partagé par le navigateur et le runtime Workers).
 *
 * Exportés explicitement (pas de `declare global`) : importés par
 * `verify-turnstile.ts` et ses tests, pas de fusion ambiante à gérer côté
 * ESLint/TS.
 */

/** Métadonnées HTTP minimales d'un objet R2 (sous-ensemble utilisé ici). */
export interface R2HttpMetadata {
  contentType?: string;
}

/** Objet R2 retourné par `R2Bucket.get()` — sous-ensemble utilisé ici. */
export interface R2ObjectBody {
  readonly body: ReadableStream;
  readonly size: number;
  readonly httpMetadata?: R2HttpMetadata;
}

/** Binding R2 — source préférée de l'artefact de téléchargement (REQ-039). */
export interface R2Bucket {
  get(key: string): Promise<R2ObjectBody | null>;
}

/**
 * Binding Workers Rate Limiting (`[[ratelimits]]` dans la configuration
 * Wrangler) — sous-ensemble utilisé ici. Compteur par emplacement Cloudflare,
 * approximatif et à cohérence éventuelle (documentation Cloudflare) : une
 * défense en profondeur, pas une limite stricte.
 */
export interface RateLimit {
  limit(options: { key: string }): Promise<{ success: boolean }>;
}

/**
 * Variables d'environnement et bindings lus par `verify-turnstile.ts`.
 * Documentées en détail dans `site/README.md` § Déploiement — Turnstile.
 */
export interface Env {
  /** Secret Turnstile — jamais exposé au client, lu uniquement côté fonction. */
  TURNSTILE_SECRET_KEY?: string;
  /**
   * Nom d'hôte attendu (production : `locamail.fr`). Défini → `hostname` doit
   * être présent dans la réponse siteverify ET égal ; sinon contrôlé contre
   * l'hôte de la requête seulement s'il est présent.
   */
  TURNSTILE_EXPECTED_HOSTNAME?: string;
  /** Binding R2 privé — source préférée de l'artefact (stream, jamais d'URL exposée). */
  ARTIFACT_BUCKET?: R2Bucket;
  /** Clé de l'objet dans ARTIFACT_BUCKET (défaut : DOWNLOAD_ARTIFACT_FILENAME). */
  ARTIFACT_OBJECT_KEY?: string;
  /** Repli sans binding R2 : URL interne, jamais exposée au client (voir README). */
  DOWNLOAD_ARTIFACT_URL?: string;
  /** Nom de fichier annoncé au téléchargement (Content-Disposition) — allowlist `[A-Za-z0-9._-]`, sinon défaut. */
  DOWNLOAD_ARTIFACT_FILENAME?: string;
  /** Binding Rate Limiting optionnel (défense en profondeur ; barrière principale = règle WAF). */
  DOWNLOAD_RATE_LIMITER?: RateLimit;
}

/**
 * Point de données Workers Analytics Engine — sous-ensemble utilisé ici
 * (LOT-V2-14). Seules des valeurs constantes y sont écrites (voir
 * `install-ping.ts`) : jamais d'IP, d'User-Agent ni d'identifiant.
 */
export interface AnalyticsEngineDataPoint {
  indexes?: string[];
  blobs?: string[];
  doubles?: number[];
}

/** Binding Workers Analytics Engine (`[[analytics_engine_datasets]]`) — sous-ensemble utilisé ici. */
export interface AnalyticsEngineDataset {
  writeDataPoint(event: AnalyticsEngineDataPoint): void;
}

/**
 * Bindings lus par `install-ping.ts` (LOT-V2-14). Documentés dans
 * `site/README.md` § Déploiement — Ping d'installation.
 */
export interface InstallPingEnv {
  /** Dataset Analytics Engine privé qui reçoit le comptage anonyme. */
  INSTALL_PING_COUNTER?: AnalyticsEngineDataset;
}

/** Contexte minimal d'une Pages Function — sous-ensemble utilisé ici. */
export interface EventContext<EnvType> {
  request: Request;
  env: EnvType;
}

/** Signature d'un handler `onRequestPost`/`onRequestGet`/... de Pages Functions. */
export type PagesFunction<EnvType = unknown> = (
  context: EventContext<EnvType>,
) => Response | Promise<Response>;
