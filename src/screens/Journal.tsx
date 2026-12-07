/**
 * Écran Journal — historique des actions de tri, pause globale et liste
 * d'exclusion (REQ-022 volet M1, REQ-023 — LOT-23.11).
 *
 * M1 strictement lecture seule Gmail : les actions consignées ici sont
 * internes au tri (classification), jamais une écriture Gmail. L'annulation
 * d'un libellé Gmail (REQ-022 crit. 2) est M2.
 */
import { IpcStateView } from "@/components/IpcStateView";
import { getControls } from "@/ipc";
import { useIpcCall } from "@/lib/useIpcCall";
import { ExclusionList } from "@/screens/journal/ExclusionList";
import { JournalHistory } from "@/screens/journal/JournalHistory";
import { PauseControl } from "@/screens/journal/PauseControl";
import { journalStrings as t } from "@/screens/journal/strings";

/**
 * `headingLevel` (Review LOT-V2-03e, L-02) : niveau des deux titres internes.
 * `2` par défaut (écran autonome, inchangé) ; `3` quand l'écran est imbriqué
 * sous le `<h2>` « Journal » de `Settings.tsx`, pour garder une hiérarchie
 * `h1 > h2 > h3` plutôt que trois `<h2>` à plat.
 */
/** Sous-titre de groupe : étiquette de 14 px semi-grasse (prototype, `.label`). */
const titreClass = "font-sans text-sm font-semibold text-muted-foreground";

export default function Journal({ headingLevel = 2 }: { headingLevel?: 2 | 3 } = {}) {
  const controls = useIpcCall(getControls, { auto: true });
  const Titre = headingLevel === 3 ? "h3" : "h2";

  return (
    <section className="flex flex-col gap-5">
      <div className="flex flex-col gap-3">
        <Titre className={titreClass}>{t.controles.titre}</Titre>
        <IpcStateView state={controls.state} onRetry={() => void controls.run()}>
          {(data) => (
            <div className="flex flex-col gap-5">
              <PauseControl paused={data.paused} onChanged={() => void controls.run()} />
              <ExclusionList items={data.exclusions} onChanged={() => void controls.run()} />
            </div>
          )}
        </IpcStateView>
      </div>

      <div className="flex flex-col gap-3">
        <Titre className={titreClass}>{t.historique.titre}</Titre>
        <JournalHistory />
      </div>
    </section>
  );
}
