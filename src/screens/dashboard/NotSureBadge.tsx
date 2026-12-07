import { useRef, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { UNCERTAIN_SHORTCUTS, type ModelCategory } from "@/lib/categories";
import { menuItemClass, menuPanelClass, menuTextClass } from "@/components/menuStyles";
import { fr } from "@/lib/i18n";
import { useOutsideClick } from "@/lib/useOutsideClick";
import { cn } from "@/lib/utils";
import { dashboardStrings as t } from "./strings";

/**
 * Repère « Pas sûr » (REQ-016, AC-V2-093) — remplace tout pourcentage de
 * confiance pour les mails de repli (`isUncertain`, `@/lib/categories`).
 * Icône `TriangleAlert` (lucide, déjà utilisé via `AlertCircle` dans
 * `StatusBanner`) plutôt que le glyphe brut « ⚠ » de l'amendement : cohérent
 * avec le reste de l'app et lisible par tous les lecteurs d'écran sans
 * dépendre du rendu de police d'un emoji (écart documenté dans le HANDOFF).
 * Jamais la couleur seule (WCAG 1.4.1) : icône + texte « Pas sûr » dans tous
 * les cas. Couleur = `muted-foreground`/`border` (comme `CategoryBadge` au
 * repos) plutôt qu'une teinte « avertissement » dédiée : la palette n'a
 * qu'un seul accent (`design-system.md` Rule 1, « jamais deux accents ») et
 * aucun second token n'existe dans `src/index.css` pour un état
 * d'avertissement — ajouter une couleur ad hoc ici dupliquerait un choix de
 * palette que seul `DESIGN.md`/`art-director` devrait trancher.
 *
 * Au clic, une disclosure propose 2 raccourcis de catégorie
 * (`UNCERTAIN_SHORTCUTS` — voir le commentaire de cette constante : ce ne
 * sont **pas** des candidates du modèle, correctif revue LOT-V2-22, constat
 * H-01). Le texte affiché (`pasSurQuestion`) ne prétend donc plus à un
 * diagnostic du modèle — il invite juste à choisir, et mentionne « Déplacer
 * vers… » (`MoveMenu`, à côté) pour les autres catégories.
 *
 * `role="group"` (pas `role="dialog"`) sur le panneau : même convention que
 * `MoveMenu`/le menu contextuel de `MailList` — ne jamais déclarer un rôle de
 * widget composite (dialog/menu) sans en implémenter la sémantique complète
 * (`aria-modal`, piège de focus, focus initial). Correctif revue LOT-V2-22
 * (constat M-03) : le panneau prétendait `role="dialog"` sans aucun de ces
 * éléments.
 *
 * Cible ≥ 24×24 px (`min-h-6`, WCAG 2.5.8) sur le bouton déclencheur :
 * correctif revue LOT-V2-22 (constat H-02) — l'ancien `py-px` (hérité des
 * classes non interactives de `CategoryBadge`) rendait ~18 px, sous le seuil.
 */
export function NotSureBadge({
  onPick,
  className,
  size = "compact",
}: {
  onPick: (category: ModelCategory) => void;
  className?: string;
  /** `control` (LOT-30, D-021) : panneau de lecture, à la taille des boutons d'action. */
  size?: "compact" | "control";
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useOutsideClick(ref, open, () => setOpen(false));

  const [a, b] = UNCERTAIN_SHORTCUTS;

  return (
    <div ref={ref} className={cn("relative inline-block", className)}>
      <button
        type="button"
        aria-haspopup="true"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className={cn(
          "inline-flex items-center whitespace-nowrap border border-badge text-foreground transition-colors duration-150 hover:bg-hover",
          size === "control"
            ? "min-h-11 gap-2 rounded-[var(--radius-button)] px-5 text-base font-semibold leading-tight"
            : "min-h-6 gap-1 rounded-full px-2.5 py-1 text-xs font-bold leading-snug",
        )}
      >
        <TriangleAlert aria-hidden="true" className={size === "control" ? "size-5" : "size-3"} />
        {t.pasSur}
      </button>
      {open && (
        <div
          role="group"
          data-testid="not-sure-menu"
          aria-label={t.pasSurTitre}
          className={cn("absolute right-0 top-full mt-1 w-72", menuPanelClass)}
        >
          <p className={menuTextClass}>{t.pasSurQuestion}</p>
          <div className="flex flex-col">
            {([a, b] as const).map((category) => (
              <button
                key={category}
                type="button"
                onClick={() => {
                  setOpen(false);
                  onPick(category);
                }}
                className={menuItemClass}
              >
                {t.correctionOption(fr.categories[category])}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
