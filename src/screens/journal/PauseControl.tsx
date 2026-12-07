/**
 * Pause globale du tri (REQ-023 crit. 1, AC-043).
 *
 * Aucune bascule optimiste : l'état affiché reste celui connu tant que
 * `set_pause` n'a pas réussi ; le parent rafraîchit `get_controls` ensuite.
 */
import { useState } from "react";
import { CircleCheck, Pause, Play } from "lucide-react";
import { Button } from "@/components/ui/button";
import { StatusBanner } from "@/components/StatusBanner";
import { errorMessage, setPause } from "@/ipc";
import { fr } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { journalStrings as t } from "@/screens/journal/strings";

interface PauseControlProps {
  paused: boolean;
  /** Appelé après une mutation réussie, pour relire `get_controls`. */
  onChanged: () => void;
}

export function PauseControl({ paused, onChanged }: PauseControlProps) {
  const [busy, setBusy] = useState(false);
  const [erreur, setErreur] = useState<string | null>(null);

  async function toggle() {
    setBusy(true);
    setErreur(null);
    try {
      await setPause(!paused);
      onChanged();
    } catch (e) {
      setErreur(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <div
        className={cn(
          "flex items-start gap-3 rounded-2xl p-4 text-base",
          paused ? "bg-secondary" : "bg-success-muted",
        )}
      >
        {paused ? (
          <Pause aria-hidden className="mt-0.5 size-5 shrink-0 text-muted-foreground" />
        ) : (
          <CircleCheck aria-hidden className="mt-0.5 size-5 shrink-0 text-success" />
        )}
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <p role="status" className="font-semibold">
            {paused ? t.pause.enPauseTitre : t.pause.actifTitre}
          </p>
          <p>{paused ? t.pause.enPauseTexte : t.pause.actifTexte}</p>
          <div className="mt-2">
            <Button size="sm" variant="outline" disabled={busy} onClick={() => void toggle()}>
              {paused ? <Play aria-hidden /> : <Pause aria-hidden />}
              {busy ? t.pause.enCours : paused ? t.pause.reprendre : t.pause.mettreEnPause}
            </Button>
          </div>
        </div>
      </div>
      {erreur && (
        <StatusBanner tone="error" title={fr.etats.erreurTitre}>
          {erreur}
        </StatusBanner>
      )}
    </div>
  );
}
