import { useCallback, useEffect, useRef, useState } from "react";
import { getFullMessageBody } from "@/ipc";
import { toFailureState, type IpcCallState } from "@/lib/useIpcCall";

export interface FullMailBody {
  /** Chargement / succès (texte complet) / erreur typée / « pas encore disponible ». */
  state: IpcCallState<string>;
  /** Déclenche la récupération à la demande (clic « Lire le mail complet »). */
  load: () => void;
  /** Écarte le corps déjà chargé (repli du bouton) — remet l'état à "idle". */
  close: () => void;
}

const IDLE: IpcCallState<string> = { status: "idle" };

interface Snapshot {
  gmailId: string;
  call: IpcCallState<string>;
}

/**
 * Récupération à la demande du corps complet d'un mail (REQ-050, volet UI).
 *
 * Invariant mémoire-seule (SPEC-V2 §7.3, RV-11) : le texte ne transite que
 * par l'état React de ce hook — jamais `localStorage`, jamais un cache
 * persistant (pas de `staleTime` Tanstack Query écrit sur disque), jamais une
 * nouvelle colonne côté store. `getFullMessageBody` (`@/ipc`) ne fait lui-même
 * aucune écriture base (LOT-V2-05, `mail_body.rs`) ; ce hook ne doit pas
 * contourner cet invariant en ajoutant son propre cache.
 *
 * Changement de mail sélectionné : `snapshot` est **réellement réinitialisé**
 * pendant le rendu — pas seulement masqué par une comparaison d'affichage —
 * via le motif React officiel « ajuster l'état au changement de prop en
 * comparant pendant le rendu », entièrement basé sur `useState`
 * (`trackedGmailId`) : aucun `ref` n'est lu ni écrit pendant le rendu, ce qui
 * serait banni par `react-hooks/refs`. `setState` dans un `useEffect` au seul
 * changement d'une prop reste banni par `react-hooks/set-state-in-effect` —
 * ce motif-ci n'est pas un effet : React rejoue le composant avec le nouvel
 * état avant de peindre, sans round-trip.
 *
 * Correctif revue (constat H-01) : la version précédente ne faisait que
 * **dériver** l'affichage (`snapshot.gmailId === gmailId ? snapshot.call :
 * IDLE`) sans jamais réécrire `snapshot` — revenir sur un mail déjà consulté
 * (A → B → A) réaffichait donc son corps instantanément depuis l'état
 * retenu, **sans nouvel appel IPC**. `snapshot` est maintenant réellement
 * remis à `IDLE` dès que `gmailId` change (bloc ci-dessous), donc
 * `state = snapshot.call` n'est plus une simple dérivation de confort.
 *
 * Deux garde-fous distincts protègent les réponses asynchrones obsolètes :
 * - `tokenRef` (même convention que `useMailActions.move`, correctif revue
 *   LOT-V2-22 constat M-01) : couvre le chevauchement de deux appels pour
 *   **le même** `gmailId` (`close()` pendant un chargement, ou un second
 *   `load()` avant que le premier ne résolve). Lu/écrit uniquement dans les
 *   callbacks de `load()`/`close()` (jamais pendant le rendu).
 * - `latestGmailIdRef` : synchronisé par un effet qui ne fait qu'écrire le
 *   ref (aucun `setState`, donc hors de portée de
 *   `react-hooks/set-state-in-effect`) — permet à une réponse tardive pour
 *   un `gmailId` qui n'est plus sélectionné de se reconnaître obsolète et de
 *   ne jamais réécrire `snapshot` pour le mauvais mail.
 */
export function useFullMailBody(gmailId: string): FullMailBody {
  const [snapshot, setSnapshot] = useState<Snapshot>({ gmailId, call: IDLE });
  const [trackedGmailId, setTrackedGmailId] = useState(gmailId);
  const tokenRef = useRef(0);
  const latestGmailIdRef = useRef(gmailId);

  useEffect(() => {
    latestGmailIdRef.current = gmailId;
  }, [gmailId]);

  if (trackedGmailId !== gmailId) {
    setTrackedGmailId(gmailId);
    setSnapshot({ gmailId, call: IDLE }); // setState pendant le rendu — pattern React officiel
  }

  const state = snapshot.call;

  const load = useCallback(() => {
    const token = ++tokenRef.current;
    setSnapshot({ gmailId, call: { status: "loading" } });
    void getFullMessageBody(gmailId)
      .then((data) => {
        if (tokenRef.current !== token || latestGmailIdRef.current !== gmailId) return; // obsolète
        setSnapshot({ gmailId, call: { status: "success", data } });
      })
      .catch((e: unknown) => {
        if (tokenRef.current !== token || latestGmailIdRef.current !== gmailId) return;
        setSnapshot({ gmailId, call: toFailureState(e) });
      });
  }, [gmailId]);

  const close = useCallback(() => {
    tokenRef.current += 1;
    setSnapshot({ gmailId, call: IDLE });
  }, [gmailId]);

  return { state, load, close };
}
