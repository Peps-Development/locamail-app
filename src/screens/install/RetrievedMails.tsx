/**
 * Mails classés affichés au 3e clic de l'onboarding (LOT-V2-03, REQ-013/033).
 *
 * Volet minimal ici à dessein : le détail mail, le bouton « Générer un
 * brouillon » et l'UI fine de l'analyse de style sont au LOT-V2-09. Rendu
 * texte brut via `PlainText` (REQ-030) — jamais de HTML interprété.
 */
import type { SimulationResult } from "@/ipc";
import { fr } from "@/lib/i18n";
import { PlainText } from "@/screens/dashboard/PlainText";
import { installFr } from "./strings";

export function RetrievedMails({ result }: { result: SimulationResult }) {
  return (
    <div className="flex flex-col gap-2">
      <p className="text-base font-semibold">{installFr.mailsRecuperes(result.count)}</p>
      {result.items.length === 0 ? (
        <p className="text-base text-muted-foreground">{installFr.aucunMailRecupere}</p>
      ) : (
        <ul
          aria-label={installFr.listeMailsRecuperes}
          className="flex flex-col divide-y divide-border rounded-2xl border border-border bg-card"
        >
          {result.items.map((mail) => (
            <li key={mail.gmail_id} className="flex items-baseline gap-2 px-4 py-2.5 text-base">
              <PlainText value={mail.subject} className="min-w-0 flex-1 truncate font-semibold" />
              <span className="shrink-0 text-sm text-muted-foreground">
                {fr.categories[mail.classification.category]}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
