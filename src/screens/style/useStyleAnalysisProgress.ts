import { useCallback, useEffect, useRef, useState } from "react";
import { getStyleAnalysisState, onStyleProgress, startStyleAnalysis } from "@/ipc";
import type { StyleAnalysisState } from "@/ipc";
import { fr } from "@/lib/i18n";

/**
 * Cadence de repli du polling pendant `running` — couvre la relance
 * manuelle (Réglages, `start()`) qui n'émet jamais `style://progress` (pas
 * d'`AppHandle` dans son contrat IPC gelé, HANDOFF LOT-V2-06) et la fenêtre
 * où l'événement de l'analyse automatique serait manqué (app réouverte en
 * cours d'analyse).
 */
export const STYLE_POLL_INTERVAL_MS = 1500;

/**
 * Avancement de l'analyse de style (REQ-033/036) — combine deux sources :
 *
 * - `style://progress` (événement) : mise à jour immédiate, mais émis
 *   **seulement** pendant le déclenchement automatique du premier lancement
 *   (`maybe_enqueue_initial`, `AppHandle` disponible) — jamais pendant une
 *   relance via `start()` (bouton Réglages, LOT-V2-09 étape 3).
 * - `get_style_analysis_state` (polling) : seule source fiable pendant une
 *   relance manuelle, et filet de sécurité si l'événement a été manqué.
 *
 * Lecture initiale au montage, puis polling tant que `status === "running"`
 * (jamais pendant `not_started`/`done`, pour ne pas solliciter l'IPC sans
 * raison). Abonnement à l'événement pendant toute la durée de vie du
 * composant (même motif que `RetrievalProvider`/`onSimulationProgress`) :
 * échec silencieux hors Tauri (aperçu navigateur, tests sans mock dédié).
 *
 * `retry` (LOT-V2-24c) relance l'analyse après un état `failed` : l'état
 * renvoyé par `start_style_analysis` (`running`) relance aussitôt le polling.
 * Un échec de la relance elle-même est restitué en `failed`.
 */
export function useStyleAnalysisProgress(): {
  state: StyleAnalysisState;
  retry: () => void;
} {
  const [state, setState] = useState<StyleAnalysisState>({ status: "not_started" });
  const mounted = useRef(true);

  const refresh = useCallback(() => {
    void getStyleAnalysisState()
      .then((s) => {
        if (mounted.current) setState(s);
      })
      .catch(() => {
        // Commande pas encore livrée / transitoire : garder le dernier état connu.
      });
  }, []);

  useEffect(() => {
    mounted.current = true;
    refresh();

    let unlisten: (() => void) | undefined;
    let disposed = false;
    Promise.resolve()
      .then(() =>
        onStyleProgress((p) => {
          if (mounted.current) setState({ status: "running", done: p.done, total: p.total });
        }),
      )
      .then((fn) => {
        if (typeof fn !== "function") return;
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {
        // Hors Tauri : pas d'événements, le polling ci-dessous suffit.
      });

    return () => {
      disposed = true;
      mounted.current = false;
      unlisten?.();
    };
  }, [refresh]);

  useEffect(() => {
    if (state.status !== "running") return;
    const id = setInterval(refresh, STYLE_POLL_INTERVAL_MS);
    return () => clearInterval(id);
  }, [state.status, refresh]);

  const retry = useCallback(() => {
    void startStyleAnalysis()
      .then((s) => {
        if (mounted.current) setState(s);
      })
      .catch((e: unknown) => {
        const message =
          typeof e === "object" && e !== null && "message" in e && typeof e.message === "string"
            ? e.message
            : fr.styleProgression.echecRelance;
        if (mounted.current) setState({ status: "failed", message });
      });
  }, []);

  return { state, retry };
}
