/**
 * Classes partagées des menus flottants (« Déplacer vers… », « Pas sûr », clic
 * droit) — design-system.md § Éléments du tableau de bord : panneau
 * `rounded-2xl` sur `--popover`, `shadow-lift`, options de 40 px. Une seule
 * définition pour les trois menus (code-quality.md, source unique).
 */
export const menuPanelClass =
  "z-10 min-w-[220px] max-w-80 rounded-2xl border border-border bg-popover p-1.5 text-popover-foreground shadow-lift animate-fade-in";

export const menuItemClass =
  "flex min-h-10 w-full items-center rounded-[10px] px-2.5 text-left text-base text-popover-foreground hover:bg-secondary focus-visible:bg-secondary focus-visible:outline-offset-[-3px]";

export const menuTextClass = "px-2.5 pb-1.5 pt-2 text-sm text-popover-foreground";
