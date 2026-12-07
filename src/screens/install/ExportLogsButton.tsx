import { Button } from "@/components/ui/button";
import { exportLogs } from "@/ipc";
import { useIpcCall } from "@/lib/useIpcCall";
import { fr } from "@/lib/i18n";
import { installFr } from "./strings";

/** « Exporter les logs » (REQ-002 crit. 2) : affiche le chemin du fichier expurgé. */
export function ExportLogsButton() {
  const { state, run } = useIpcCall(exportLogs);
  return (
    <div className="flex flex-col gap-1.5">
      <Button
        size="sm"
        variant="outline"
        onClick={run}
        disabled={state.status === "loading"}
        className="self-start"
      >
        {state.status === "loading" ? installFr.exportEnCours : installFr.exporterLogs}
      </Button>
      {state.status === "success" && (
        <p role="status" className="text-sm text-muted-foreground">
          {installFr.logsExportes} <span className="select-all break-all">{state.data}</span>
        </p>
      )}
      {state.status === "unavailable" && (
        <p role="status" className="text-sm text-muted-foreground">
          {fr.etats.indisponible}
        </p>
      )}
      {state.status === "error" && (
        <p role="status" className="text-sm text-destructive">
          {installFr.exportEchec} {state.message}
        </p>
      )}
    </div>
  );
}
