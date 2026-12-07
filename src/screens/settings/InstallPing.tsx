import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { getTelemetrySetting, reportInstallPing, setTelemetrySetting } from "@/ipc";
import { useIpcCall } from "@/lib/useIpcCall";
import { settingsFr } from "@/screens/settings/strings";

/**
 * Ping d'installation anonyme, opt-in (LOT-V2-14, REQ-040) : un seul
 * contrôle, désactivé par défaut, réutilisant le store de télémétrie V1
 * (`get_telemetry_setting`/`set_telemetry_setting` ; seul contrôle de ce
 * réglage depuis le retrait du bloc du tableau de bord, LOT-V2-24). Le
 * comptage lui-même (au plus un par installation, aucun contenu ni
 * identifiant) est décidé côté Rust par `report_install_ping` — ce
 * composant se contente de refléter/faire basculer l'opt-in et de
 * déclencher la tentative, jamais en échec visible pour l'utilisateur.
 */
export function InstallPing() {
  const t = settingsFr.installPing;
  const lecture = useIpcCall(getTelemetrySetting, { auto: true });
  const [override, setOverride] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);

  const enabled = override ?? (lecture.state.status === "success" && lecture.state.data === true);
  const disponible = lecture.state.status === "success";

  // Déclenche la tentative de ping chaque fois que l'opt-in est actif :
  // au montage de l'écran (opt-in déjà activé lors d'une visite précédente)
  // et juste après l'activation. Toutes les gardes (déjà envoyé,
  // installation non terminée, etc.) sont côté Rust ; un échec réseau ou
  // IPC reste silencieux ici comme là-bas.
  useEffect(() => {
    if (enabled) {
      void reportInstallPing().catch(() => {});
    }
  }, [enabled]);

  const toggle = async () => {
    setBusy(true);
    try {
      await setTelemetrySetting(!enabled);
      setOverride(!enabled);
    } catch {
      // Échec : l'état affiché reste celui connu (pas de bascule optimiste).
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-2">
      <h3 className="font-sans text-sm font-semibold text-muted-foreground">{t.titre}</h3>
      <p className="text-sm text-muted-foreground">{t.texte}</p>
      <div className="flex items-center gap-3">
        <span data-testid="install-ping-state">{t.etat(enabled)}</span>
        <Button
          size="sm"
          variant="outline"
          role="switch"
          aria-checked={enabled}
          aria-label={t.titre}
          disabled={!disponible || busy}
          onClick={() => void toggle()}
        >
          {enabled ? t.desactiver : t.activer}
        </Button>
      </div>
    </div>
  );
}
