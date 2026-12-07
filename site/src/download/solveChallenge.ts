import { ALTCHA_DEADLINE_MS, ALTCHA_ENDPOINT } from "@/download/altchaConfig";
import { loadAltcha } from "@/download/loadAltcha";

export type SolveFailureReason = "delai_maximal_depasse" | "contexte_non_securise" | "echec";

export class SolveChallengeError extends Error {
  constructor(readonly reason: SolveFailureReason) {
    super(reason);
    this.name = "SolveChallengeError";
  }
}

/**
 * Le widget est un élément personnalisé (Svelte) : `configure` et `verify` n'existent qu'après sa
 * connexion au document, un tour de boucle plus tard. Les appeler aussitôt lève « is not a
 * function » (constaté dans Chrome avec le vrai widget) : on attend, au plus ~1 s.
 */
const READY_ATTEMPTS = 100;
const READY_STEP_MS = 10;

async function whenReady(widget: HTMLElement & { configure?: unknown; verify?: unknown }): Promise<void> {
  for (let attempt = 0; attempt < READY_ATTEMPTS; attempt += 1) {
    if (typeof widget.configure === "function" && typeof widget.verify === "function") {
      return;
    }
    await new Promise<void>((resolve) => window.setTimeout(resolve, READY_STEP_MS));
  }
  throw new SolveChallengeError("echec");
}

/**
 * Résout l'épreuve de calcul du site et renvoie la solution (charge utile
 * ALTCHA en base64), à renvoyer telle quelle à `POST /altcha`.
 *
 * Le widget est créé par programme, invisible (`display: "invisible"`), sans
 * cookie (`credentials: "omit"`), puis retiré du DOM dans tous les cas. Il
 * n'envoie rien d'autre que la requête GET de l'épreuve vers `/altcha`
 * (même origine). Le calcul s'arrête à `ALTCHA_DEADLINE_MS`.
 */
export async function solveChallenge(host: HTMLElement): Promise<string> {
  if (!window.isSecureContext) {
    throw new SolveChallengeError("contexte_non_securise");
  }
  await loadAltcha();

  const widget = document.createElement("altcha-widget");
  host.appendChild(widget);
  const controller = new AbortController();
  const timer = window.setTimeout(() => controller.abort(), ALTCHA_DEADLINE_MS);
  try {
    await whenReady(widget);
    await widget.configure({
      challenge: ALTCHA_ENDPOINT,
      credentials: "omit",
      display: "invisible",
      auto: "off",
      humanInteractionSignature: false,
      hideLogo: true,
      hideFooter: true,
    });
    const result = await widget.verify({ controller });
    if (controller.signal.aborted) {
      throw new SolveChallengeError("delai_maximal_depasse");
    }
    if (!result || typeof result.payload !== "string" || result.payload === "") {
      throw new SolveChallengeError("echec");
    }
    return result.payload;
  } catch (error) {
    if (error instanceof SolveChallengeError) {
      throw error;
    }
    throw new SolveChallengeError(controller.signal.aborted ? "delai_maximal_depasse" : "echec");
  } finally {
    window.clearTimeout(timer);
    widget.remove();
  }
}
