import { type RefObject, useCallback, useEffect, useRef, useState } from "react";

import { loadTurnstileScript } from "@/download/loadTurnstileScript";
import { obtainTurnstileToken, TurnstileTokenError } from "@/download/obtainTurnstileToken";
import { getTurnstileSiteKey, TURNSTILE_VERIFY_ENDPOINT } from "@/download/turnstileConfig";
import type { TurnstileApi } from "@/download/turnstileTypes";

export type GatedDownloadStatus = "idle" | "verifying" | "error";

const MESSAGE_CLE_MANQUANTE =
  "Le téléchargement protégé n'est pas configuré sur cet environnement.";
const MESSAGE_GENERIQUE = "Vérification anti-robot échouée. Rechargez la page et réessayez.";
const MESSAGE_DELAI_DEPASSE =
  "La vérification anti-robot n'a pas abouti à temps. Cliquez de nouveau sur « Télécharger » pour réessayer.";
const MESSAGE_NAVIGATEUR_NON_SUPPORTE =
  "Votre navigateur n'est pas pris en charge par la vérification anti-robot. Essayez avec un navigateur à jour.";

/**
 * Flux de téléchargement gardé par Turnstile (REQ-039, LOT-V2-13) :
 * 1. Au clic, charge le script Turnstile à la demande (jamais avant,
 *    jamais sur une autre page — voir `loadTurnstileScript.ts`).
 * 2. Rend le widget (`appearance: "interaction-only"`, `execution: "execute"`
 *    — voir `obtainTurnstileToken.ts`) : invisible dans le cas nominal, rendu
 *    visible et cliquable si Cloudflare exige une interaction
 *    (`interactionRequired`), avec un délai maximal côté client — aucune voie
 *    de non-résolution du widget ne laisse le bouton bloqué (H-01).
 * 3. Envoie le jeton obtenu à `verify-turnstile` (même origine,
 *    `credentials: "omit"` — cookieless par construction, REQ-039).
 * 4. Si la fonction edge accepte, transforme la réponse en téléchargement de
 *    fichier (`Blob` → lien `blob:` temporaire) — ce qui a pour effet
 *    secondaire de rendre l'attribut `download` fiable même si l'artefact
 *    réel est proxyfié depuis une autre origine côté serveur (contrairement
 *    au lien `<a href>` direct de LOT-V2-12, cf. finding L-01 de la revue de
 *    ce lot).
 *
 * Échec à n'importe quelle étape → `status: "error"` avec un message en
 * français, jamais de téléchargement déclenché (fail-closed côté client,
 * en complément du fail-closed côté fonction edge).
 */
export function useGatedDownload(artifactFilenameFallback: string) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const widgetIdRef = useRef<string | undefined>(undefined);
  const [status, setStatus] = useState<GatedDownloadStatus>("idle");
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [interactionRequired, setInteractionRequired] = useState(false);

  useEffect(() => {
    return () => {
      if (widgetIdRef.current && window.turnstile) {
        window.turnstile.remove(widgetIdRef.current);
      }
    };
  }, []);

  const triggerDownload = useCallback(async () => {
    setStatus("verifying");
    setErrorMessage(null);

    const siteKey = getTurnstileSiteKey();
    if (!siteKey) {
      setStatus("error");
      setErrorMessage(MESSAGE_CLE_MANQUANTE);
      return;
    }
    const container = containerRef.current;
    if (!container) {
      setStatus("error");
      setErrorMessage(MESSAGE_GENERIQUE);
      return;
    }

    try {
      const turnstile = await loadTurnstileScript();
      removeWidget(turnstile, widgetIdRef);

      let token: string;
      try {
        token = await obtainTurnstileToken({
          turnstile,
          container,
          siteKey,
          onInteractionChange: setInteractionRequired,
          onWidgetRendered: (widgetId) => {
            widgetIdRef.current = widgetId;
          },
        });
      } finally {
        // Jeton obtenu ou échec : le widget (éventuellement devenu visible)
        // n'a plus de raison d'être affiché ; un nouveau clic le re-rend.
        removeWidget(turnstile, widgetIdRef);
      }

      const response = await fetch(TURNSTILE_VERIFY_ENDPOINT, {
        method: "POST",
        headers: { "content-type": "application/json" },
        credentials: "omit", // cookieless par construction (REQ-039)
        body: JSON.stringify({ token }),
      });

      if (!response.ok) {
        setStatus("error");
        setErrorMessage(await readErrorMessage(response));
        return;
      }

      const blob = await response.blob();
      const filename = extractFilename(response.headers.get("content-disposition")) ?? artifactFilenameFallback;
      saveBlob(blob, filename);
      setStatus("idle");
    } catch (error) {
      setStatus("error");
      setErrorMessage(messageForFailure(error));
    }
  }, [artifactFilenameFallback]);

  return { containerRef, status, errorMessage, interactionRequired, triggerDownload };
}

function removeWidget(turnstile: TurnstileApi, widgetIdRef: RefObject<string | undefined>): void {
  if (widgetIdRef.current) {
    turnstile.remove(widgetIdRef.current);
    widgetIdRef.current = undefined;
  }
}

function messageForFailure(error: unknown): string {
  if (!(error instanceof TurnstileTokenError)) {
    return MESSAGE_GENERIQUE;
  }
  switch (error.reason) {
    case "delai_maximal_depasse":
    case "defi_interactif_expire":
      return MESSAGE_DELAI_DEPASSE;
    case "navigateur_non_supporte":
      return MESSAGE_NAVIGATEUR_NON_SUPPORTE;
    default:
      return MESSAGE_GENERIQUE;
  }
}

async function readErrorMessage(response: Response): Promise<string> {
  try {
    const body: unknown = await response.json();
    if (isMessageBody(body)) {
      return body.message;
    }
  } catch {
    // Réponse non-JSON — message générique ci-dessous.
  }
  return MESSAGE_GENERIQUE;
}

function isMessageBody(value: unknown): value is { message: string } {
  return (
    typeof value === "object" &&
    value !== null &&
    "message" in value &&
    typeof (value as { message: unknown }).message === "string"
  );
}

function extractFilename(contentDisposition: string | null): string | null {
  if (!contentDisposition) {
    return null;
  }
  const match = /filename="?([^";]+)"?/i.exec(contentDisposition);
  return match?.[1] ?? null;
}

function saveBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  link.remove();
  URL.revokeObjectURL(url);
}
