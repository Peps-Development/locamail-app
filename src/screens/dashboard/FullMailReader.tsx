import { useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { IpcStateView } from "@/components/IpcStateView";
import { useFullMailBody } from "@/hooks/useFullMailBody";
import { PlainText } from "./PlainText";
import { dashboardStrings as t } from "./strings";

/**
 * « Lire le mail complet » (étape 5/5, LOT-V2-23, REQ-050) — remplit le
 * squelette posé par LOT-V2-22. Bouton repliable : au premier clic, déclenche
 * `getFullMessageBody(gmailId)` via `useFullMailBody` (mémoire React
 * uniquement, jamais persisté — §7.3) ; le corps est rendu en **texte brut
 * sûr** (`PlainText`/`safe-render` V1, réutilisé tel quel — REQ-030) : liens
 * neutralisés (jamais `<a href>` cliquable), aucun HTML interprété, aucune
 * ressource distante chargée.
 *
 * `openFor` retient le `gmailId` pour lequel la disclosure a été ouverte.
 * Au changement de mail sélectionné, il est **réellement réinitialisé** à
 * `null` pendant le rendu — motif React officiel « ajuster l'état au
 * changement de prop en comparant pendant le rendu », entièrement basé sur
 * `useState` (`trackedGmailId`) : aucun `ref` n'est lu ni écrit pendant le
 * rendu (banni par `react-hooks/refs`), et ce n'est pas un `setState` dans
 * un effet (banni par `react-hooks/set-state-in-effect`) — React rejoue le
 * composant avec le nouvel état avant de peindre, sans round-trip.
 *
 * Correctif revue (constat H-01) : la version précédente ne faisait que
 * **dériver** l'affichage (`openFor === gmailId`) sans jamais réécrire
 * `openFor` — revenir sur un mail déjà consulté (A → B → A) rouvrait donc la
 * disclosure instantanément, sans clic ni nouvel appel IPC. `useFullMailBody`
 * applique désormais le même vrai correctif côté état de la requête.
 */
export function FullMailReader({ gmailId }: { gmailId: string }) {
  const regionId = useId();
  const [openFor, setOpenFor] = useState<string | null>(null);
  const [trackedGmailId, setTrackedGmailId] = useState(gmailId);

  if (trackedGmailId !== gmailId) {
    setTrackedGmailId(gmailId);
    setOpenFor(null); // setState pendant le rendu — pattern React officiel
  }

  const open = openFor === gmailId;
  const { state, load, close } = useFullMailBody(gmailId);

  function toggle() {
    if (open) {
      close();
      setOpenFor(null);
    } else {
      setOpenFor(gmailId);
      load();
    }
  }

  return (
    <>
      <Button
        type="button"
        variant="outline"
        aria-expanded={open}
        aria-controls={regionId}
        onClick={toggle}
        data-mail-id={gmailId}
      >
        {open ? t.masquerMailComplet : t.lireMailComplet}
      </Button>
      {open && (
        <div
          id={regionId}
          role="group"
          data-testid="full-mail"
          aria-label={t.mailCompletTitre}
          className="w-full border-t border-border pt-4"
        >
          <p className="mb-2 font-sans text-sm font-[number:var(--eyebrow-weight)] uppercase tracking-[0.14em] text-muted-foreground">
            {t.mailCompletTitre}
          </p>
          <IpcStateView state={state} onRetry={load}>
            {(body) => (
              <div className="max-w-[72ch] whitespace-pre-wrap break-words text-lg leading-relaxed">
                <PlainText value={body} />
              </div>
            )}
          </IpcStateView>
        </div>
      )}
    </>
  );
}
