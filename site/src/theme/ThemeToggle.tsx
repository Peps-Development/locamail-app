import { Monitor, Moon, Sun } from "lucide-react";

import { cn } from "@/lib/utils";
import { originOf, type ThemeChoice, useTheme } from "@/theme/useTheme";

const OPTIONS: { value: ThemeChoice; label: string; Icon: typeof Sun }[] = [
  { value: "light", label: "Jour", Icon: Sun },
  { value: "dark", label: "Nuit", Icon: Moon },
  { value: "system", label: "Auto", Icon: Monitor },
];

/**
 * Sélecteur Jour / Nuit / Auto. Libellés texte toujours visibles (le public
 * visé ne doit pas deviner le sens d'une icône), cibles ≥ 40 px de haut
 * (WCAG 2.5.8 exige 24 px minimum), état annoncé via `aria-pressed`.
 */
export function ThemeToggle({ className }: { className?: string }) {
  const { choice, choose } = useTheme();

  return (
    <div
      role="group"
      aria-label="Apparence du site"
      className={cn(
        "inline-flex items-center gap-1 rounded-full border border-border bg-card p-1",
        className,
      )}
    >
      {OPTIONS.map(({ value, label, Icon }) => {
        const active = choice === value;
        return (
          <button
            key={value}
            type="button"
            aria-pressed={active}
            title={
              value === "system"
                ? "Suivre le réglage de mon appareil"
                : `Affichage ${label.toLowerCase()}`
            }
            onClick={(event) => choose(value, originOf(event.currentTarget))}
            className={cn(
              "inline-flex h-10 items-center gap-1.5 rounded-full px-3 text-sm font-semibold transition-colors",
              active
                ? "bg-foreground text-background"
                : "text-muted-foreground hover:bg-secondary hover:text-foreground",
            )}
          >
            <Icon aria-hidden="true" className="h-4 w-4" />
            {label}
          </button>
        );
      })}
    </div>
  );
}
