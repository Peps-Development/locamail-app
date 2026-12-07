import { z } from "zod";

import type { InstallPingEnv, PagesFunction } from "./types";

/**
 * Pages Function `/install-ping` (POST) — REQ-040, REQ-042, LOT-V2-14.
 *
 * Reçoit le ping d'installation anonyme, opt-in, émis au plus une fois par
 * installation par l'app (`src-tauri/src/install_ping.rs`) et incrémente un
 * compteur privé (Workers Analytics Engine, binding `INSTALL_PING_COUNTER`).
 *
 * Séparation stricte (REQ-042) — ce que la fonction lit, et rien d'autre :
 * - le corps, accepté SEULEMENT s'il vaut exactement `{"v":1}` (version du
 *   schéma du ping ; tout champ supplémentaire → 400, rien n'est compté) ;
 * - aucun en-tête : ni `CF-Connecting-IP`, ni `User-Agent`, ni cookie.
 * Le point de données écrit est constant (aucune valeur issue de la
 * requête) : le compteur ne peut, par construction, contenir ni contenu de
 * mail, ni PII, ni identifiant d'appareil.
 *
 * Best-effort côté app : la réponse n'est jamais lue par l'app (échec
 * silencieux) — les codes d'erreur servent uniquement au diagnostic.
 */

/** Plafond du corps : `{"v":1}` fait 7 octets ; tout corps plus gros est rejeté sans être lu en entier. */
const MAX_BODY_BYTES = 64;

/** Point de données constant — voir la doc de tête. */
const DATA_POINT = { indexes: ["install"], blobs: ["v1"], doubles: [1] };

const PayloadSchema = z.object({ v: z.literal(1) }).strict();

function jsonError(status: number, error: string): Response {
  return new Response(JSON.stringify({ error }), {
    status,
    headers: {
      "content-type": "application/json; charset=utf-8",
      "cache-control": "no-store",
    },
  });
}

export const onRequestPost: PagesFunction<InstallPingEnv> = async (context) => {
  const { request, env } = context;

  const body = await readBoundedText(request);
  if (body === null) {
    return jsonError(413, "corps_trop_gros");
  }

  let payload: unknown;
  try {
    payload = JSON.parse(body);
  } catch {
    return jsonError(400, "corps_invalide");
  }
  if (!PayloadSchema.safeParse(payload).success) {
    return jsonError(400, "corps_invalide");
  }

  if (!env.INSTALL_PING_COUNTER) {
    console.error("install-ping: binding INSTALL_PING_COUNTER manquant — ping non compté");
    return jsonError(503, "compteur_non_configure");
  }
  try {
    env.INSTALL_PING_COUNTER.writeDataPoint(DATA_POINT);
  } catch {
    console.error("install-ping: écriture Analytics Engine en erreur — ping non compté");
    return jsonError(503, "compteur_indisponible");
  }

  return new Response(null, { status: 204, headers: { "cache-control": "no-store" } });
};

/**
 * Lit le corps en s'arrêtant dès que {@link MAX_BODY_BYTES} est dépassé
 * (un `Content-Length` peut mentir ou manquer) ; `null` = trop gros.
 */
async function readBoundedText(request: Request): Promise<string | null> {
  if (!request.body) {
    return "";
  }
  const reader = request.body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) {
      break;
    }
    total += value.byteLength;
    if (total > MAX_BODY_BYTES) {
      await reader.cancel();
      return null;
    }
    chunks.push(value);
  }
  const bytes = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return new TextDecoder().decode(bytes);
}
