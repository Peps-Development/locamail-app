import { useCallback, useEffect, useSyncExternalStore } from "react";

/**
 * Thème du site : trois états (recommandation Chrome « dark mode toggles ») —
 *   - "system" : aucun choix stocké, le site suit le réglage de l'appareil (défaut) ;
 *   - "light" / "dark" : choix explicite du visiteur, mémorisé localement.
 * L'application initiale est faite par `public/theme-init.js` avant le rendu ;
 * ce hook la reprend et la tient à jour.
 *
 * L'état est PARTAGÉ (petit store module + `useSyncExternalStore`) : le
 * sélecteur du pied de page, celui du menu mobile et l'astre cliquable du hero
 * restent toujours d'accord entre eux.
 */
export type ThemeChoice = "system" | "light" | "dark";

export const THEME_STORAGE_KEY = "locamail-theme";

/** Point de départ (coordonnées écran) de l'animation de bascule. */
export interface ThemeOrigin {
  x: number;
  y: number;
}

function readStoredChoice(): ThemeChoice {
  try {
    const value = window.localStorage.getItem(THEME_STORAGE_KEY);
    return value === "light" || value === "dark" ? value : "system";
  } catch {
    return "system";
  }
}

function systemPrefersDark(): boolean {
  return typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-color-scheme: dark)").matches
    : false;
}

function prefersReducedMotion(): boolean {
  return typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-reduced-motion: reduce)").matches
    : false;
}

function isDark(choice: ThemeChoice): boolean {
  return choice === "dark" || (choice === "system" && systemPrefersDark());
}

function applyTheme(choice: ThemeChoice) {
  document.documentElement.classList.toggle("dark", isDark(choice));
}

// ——— Store partagé ———
let current: ThemeChoice | null = null;
const listeners = new Set<() => void>();

function getSnapshot(): ThemeChoice {
  if (current === null) current = readStoredChoice();
  return current;
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function setChoice(next: ThemeChoice) {
  try {
    if (next === "system") window.localStorage.removeItem(THEME_STORAGE_KEY);
    else window.localStorage.setItem(THEME_STORAGE_KEY, next);
  } catch {
    /* Stockage indisponible (navigation privée stricte) : choix pour la session seulement. */
  }
  current = next;
  applyTheme(next);
  listeners.forEach((listener) => listener());
}

type ViewTransitionDocument = Document & {
  startViewTransition?: (update: () => void) => { ready: Promise<void> };
};

/**
 * Bascule avec un dévoilement circulaire depuis `origin` (View Transitions
 * API). Sans prise en charge, ou si le visiteur réduit les animations, le
 * changement est immédiat.
 */
function setChoiceAnimated(next: ThemeChoice, origin?: ThemeOrigin) {
  const doc = document as ViewTransitionDocument;
  const willChange = isDark(next) !== document.documentElement.classList.contains("dark");
  if (!origin || !willChange || !doc.startViewTransition || prefersReducedMotion()) {
    setChoice(next);
    return;
  }
  const radius = Math.hypot(
    Math.max(origin.x, window.innerWidth - origin.x),
    Math.max(origin.y, window.innerHeight - origin.y),
  );
  const root = document.documentElement;
  root.classList.add("theme-transition");
  const transition = doc.startViewTransition(() => setChoice(next));
  transition.ready
    .then(() => {
      const animation = root.animate(
        {
          clipPath: [
            `circle(0px at ${origin.x}px ${origin.y}px)`,
            `circle(${radius}px at ${origin.x}px ${origin.y}px)`,
          ],
        },
        {
          duration: 650,
          easing: "cubic-bezier(0.4, 0, 0.2, 1)",
          pseudoElement: "::view-transition-new(root)",
        },
      );
      return animation.finished;
    })
    .catch(() => undefined)
    .finally(() => root.classList.remove("theme-transition"));
}

/** Origine de l'animation : le centre de l'élément cliqué (souris comme clavier). */
export function originOf(element: Element): ThemeOrigin {
  const rect = element.getBoundingClientRect();
  return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
}

export function useTheme() {
  const choice = useSyncExternalStore(subscribe, getSnapshot, () => "system" as ThemeChoice);

  useEffect(() => {
    applyTheme(choice);
    if (choice !== "system" || typeof window.matchMedia !== "function") return;
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => applyTheme("system");
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, [choice]);

  const choose = useCallback(
    (next: ThemeChoice, origin?: ThemeOrigin) => setChoiceAnimated(next, origin),
    [],
  );

  /** Bascule Jour ↔ Nuit selon ce qui est affiché maintenant. */
  const toggle = useCallback(
    (origin?: ThemeOrigin) =>
      setChoiceAnimated(
        document.documentElement.classList.contains("dark") ? "light" : "dark",
        origin,
      ),
    [],
  );

  return { choice, dark: isDark(choice), choose, toggle };
}
