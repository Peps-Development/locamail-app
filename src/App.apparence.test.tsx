/**
 * LOT-28 QA — AC-072 et AC-071 sur l'app montée (`App`, pas le module de thème
 * seul) : ce que l'utilisateur voit dans Réglages au démarrage, selon le choix
 * mémorisé et l'apparence de macOS à cet instant (D-018).
 *
 * Non prouvé ici : la fenêtre Tauri native (WKWebView, `setTheme` natif).
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const NOT_IMPLEMENTED = { kind: "not_implemented", message: "Pas encore implémenté." };
vi.mock("@tauri-apps/api/core", () => ({
  invoke: () => Promise.reject(NOT_IMPLEMENTED),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

const root = document.documentElement;
const KEY = "locamail-apparence";

/** `matchMedia` pilotable : seul `prefers-color-scheme: dark` varie ; compte les écouteurs posés. */
function installMatchMedia(systemDark: boolean) {
  let dark = systemDark;
  const addEventListener = vi.fn();
  window.matchMedia = vi.fn().mockImplementation((query: string) => ({
    get matches() {
      return query.includes("prefers-color-scheme: dark") ? dark : false;
    },
    media: query,
    addEventListener,
    removeEventListener: vi.fn(),
  })) as unknown as typeof window.matchMedia;
  return {
    addEventListener,
    setSystemDark(value: boolean) {
      dark = value;
    },
  };
}

/** Monte l'app neuve (module de thème réinitialisé) et ouvre Réglages. */
async function openSettings() {
  vi.resetModules();
  const { default: App } = await import("./App");
  render(<App />);
  await screen.findByRole("heading", { level: 1, name: "Installation" });
  const nav = screen.getByRole("navigation", { name: "Navigation principale" });
  fireEvent.click(within(nav).getByRole("button", { name: "Réglages" }));
  await screen.findByRole("radiogroup", { name: "Apparence" });
}

const checkedRadio = () =>
  screen
    .getAllByRole("radio")
    .filter((r) => r.getAttribute("aria-checked") === "true")
    .map((r) => r.textContent);

beforeEach(() => {
  window.localStorage.clear();
  root.className = "";
  root.removeAttribute("data-apparence");
});

describe("App montée — AC-072 : démarrage sans choix valide", () => {
  it("sans choix mémorisé et macOS sombre : Réglages coche « Sombre », classe dark, choix mémorisé", async () => {
    installMatchMedia(true);
    await openSettings();
    expect(checkedRadio()).toEqual(["Sombre"]);
    expect(root).toHaveClass("dark");
    expect(window.localStorage.getItem(KEY)).toBe("sombre");
  });

  it("sans choix mémorisé et macOS clair : Réglages coche « Clair », ni dark ni peps", async () => {
    installMatchMedia(false);
    await openSettings();
    expect(checkedRadio()).toEqual(["Clair"]);
    expect(root).not.toHaveClass("dark");
    expect(root).not.toHaveClass("peps");
    expect(window.localStorage.getItem(KEY)).toBe("clair");
  });

  it("« Automatique » hérité (macOS sombre) : Sombre coché, aucune option Automatique, valeur remplacée", async () => {
    installMatchMedia(true);
    window.localStorage.setItem(KEY, "auto");
    await openSettings();
    expect(checkedRadio()).toEqual(["Sombre"]);
    expect(screen.queryByRole("radio", { name: "Automatique" })).toBeNull();
    expect(window.localStorage.getItem(KEY)).toBe("sombre");
  });

  it("ne suit plus macOS : aucun écouteur posé, et macOS qui change n'a aucun effet", async () => {
    const media = installMatchMedia(false);
    await openSettings();
    media.setSystemDark(true);
    expect(media.addEventListener).not.toHaveBeenCalled();
    expect(checkedRadio()).toEqual(["Clair"]);
    expect(root).not.toHaveClass("dark");
  });
});

describe("App montée — AC-071 : Peps conservé au lancement suivant", () => {
  it("choisi dans Réglages puis relancé (macOS sombre) : Peps coché, classe peps, pas de dark", async () => {
    installMatchMedia(false);
    await openSettings();
    fireEvent.click(screen.getByRole("radio", { name: "Peps" }));
    expect(root).toHaveClass("peps");
    expect(window.localStorage.getItem(KEY)).toBe("peps");

    // Deuxième lancement : le DOM repart de zéro, macOS est devenu sombre.
    document.body.innerHTML = "";
    root.className = "";
    installMatchMedia(true);
    await openSettings();
    await waitFor(() => expect(checkedRadio()).toEqual(["Peps"]));
    expect(root).toHaveClass("peps");
    expect(root).not.toHaveClass("dark");
  });
});
