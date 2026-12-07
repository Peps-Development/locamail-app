/**
 * Contexte app-level de récupération des mails (hotfix LOT-V2-03c, constat
 * utilisateur) : avant ce hotfix, l'étape 3 de l'onboarding (« Récupérer mes
 * mails ») gardait son état (`useIpcCall`) localement dans `Onboarding.tsx` —
 * démonter cet écran (navigation vers un autre onglet) perdait toute trace de
 * la récupération en cours côté UI, même si `run_mini_simulation` continuait
 * réellement côté Rust. Résultat observé : bouton grisé sans aucun retour
 * visible, puis redemande du clic 3 au retour sur l'onglet Installation.
 *
 * Ce contexte, monté une seule fois dans `App.tsx` (donc jamais démonté par
 * la navigation entre onglets), porte désormais :
 *  - l'état de l'appel (`idle`/`loading`/`success`/`unavailable`/`error`,
 *    même forme que `IpcCallState` pour rester cohérent avec le reste de
 *    l'app) ;
 *  - la progression live (`simulation://progress`), abonnement unique porté
 *    par le fournisseur (jamais par un écran) ;
 *  - une garde anti-parallèle : `start()` est un no-op si un run est déjà en
 *    cours, qu'il ait été lancé depuis l'onboarding ou depuis le tableau de
 *    bord (bouton « Actualiser ») — un seul run en vol, quel que soit
 *    l'appelant ;
 *  - `successCount`, pour distinguer le tout premier succès de la séance
 *    (message de premier lancement de l'analyse de style, REQ-036) d'une
 *    relance ultérieure, sans dépendre de quel écran a cliqué.
 *
 * `Onboarding.tsx` (étape 3) et `Dashboard.tsx` (bouton « Actualiser »)
 * consomment tous les deux `useRetrieval()` : même run, même progression, (security-basics-exception: D-014 (useRetrieval, not eval))
 * visible depuis n'importe quel onglet.
 *
 * Hotfix LOT-V2-03e (constat utilisateur) : « Actualiser » sur le tableau de
 * bord ne doit plus relancer la récupération initiale (`start`/`run_mini_
 * simulation`, jusqu'à 50 mails reclassés en entier) mais une passe
 * incrémentale (`refresh`/`run_sync`, REQ-012 — ne traite que les mails
 * jamais vus depuis le dernier point de référence Gmail). Les deux runs
 * restent mutuellement exclusifs (`busyRef` partagé) et partagent le même
 * abonnement de progression (`simulation://progress`) : côté Rust,
 * `ipc::run_sync` émet désormais cet événement exactement comme
 * `run_mini_simulation`, aucun nouveau type ni nouvel événement IPC. `start`
 * garde seul l'incrément de `successCount` (message de premier lancement de
 * l'analyse de style, REQ-036 — ne doit jamais réapparaître sur un
 * `refresh`).
 */
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import {
  onSimulationProgress,
  runMiniSimulation,
  runSync,
  type SimulationResult,
  type SyncOutcome,
} from "@/ipc";
import { toFailureState, type IpcCallState } from "@/lib/useIpcCall";

export interface RetrievalContextValue {
  state: IpcCallState<SimulationResult>;
  /** Résultat de la dernière passe incrémentale (hotfix LOT-V2-03e). */
  refreshState: IpcCallState<SyncOutcome>;
  /** Nombre de mails traités pour le run en cours (0 avant le premier événement). */
  processed: number;
  /** Total annoncé pour le run en cours (0 = pas encore connu, affichage indéterminé). */
  total: number;
  /** Nombre de runs réussis depuis le montage de l'app (jamais réinitialisé). */
  successCount: number;
  /** Vrai si une récupération OU une actualisation est en cours (garde anti-parallèle commune). */
  busy: boolean;
  /** Démarre une récupération ; sans effet si un run est déjà en cours (garde anti-parallèle). */
  start: () => void;
  /** Démarre une passe incrémentale ; sans effet si un run est déjà en cours (garde anti-parallèle). */
  refresh: () => void;
}

const RetrievalContext = createContext<RetrievalContextValue | null>(null);

export function RetrievalProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<IpcCallState<SimulationResult>>({ status: "idle" });
  const [refreshState, setRefreshState] = useState<IpcCallState<SyncOutcome>>({ status: "idle" });
  const [progress, setProgress] = useState({ processed: 0, total: 0 });
  const [successCount, setSuccessCount] = useState(0);
  // Garde anti-parallèle commune aux deux runs (`start` et `refresh`) : un
  // seul run en vol, quel que soit son type ou l'écran qui l'a déclenché.
  const busyRef = useRef(false);
  const mounted = useRef(true);

  // Abonnement permanent (pas seulement pendant un run) : porté par le
  // fournisseur, jamais par un écran, pour survivre à la navigation entre
  // onglets. Hors Tauri (aperçu navigateur, tests sans mock dédié) : échec
  // silencieux, même garde que `useInstallFlow.ts`/`onInstallProgress`.
  useEffect(() => {
    mounted.current = true;
    let unlisten: (() => void) | undefined;
    let disposed = false;
    Promise.resolve()
      .then(() =>
        onSimulationProgress((p) => {
          if (mounted.current) setProgress({ processed: p.processed, total: p.total });
        }),
      )
      .then((fn) => {
        if (typeof fn !== "function") return;
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {
        // Hors Tauri : pas d'événements, l'état final (succès/erreur) suffit.
      });
    return () => {
      disposed = true;
      mounted.current = false;
      unlisten?.();
    };
  }, []);

  const start = useCallback(() => {
    if (busyRef.current) return; // un seul run en vol (tous écrans confondus)
    busyRef.current = true;
    setProgress({ processed: 0, total: 0 });
    setState({ status: "loading" });
    runMiniSimulation().then(
      (data) => {
        busyRef.current = false;
        if (!mounted.current) return;
        setSuccessCount((n) => n + 1);
        setState({ status: "success", data });
      },
      (e: unknown) => {
        busyRef.current = false;
        if (!mounted.current) return;
        setState(toFailureState(e));
      },
    );
  }, []);

  const refresh = useCallback(() => {
    if (busyRef.current) return; // un seul run en vol (tous écrans confondus)
    busyRef.current = true;
    setProgress({ processed: 0, total: 0 });
    setRefreshState({ status: "loading" });
    runSync().then(
      (data) => {
        busyRef.current = false;
        if (!mounted.current) return;
        setRefreshState({ status: "success", data });
      },
      (e: unknown) => {
        busyRef.current = false;
        if (!mounted.current) return;
        setRefreshState(toFailureState(e));
      },
    );
  }, []);

  const busy = state.status === "loading" || refreshState.status === "loading";

  return (
    <RetrievalContext.Provider
      value={{ state, refreshState, ...progress, successCount, busy, start, refresh }}
    >
      {children}
    </RetrievalContext.Provider>
  );
}

/** À utiliser uniquement sous `RetrievalProvider` (monté une fois dans `App.tsx`). */
export function useRetrieval(): RetrievalContextValue { // security-basics-exception: D-014 (useRetrieval, not eval)
  const ctx = useContext(RetrievalContext);
  if (!ctx) throw new Error("useRetrieval doit être utilisé sous RetrievalProvider.");
  return ctx;
}
