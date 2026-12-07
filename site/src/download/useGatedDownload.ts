import { useCallback, useEffect, useRef, useState } from "react";

import { ALTCHA_ENDPOINT, isAllowedDownloadUrl } from "@/download/altchaConfig";
import { SolveChallengeError, solveChallenge } from "@/download/solveChallenge";
import { startDownload } from "@/download/startDownload";

export type GatedDownloadStatus = "idle" | "verifying" | "error";

const MESSAGE_GENERIQUE =
  "La vérification n'a pas abouti. Rechargez la page et réessayez.";
const MESSAGE_DELAI_DEPASSE =
  "La vérification n'a pas abouti à temps. Cliquez de nouveau sur « Télécharger » pour réessayer.";
const MESSAGE_CONTEXTE_NON_SECURISE =
  "Votre navigateur n'autorise pas la vérification sur une page non sécurisée. Ouvrez le site en https://locamail.fr.";
const MESSAGE_EPREUVE_EXPIREE =
  "La vérification a expiré. Cliquez de nouveau sur « Télécharger » pour réessayer.";

/**
 * Flux de téléchargement protégé par une épreuve de calcul (REQ-039, LOT-34,
 * D-032) :
 * 1. Au clic seulement, charge le widget ALTCHA et résout l'épreuve émise par
 *    le site (`GET /altcha`, même origine, sans cookie) : un calcul de
 *    quelques instants, invisible, aucun tiers contacté.
 * 2. Envoie la solution à `POST /altcha` (`credentials: "omit"`).
 * 3. Si le serveur l'accepte, il renvoie l'URL de la Release GitHub du
 *    `.dmg` ; le client ne navigue que vers une URL de la dernière Release du
 *    dépôt public (`isAllowedDownloadUrl`), jamais vers une autre.
 *
 * Échec à n'importe quelle étape : `status: "error"` avec un message en
 * français, aucun téléchargement déclenché (fail-closed). Aucune de ces
 * étapes ne laisse le bouton bloqué : le calcul est borné dans le temps.
 */
export function useGatedDownload() {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [status, setStatus] = useState<GatedDownloadStatus>("idle");
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const triggerDownload = useCallback(async () => {
    const host = containerRef.current;
    setStatus("verifying");
    setErrorMessage(null);
    if (!host) {
      setStatus("error");
      setErrorMessage(MESSAGE_GENERIQUE);
      return;
    }
    try {
      const payload = await solveChallenge(host);
      const response = await fetch(ALTCHA_ENDPOINT, {
        method: "POST",
        headers: { "content-type": "application/json" },
        credentials: "omit", // sans cookie par construction (REQ-039)
        body: JSON.stringify({ payload }),
      });
      if (!response.ok) {
        throw new ServerRefusal(await readErrorCode(response));
      }
      const body: unknown = await response.json();
      const url = isUrlBody(body) ? body.url : undefined;
      if (!isAllowedDownloadUrl(url)) {
        throw new ServerRefusal(null);
      }
      if (mounted.current) {
        setStatus("idle");
      }
      startDownload(url);
    } catch (error) {
      if (mounted.current) {
        setStatus("error");
        setErrorMessage(messageForFailure(error));
      }
    }
  }, []);

  return { containerRef, status, errorMessage, triggerDownload };
}

class ServerRefusal extends Error {
  constructor(readonly code: string | null) {
    super(code ?? "reponse_inattendue");
    this.name = "ServerRefusal";
  }
}

function messageForFailure(error: unknown): string {
  if (error instanceof SolveChallengeError) {
    switch (error.reason) {
      case "delai_maximal_depasse":
        return MESSAGE_DELAI_DEPASSE;
      case "contexte_non_securise":
        return MESSAGE_CONTEXTE_NON_SECURISE;
      default:
        return MESSAGE_GENERIQUE;
    }
  }
  if (error instanceof ServerRefusal && error.code === "epreuve_expiree") {
    return MESSAGE_EPREUVE_EXPIREE;
  }
  return MESSAGE_GENERIQUE;
}

async function readErrorCode(response: Response): Promise<string | null> {
  try {
    const body: unknown = await response.json();
    if (typeof body === "object" && body !== null && "error" in body) {
      const code = (body as { error: unknown }).error;
      return typeof code === "string" ? code : null;
    }
  } catch {
    // Réponse non JSON : message générique.
  }
  return null;
}

function isUrlBody(value: unknown): value is { url: unknown } {
  return typeof value === "object" && value !== null && "url" in value;
}
