import { useEffect, useRef } from "react";
import { runSync } from "@/ipc";

/** Cadence de synchronisation retenue dans la plage 2–5 min de REQ-012. */
export const SYNC_INTERVAL_MS = 3 * 60 * 1000;

/**
 * Boucle de synchronisation périodique (REQ-012) : un appel immédiat au
 * montage, puis un appel toutes les `SYNC_INTERVAL_MS`, jamais deux passes
 * simultanées. S'arrête au démontage ou dès qu'une passe renvoie
 * `account_status: "needs_reconnect"` — l'écran de reconnexion (LOT-22.2)
 * prend alors le relais, aucun nouvel appel n'est émis (AC-021).
 *
 * `skip()` est relu à chaque tic (jamais mémorisé) : il suspend ce seul tic
 * sans casser la cadence — utilisé pour ne pas synchroniser pendant qu'une
 * mini-simulation est en cours.
 */
export function useSyncLoop(skip: () => boolean): void {
  const skipRef = useRef(skip);

  // Hors du corps de rendu (règle react-hooks/refs) : s'exécute après chaque
  // commit, sans dépendances, pour que le tic lise toujours le dernier
  // `skip` sans recréer l'intervalle à chaque rendu.
  useEffect(() => {
    skipRef.current = skip;
  });

  useEffect(() => {
    let stopped = false;
    let pending = false;

    const tick = async () => {
      if (stopped || pending || skipRef.current()) return;
      pending = true;
      try {
        const outcome = await runSync();
        if (outcome.account_status === "needs_reconnect") stopped = true;
      } catch {
        // Erreur transitoire ou commande pas encore livrée (LOT-22.1) :
        // boucle silencieuse (aucune alarme utilisateur), la cadence continue.
      } finally {
        pending = false;
      }
    };

    void tick();
    const id = setInterval(() => void tick(), SYNC_INTERVAL_MS);
    return () => {
      stopped = true;
      clearInterval(id);
    };
  }, []);
}
