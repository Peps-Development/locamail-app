import { useRef, useState } from "react";
import { ChevronDown } from "lucide-react";
import type { EmailCategory } from "@/ipc";
import { MODEL_CATEGORIES, type ModelCategory } from "@/lib/categories";
import { fr } from "@/lib/i18n";
import { useOutsideClick } from "@/lib/useOutsideClick";
import { Button } from "@/components/ui/button";
import { menuItemClass, menuPanelClass } from "@/components/menuStyles";
import { dashboardStrings as t } from "./strings";

/**
 * Liste des 6 catégories modèle en options de correction (REQ-019),
 * partagée par `MoveMenu` (bouton « Déplacer vers… ») et le menu contextuel
 * (clic droit) de `MailList` — un seul rendu de la liste, jamais deux copies.
 * `exclude` masque la catégorie actuelle du mail (inutile de « déplacer »
 * vers sa propre catégorie).
 *
 * Boutons simples (pas `role="menu"`/`menuitem"`) : ce widget n'implémente
 * pas la navigation flèches/Home/End attendue d'un vrai menu ARIA (motif
 * déjà établi par `ConfirmDialog.tsx` — pas de rôle de widget composite sans
 * en implémenter le clavier complet). Tab/Maj+Tab et Entrée/Espace suffisent
 * ici (WCAG 2.1.1).
 */
export function MoveCategoryOptions({
  exclude,
  onPick,
}: {
  exclude?: EmailCategory;
  onPick: (category: ModelCategory) => void;
}) {
  return (
    <div className="flex flex-col">
      {MODEL_CATEGORIES.filter((category) => category !== exclude).map((category) => (
        <button
          key={category}
          type="button"
          onClick={() => onPick(category)}
          className={menuItemClass}
        >
          {t.correctionOption(fr.categories[category])}
        </button>
      ))}
    </div>
  );
}

/**
 * Bouton « Déplacer vers… » + disclosure (REQ-019, AC-V2-098) — remplace le
 * `<select>` permanent par ligne de l'ancien tableau de bord. Pas de
 * composant `dropdown-menu` shadcn installé (seuls Button/Card/Input le
 * sont) : disclosure accessible maison, fermée au clic extérieur ou à Échap
 * via `useOutsideClick`, cohérente avec `ConfirmDialog.tsx` (même
 * convention « pas de librairie dédiée »).
 */
export function MoveMenu({
  current,
  onPick,
  disabled,
}: {
  current: EmailCategory;
  onPick: (category: ModelCategory) => void;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useOutsideClick(ref, open, () => setOpen(false));

  return (
    <div ref={ref} className="relative inline-block">
      <Button
        type="button"
        variant="outline"
        disabled={disabled}
        aria-haspopup="true"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
      >
        {t.deplacerVers}
        <ChevronDown aria-hidden="true" />
      </Button>
      {open && (
        <div data-testid="move-menu" className={`absolute left-0 top-full mt-1 ${menuPanelClass}`}>
          <MoveCategoryOptions
            exclude={current}
            onPick={(category) => {
              setOpen(false);
              onPick(category);
            }}
          />
        </div>
      )}
    </div>
  );
}
