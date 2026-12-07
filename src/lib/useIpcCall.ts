/**
 * Appel IPC avec état typé pour les écrans.
 *
 * Distingue l'erreur `not_implemented` (fonction pas encore livrée → état
 * « pas encore disponible », sans alarme) des vraies erreurs applicatives.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage, isAppError } from "@/ipc";

export type IpcCallState<T> =
  | { status: "idle" }
  | { status: "loading" }
  | { status: "success"; data: T }
  | { status: "unavailable" }
  | { status: "error"; message: string };

/** Traduit un rejet IPC en état d'écran. */
export function toFailureState(e: unknown): IpcCallState<never> {
  if (isAppError(e) && e.kind === "not_implemented") return { status: "unavailable" };
  return { status: "error", message: errorMessage(e) };
}

/**
 * `auto` = appel au montage (lecture d'état) ; sinon l'appel attend `run()`
 * (action déclenchée par l'utilisateur).
 */
export function useIpcCall<T>(call: () => Promise<T>, { auto = false } = {}) {
  const [state, setState] = useState<IpcCallState<T>>(
    auto ? { status: "loading" } : { status: "idle" },
  );
  const callRef = useRef(call);
  const mounted = useRef(true);

  useEffect(() => {
    callRef.current = call;
  });

  // N'écrit l'état qu'après l'await (jamais de setState synchrone dans un effet).
  const execute = useCallback(async () => {
    try {
      const data = await callRef.current();
      if (mounted.current) setState({ status: "success", data });
    } catch (e) {
      if (mounted.current) setState(toFailureState(e));
    }
  }, []);

  const run = useCallback(() => {
    setState({ status: "loading" });
    return execute();
  }, [execute]);

  useEffect(() => {
    mounted.current = true;
    if (auto) void execute();
    return () => {
      mounted.current = false;
    };
  }, [auto, execute]);

  return { state, run };
}
