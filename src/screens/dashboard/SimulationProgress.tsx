import { useRetrieval } from "@/lib/retrieval";
import { dashboardStrings as t } from "./strings";

/**
 * Barre de progression « n / total · % » pendant une récupération (F19,
 * hotfix LOT-V2-03c).
 *
 * Lit l'état et la progression depuis le contexte partagé `@/lib/retrieval`
 * (monté une fois dans `App.tsx`) plutôt que de s'abonner elle-même à
 * `simulation://progress` : l'abonnement est désormais porté par le
 * fournisseur pour survivre à la navigation entre onglets (avant ce hotfix,
 * démonter cet écran pendant une récupération perdait toute trace de la
 * progression côté UI, bien que le run continue réellement côté Rust).
 *
 * État indéterminé (`total === 0`, run démarré mais aucun événement reçu
 * encore) : texte « Préparation… », `aria-valuenow`/`aria-valuemax` omis
 * (progressbar indéterminée au sens ARIA).
 *
 * Hotfix LOT-V2-03e : affichée pendant `busy` (récupération INITIALE OU
 * actualisation incrémentale), pas seulement `state.status === "loading"` —
 * sinon la barre resterait invisible pendant une passe lancée via
 * « Actualiser » (`refresh`), qui ne touche jamais `state`.
 */
export function SimulationProgress() {
  const { busy, processed, total } = useRetrieval(); // security-basics-exception: D-014 (useRetrieval, not eval)
  if (!busy) return null;

  const indetermine = total <= 0;
  const pct = indetermine ? 0 : Math.round((processed / total) * 100);
  const texte = indetermine ? t.preparation : t.progressionTexte(processed, total);

  return (
    <div className="flex flex-col gap-1.5" data-testid="simulation-progress">
      <div className="flex justify-between gap-3 text-sm">
        <span className="font-semibold">{t.progressionLabel}</span>
        <span className="whitespace-nowrap text-muted-foreground">{texte}</span>
      </div>
      <div
        role="progressbar"
        aria-label={t.progressionLabel}
        aria-valuemin={0}
        aria-valuemax={indetermine ? undefined : total}
        aria-valuenow={indetermine ? undefined : processed}
        aria-valuetext={texte}
        className="h-2 w-full overflow-hidden rounded-full bg-muted"
      >
        <div
          className="h-full rounded-full bg-primary transition-[width] duration-300"
          style={{ width: indetermine ? "33%" : `${pct}%` }}
        />
      </div>
    </div>
  );
}
