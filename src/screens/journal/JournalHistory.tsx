/**
 * Historique des actions internes de tri (REQ-022 volet M1, AC-041).
 *
 * Lecture seule : aucun sujet/corps/expéditeur de mail n'est affiché (la
 * cible est déjà une valeur non sensible côté backend — catégorie,
 * identifiant opaque ou valeur d'exclusion). Rendue en texte brut, jamais de
 * HTML injecté.
 */
import { IpcStateView } from "@/components/IpcStateView";
import { getJournal } from "@/ipc";
import { useIpcCall } from "@/lib/useIpcCall";
import { toPlainText } from "@/lib/safe-render";
import { actionLabel, formatTimestamp } from "@/screens/journal/model";
import { journalStrings as t } from "@/screens/journal/strings";

export function JournalHistory() {
  const journal = useIpcCall(getJournal, { auto: true });

  return (
    <IpcStateView state={journal.state} onRetry={() => void journal.run()}>
      {(entries) =>
        entries.length === 0 ? (
          <p className="text-sm text-muted-foreground">{t.historique.vide}</p>
        ) : (
          <ul
            aria-label={t.historique.titre}
            className="flex flex-col divide-y divide-border rounded-2xl border border-border bg-card"
          >
            {entries.map((entry) => (
              <li key={entry.id} className="flex flex-col gap-0.5 px-4 py-3 text-base">
                <div className="flex items-baseline justify-between gap-2">
                  <span className="font-semibold">{actionLabel(entry.action)}</span>
                  <time
                    dateTime={entry.created_at}
                    className="shrink-0 text-sm text-muted-foreground"
                  >
                    {formatTimestamp(entry.created_at)}
                  </time>
                </div>
                <span className="min-w-0 truncate text-sm text-muted-foreground">
                  {t.historique.cible} : {toPlainText(entry.target)}
                </span>
              </li>
            ))}
          </ul>
        )
      }
    </IpcStateView>
  );
}
