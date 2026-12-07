import { z } from "zod";

import type { Env, PagesFunction, R2Bucket } from "./types";

/**
 * Pages Function `/verify-turnstile` (POST) — REQ-039, REQ-042, LOT-V2-13.
 *
 * Vérifie le jeton Cloudflare Turnstile **côté serveur** avant de servir le
 * téléchargement de l'artefact. Fail-closed à chaque étape : secret absent,
 * corps/jeton invalide, échec réseau vers siteverify, `success: false`, ou
 * `hostname`/`action` incohérents → refus (4xx/5xx), jamais de téléchargement.
 * Débit borné par IP (429) si le binding `DOWNLOAD_RATE_LIMITER` est
 * configuré, en complément de la règle WAF Rate Limiting (README).
 *
 * Séparation stricte (REQ-042) : cette fonction ne reçoit et ne journalise
 * QUE le jeton transmis par le client et l'IP transmise à siteverify
 * (`CF-Connecting-IP`, si présente). Aucun contenu de mail, métadonnée ou
 * profil de style ne transite jamais par ce fichier — il ne communique
 * d'ailleurs avec aucun autre composant du site ou de l'app.
 *
 * L'URL/l'emplacement réel de l'artefact n'est JAMAIS exposé au client :
 * `ARTIFACT_BUCKET` (R2 privé, préféré — l'objet est streamé, son URL
 * n'existe même pas côté client) ou, à défaut, `DOWNLOAD_ARTIFACT_URL` (une
 * variable d'environnement serveur) sont proxyfiés ici, jamais renvoyés en
 * redirection — voir § Key Decisions de
 * `outputs/lots-v2/LOT-V2-13/HANDOFF.md` pour la justification.
 */

const TURNSTILE_SITEVERIFY_URL = "https://challenges.cloudflare.com/turnstile/v0/siteverify";
const TURNSTILE_ACTION = "download";
const SITEVERIFY_TIMEOUT_MS = 5_000;
const ARTIFACT_PROXY_TIMEOUT_MS = 30_000;
const DEFAULT_ARTIFACT_FILENAME = "LocaMail.dmg";

/**
 * Allowlist du nom de fichier annoncé dans `Content-Disposition` (L-02) :
 * lettres ASCII, chiffres, `.`, `_`, `-`, 128 caractères au plus, sans point
 * initial — aucun guillemet, `;`, espace ni saut de ligne ne peut produire un
 * en-tête malformé. Hors allowlist → repli sur le nom par défaut.
 */
const ArtifactFilenameSchema = z.string().regex(/^[A-Za-z0-9_-][A-Za-z0-9._-]{0,127}$/);

const RequestBodySchema = z.object({
  token: z.string().min(1).max(4096),
});

const SiteverifyResponseSchema = z.object({
  success: z.boolean(),
  hostname: z.string().optional(),
  action: z.string().optional(),
  "error-codes": z.array(z.string()).optional(),
});

interface ErrorBody {
  error: string;
  message: string;
}

function jsonError(status: number, error: string, message: string): Response {
  const body: ErrorBody = { error, message };
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "content-type": "application/json; charset=utf-8",
      "cache-control": "no-store",
    },
  });
}

/** Message générique côté utilisateur — jamais le détail interne (code-quality.md). */
const MESSAGE_VERIFICATION_INDISPONIBLE =
  "La vérification anti-robot est momentanément indisponible. Rechargez la page et réessayez.";
const MESSAGE_JETON_INVALIDE =
  "Vérification anti-robot échouée. Rechargez la page et réessayez.";
const MESSAGE_ARTEFACT_INDISPONIBLE =
  "Le fichier à télécharger n'est pas disponible pour le moment. Réessayez plus tard.";
const MESSAGE_TROP_DE_REQUETES = "Trop de tentatives de téléchargement. Patientez une minute et réessayez.";

export const onRequestPost: PagesFunction<Env> = async (context) => {
  const { request, env } = context;

  const secret = env.TURNSTILE_SECRET_KEY;
  if (!secret) {
    // Pas de détail de configuration renvoyé au client — refus fail-closed générique.
    console.error("verify-turnstile: TURNSTILE_SECRET_KEY manquant — refus fail-closed");
    return jsonError(503, "configuration_manquante", MESSAGE_VERIFICATION_INDISPONIBLE);
  }

  // Seule donnée additionnelle transmise à Cloudflare pour la vérification
  // (REQ-042) — jamais journalisée, jamais stockée.
  const remoteIp = request.headers.get("CF-Connecting-IP") ?? undefined;

  const rateLimited = await enforceRateLimit(env, remoteIp);
  if (rateLimited) {
    return rateLimited;
  }

  const token = await readToken(request);
  if (token instanceof Response) {
    return token;
  }

  const refusal = await verifyTurnstileToken({ token, remoteIp, secret, request, env });
  if (refusal) {
    return refusal;
  }

  return serveArtifact(env);
};

/**
 * Défense en profondeur applicative (M-01) : si le binding Workers Rate
 * Limiting `DOWNLOAD_RATE_LIMITER` est configuré, refuse en 429 au-delà du
 * seuil par IP AVANT tout appel sortant vers siteverify. Absent → aucune
 * limite ici : la barrière principale est la règle WAF Rate Limiting placée
 * devant la route (checkpoint humain, `site/README.md` § Déploiement —
 * Turnstile, étape 4), qui bloque avant même l'invocation de la fonction.
 * Une erreur du binding laisse passer (fail-open) : c'est un contrôle de
 * débit, pas d'autorisation — Turnstile reste la condition nécessaire.
 */
async function enforceRateLimit(env: Env, remoteIp: string | undefined): Promise<Response | null> {
  if (!env.DOWNLOAD_RATE_LIMITER) {
    return null;
  }
  try {
    const { success } = await env.DOWNLOAD_RATE_LIMITER.limit({ key: remoteIp ?? "ip-inconnue" });
    return success ? null : jsonError(429, "trop_de_requetes", MESSAGE_TROP_DE_REQUETES);
  } catch {
    console.error("verify-turnstile: binding DOWNLOAD_RATE_LIMITER en erreur — limite ignorée");
    return null;
  }
}

/** Lit et valide (Zod) le corps `{ token }` ; renvoie une réponse 400 sinon. */
async function readToken(request: Request): Promise<string | Response> {
  let payload: unknown;
  try {
    payload = await request.json();
  } catch {
    return jsonError(400, "corps_invalide", "Requête invalide.");
  }

  const parsedBody = RequestBodySchema.safeParse(payload);
  if (!parsedBody.success) {
    return jsonError(400, "jeton_absent", "Jeton de vérification manquant ou invalide.");
  }
  return parsedBody.data.token;
}

interface VerificationInput {
  token: string;
  remoteIp: string | undefined;
  secret: string;
  request: Request;
  env: Env;
}

/**
 * Vérifie le jeton auprès de siteverify puis contrôle `hostname`/`action`.
 * Renvoie `null` si le jeton est accepté, sinon la réponse de refus.
 */
async function verifyTurnstileToken(input: VerificationInput): Promise<Response | null> {
  const outcome = await callSiteverify(input.token, input.remoteIp, input.secret);
  if (outcome instanceof Response) {
    return outcome;
  }
  if (!outcome.success) {
    return jsonError(403, "jeton_invalide", MESSAGE_JETON_INVALIDE);
  }
  if (!isHostnameAccepted(outcome.hostname, input.env, input.request)) {
    return jsonError(403, "jeton_invalide", MESSAGE_JETON_INVALIDE);
  }
  if (outcome.action !== undefined && outcome.action !== TURNSTILE_ACTION) {
    return jsonError(403, "jeton_invalide", MESSAGE_JETON_INVALIDE);
  }
  return null;
}

type SiteverifyResult = z.infer<typeof SiteverifyResponseSchema>;

/** Appel siteverify borné (timeout) ; toute anomalie réseau/format → 502 ou 403, jamais d'acceptation. */
async function callSiteverify(
  token: string,
  remoteIp: string | undefined,
  secret: string,
): Promise<SiteverifyResult | Response> {
  let siteverifyResponse: Response;
  try {
    siteverifyResponse = await fetch(TURNSTILE_SITEVERIFY_URL, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        secret,
        response: token,
        ...(remoteIp ? { remoteip: remoteIp } : {}),
      }),
      signal: AbortSignal.timeout(SITEVERIFY_TIMEOUT_MS),
    });
  } catch {
    // Jeton potentiellement non consommé côté Cloudflare si la requête n'a
    // jamais abouti ; pas de retry automatique (les jetons Turnstile sont à
    // usage unique, un retry aveugle risquerait de consommer un jeton déjà
    // validé sans jamais lire sa réponse). L'utilisateur relance avec un
    // jeton neuf (le widget est re-rendu à chaque tentative côté client).
    return jsonError(502, "verification_indisponible", MESSAGE_VERIFICATION_INDISPONIBLE);
  }

  if (!siteverifyResponse.ok) {
    return jsonError(502, "verification_indisponible", MESSAGE_VERIFICATION_INDISPONIBLE);
  }

  let siteverifyJson: unknown;
  try {
    siteverifyJson = await siteverifyResponse.json();
  } catch {
    return jsonError(502, "verification_indisponible", MESSAGE_VERIFICATION_INDISPONIBLE);
  }

  const parsedSiteverify = SiteverifyResponseSchema.safeParse(siteverifyJson);
  if (!parsedSiteverify.success) {
    return jsonError(403, "jeton_invalide", MESSAGE_JETON_INVALIDE);
  }
  return parsedSiteverify.data;
}

/**
 * Contrôle `hostname` (L-01) :
 * - `TURNSTILE_EXPECTED_HOSTNAME` défini (production) → `hostname` DOIT être
 *   présent dans la réponse siteverify ET égal à cette valeur ;
 * - non défini (préproduction, clés de test Cloudflare qui ne renvoient pas
 *   toujours `hostname`) → contrôlé seulement s'il est présent, contre l'hôte
 *   de la requête.
 */
function isHostnameAccepted(hostname: string | undefined, env: Env, request: Request): boolean {
  if (env.TURNSTILE_EXPECTED_HOSTNAME) {
    return hostname === env.TURNSTILE_EXPECTED_HOSTNAME;
  }
  return hostname === undefined || hostname === new URL(request.url).hostname;
}

/** Nom de fichier servi : `DOWNLOAD_ARTIFACT_FILENAME` s'il passe l'allowlist, sinon le défaut (L-02). */
function resolveArtifactFilename(env: Env): string {
  const configured = env.DOWNLOAD_ARTIFACT_FILENAME;
  if (configured === undefined) {
    return DEFAULT_ARTIFACT_FILENAME;
  }
  if (ArtifactFilenameSchema.safeParse(configured).success) {
    return configured;
  }
  console.error("verify-turnstile: DOWNLOAD_ARTIFACT_FILENAME hors allowlist — repli sur le nom par défaut");
  return DEFAULT_ARTIFACT_FILENAME;
}

function artifactHeaders(contentType: string | null | undefined, filename: string): Record<string, string> {
  return {
    "content-type": contentType ?? "application/octet-stream",
    "content-disposition": `attachment; filename="${filename}"`,
    "cache-control": "no-store",
  };
}

async function serveArtifact(env: Env): Promise<Response> {
  const filename = resolveArtifactFilename(env);

  if (env.ARTIFACT_BUCKET) {
    return serveFromBucket(env.ARTIFACT_BUCKET, env.ARTIFACT_OBJECT_KEY ?? filename, filename);
  }
  if (env.DOWNLOAD_ARTIFACT_URL) {
    return proxyArtifact(env.DOWNLOAD_ARTIFACT_URL, filename);
  }

  console.error(
    "verify-turnstile: aucun artefact configuré (ni ARTIFACT_BUCKET ni DOWNLOAD_ARTIFACT_URL) — refus fail-closed",
  );
  return jsonError(503, "artefact_non_configure", MESSAGE_ARTEFACT_INDISPONIBLE);
}

async function serveFromBucket(bucket: R2Bucket, objectKey: string, filename: string): Promise<Response> {
  const object = await bucket.get(objectKey);
  if (!object) {
    console.error("verify-turnstile: objet R2 introuvable — refus fail-closed");
    return jsonError(503, "artefact_indisponible", MESSAGE_ARTEFACT_INDISPONIBLE);
  }
  return new Response(object.body, {
    status: 200,
    headers: {
      ...artifactHeaders(object.httpMetadata?.contentType, filename),
      "content-length": String(object.size),
    },
  });
}

/**
 * Repli sans binding R2 : la fonction proxyfie elle-même l'objet distant
 * (jamais une redirection 302) afin que l'URL réelle ne transite jamais
 * par le navigateur (ni bundle, ni Network tab/Location). Timeout borné
 * (code-quality.md / supabase.md invariant 3) ; généreux car il couvre un
 * artefact binaire potentiellement volumineux — R2 reste la voie
 * recommandée pour un gros fichier (voir README).
 */
async function proxyArtifact(artifactUrl: string, filename: string): Promise<Response> {
  let upstream: Response;
  try {
    upstream = await fetch(artifactUrl, {
      signal: AbortSignal.timeout(ARTIFACT_PROXY_TIMEOUT_MS),
    });
  } catch {
    return jsonError(502, "artefact_indisponible", MESSAGE_ARTEFACT_INDISPONIBLE);
  }
  if (!upstream.ok || !upstream.body) {
    return jsonError(502, "artefact_indisponible", MESSAGE_ARTEFACT_INDISPONIBLE);
  }
  return new Response(upstream.body, {
    status: 200,
    headers: artifactHeaders(upstream.headers.get("content-type"), filename),
  });
}
