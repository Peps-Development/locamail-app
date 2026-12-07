import { ArrowLeft } from "lucide-react";
import type { ClassifiedEmail } from "@/ipc";
import { categoryToBox, isUncertain, type ModelCategory } from "@/lib/categories";
import { cn } from "@/lib/utils";
import { CategoryBadge } from "@/components/CategoryBadge";
import { DraftPanel } from "@/screens/draft/DraftPanel";
import { FullMailReader } from "./FullMailReader";
import { MoveMenu } from "./MoveMenu";
import { NotSureBadge } from "./NotSureBadge";
import { PlainText } from "./PlainText";
import { formatRelativeDate } from "./relativeDate";
import { senderAddress, senderDisplayName } from "./senderDisplayName";
import { dashboardStrings as t } from "./strings";

/**
 * Panneau de lecture — shell (étape 2/5, REQ-049 ; forme du prototype validé,
 * LOT-26). Compose l'expéditeur, l'objet en Fraunces, la catégorie et
 * « Déplacer vers… », l'encart « EN BREF » (résumé + actions suggérées non
 * exécutées), puis « Préparer une réponse » / « Lire le mail complet »
 * (`DraftPanel`, `FullMailReader`).
 *
 * Aucun mail choisi (AC-064) : flèche et « Choisissez un mail pour voir le
 * résumé que LocaMail en fait. ».
 *
 * Identifiants transmis aux enfants : `gmailId` (lecture complète) et
 * `emailMetaId` (brouillon : `preview_draft`/`create_gmail_draft` attendent
 * l'id local), tous deux portés par `ClassifiedEmail`. Tout texte du mail passe
 * par `PlainText` (texte brut, liens neutralisés, REQ-030) : jamais de HTML.
 */
export function ReadingPane({
  mail,
  onMove,
  readable = false,
}: {
  mail: ClassifiedEmail | null;
  onMove: (gmailId: string, category: ModelCategory) => void;
  /**
   * LOT-30 (REQ-054) : le panneau occupe toute la largeur de la carte (liste
   * masquée) ; le contenu garde alors une largeur de ligne lisible (42 rem, soit
   * environ 75 caractères en texte de lecture de 18 px), centrée dans la carte.
   */
  readable?: boolean;
}) {
  if (!mail) {
    const accent = t.panneauVideAccent;
    return (
      <div
        aria-label={t.panneauTitre}
        data-testid="reading-pane"
        className="flex min-h-72 flex-1 flex-col items-start justify-center gap-3 p-7 text-muted-foreground"
      >
        <ArrowLeft aria-hidden="true" className="size-6 text-primary-ink" />
        <p className="max-w-[22rem] text-lg">
          <strong className="font-bold text-foreground">{accent}</strong>
          {t.panneauVide.slice(accent.length)}
        </p>
      </div>
    );
  }

  const category = mail.classification.category;
  const address = senderAddress(mail.sender);
  const date = formatRelativeDate(mail.date);

  return (
    <div
      aria-label={t.panneauTitre}
      data-testid="reading-pane"
      className={cn(
        "flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto p-7",
        readable && "[&>*]:mx-auto [&>*]:w-full [&>*]:max-w-[42rem]",
      )}
    >
      <header>
        <p className="text-sm font-semibold text-muted-foreground">
          <span className="block text-foreground">
            <PlainText value={senderDisplayName(mail.sender)} />
          </span>
          {address && (
            <>
              <PlainText value={address} />
              {" · "}
            </>
          )}
          <span>{date}</span>
        </p>
        <h2 className="mt-1 text-2xl font-semibold leading-tight">
          <PlainText value={mail.subject} />
        </h2>
      </header>

      <div className="flex flex-wrap items-center gap-2">
        {isUncertain(category) ? (
          <NotSureBadge size="control" onPick={(picked) => onMove(mail.gmail_id, picked)} />
        ) : (
          <CategoryBadge category={category} size="control" />
        )}
        <MoveMenu current={category} onPick={(picked) => onMove(mail.gmail_id, picked)} />
      </div>

      <section className="rounded-2xl bg-ia p-4 text-ia-foreground">
        <h3 className="eyebrow-dot font-sans text-sm font-[number:var(--eyebrow-weight)] uppercase tracking-[0.14em] text-ia-label">
          {t.resumeIA}
        </h3>
        <p className="mt-1">
          <PlainText value={mail.classification.summary} />
        </p>
        {mail.classification.actions.length > 0 && (
          <>
            <p className="mt-3 text-sm font-semibold">{t.actions}</p>
            {/*
             * Correctif revue LOT-V2-22 (constat M-02) : jamais de case à cocher
             * décorative sans état — puces non interactives (le titre précise
             * déjà « non exécutées »).
             */}
            <ul className="mt-1 list-disc pl-5 text-base">
              {mail.classification.actions.map((action) => (
                <li key={action}>
                  <PlainText value={action} />
                </li>
              ))}
            </ul>
          </>
        )}
      </section>

      <div className="flex flex-wrap items-start gap-3">
        <DraftPanel
          key={mail.email_meta_id}
          gmailId={mail.gmail_id}
          emailMetaId={mail.email_meta_id}
          primary={categoryToBox(category) === "a_traiter"}
        />
        <FullMailReader gmailId={mail.gmail_id} />
      </div>
    </div>
  );
}
