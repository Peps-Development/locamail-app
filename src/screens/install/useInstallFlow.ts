/**
 * Flux d'installation : préflight au montage (aucun téléchargement), état
 * courant pour la reprise (US-03), abonnement à `install://progress`, puis
 * `start_install` uniquement si le préflight ne bloque pas (US-01).
 */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  getInstallState,
  onInstallProgress,
  runPreflight,
  startInstall,
  type InstallState,
  type PreflightReport,
} from "@/ipc";
import { toFailureState, type IpcCallState } from "@/lib/useIpcCall";

export function useInstallFlow() {
  const [initial, setInitial] = useState<IpcCallState<InstallState>>({ status: "loading" });
  const [preflight, setPreflight] = useState<IpcCallState<PreflightReport>>({ status: "loading" });
  const [install, setInstall] = useState<IpcCallState<InstallState>>({ status: "idle" });
  const [live, setLive] = useState<InstallState | null>(null);
  const mounted = useRef(true);

  const safe = useCallback(<T>(set: (v: T) => void) => {
    return (v: T) => {
      if (mounted.current) set(v);
    };
  }, []);

  const loadInitial = useCallback(async () => {
    try {
      safe(setInitial)({ status: "success", data: await getInstallState() });
    } catch (e) {
      safe(setInitial)(toFailureState(e));
    }
  }, [safe]);

  /** Renvoie le rapport, ou `null` si le préflight n'a pas pu s'exécuter. */
  const checkSystem = useCallback(async (): Promise<PreflightReport | null> => {
    try {
      const report = await runPreflight();
      safe(setPreflight)({ status: "success", data: report });
      return report;
    } catch (e) {
      safe(setPreflight)(toFailureState(e));
      return null;
    }
  }, [safe]);

  useEffect(() => {
    mounted.current = true;
    void loadInitial();
    void checkSystem();
    let unlisten: (() => void) | undefined;
    let disposed = false;
    Promise.resolve()
      .then(() => onInstallProgress((s) => safe(setLive)(s)))
      .then((fn) => {
        if (typeof fn !== "function") return;
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {
        // Hors Tauri (aperçu navigateur) : pas d'événements, l'état final suffit.
      });
    return () => {
      disposed = true;
      mounted.current = false;
      unlisten?.();
    };
  }, [loadInitial, checkSystem, safe]);

  const recheck = useCallback(() => {
    setPreflight({ status: "loading" });
    return checkSystem();
  }, [checkSystem]);

  const launch = useCallback(async () => {
    setPreflight({ status: "loading" });
    const report = await checkSystem();
    // Préflight bloquant ou impossible : on ne télécharge rien.
    if (!report || report.blocking.length > 0) return;
    safe(setInstall)({ status: "loading" });
    try {
      const final = await startInstall();
      safe(setLive)(final);
      safe(setInstall)({ status: "success", data: final });
    } catch (e) {
      safe(setInstall)(toFailureState(e));
    }
  }, [checkSystem, safe]);

  const current = live ?? (initial.status === "success" ? initial.data : null);

  return { initial, preflight, install, current, launch, recheck, reloadInitial: loadInitial };
}
