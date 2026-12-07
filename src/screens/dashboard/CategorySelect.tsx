import type { EmailCategory } from "@/ipc";
import { isModelCategory, MODEL_CATEGORIES } from "@/lib/categories";
import { fr } from "@/lib/i18n";
import { dashboardStrings as t } from "./strings";

/**
 * Sélecteur de catégorie (correction en un clic, REQ-019).
 *
 * Source unique des options : `MODEL_CATEGORIES` (les 6 catégories que le
 * modèle a le droit de produire, `@/lib/categories`) et `fr.categories` pour
 * les libellés — jamais de liste locale redéclarée (code-quality.md ; revue
 * M1, constats 7 et N-01). Le backend (`corrections.rs`) rejette
 * systématiquement une correction vers l'un des deux replis orchestrateur
 * `a_verifier`/`a_revoir` : ils ne sont donc jamais proposés comme cible de
 * correction, à la différence du regroupement d'affichage par boîte du
 * tableau de bord (`@/lib/categories`, `categoryToBox`/`BOX_MODEL_
 * CATEGORIES`, LOT-V2-22), qui route ces deux replis par défaut — un besoin
 * différent.
 *
 * Ce composant n'est plus utilisé que par `Rules.tsx` (règles en langage
 * naturel, REQ-024) depuis la refonte du tableau de bord (LOT-V2-22) : la
 * correction en un clic y passe désormais par « Déplacer vers… »
 * (`MoveMenu.tsx`), qui réutilise les mêmes `MODEL_CATEGORIES`.
 *
 * Si la catégorie *actuelle* du mail est déjà l'un de ces replis (mail pas
 * encore corrigé), elle est ajoutée en tête comme option supplémentaire
 * **désactivée**, uniquement pour que l'affichage de la sélection courante
 * reste correct — un `<select>` contrôlé sans `<option>` correspondant à
 * `value` s'affiche vide/sans sélection visible. Cette option n'est jamais
 * re-sélectionnable : seules les 6 catégories modèle le sont.
 *
 * Le préfixe « → » (`t.correctionOption`) évite qu'une option affiche
 * exactement le même texte qu'un titre de groupe de même nom (ex. « Urgent »)
 * ailleurs dans l'écran.
 */
export function CategorySelect({
  value,
  label,
  disabled,
  onChange,
}: {
  value: EmailCategory;
  label: string;
  disabled?: boolean;
  onChange: (category: EmailCategory) => void;
}) {
  const currentIsFallback = !isModelCategory(value);
  return (
    <select
      aria-label={label}
      value={value}
      disabled={disabled}
      onChange={(e) => onChange(e.target.value as EmailCategory)}
      className="min-h-9 rounded-lg border border-input bg-card px-2 text-sm text-foreground"
    >
      {currentIsFallback && (
        <option value={value} disabled>
          {t.correctionOption(fr.categories[value])}
        </option>
      )}
      {MODEL_CATEGORIES.map((category) => (
        <option key={category} value={category}>
          {t.correctionOption(fr.categories[category])}
        </option>
      ))}
    </select>
  );
}
