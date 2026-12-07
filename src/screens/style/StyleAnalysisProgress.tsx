import { ProgressBar } from "@/components/ProgressBar";
import { Button } from "@/components/ui/button";
import { fr } from "@/lib/i18n";
import { useStyleAnalysisProgress } from "./useStyleAnalysisProgress";

/**
 * Barre de progression n/300 de l'analyse de style (REQ-033/036, AC-V2-056),
 * précédée d'une phrase visible qui dit ce qui est analysé (les mails
 * envoyés, pour le style — LOT-V2-24), visible pendant `running` seulement
 * (automatique ou relance manuelle, `useStyleAnalysisProgress`) — invisible (`null`) pour `not_started`/`done`,
 * message d'échec + « Réessayer » pour `failed` (LOT-V2-24c).
 * Réutilise `ProgressBar` (`@/components/ProgressBar`, déjà existant) plutôt
 * que d'en recréer une — convention `code-quality.md`.
 *
 * Non bloquant (REQ-033) : purement affiché par ce composant autonome, qui
 * ne désactive ni ne verrouille aucun autre écran pendant l'analyse.
 */
export function StyleAnalysisProgress() {
  return <StyleAnalysisProgressView progress={useStyleAnalysisProgress()} />;
}

/**
 * Rendu seul, état fourni par l'appelant : permet à un écran qui a besoin
 * de connaître l'état (Réglages, qui masque alors son propre bouton de
 * relance après un échec — revue LOT-V2-24c, L-02) de n'avoir qu'une seule
 * source d'état et un seul polling.
 */
export function StyleAnalysisProgressView({
  progress,
}: {
  progress: ReturnType<typeof useStyleAnalysisProgress>;
}) {
  const { state, retry } = progress;
  if (state.status === "failed") {
    // LOT-V2-24c : l'échec (jeton expiré, moteur local injoignable, erreur
    // Gmail…) est affiché à la place de la barre, avec son message neutre et
    // une relance en un clic — plus jamais une barre qui disparaît sans rien dire.
    return (
      <div
        className="flex flex-wrap items-center gap-3 rounded-2xl border border-destructive bg-card p-4 text-base"
        data-testid="style-analysis-failed"
      >
        {/* Région live sur le seul message, le bouton reste hors de l'alerte
            (revue LOT-V2-24c, L-03). */}
        <p role="alert" className="min-w-0 flex-1 font-semibold text-destructive">
          {fr.styleProgression.echec} {state.message}
        </p>
        <Button type="button" size="sm" variant="outline" onClick={retry}>
          {fr.styleProgression.reessayer}
        </Button>
      </div>
    );
  }
  if (state.status !== "running") return null;

  const pct = state.total > 0 ? (state.done / state.total) * 100 : 0;
  // `total` vaut 0 tant que les mails envoyés sont en cours de lecture
  // (signal de démarrage immédiat, LOT-V2-24) : la barre est déjà là, avec
  // un texte de préparation plutôt qu'un « 0 / 0 ».
  const detail =
    state.total > 0
      ? fr.styleProgression.texte(state.done, state.total)
      : fr.styleProgression.preparation;
  return (
    <div className="flex flex-col gap-1.5" data-testid="style-analysis-progress">
      <p className="text-sm font-semibold">{fr.styleProgression.label}</p>
      <ProgressBar value={pct} label={fr.styleProgression.barre} />
      <p className="text-sm text-muted-foreground">{detail}</p>
    </div>
  );
}
