import { Moon, Palette, Sun } from "lucide-react";
import { useId, useRef, type KeyboardEvent } from "react";
import { cardSurface } from "@/components/ui/card";
import { APPEARANCES, originOf, useAppearance, type Appearance } from "@/lib/theme";
import { cn } from "@/lib/utils";
import { settingsFr } from "@/screens/settings/strings";

const ICONS = { peps: Palette, clair: Sun, sombre: Moon } as const;

/**
 * Choix d'apparence (REQ-052, REQ-053) : Peps / Clair / Sombre, groupe de
 * boutons radio. Appliqué immédiatement et conservé (`@/lib/theme`), avec un
 * dévoilement circulaire parti du centre de l'option choisie (D-015) ; le
 * contrôle suit le modèle ARIA du groupe radio (tabulation sur l'option
 * cochée, flèches pour changer d'option).
 */
export function AppearanceChoice() {
  const t = settingsFr.apparence;
  const [choice, setChoice] = useAppearance();
  const titleId = useId();
  const helpId = useId();
  const refs = useRef<Partial<Record<Appearance, HTMLButtonElement | null>>>({});

  function onKeyDown(e: KeyboardEvent<HTMLButtonElement>, index: number) {
    const delta =
      e.key === "ArrowRight" || e.key === "ArrowDown"
        ? 1
        : e.key === "ArrowLeft" || e.key === "ArrowUp"
          ? -1
          : 0;
    if (delta === 0) return;
    e.preventDefault();
    const next = APPEARANCES[(index + delta + APPEARANCES.length) % APPEARANCES.length]!;
    const target = refs.current[next];
    setChoice(next, target ? originOf(target) : undefined);
    target?.focus();
  }

  return (
    <section
      aria-labelledby={titleId}
      data-testid="appearance-setting"
      className={cn(cardSurface, "flex flex-col gap-4 p-6")}
    >
      <h2 id={titleId} className="text-[1.375rem] leading-tight text-section-title">
        {t.titre}
      </h2>
      <div
        role="radiogroup"
        aria-labelledby={titleId}
        aria-describedby={helpId}
        className="inline-flex gap-1 self-start rounded-full border border-border bg-secondary p-1"
      >
        {APPEARANCES.map((value, index) => {
          const Icon = ICONS[value];
          const checked = choice === value;
          return (
            <button
              key={value}
              ref={(el) => {
                refs.current[value] = el;
              }}
              type="button"
              role="radio"
              aria-checked={checked}
              tabIndex={checked ? 0 : -1}
              onClick={(e) => setChoice(value, originOf(e.currentTarget))}
              onKeyDown={(e) => onKeyDown(e, index)}
              className={cn(
                "inline-flex min-h-10 items-center gap-2 rounded-full px-4 text-base font-semibold transition-colors duration-150",
                checked
                  ? "bg-foreground text-background shadow-xs"
                  : "text-foreground hover:bg-card",
              )}
            >
              <Icon aria-hidden="true" className="size-4" />
              {t[value]}
            </button>
          );
        })}
      </div>
      <p id={helpId} className="text-sm text-muted-foreground">
        {t.aide}
      </p>
    </section>
  );
}
