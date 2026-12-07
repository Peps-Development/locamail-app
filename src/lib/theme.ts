/**
 * Apparence (REQ-052, REQ-053, D-004, D-018) : Peps (couleurs de la charte
 * Pep's Development), Clair ou Sombre. Le choix est conservé entre deux
 * lancements.
 *
 * Les jetons OKLCH vivent dans `src/index.css` (`:root` / `.dark` / `.peps`) ;
 * ce module pose la classe `dark` (Sombre) ou `peps` (Peps) sur `<html>`,
 * mémorise le choix (`localStorage`, clé `locamail-apparence`, la même que lit
 * `public/theme-init.js` avant le premier rendu : pas de flash de mauvais
 * thème) et aligne l'apparence de la fenêtre native (boutons de fenêtre de
 * macOS, capacité `core:window:allow-set-theme`). Peps est une apparence
 * claire : la fenêtre native reçoit « light », jamais « dark ».
 *
 * Sans choix mémorisé (ou avec « auto » d'une version précédente, ou toute
 * valeur inconnue), `prefers-color-scheme` est lu **une seule fois** au
 * démarrage : Clair ou Sombre, mémorisé, et macOS n'est plus suivi (AC-072).
 */
import { useSyncExternalStore } from "react";

export type Appearance = "peps" | "clair" | "sombre";

export const APPEARANCES: readonly Appearance[] = ["peps", "clair", "sombre"];
export const APPEARANCE_KEY = "locamail-apparence";
const QUERY = "(prefers-color-scheme: dark)";

function isAppearance(value: unknown): value is Appearance {
  return typeof value === "string" && (APPEARANCES as readonly string[]).includes(value);
}

function systemPrefersDark(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia(QUERY).matches;
}

/**
 * Choix mémorisé. Sans choix valide : l'apparence de macOS à cet instant
 * (Clair ou Sombre), mémorisée aussitôt (AC-072).
 */
export function readAppearance(): Appearance {
  try {
    const stored = window.localStorage.getItem(APPEARANCE_KEY);
    if (isAppearance(stored)) return stored;
  } catch {
    // Stockage indisponible : on se règle sur macOS, pour cette séance.
  }
  const initial: Appearance = systemPrefersDark() ? "sombre" : "clair";
  try {
    window.localStorage.setItem(APPEARANCE_KEY, initial);
  } catch {
    // Non mémorisé : le même calcul se refera au lancement suivant.
  }
  return initial;
}

/** Jeu de jetons actuellement posé sur `<html>`. */
function displayedNow(root: HTMLElement): Appearance {
  if (root.classList.contains("dark")) return "sombre";
  return root.classList.contains("peps") ? "peps" : "clair";
}

/** Pose la classe `dark` ou `peps` (et `data-apparence`) sur `<html>`. */
export function applyAppearance(
  choice: Appearance,
  root: HTMLElement = document.documentElement,
): void {
  root.classList.toggle("dark", choice === "sombre");
  root.classList.toggle("peps", choice === "peps");
  root.setAttribute("data-apparence", choice);
}

/** Aligne l'apparence de la fenêtre macOS ; sans effet hors de l'app Tauri. */
async function syncNativeWindow(choice: Appearance): Promise<void> {
  if (!("__TAURI_INTERNALS__" in window)) return;
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().setTheme(choice === "sombre" ? "dark" : "light");
  } catch {
    // La fenêtre native garde son apparence : la page, elle, est déjà à jour.
  }
}

let current: Appearance | null = null;
const listeners = new Set<() => void>();

function emit(): void {
  listeners.forEach((listener) => listener());
}

/** Choix en cours (lu une fois depuis le stockage, puis tenu à jour). */
export function getAppearance(): Appearance {
  if (current === null) current = readAppearance();
  return current;
}

function commitAppearance(choice: Appearance): void {
  current = choice;
  try {
    window.localStorage.setItem(APPEARANCE_KEY, choice);
  } catch {
    // Stockage indisponible : le choix vaut pour cette séance seulement.
  }
  applyAppearance(choice);
  void syncNativeWindow(choice);
  emit();
}

/** Point de départ (coordonnées de la fenêtre, en pixels) du dévoilement circulaire. */
export interface AppearanceOrigin {
  x: number;
  y: number;
}

/** Centre de l'élément cliqué ou choisi au clavier : d'où part le dévoilement. */
export function originOf(element: Element): AppearanceOrigin {
  const rect = element.getBoundingClientRect();
  return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
}

/** Durée et courbe du dévoilement : celles du site (`site/src/theme/useTheme.ts`). */
export const REVEAL_DURATION_MS = 650;
export const REVEAL_EASING = "cubic-bezier(0.4, 0, 0.2, 1)";

type ViewTransitionDocument = Document & {
  startViewTransition?: (update: () => void) => { ready: Promise<void> };
};

function prefersReducedMotion(): boolean {
  return (
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

/**
 * Applique un choix, le mémorise et prévient l'interface : immédiat, sans
 * relance. Avec `origin` (D-015, AC-069), l'apparence qui change se dévoile en
 * cercle depuis ce point jusqu'à couvrir la fenêtre (View Transitions API,
 * comme sur le site), y compris vers et depuis Peps (D-018). Repli immédiat
 * (AC-070) si l'API manque, si « Réduire les animations » est actif, ou si le
 * thème affiché ne change pas.
 */
export function setAppearance(choice: Appearance, origin?: AppearanceOrigin): void {
  const doc = document as ViewTransitionDocument;
  const root = document.documentElement;
  const willChange = choice !== displayedNow(root);
  if (!origin || !willChange || !doc.startViewTransition || prefersReducedMotion()) {
    commitAppearance(choice);
    return;
  }
  const radius = Math.hypot(
    Math.max(origin.x, window.innerWidth - origin.x),
    Math.max(origin.y, window.innerHeight - origin.y),
  );
  root.classList.add("theme-transition");
  const transition = doc.startViewTransition(() => commitAppearance(choice));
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
          duration: REVEAL_DURATION_MS,
          easing: REVEAL_EASING,
          pseudoElement: "::view-transition-new(root)",
        },
      );
      return animation.finished;
    })
    .catch(() => undefined)
    .finally(() => root.classList.remove("theme-transition"));
}

/**
 * Au démarrage : lit le choix mémorisé (ou, à défaut, l'apparence de macOS une
 * seule fois, AC-072), l'applique et aligne la fenêtre native. macOS n'est
 * plus suivi ensuite : aucun écouteur.
 */
export function initAppearance(): void {
  current = readAppearance();
  applyAppearance(current);
  void syncNativeWindow(current);
  emit();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Choix d'apparence courant et son setter, pour Réglages. */
export function useAppearance(): readonly [
  Appearance,
  (choice: Appearance, origin?: AppearanceOrigin) => void,
] {
  const choice = useSyncExternalStore(subscribe, getAppearance, getAppearance);
  return [choice, setAppearance] as const;
}
