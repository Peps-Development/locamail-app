import { TURNSTILE_SCRIPT_SRC } from "@/download/turnstileConfig";
import type { TurnstileApi } from "@/download/turnstileTypes";

const SCRIPT_ELEMENT_ID = "cf-turnstile-script";

/**
 * Injecte le script Turnstile dans `<head>`, une seule fois (idempotent via
 * l'`id` du `<script>`, pas d'état mémoïsé au niveau module — pas de fuite
 * d'état entre tests, chaque rendu vérifie le DOM réel).
 *
 * N'est appelé que depuis `useGatedDownload.ts`, lui-même déclenché au clic
 * sur « Télécharger » dans `Download.tsx` : jamais au chargement de
 * l'accueil ni d'aucune autre page (voir `site/README.md` § Flux de données
 * — Turnstile est le seul tiers chargé par ce site, et seulement à la
 * demande).
 */
export function loadTurnstileScript(): Promise<TurnstileApi> {
  if (window.turnstile) {
    return Promise.resolve(window.turnstile);
  }

  const existing = document.getElementById(SCRIPT_ELEMENT_ID);
  if (existing) {
    return new Promise((resolve, reject) => {
      existing.addEventListener("load", () => resolveTurnstile(resolve, reject));
      existing.addEventListener("error", () => reject(new Error("turnstile_script_error")));
    });
  }

  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.id = SCRIPT_ELEMENT_ID;
    script.src = TURNSTILE_SCRIPT_SRC;
    script.async = true;
    script.defer = true;
    script.addEventListener("load", () => resolveTurnstile(resolve, reject));
    script.addEventListener("error", () => {
      script.remove();
      reject(new Error("turnstile_script_error"));
    });
    document.head.appendChild(script);
  });
}

function resolveTurnstile(resolve: (api: TurnstileApi) => void, reject: (reason: Error) => void): void {
  if (window.turnstile) {
    resolve(window.turnstile);
  } else {
    reject(new Error("turnstile_unavailable_after_load"));
  }
}
