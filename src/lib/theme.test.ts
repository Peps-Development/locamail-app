/**
 * Apparence (REQ-052, REQ-053, D-018) : AC-072 (au démarrage, sans choix ou
 * avec « Automatique » hérité : macOS lu une fois, Clair ou Sombre mémorisé,
 * plus de suivi), AC-067 (Clair / Sombre appliqués tout de suite et conservés),
 * AC-071 (Peps : classe `peps`, jamais `dark`, fenêtre native claire, conservé),
 * et l'absence de flash de mauvais thème au démarrage (`public/theme-init.js`).
 * AC-066 (suivi live de macOS) est WAIVED par D-018.
 */
import { readFileSync } from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type Listener = () => void;

/** `matchMedia` pilotable : `setSystemDark` change la valeur ; `listeners` compte les abonnés. */
function installMatchMedia(initialDark: boolean) {
  let dark = initialDark;
  const listeners = new Set<Listener>();
  const addEventListener = vi.fn((_: string, l: Listener) => listeners.add(l));
  window.matchMedia = vi.fn().mockImplementation((query: string) => ({
    get matches() {
      return query.includes("dark") ? dark : false;
    },
    media: query,
    addEventListener,
    removeEventListener: (_: string, l: Listener) => listeners.delete(l),
  })) as unknown as typeof window.matchMedia;
  return {
    addEventListener,
    setSystemDark(value: boolean) {
      dark = value;
      listeners.forEach((l) => l());
    },
  };
}

const root = document.documentElement;
const isDark = () => root.classList.contains("dark");
const isPeps = () => root.classList.contains("peps");
const stored = () => window.localStorage.getItem("locamail-apparence");

async function freshTheme() {
  vi.resetModules();
  return import("@/lib/theme");
}

beforeEach(() => {
  window.localStorage.clear();
  root.className = "";
  root.removeAttribute("data-apparence");
});

describe("AC-072 — au démarrage : macOS lu une fois, puis plus suivi", () => {
  it("sans choix mémorisé et macOS clair : Clair, appliqué et mémorisé", async () => {
    installMatchMedia(false);
    const theme = await freshTheme();
    theme.initAppearance();
    expect(theme.getAppearance()).toBe("clair");
    expect(isDark()).toBe(false);
    expect(isPeps()).toBe(false);
    expect(root.getAttribute("data-apparence")).toBe("clair");
    expect(stored()).toBe("clair");
  });

  it("sans choix mémorisé et macOS sombre : Sombre, appliqué et mémorisé", async () => {
    installMatchMedia(true);
    const theme = await freshTheme();
    theme.initAppearance();
    expect(theme.getAppearance()).toBe("sombre");
    expect(isDark()).toBe(true);
    expect(stored()).toBe("sombre");
  });

  it("« Automatique » mémorisé par une version précédente (macOS sombre) : Sombre, et la valeur est remplacée", async () => {
    installMatchMedia(true);
    window.localStorage.setItem("locamail-apparence", "auto");
    const theme = await freshTheme();
    theme.initAppearance();
    expect(isDark()).toBe(true);
    expect(stored()).toBe("sombre");
  });

  it("« Automatique » mémorisé (macOS clair) : Clair, mémorisé", async () => {
    installMatchMedia(false);
    window.localStorage.setItem("locamail-apparence", "auto");
    const theme = await freshTheme();
    expect(theme.readAppearance()).toBe("clair");
    expect(stored()).toBe("clair");
  });

  it("une valeur mémorisée inconnue est traitée comme « Automatique » : macOS, mémorisé", async () => {
    installMatchMedia(true);
    window.localStorage.setItem("locamail-apparence", "violet");
    const theme = await freshTheme();
    expect(theme.readAppearance()).toBe("sombre");
    expect(stored()).toBe("sombre");
  });

  it("ne suit plus macOS : aucun écouteur, et un changement de macOS ne touche pas l'apparence", async () => {
    const media = installMatchMedia(false);
    const theme = await freshTheme();
    theme.initAppearance();
    expect(media.addEventListener).not.toHaveBeenCalled();
    media.setSystemDark(true);
    expect(isDark()).toBe(false);
    expect(stored()).toBe("clair");
  });

  it("au lancement suivant, le choix mémorisé l'emporte sur macOS (macOS lu une seule fois)", async () => {
    installMatchMedia(false);
    const first = await freshTheme();
    first.initAppearance();
    expect(stored()).toBe("clair");
    // macOS est devenu sombre entre deux lancements : le choix mémorisé reste Clair.
    installMatchMedia(true);
    const second = await freshTheme();
    second.initAppearance();
    expect(isDark()).toBe(false);
    expect(stored()).toBe("clair");
  });

  it("stockage indisponible : Clair ou Sombre selon macOS pour la séance, sans erreur", async () => {
    installMatchMedia(true);
    const getItem = vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("indisponible");
    });
    const setItem = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("indisponible");
    });
    const theme = await freshTheme();
    expect(() => theme.initAppearance()).not.toThrow();
    expect(isDark()).toBe(true);
    getItem.mockRestore();
    setItem.mockRestore();
  });
});

describe("AC-067 — Clair / Sombre appliqués tout de suite et conservés", () => {
  it("« Sombre » s'applique immédiatement même si macOS est clair, et est mémorisé", async () => {
    installMatchMedia(false);
    const theme = await freshTheme();
    theme.setAppearance("sombre");
    expect(isDark()).toBe(true);
    expect(root.getAttribute("data-apparence")).toBe("sombre");
    expect(stored()).toBe("sombre");
  });

  it("« Clair » s'applique même si macOS est sombre, et est mémorisé", async () => {
    installMatchMedia(true);
    const theme = await freshTheme();
    theme.initAppearance();
    expect(isDark()).toBe(true);
    theme.setAppearance("clair");
    expect(isDark()).toBe(false);
    expect(stored()).toBe("clair");
  });

  it("au lancement suivant, le choix mémorisé l'emporte sur macOS", async () => {
    installMatchMedia(true);
    window.localStorage.setItem("locamail-apparence", "clair");
    const theme = await freshTheme();
    theme.initAppearance();
    expect(isDark()).toBe(false);
  });
});

describe("AC-071 — Peps : apparence claire, classe `peps`, conservée", () => {
  it("« Peps » pose la classe peps, jamais dark, même si macOS est sombre, et est mémorisé", async () => {
    installMatchMedia(true);
    const theme = await freshTheme();
    theme.initAppearance();
    expect(isDark()).toBe(true);
    theme.setAppearance("peps");
    expect(isPeps()).toBe(true);
    expect(isDark()).toBe(false);
    expect(root.getAttribute("data-apparence")).toBe("peps");
    expect(stored()).toBe("peps");
  });

  it("de Peps à Sombre puis à Clair : une seule classe d'apparence à la fois", async () => {
    installMatchMedia(false);
    const theme = await freshTheme();
    theme.setAppearance("peps");
    theme.setAppearance("sombre");
    expect([isPeps(), isDark()]).toEqual([false, true]);
    theme.setAppearance("clair");
    expect([isPeps(), isDark()]).toEqual([false, false]);
  });

  it("au lancement suivant, Peps est rétabli (macOS sombre ou clair n'y change rien)", async () => {
    installMatchMedia(true);
    window.localStorage.setItem("locamail-apparence", "peps");
    const theme = await freshTheme();
    theme.initAppearance();
    expect(theme.getAppearance()).toBe("peps");
    expect(isPeps()).toBe(true);
    expect(isDark()).toBe(false);
  });

  it("le choix d'apparence liste Peps, Clair, Sombre dans cet ordre, sans Automatique", async () => {
    const theme = await freshTheme();
    expect(theme.APPEARANCES).toEqual(["peps", "clair", "sombre"]);
  });
});

describe("pas de flash de mauvais thème au démarrage (theme-init.js, avant le premier rendu)", () => {
  const script = readFileSync(path.resolve(__dirname, "../../public/theme-init.js"), "utf8");
  const run = () => new Function(script)();

  it("est chargé de façon synchrone dans <head>, avant le bundle", () => {
    const html = readFileSync(path.resolve(__dirname, "../../index.html"), "utf8");
    const head = html.slice(0, html.indexOf("</head>"));
    expect(head).toContain('<script src="/theme-init.js"></script>');
    expect(html.indexOf("theme-init.js")).toBeLessThan(html.indexOf("/src/main.tsx"));
  });

  it("sans choix et macOS sombre : classe dark posée avant tout rendu, et mémorisée (AC-072)", () => {
    installMatchMedia(true);
    run();
    expect(isDark()).toBe(true);
    expect(stored()).toBe("sombre");
  });

  it("sans choix et macOS clair : ni dark ni peps, « clair » mémorisé", () => {
    installMatchMedia(false);
    run();
    expect([isDark(), isPeps()]).toEqual([false, false]);
    expect(stored()).toBe("clair");
  });

  it("« auto » hérité (macOS sombre) : Sombre, valeur remplacée ; aucun écouteur posé", () => {
    const media = installMatchMedia(true);
    window.localStorage.setItem("locamail-apparence", "auto");
    run();
    expect(isDark()).toBe(true);
    expect(stored()).toBe("sombre");
    expect(media.addEventListener).not.toHaveBeenCalled();
  });

  it("valeur inconnue : traitée comme « auto »", () => {
    installMatchMedia(false);
    window.localStorage.setItem("locamail-apparence", "violet");
    run();
    expect(isDark()).toBe(false);
    expect(stored()).toBe("clair");
  });

  it("choix « clair » mémorisé alors que macOS est sombre : pas de classe dark", () => {
    installMatchMedia(true);
    window.localStorage.setItem("locamail-apparence", "clair");
    run();
    expect(isDark()).toBe(false);
  });

  it("choix « sombre » mémorisé alors que macOS est clair : classe dark posée", () => {
    installMatchMedia(false);
    window.localStorage.setItem("locamail-apparence", "sombre");
    run();
    expect(isDark()).toBe(true);
  });

  it("choix « peps » mémorisé alors que macOS est sombre : classe peps, pas de dark", () => {
    installMatchMedia(true);
    window.localStorage.setItem("locamail-apparence", "peps");
    run();
    expect(isPeps()).toBe(true);
    expect(isDark()).toBe(false);
    expect(root.getAttribute("data-apparence")).toBe("peps");
    expect(stored()).toBe("peps");
  });
});

describe("fenêtre native : setTheme suit le choix (app Tauri, pont simulé)", () => {
  async function withTauri() {
    const setTheme = vi.fn().mockResolvedValue(undefined);
    vi.resetModules();
    vi.doMock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ setTheme }) }));
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    const theme = await import("@/lib/theme");
    return { theme, setTheme };
  }

  afterEach(() => {
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    vi.doUnmock("@tauri-apps/api/window");
  });

  it("Peps → light (apparence claire), Clair → light, Sombre → dark ; jamais null (plus d'Automatique)", async () => {
    installMatchMedia(false);
    const { theme, setTheme } = await withTauri();
    theme.setAppearance("peps");
    await vi.waitFor(() => expect(setTheme).toHaveBeenCalledTimes(1));
    theme.setAppearance("clair");
    await vi.waitFor(() => expect(setTheme).toHaveBeenCalledTimes(2));
    theme.setAppearance("sombre");
    await vi.waitFor(() => expect(setTheme).toHaveBeenCalledTimes(3));
    expect(setTheme.mock.calls.map((c) => c[0])).toEqual(["light", "light", "dark"]);
  });

  it("au démarrage avec Peps mémorisé, la fenêtre native reçoit « light » même si macOS est sombre", async () => {
    installMatchMedia(true);
    window.localStorage.setItem("locamail-apparence", "peps");
    const { theme, setTheme } = await withTauri();
    theme.initAppearance();
    await vi.waitFor(() => expect(setTheme).toHaveBeenCalledTimes(1));
    expect(setTheme).toHaveBeenCalledWith("light");
  });

  it("hors de l'app Tauri, aucun appel natif n'est tenté", async () => {
    installMatchMedia(false);
    const setTheme = vi.fn();
    vi.resetModules();
    vi.doMock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ setTheme }) }));
    const theme = await import("@/lib/theme");
    theme.setAppearance("sombre");
    await Promise.resolve();
    expect(setTheme).not.toHaveBeenCalled();
  });
});
