import type { ScreenId } from "@/lib/navigation";
import { useRetrieval } from "@/lib/retrieval";
import { dashboardStrings as t } from "./strings";

/**
 * Indicateur compact de récupération en arrière-plan (hotfix LOT-V2-03c,
 * constat utilisateur) : visible dans la barre latérale (`AppShell`) sur
 * n'importe quel onglet AUTRE que ceux qui affichent déjà leur propre barre
 * complète (`SimulationProgress`) — le tableau de bord, et depuis le hotfix
 * LOT-V2-03d l'onglet « Connexion Gmail » (étape 3/3, revisité pendant un
 * run) — pour que l'utilisateur sache toujours où en est une récupération
 * lancée en arrière-plan, même après avoir changé d'onglet (M-01, re-revue).
 *
 * Hotfix LOT-V2-03e : lit `busy` (récupération initiale OU actualisation
 * incrémentale) plutôt que `state.status` seul, sinon une actualisation
 * lancée en arrière-plan (bouton « Actualiser ») n'aurait plus aucun
 * indicateur visible en dehors du tableau de bord.
 */
export function RetrievalIndicator({ current }: { current: ScreenId }) {
  const { busy, processed, total } = useRetrieval(); // security-basics-exception: D-014 (useRetrieval, not eval)
  if (current === "dashboard" || current === "connect" || !busy) return null;

  return (
    <p
      role="status"
      className="px-2 text-sm text-sidebar-muted"
      data-testid="sidebar-retrieval-indicator"
    >
      {total > 0 ? t.progressionTexte(processed, total) : t.preparation}
    </p>
  );
}
