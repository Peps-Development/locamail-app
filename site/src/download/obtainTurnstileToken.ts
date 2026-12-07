import { TURNSTILE_ACTION } from "@/download/turnstileConfig";
import type { TurnstileApi } from "@/download/turnstileTypes";

/**
 * Raison d'un échec d'obtention du jeton Turnstile — chaque voie de
 * non-résolution du widget aboutit à l'une d'elles (correctif H-01 de la revue
 * LOT-V2-13 : la Promise ne doit JAMAIS rester en suspens).
 */
export type TurnstileFailureReason =
  | "erreur"
  | "jeton_expire"
  | "defi_interactif_expire"
  | "navigateur_non_supporte"
  | "delai_maximal_depasse";

export class TurnstileTokenError extends Error {
  readonly reason: TurnstileFailureReason;

  constructor(reason: TurnstileFailureReason) {
    super(`turnstile_${reason}`);
    this.name = "TurnstileTokenError";
    this.reason = reason;
  }
}

/** Délai maximal côté client pour obtenir un jeton sans interaction (cas nominal : quelques secondes). */
export const TURNSTILE_TOKEN_DEADLINE_MS = 20_000;

/**
 * Délai maximal, réarmé quand Cloudflare exige une interaction
 * (`before-interactive-callback`) : laisse au visiteur le temps de répondre
 * au défi désormais visible, sans jamais laisser le bouton bloqué.
 */
export const TURNSTILE_INTERACTIVE_DEADLINE_MS = 120_000;

interface ObtainTurnstileTokenOptions {
  turnstile: TurnstileApi;
  container: HTMLElement;
  siteKey: string;
  /** Appelé avec `true` quand le widget devient interactif, `false` au règlement. */
  onInteractionChange?: (required: boolean) => void;
  /** Reçoit l'identifiant du widget rendu (pour `turnstile.remove()`). */
  onWidgetRendered?: (widgetId: string | undefined) => void;
}

/**
 * Rend le widget Turnstile (`appearance: "interaction-only"`,
 * `execution: "execute"`), l'exécute et résout avec le jeton. Rejette avec un
 * `TurnstileTokenError` sur TOUTE voie de non-résolution : `error-callback`,
 * `expired-callback`, `timeout-callback`, `unsupported-callback`, exception de
 * `render`/`execute`, ou dépassement du délai maximal côté client. Le premier
 * événement l'emporte ; les suivants sont ignorés.
 */
export function obtainTurnstileToken({
  turnstile,
  container,
  siteKey,
  onInteractionChange,
  onWidgetRendered,
}: ObtainTurnstileTokenOptions): Promise<string> {
  return new Promise<string>((resolve, reject) => {
    let settled = false;
    let deadline: ReturnType<typeof setTimeout> | undefined;

    const settle = (outcome: () => void) => {
      if (settled) {
        return;
      }
      settled = true;
      clearTimeout(deadline);
      onInteractionChange?.(false);
      outcome();
    };
    const fail = (reason: TurnstileFailureReason) => settle(() => reject(new TurnstileTokenError(reason)));
    const armDeadline = (ms: number) => {
      clearTimeout(deadline);
      deadline = setTimeout(() => fail("delai_maximal_depasse"), ms);
    };

    armDeadline(TURNSTILE_TOKEN_DEADLINE_MS);
    try {
      const widgetId = turnstile.render(container, {
        sitekey: siteKey,
        action: TURNSTILE_ACTION,
        appearance: "interaction-only",
        execution: "execute",
        callback: (token) => settle(() => resolve(token)),
        "error-callback": () => fail("erreur"),
        "expired-callback": () => fail("jeton_expire"),
        "timeout-callback": () => fail("defi_interactif_expire"),
        "unsupported-callback": () => fail("navigateur_non_supporte"),
        "before-interactive-callback": () => {
          if (!settled) {
            onInteractionChange?.(true);
            armDeadline(TURNSTILE_INTERACTIVE_DEADLINE_MS);
          }
        },
      });
      onWidgetRendered?.(widgetId);
      turnstile.execute(container, { action: TURNSTILE_ACTION });
    } catch {
      fail("erreur");
    }
  });
}
