/**
 * Écran de reconnexion en un clic (LOT-22.2, REQ-010 / AC-021).
 *
 * Affiché par `ConnectGmail` à la place du parcours de connexion initial dès
 * que le compte passe en `needs_reconnect` (révocation admin, mot de passe
 * changé, suspension). Réutilise la commande `connect_gmail` (LOT-12) — aucune
 * nouvelle commande IPC, aucune donnée de mail ni détail technique affiché.
 */
import { RefreshCw, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { StatusBanner } from "@/components/StatusBanner";
import type { AccountInfo } from "@/ipc";
import { fr } from "@/lib/i18n";
import type { ConnectFailure } from "@/screens/connect/model";
import { connectFr } from "@/screens/connect/strings";

interface ReconnectProps {
  /** Compte connu avant la reconnexion. */
  account: AccountInfo;
  busy: boolean;
  failure: ConnectFailure | null;
  onConnect: () => void;
}

export function Reconnect({ busy, failure, onConnect }: ReconnectProps) {
  const t = connectFr.compte;
  const r = connectFr.reconnect;

  if (busy) {
    return (
      <p role="status" className="flex items-center gap-2 text-base text-muted-foreground">
        {t.enCours}
      </p>
    );
  }

  const errorBanner =
    failure?.type === "error" ? (
      <StatusBanner tone="error" title={fr.etats.erreurTitre}>
        {failure.message}
      </StatusBanner>
    ) : failure?.type === "unavailable" ? (
      <StatusBanner tone="info" title={fr.etats.indisponibleTitre}>
        {fr.etats.indisponible}
      </StatusBanner>
    ) : null;

  return (
    <Card data-testid="reconnect-screen" className="flex flex-col gap-4 p-6">
      <div role="alert" className="flex flex-col gap-3">
        <TriangleAlert aria-hidden="true" className="size-7 text-destructive" />
        <h2 className="text-[1.375rem] leading-tight">{t.reconnexionTitre}</h2>
        <p className="text-base">{r.message}</p>
      </div>
      <p className="text-sm text-muted-foreground">{r.pendant}</p>
      {errorBanner}
      <div>
        <Button size="lg" onClick={onConnect}>
          <RefreshCw aria-hidden="true" />
          {t.reconnecter}
        </Button>
      </div>
    </Card>
  );
}
