import { Check, CheckCircle2, PanelLeftClose, PanelLeftOpen } from "lucide-react";
import { useState, type ReactNode } from "react";
import { HeaderSlotContext } from "@/components/header-slot-context";
import { LogoMark } from "@/components/Logo";
import { fr } from "@/lib/i18n";
import { SCREEN_ICONS, SCREEN_ORDER, type ScreenId } from "@/lib/navigation";
import { readSidebarCollapsed, writeSidebarCollapsed } from "@/lib/sidebar";
import { cn } from "@/lib/utils";

interface AppShellProps {
  current: ScreenId;
  onNavigate: (screen: ScreenId) => void;
  children: ReactNode;
  /**
   * Zone optionnelle sous la navigation (hotfix LOT-V2-03c) : ex. indicateur
   * compact d'une récupération en arrière-plan. `AppShell` reste agnostique
   * de son contenu — composé par l'appelant (`App.tsx`), pas importé ici,
   * pour ne pas coupler ce layout générique à un écran particulier.
   */
  sidebarFooter?: ReactNode;
  /**
   * Étapes du parcours guidé déjà terminées (hotfix LOT-V2-03d) : affiche
   * une coche à côté de l'onglet correspondant. Composé par l'appelant
   * (`App.tsx`) — `AppShell` reste agnostique de la logique qui détermine
   * si une étape est terminée.
   */
  completedSteps?: Partial<Record<ScreenId, boolean>>;
}

/**
 * Texte de la barre pendant la transition (D-023) : jamais à la ligne, rogné par la barre, fondu. À
 * l'ouverture l'opacité monte à la fin de l'élargissement (délai 100 ms), à la fermeture le texte
 * disparaît aussitôt ; sous « Réduire les animations » tout est immédiat (délai compris).
 */
const FADE =
  "whitespace-nowrap transition-opacity motion-reduce:transition-none motion-reduce:delay-0";
const FADE_IN = "opacity-100 delay-100 duration-100";
const FADE_OUT = "opacity-0 delay-0 duration-75";

/**
 * Fenêtre de l'app, identité « Courrier fait maison » (LOT-26, D-011) : barre
 * de titre de 40 px en surimpression (macOS dessine les boutons de fenêtre à
 * gauche, `titleBarStyle: "Overlay"` ; toute la barre déplace la fenêtre),
 * barre latérale de 224 px (192 px en fenêtre compacte) sur `--secondary`, puis
 * la zone de contenu. Navigation au clavier via Tab / Entrée / Espace ; l'entrée
 * active est en encre pleine (`--foreground` / `--background`).
 *
 * LOT-30 (D-021, REQ-055) : la barre se replie en rail d'icônes de 64 px (une
 * icône lucide par entrée, nom en `aria-label` et en infobulle `title`, coche
 * d'étape en pastille sur l'icône) ; le choix est mémorisé (`@/lib/sidebar`).
 * LOT-31 (D-023) : le bouton de repli est une icône seule, en haut à droite de
 * la barre ; la transition ne déplace rien (voir le commentaire de l'en-tête).
 * La largeur s'anime, sauf sous « Réduire les animations ».
 */
export function AppShell({
  current,
  onNavigate,
  children,
  sidebarFooter,
  completedSteps,
}: AppShellProps) {
  // LOT-V2-22 : le tableau de bord (split view liste + panneau de lecture,
  // REQ-049) a besoin de remplir toute la hauteur disponible et de gérer son
  // propre défilement interne (liste et panneau défilent indépendamment) —
  // la colonne de 720 px des écrans de parcours l'empêcherait d'utiliser la
  // largeur de la fenêtre. Changement localisé au seul tableau de bord.
  const fluid = current === "dashboard";
  const [headerSlot, setHeaderSlot] = useState<HTMLElement | null>(null);
  const [collapsed, setCollapsed] = useState(readSidebarCollapsed);
  function toggleCollapsed() {
    const next = !collapsed;
    setCollapsed(next);
    writeSidebarCollapsed(next);
  }
  const ToggleIcon = collapsed ? PanelLeftOpen : PanelLeftClose;
  const toggleLabel = collapsed ? fr.app.deplierMenu : fr.app.replierMenu;
  return (
    <div className="flex h-screen flex-col bg-background text-foreground">
      <div
        data-tauri-drag-region
        className="grid h-10 shrink-0 select-none grid-cols-[1fr_auto_1fr] items-center border-b border-sidebar-border bg-sidebar px-3.5"
      >
        <div data-tauri-drag-region aria-hidden="true" />
        <p
          data-tauri-drag-region
          className="text-sm font-semibold text-sidebar-muted"
          aria-hidden="true"
        >
          {fr.app.nom}
        </p>
        <div data-tauri-drag-region aria-hidden="true" />
      </div>
      <div className="flex min-h-0 flex-1">
        <aside
          data-collapsed={collapsed ? "true" : "false"}
          className={cn(
            "flex shrink-0 flex-col gap-1 overflow-y-auto overflow-x-hidden border-r border-sidebar-border bg-sidebar px-2 py-4 text-sidebar-foreground transition-[width] duration-200 motion-reduce:transition-none",
            collapsed ? "w-16" : "w-48 min-[1024px]:w-56",
          )}
        >
          {/*
            Aucune boîte ne change de taille entre les deux états (D-023) : en-tête de 88 px, icônes à la
            même abscisse (colonne d'icône de 47 px = largeur utile du rail), textes sur une seule ligne,
            rognés par la barre et fondus. Seule la largeur de la barre s'anime.
          */}
          <div className="relative h-[88px] shrink-0">
            <div className="flex h-11 items-center gap-2.5 pl-[5.5px]">
              <LogoMark className="shrink-0" />
              <p
                aria-hidden={collapsed}
                className={cn(
                  FADE,
                  collapsed ? FADE_OUT : FADE_IN,
                  "font-display text-xl font-semibold leading-[1.1] tracking-tight [font-variation-settings:'SOFT'_60,'WONK'_0]",
                )}
              >
                Loca
                <em className="font-medium italic text-sidebar-accent [font-variation-settings:'SOFT'_100,'WONK'_1]">
                  Mail
                </em>
              </p>
            </div>
            {/* Deuxième rangée : la signature déplié ; replié, la place est celle du bouton de repli. */}
            <p
              aria-hidden={collapsed}
              className={cn(
                FADE,
                collapsed ? FADE_OUT : FADE_IN,
                "h-11 pl-[5.5px] text-[0.8125rem] leading-snug text-sidebar-muted",
              )}
            >
              {fr.app.signature}
            </p>
            {/* Bouton de repli : une icône seule, en haut à droite ; replié, il glisse sous le logo. */}
            <button
              type="button"
              onClick={toggleCollapsed}
              aria-label={toggleLabel}
              title={toggleLabel}
              className={cn(
                "absolute right-[1.5px] flex size-11 items-center justify-center rounded-[var(--radius-nav)] text-sidebar-foreground transition-[top,background-color] duration-200 hover:bg-sidebar-hover focus-visible:outline-sidebar-ring motion-reduce:transition-none",
                collapsed ? "top-11" : "top-0",
              )}
            >
              <ToggleIcon aria-hidden="true" className="size-5" />
            </button>
          </div>
          <nav aria-label={fr.app.navigation} className="flex flex-col gap-1">
            {SCREEN_ORDER.map((id) => {
              const Icon = SCREEN_ICONS[id];
              const titre = fr.ecrans[id].titre;
              const active = id === current;
              const done = completedSteps?.[id] === true;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => onNavigate(id)}
                  aria-current={active ? "page" : undefined}
                  aria-label={collapsed ? titre : undefined}
                  title={collapsed ? titre : undefined}
                  className={cn(
                    "flex min-h-11 w-full items-center gap-2.5 overflow-hidden rounded-[var(--radius-nav)] pl-[13.5px] pr-3 text-left text-base font-semibold transition-colors duration-150 focus-visible:outline-sidebar-ring",
                    active
                      ? "bg-sidebar-active text-sidebar-active-foreground"
                      : "text-sidebar-foreground hover:bg-sidebar-hover",
                  )}
                >
                  <span className="relative inline-flex shrink-0">
                    <Icon aria-hidden="true" className="size-5" />
                    {done && (
                      // Coche d'étape en pastille sur l'icône (rail, et menu déplié d'une fenêtre compacte où
                      // la coche de droite ne tient pas à côté du libellé) : mêmes jetons que la coche du
                      // menu déplié.
                      <span
                        data-testid="rail-check"
                        aria-hidden="true"
                        className={cn(
                          "absolute -right-2 -top-2 flex size-4 items-center justify-center rounded-full",
                          !collapsed && "min-[1024px]:hidden",
                          active
                            ? "bg-sidebar-check-active text-sidebar-active"
                            : "bg-sidebar-check text-sidebar",
                        )}
                      >
                        <Check aria-hidden="true" strokeWidth={3.5} className="size-2.5" />
                      </span>
                    )}
                  </span>
                  <span
                    data-testid="nav-label"
                    aria-hidden={collapsed}
                    className={cn(FADE, collapsed ? FADE_OUT : FADE_IN, "shrink-0")}
                  >
                    {titre}
                  </span>
                  {done && (
                    <CheckCircle2
                      aria-hidden
                      className={cn(
                        FADE,
                        collapsed ? FADE_OUT : FADE_IN,
                        "ml-auto size-4 shrink-0 max-[1023px]:hidden",
                        active ? "text-sidebar-check-active" : "text-sidebar-check",
                      )}
                    />
                  )}
                </button>
              );
            })}
          </nav>
          <div className="group mt-auto flex flex-col gap-1">
            {sidebarFooter && (
              <div
                className={cn(
                  collapsed
                    ? "sr-only"
                    : [
                        FADE,
                        FADE_IN,
                        "w-[10.9rem] shrink-0 px-2 pb-1 pt-3 min-[1024px]:w-[12.9rem]",
                      ],
                )}
              >
                {sidebarFooter}
              </div>
            )}
            {collapsed && sidebarFooter && (
              // Rail : le texte d'avancement ne tient pas en 64 px ; un point pulsé signale la récupération
              // (le texte reste lu par les lecteurs d'écran, `sr-only` ci-dessus).
              <span
                aria-hidden="true"
                className="mx-auto hidden size-2.5 animate-pulse rounded-full bg-sidebar-accent group-has-[[data-testid=sidebar-retrieval-indicator]]:block"
              />
            )}
          </div>
        </aside>
        <main className={cn("min-w-0 flex-1", fluid ? "overflow-hidden" : "overflow-y-auto")}>
          <div
            className={cn(
              "flex flex-col px-6 min-[1024px]:px-8",
              fluid ? "h-full gap-3 pb-6 pt-7" : "gap-5 pb-12 pt-7",
            )}
          >
            <header className="flex shrink-0 flex-wrap items-start justify-between gap-x-6 gap-y-3">
              <div>
                <h1 className="text-[1.75rem] font-semibold leading-[1.15]">
                  {fr.ecrans[current].titre}
                </h1>
                <p className="mt-1 text-base text-muted-foreground">
                  {fr.ecrans[current].description}
                </p>
              </div>
              <div
                ref={setHeaderSlot}
                className="flex max-w-[340px] flex-col items-end gap-1.5 text-right empty:hidden"
              />
            </header>
            <HeaderSlotContext.Provider value={headerSlot}>
              {fluid ? (
                <div className="flex min-h-0 flex-1 flex-col">{children}</div>
              ) : (
                <div className="flex max-w-[720px] flex-col gap-5">{children}</div>
              )}
            </HeaderSlotContext.Provider>
          </div>
        </main>
      </div>
    </div>
  );
}
