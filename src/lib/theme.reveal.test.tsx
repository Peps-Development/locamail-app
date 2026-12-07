/**
 * LOT-27 — dévoilement circulaire au changement d'apparence (D-015) :
 * AC-069 (View Transitions, cercle depuis le centre du contrôle, 650 ms) et
 * AC-070 (repli immédiat : API absente, « Réduire les animations », thème
 * affiché inchangé). Le comportement de LOT-26 (AC-066, AC-067) reste prouvé
 * par `theme.test.ts` et `Settings.apparence.test.tsx`.
 */
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const root = document.documentElement;
const isDark = () => root.classList.contains("dark");

/** `matchMedia` pilotable pour le thème de macOS et « Réduire les animations ». */
function installMatchMedia({ dark, reduced }: { dark: boolean; reduced: boolean }) {
  window.matchMedia = vi.fn().mockImplementation((query: string) => ({
    matches: query.includes("reduced-motion") ? reduced : query.includes("dark") ? dark : false,
    media: query,
    addEventListener: () => {},
    removeEventListener: () => {},
  })) as unknown as typeof window.matchMedia;
}

type Keyframes = { clipPath: string[] };
type AnimateOptions = { duration: number; easing: string; pseudoElement: string };

/** View Transitions simulée : exécute la mise à jour puis résout `ready`. */
function installViewTransition() {
  const startViewTransition = vi.fn((update: () => void) => {
    update();
    return { ready: Promise.resolve() };
  });
  const animate = vi.fn((_keyframes: Keyframes, _options: AnimateOptions) => ({
    finished: Promise.resolve(),
  }));
  (document as unknown as Record<string, unknown>).startViewTransition = startViewTransition;
  (root as unknown as Record<string, unknown>).animate = animate;
  return { startViewTransition, animate };
}

function removeViewTransition() {
  delete (document as unknown as Record<string, unknown>).startViewTransition;
  delete (root as unknown as Record<string, unknown>).animate;
}

/** Un contrôle dont le rectangle est connu : centre = (left + w/2, top + h/2). */
function controlAt(rect: { left: number; top: number; width: number; height: number }) {
  const el = document.createElement("button");
  el.getBoundingClientRect = () =>
    ({ ...rect, right: rect.left + rect.width, bottom: rect.top + rect.height }) as DOMRect;
  return el;
}

async function freshTheme() {
  vi.resetModules();
  return import("@/lib/theme");
}

beforeEach(() => {
  window.localStorage.clear();
  root.className = "";
  root.removeAttribute("data-apparence");
  Object.defineProperty(window, "innerWidth", { value: 1000, configurable: true });
  Object.defineProperty(window, "innerHeight", { value: 700, configurable: true });
  installMatchMedia({ dark: false, reduced: false });
});

afterEach(() => {
  removeViewTransition();
});

describe("AC-069 — dévoilement circulaire depuis le centre du contrôle", () => {
  it("appelle startViewTransition et anime clip-path de circle(0px) au rayon couvrant la fenêtre, en 650 ms", async () => {
    const { startViewTransition, animate } = installViewTransition();
    const theme = await freshTheme();
    const origin = theme.originOf(controlAt({ left: 80, top: 30, width: 40, height: 40 }));
    expect(origin).toEqual({ x: 100, y: 50 });

    theme.setAppearance("sombre", origin);

    expect(startViewTransition).toHaveBeenCalledTimes(1);
    await vi.waitFor(() => expect(animate).toHaveBeenCalledTimes(1));
    const [keyframes, options] = animate.mock.calls[0]!;
    // Coin le plus éloigné de (100, 50) dans 1000 × 700 : (1000, 700).
    const radius = Math.hypot(900, 650);
    expect(keyframes.clipPath).toEqual([
      "circle(0px at 100px 50px)",
      `circle(${radius}px at 100px 50px)`,
    ]);
    expect(options).toEqual({
      duration: 650,
      easing: "cubic-bezier(0.4, 0, 0.2, 1)",
      pseudoElement: "::view-transition-new(root)",
    });
  });

  it("le rayon couvre la fenêtre depuis n'importe quelle origine (coin bas-droit)", async () => {
    const { animate } = installViewTransition();
    const theme = await freshTheme();
    theme.setAppearance("sombre", { x: 1000, y: 700 });
    await vi.waitFor(() => expect(animate).toHaveBeenCalledTimes(1));
    const [keyframes] = animate.mock.calls[0]!;
    expect(keyframes.clipPath[1]).toBe(`circle(${Math.hypot(1000, 700)}px at 1000px 700px)`);
  });

  it("l'apparence est appliquée et mémorisée dans la mise à jour de la transition", async () => {
    installViewTransition();
    const theme = await freshTheme();
    theme.setAppearance("sombre", { x: 10, y: 10 });
    expect(isDark()).toBe(true);
    expect(root.getAttribute("data-apparence")).toBe("sombre");
    expect(window.localStorage.getItem("locamail-apparence")).toBe("sombre");
  });

  it("la classe theme-transition est posée pendant l'animation puis retirée", async () => {
    const { startViewTransition, animate } = installViewTransition();
    let during = false;
    startViewTransition.mockImplementation((update: () => void) => {
      during = root.classList.contains("theme-transition");
      update();
      return { ready: Promise.resolve() };
    });
    const theme = await freshTheme();
    theme.setAppearance("sombre", { x: 10, y: 10 });
    expect(during).toBe(true);
    await vi.waitFor(() => expect(animate).toHaveBeenCalled());
    await vi.waitFor(() => expect(root).not.toHaveClass("theme-transition"));
  });

  it("une transition refusée par le navigateur retire quand même la classe, thème appliqué", async () => {
    const { startViewTransition } = installViewTransition();
    startViewTransition.mockImplementation((update: () => void) => {
      update();
      return { ready: Promise.reject(new Error("skipped")) };
    });
    const theme = await freshTheme();
    theme.setAppearance("sombre", { x: 10, y: 10 });
    await vi.waitFor(() => expect(root).not.toHaveClass("theme-transition"));
    expect(isDark()).toBe(true);
  });

  it("vers Peps (D-018) : dévoilement circulaire, classe peps posée dans la mise à jour, jamais dark", async () => {
    const { startViewTransition, animate } = installViewTransition();
    const theme = await freshTheme();
    theme.setAppearance("peps", { x: 100, y: 50 });
    expect(startViewTransition).toHaveBeenCalledTimes(1);
    expect(root).toHaveClass("peps");
    expect(isDark()).toBe(false);
    expect(window.localStorage.getItem("locamail-apparence")).toBe("peps");
    await vi.waitFor(() => expect(animate).toHaveBeenCalledTimes(1));
    expect(animate.mock.calls[0]![0].clipPath[0]).toBe("circle(0px at 100px 50px)");
    expect(animate.mock.calls[0]![1].duration).toBe(650);
  });

  it("depuis Peps (D-018) : vers Clair, puis vers Sombre, chaque changement se dévoile", async () => {
    const { startViewTransition } = installViewTransition();
    const theme = await freshTheme();
    theme.setAppearance("peps"); // sans origine : immédiat
    expect(startViewTransition).not.toHaveBeenCalled();
    theme.setAppearance("clair", { x: 10, y: 10 });
    expect(startViewTransition).toHaveBeenCalledTimes(1);
    expect(root).not.toHaveClass("peps");
    theme.setAppearance("peps"); // retour immédiat à Peps
    theme.setAppearance("sombre", { x: 10, y: 10 });
    expect(startViewTransition).toHaveBeenCalledTimes(2);
    expect(root).not.toHaveClass("peps");
    expect(isDark()).toBe(true);
  });
});

describe("AC-070 — repli immédiat, sans animation", () => {
  it("API absente : le changement est immédiat, mémorisé, sans erreur", async () => {
    removeViewTransition();
    const theme = await freshTheme();
    theme.setAppearance("sombre", { x: 10, y: 10 });
    expect(isDark()).toBe(true);
    expect(window.localStorage.getItem("locamail-apparence")).toBe("sombre");
    expect(root).not.toHaveClass("theme-transition");
  });

  it("« Réduire les animations » actif : aucune transition, changement immédiat", async () => {
    installMatchMedia({ dark: false, reduced: true });
    const { startViewTransition, animate } = installViewTransition();
    const theme = await freshTheme();
    theme.setAppearance("sombre", { x: 10, y: 10 });
    expect(startViewTransition).not.toHaveBeenCalled();
    expect(animate).not.toHaveBeenCalled();
    expect(isDark()).toBe(true);
    expect(window.localStorage.getItem("locamail-apparence")).toBe("sombre");
    expect(root).not.toHaveClass("theme-transition");
  });

  it("le thème affiché ne change pas (Clair choisi alors que l'app est déjà Clair) : immédiat", async () => {
    const { startViewTransition, animate } = installViewTransition();
    const theme = await freshTheme();
    theme.setAppearance("clair", { x: 10, y: 10 });
    expect(startViewTransition).not.toHaveBeenCalled();
    expect(animate).not.toHaveBeenCalled();
    expect(window.localStorage.getItem("locamail-apparence")).toBe("clair");
    expect(root.getAttribute("data-apparence")).toBe("clair");
  });

  it("le thème affiché ne change pas (Peps choisi alors que l'app est déjà Peps) : immédiat", async () => {
    const { startViewTransition } = installViewTransition();
    const theme = await freshTheme();
    theme.setAppearance("peps"); // sans origine : immédiat, l'app est maintenant Peps
    startViewTransition.mockClear();
    theme.setAppearance("peps", { x: 10, y: 10 });
    expect(startViewTransition).not.toHaveBeenCalled();
    expect(root).toHaveClass("peps");
  });

  it("« Réduire les animations » actif, vers Peps : immédiat, sans transition", async () => {
    installMatchMedia({ dark: false, reduced: true });
    const { startViewTransition, animate } = installViewTransition();
    const theme = await freshTheme();
    theme.setAppearance("peps", { x: 10, y: 10 });
    expect(startViewTransition).not.toHaveBeenCalled();
    expect(animate).not.toHaveBeenCalled();
    expect(root).toHaveClass("peps");
  });

  it("sans origine (appel programmatique) : immédiat, aucune animation", async () => {
    const { startViewTransition, animate } = installViewTransition();
    const theme = await freshTheme();
    theme.setAppearance("sombre");
    expect(startViewTransition).not.toHaveBeenCalled();
    expect(animate).not.toHaveBeenCalled();
    expect(isDark()).toBe(true);
  });
});

describe("Réglages monté — l'origine est le centre de l'option choisie (souris comme clavier)", () => {
  async function mountChoice() {
    const theme = await freshTheme();
    const { AppearanceChoice } = await import("@/screens/settings/AppearanceChoice");
    render(<AppearanceChoice />);
    const rects: Record<string, { left: number; top: number; width: number; height: number }> = {
      Peps: { left: 20, top: 100, width: 100, height: 40 },
      Clair: { left: 130, top: 100, width: 60, height: 40 },
      Sombre: { left: 200, top: 100, width: 80, height: 40 },
    };
    for (const [name, rect] of Object.entries(rects)) {
      const el = screen.getByRole("radio", { name });
      el.getBoundingClientRect = () =>
        ({ ...rect, right: rect.left + rect.width, bottom: rect.top + rect.height }) as DOMRect;
    }
    return theme;
  }

  it("clic sur « Sombre » : cercle centré sur ce bouton (240, 120), 650 ms", async () => {
    const { startViewTransition, animate } = installViewTransition();
    await mountChoice();
    fireEvent.click(screen.getByRole("radio", { name: "Sombre" }));
    expect(startViewTransition).toHaveBeenCalledTimes(1);
    expect(isDark()).toBe(true);
    await vi.waitFor(() => expect(animate).toHaveBeenCalledTimes(1));
    const [keyframes, options] = animate.mock.calls[0]!;
    expect(keyframes.clipPath[0]).toBe("circle(0px at 240px 120px)");
    expect(options.duration).toBe(650);
  });

  it("clic sur « Peps » depuis Clair : cercle centré sur ce bouton (70, 120), classe peps", async () => {
    const { startViewTransition, animate } = installViewTransition();
    await mountChoice();
    fireEvent.click(screen.getByRole("radio", { name: "Peps" }));
    expect(startViewTransition).toHaveBeenCalledTimes(1);
    expect(root).toHaveClass("peps");
    expect(isDark()).toBe(false);
    await vi.waitFor(() => expect(animate).toHaveBeenCalledTimes(1));
    expect(animate.mock.calls[0]![0].clipPath[0]).toBe("circle(0px at 70px 120px)");
  });

  it("flèche droite depuis « Peps » : cercle centré sur « Clair », au clavier", async () => {
    window.localStorage.setItem("locamail-apparence", "peps");
    root.classList.add("peps"); // l'app est déjà en Peps
    const { startViewTransition, animate } = installViewTransition();
    await mountChoice();
    const peps = screen.getByRole("radio", { name: "Peps" });
    expect(peps).toBeChecked();
    peps.focus();
    fireEvent.keyDown(peps, { key: "ArrowRight" });
    expect(startViewTransition).toHaveBeenCalledTimes(1);
    await vi.waitFor(() => expect(animate).toHaveBeenCalledTimes(1));
    const [keyframes, options] = animate.mock.calls[0]!;
    expect(keyframes.clipPath[0]).toBe("circle(0px at 160px 120px)");
    expect(options.duration).toBe(650);
    expect(screen.getByRole("radio", { name: "Clair" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Clair" })).toHaveFocus();
    expect(isDark()).toBe(false);
    expect(root).not.toHaveClass("peps");
  });

  it("« Réduire les animations » : le clic applique tout de suite, sans transition", async () => {
    installMatchMedia({ dark: false, reduced: true });
    const { startViewTransition } = installViewTransition();
    await mountChoice();
    fireEvent.click(screen.getByRole("radio", { name: "Sombre" }));
    expect(startViewTransition).not.toHaveBeenCalled();
    expect(isDark()).toBe(true);
    expect(screen.getByRole("radio", { name: "Sombre" })).toBeChecked();
  });
});
