import type { EmailCategory } from "@/ipc";
import { fr } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/**
 * Badge de catégorie (libellé FR) : pastille à contour, neutre pour toutes les
 * catégories — le libellé écrit porte le sens, jamais la couleur seule
 * (design-system.md § Éléments du tableau de bord).
 */
export function CategoryBadge({
  category,
  size = "compact",
}: {
  category: EmailCategory;
  /**
   * `compact` : ligne de la liste. `control` (LOT-30, D-021) : à côté de
   * « Déplacer vers… » dans le panneau de lecture, même hauteur, même rayon et
   * même taille de texte que les boutons d'action (étiquette, pas un bouton).
   */
  size?: "compact" | "control";
}) {
  return (
    <span
      className={cn(
        "inline-flex items-center whitespace-nowrap border border-badge text-foreground",
        size === "control"
          ? "min-h-11 rounded-[var(--radius-button)] px-5 text-base font-semibold leading-tight"
          : "rounded-full px-2.5 py-0.5 text-xs font-bold leading-snug",
      )}
    >
      {fr.categories[category]}
    </span>
  );
}
