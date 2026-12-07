import { useId, type ReactNode } from "react";
import { LoaderCircle, PenLine, ShieldCheck } from "lucide-react";
import { Button } from "@/components/ui/button";
import { StatusBanner } from "@/components/StatusBanner";
import { useDraftPreview } from "@/hooks/useDraftPreview";
import { fr } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { dashboardStrings as t } from "@/screens/dashboard/strings";

/**
 * Brouillon en deux temps (REQ-037 amendé, LOT-V2-09 ; mise en forme LOT-26).
 * Un **seul** bouton « Préparer une réponse » (aucun contrôle de
 * ton/longueur/instruction, AC-V2-060) → aperçu éditable en texte brut sur un
 * papier ligné titré « Brouillon, dans votre style » (AC-063) → « Régénérer » /
 * « Ignorer » / « Générer le brouillon Gmail ». Seul le dernier bouton appelle
 * `createGmailDraft` (`useDraftPreview`, AC-V2-098/099) ; la mention bouclier
 * rappelle que le brouillon ne part jamais tout seul (REQ-035).
 *
 * ## `emailMetaId` — écart documenté, voir le HANDOFF LOT-V2-09 (Risk #1)
 * `emailMetaId` est une prop **optionnelle** : absente, le panneau affiche un
 * état « indisponible pour ce mail » honnête plutôt que de fabriquer un
 * identifiant (qui pointerait potentiellement vers le mauvais mail — risque
 * de sécurité des données, pas seulement un défaut d'UX). `ReadingPane` la
 * fournit depuis `ClassifiedEmail.email_meta_id`.
 */
export function DraftPanel({
  gmailId,
  emailMetaId,
  primary = false,
}: {
  gmailId: string;
  emailMetaId?: number;
  /** Bouton de lancement en terre cuite (l'action qui fait avancer la vue), sinon contour. */
  primary?: boolean;
}) {
  const titleId = useId();
  const subId = useId();
  const warningId = useId();
  const blockedId = useId();
  const { state, generate, regenerate, ignore, editText, createDraft } =
    useDraftPreview(emailMetaId);
  const launchVariant = primary ? "default" : "outline";

  if (emailMetaId === undefined) {
    return (
      <div className="flex flex-col gap-1.5">
        <Button
          type="button"
          variant={launchVariant}
          disabled
          aria-describedby={blockedId}
          data-mail-id={gmailId}
        >
          <PenLine aria-hidden="true" />
          {t.genererBrouillon}
        </Button>
        <p id={blockedId} className="text-sm text-muted-foreground">
          {t.brouillonIndisponible}
        </p>
      </div>
    );
  }

  if (state.status === "idle") {
    return (
      <Button type="button" variant={launchVariant} onClick={generate} data-mail-id={gmailId}>
        <PenLine aria-hidden="true" />
        {t.genererBrouillon}
      </Button>
    );
  }

  if (state.status === "generating") {
    return (
      <DraftSheet titleId={titleId} subId={subId} className="w-full">
        <p
          role="status"
          className="letter-paper mt-2 flex min-h-[12.9rem] items-center gap-2.5 text-base text-muted-foreground"
        >
          <LoaderCircle aria-hidden="true" className="size-5 shrink-0 animate-spin" />
          {t.brouillonGenerationEnCours}
        </p>
      </DraftSheet>
    );
  }

  if (state.status === "style_required") {
    return (
      <div className="w-full">
        <StatusBanner
          tone="info"
          title={t.brouillonStyleRequisTitre}
          action={
            <Button type="button" size="sm" variant="outline" onClick={ignore}>
              {t.brouillonFermer}
            </Button>
          }
        >
          {state.message}
        </StatusBanner>
      </div>
    );
  }

  if (state.status === "error") {
    return (
      <div className="w-full">
        <StatusBanner
          tone="error"
          title={fr.etats.erreurTitre}
          action={
            <div className="flex flex-wrap gap-2">
              <Button type="button" size="sm" variant="outline" onClick={generate}>
                {fr.etats.reessayer}
              </Button>
              <Button type="button" size="sm" variant="ghost" onClick={ignore}>
                {t.brouillonIgnorer}
              </Button>
            </div>
          }
        >
          {state.message}
        </StatusBanner>
      </div>
    );
  }

  if (state.status === "created") {
    return (
      <div className="w-full" data-testid="draft-created">
        <StatusBanner
          tone="success"
          title={t.brouillonCreeTitre}
          action={
            <Button type="button" size="sm" variant="outline" onClick={ignore}>
              {t.brouillonFermer}
            </Button>
          }
        >
          {t.brouillonCree}
        </StatusBanner>
      </div>
    );
  }

  // state.status === "preview"
  return (
    <div className="flex w-full flex-col gap-4" data-testid="draft-preview">
      <DraftSheet titleId={titleId} subId={subId}>
        <textarea
          value={state.text}
          onChange={(e) => editText(e.target.value)}
          disabled={state.creating}
          rows={8}
          aria-labelledby={titleId}
          aria-describedby={`${subId} ${warningId}`}
          className="letter-paper mt-2 block min-h-[17.2rem] w-full resize-y border-0 px-0.5 text-lg leading-[2.15rem] text-foreground focus-visible:outline-none disabled:opacity-70"
        />
      </DraftSheet>
      <p id={warningId} className="flex items-start gap-2 text-sm text-muted-foreground">
        <ShieldCheck aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-success" />
        <span>{t.brouillonAvertissement}</span>
      </p>
      {state.createError && (
        <p role="alert" className="text-sm text-destructive">
          {state.createError}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-3">
        <Button type="button" onClick={createDraft} disabled={state.creating}>
          {state.creating && <LoaderCircle aria-hidden="true" className="animate-spin" />}
          {state.creating ? t.brouillonCreationEnCours : t.brouillonGenererGmail}
        </Button>
        <Button type="button" variant="outline" onClick={regenerate} disabled={state.creating}>
          {t.brouillonRegenerer}
        </Button>
        <Button type="button" variant="ghost" onClick={ignore} disabled={state.creating}>
          {t.brouillonIgnorer}
        </Button>
      </div>
    </div>
  );
}

/**
 * Feuille du brouillon (AC-063) : bloc `rounded-2xl` à contour `--draft-edge` (= `--input` en Clair et
 * Sombre, vert profond en Peps : le texte de l'humain ; c'est aussi un champ éditable), titre « Brouillon, dans votre style » avec crayon et
 * sous-ligne « Proposé par l'IA : relisez-le avant de l'utiliser. ». Le papier
 * ligné (`.letter-paper`) est réservé à ce bloc.
 */
function DraftSheet({
  titleId,
  subId,
  className,
  children,
}: {
  titleId: string;
  subId: string;
  className?: string;
  children: ReactNode;
}) {
  return (
    <section
      aria-labelledby={titleId}
      className={cn(
        "rounded-2xl border-[length:var(--control-border-width)] border-draft-edge bg-card p-4 focus-within:outline focus-within:outline-[3px] focus-within:outline-offset-[3px] focus-within:outline-ring",
        className,
      )}
    >
      <p id={titleId} className="flex items-center gap-2 text-sm font-bold text-draft-label">
        <PenLine aria-hidden="true" className="size-4" />
        {t.brouillonTitreApercu}
      </p>
      <p id={subId} className="mt-0.5 text-sm text-muted-foreground">
        {t.brouillonSousTitre}
      </p>
      {children}
    </section>
  );
}
