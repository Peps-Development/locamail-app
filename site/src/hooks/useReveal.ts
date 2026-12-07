import { useEffect, useRef, useState } from "react";

/**
 * Révélation douce au défilement. Le contenu n'est masqué QUE si le
 * navigateur sait l'observer et que le visiteur n'a pas demandé à réduire
 * les animations (prefers-reduced-motion — W3C technique C39) ; sinon il est
 * visible d'emblée.
 */
export function useReveal<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [hidden, setHidden] = useState(() => {
    if (typeof window === "undefined" || typeof IntersectionObserver === "undefined") return false;
    if (typeof window.matchMedia !== "function") return false;
    return !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  });

  useEffect(() => {
    if (!hidden || !ref.current) return;
    const node = ref.current;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setHidden(false);
          observer.disconnect();
        }
      },
      { rootMargin: "0px 0px -10% 0px", threshold: 0.08 },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [hidden]);

  return { ref, hidden };
}
