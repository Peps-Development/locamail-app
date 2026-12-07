/**
 * Menu latéral replié ou déplié (REQ-055, D-021). Le choix est conservé entre
 * deux lancements dans `localStorage`, comme l'apparence (`@/lib/theme`) : l'app
 * n'a pas de magasin de préférences côté Rust pour une simple mise en page, et
 * la lecture synchrone évite un premier rendu à la mauvaise largeur.
 */
export const SIDEBAR_COLLAPSED_KEY = "locamail-menu-replie";

/** Replié seulement si le choix mémorisé est exactement « replie » ; tout autre état = déplié. */
export function readSidebarCollapsed(): boolean {
  try {
    return window.localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === "replie";
  } catch {
    return false;
  }
}

export function writeSidebarCollapsed(collapsed: boolean): void {
  try {
    window.localStorage.setItem(SIDEBAR_COLLAPSED_KEY, collapsed ? "replie" : "deplie");
  } catch {
    // Non mémorisé : le menu reprend sa largeur par défaut au prochain lancement.
  }
}
