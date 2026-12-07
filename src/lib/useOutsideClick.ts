import { useEffect, useRef, type RefObject } from "react";

/**
 * Ferme un panneau flottant (menu, popover) sur un clic hors de `ref.current`
 * ou sur Échap — tant que `active`. Utilisé par les disclosures sans
 * librairie dédiée du tableau de bord (`MoveMenu`, `NotSureBadge`, menu
 * contextuel de `MailList` — LOT-V2-22) : aucun composant `popover`/
 * `dropdown-menu`/`context-menu` n'existe encore dans `src/components/ui`
 * (seuls Button/Card/Input y sont installés), ce hook reste donc la seule
 * dépendance partagée plutôt que trois copies locales du même listener
 * (code-quality.md, single source of truth).
 *
 * Correctif revue LOT-V2-22 (constat M-03) : restitue le focus clavier à
 * l'élément actif au moment où le panneau s'ouvre (le déclencheur, dans les
 * 3 cas d'usage) quand `active` repasse à `false` — quelle que soit la cause
 * (Échap, clic extérieur via `onClose`, ou sélection d'une option qui ferme
 * le panneau en mettant `active` à `false` sans jamais appeler `onClose`).
 * Observer `active` plutôt que `onClose` couvre ce 3e cas : auparavant,
 * aucun des 3 appelants ne rendait la main au clavier, le focus retombait
 * sur `<body>` à chaque fermeture, désorientant la navigation clavier/lecteur
 * d'écran. Garde `document.contains(...)` avant de refocaliser : l'élément
 * capturé peut avoir été démonté entre-temps (ex. la ligne de `MailList`
 * disparaît de sa boîte après un déplacement).
 */
export function useOutsideClick(
  ref: RefObject<HTMLElement | null>,
  active: boolean,
  onClose: () => void,
): void {
  const triggerRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (active) {
      triggerRef.current = document.activeElement as HTMLElement | null;
      return;
    }
    const trigger = triggerRef.current;
    triggerRef.current = null;
    if (trigger && document.contains(trigger)) trigger.focus();
  }, [active]);

  useEffect(() => {
    if (!active) return;
    const onPointerDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [active, ref, onClose]);
}
