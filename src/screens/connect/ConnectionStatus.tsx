import { CheckCircle2, LogOut, Mail, RefreshCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { StatusBanner } from "@/components/StatusBanner";
import type { AccountInfo } from "@/ipc";
import { fr } from "@/lib/i18n";
import { connectFr } from "./strings";
import type { ConnectFailure } from "./model";

interface ConnectionStatusProps {
  account: AccountInfo;
  busy: boolean;
  failure: ConnectFailure | null;
  onConnect: () => void;
  onDisconnect: () => void;
}

/**
 * États de connexion (US-05 / US-06 / REQ-008-010) : connecter en un clic,
 * boîte connectée, reconnexion (`invalid_grant`).
 * Aucun token n'atteint jamais la webview.
 */
export function ConnectionStatus({
  account,
  busy,
  failure,
  onConnect,
  onDisconnect,
}: ConnectionStatusProps) {
  const t = connectFr.compte;
  const needsReconnect = failure?.type === "reconnect" || account.status === "needs_reconnect";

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

  if (needsReconnect) {
    return (
      <div className="flex flex-col gap-3">
        <StatusBanner tone="error" title={t.reconnexionTitre}>
          {t.reconnexion}
        </StatusBanner>
        <div>
          <Button size="lg" onClick={onConnect}>
            <RefreshCw aria-hidden="true" />
            {t.reconnecter}
          </Button>
        </div>
      </div>
    );
  }

  if (account.status === "connected") {
    return (
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2 text-base">
            <CheckCircle2 aria-hidden className="size-5 text-success" />
            <span>
              {t.connecteeTitre} : <strong className="font-semibold">{account.email}</strong>
            </span>
          </div>
          <Button variant="outline" onClick={onDisconnect}>
            <LogOut aria-hidden="true" />
            {t.deconnecter}
          </Button>
        </div>
        {errorBanner}
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <p className="text-base text-muted-foreground">{t.nonConnectee}</p>
      {errorBanner}
      <div className="flex flex-col items-start gap-2">
        <Button size="lg" onClick={onConnect}>
          <Mail aria-hidden="true" />
          {t.connecter}
        </Button>
        <p className="text-sm text-muted-foreground">{t.aide}</p>
      </div>
    </div>
  );
}
