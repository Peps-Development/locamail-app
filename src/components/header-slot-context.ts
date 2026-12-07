import { createContext } from "react";

/**
 * Emplacement, dans l'en-tête de l'écran (`AppShell`), où un écran peut poser
 * ses actions principales (ex. « Actualiser » du tableau de bord, à droite du
 * titre comme dans le prototype validé). `null` hors de `AppShell` (rendu
 * isolé d'un écran, tests) : `HeaderActions` rend alors ses enfants sur place.
 */
export const HeaderSlotContext = createContext<HTMLElement | null>(null);
