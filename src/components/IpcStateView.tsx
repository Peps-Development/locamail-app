import type { ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { StatusBanner } from "@/components/StatusBanner";
import { fr } from "@/lib/i18n";
import type { IpcCallState } from "@/lib/useIpcCall";

interface IpcStateViewProps<T> {
  state: IpcCallState<T>;
  onRetry?: () => void;
  children: (data: T) => ReactNode;
}

/**
 * Rendu standard d'un appel IPC : chargement, « pas encore disponible »
 * (`not_implemented`), erreur typée (message FR de l'orchestrateur) ou succès.
 */
export function IpcStateView<T>({ state, onRetry, children }: IpcStateViewProps<T>) {
  switch (state.status) {
    case "idle":
      return null;
    case "loading":
      return (
        <p role="status" className="text-sm text-muted-foreground">
          {fr.app.chargement}
        </p>
      );
    case "unavailable":
      return (
        <StatusBanner tone="info" title={fr.etats.indisponibleTitre}>
          {fr.etats.indisponible}
        </StatusBanner>
      );
    case "error":
      return (
        <StatusBanner
          tone="error"
          title={fr.etats.erreurTitre}
          action={
            onRetry && (
              <Button size="sm" variant="outline" onClick={onRetry}>
                {fr.etats.reessayer}
              </Button>
            )
          }
        >
          {state.message}
        </StatusBanner>
      );
    case "success":
      return <>{children(state.data)}</>;
  }
}
