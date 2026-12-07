/**
 * LOT-29 (AC-074, D-019) — identité Peps « à la manière du site », sur l'app
 * montée : ce que le DOM porte pour que la feuille de style Peps puisse dessiner
 * la barre latérale prune, les cartes blanches, les pilules à contour, l'encart
 * IA et le brouillon vert, sans qu'une seule classe n'ait changé de structure.
 *
 * Non prouvé ici : le rendu des pixels (jsdom ne charge pas `index.css`) ; il
 * est prouvé par les captures Chromium de `outputs/lot/evidence/LOT-29/`.
 */
import { fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const NOT_IMPLEMENTED = { kind: "not_implemented", message: "Pas encore implémenté." };
vi.mock("@tauri-apps/api/core", () => ({
  invoke: () => Promise.reject(NOT_IMPLEMENTED),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

const root = document.documentElement;

beforeEach(() => {
  window.localStorage.clear();
  root.className = "";
  root.removeAttribute("data-apparence");
  window.matchMedia = vi.fn().mockImplementation((query: string) => ({
    matches: false,
    media: query,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  })) as unknown as typeof window.matchMedia;
});

async function mountApp() {
  vi.resetModules();
  const { default: App } = await import("./App");
  render(<App />);
  await screen.findByRole("heading", { level: 1, name: "Installation" });
  return screen.getByRole("navigation", { name: "Navigation principale" });
}

const actions = () => Array.from(document.querySelectorAll(".bg-action"));

describe("AC-074 — un seul élément orange (bg-action) par écran, sur chaque écran de la navigation", () => {
  for (const name of ["Installation", "Connexion Gmail", "Tableau de bord", "Réglages"]) {
    it(`« ${name} » : au plus un bouton d'action, aucune classe d'abricot ni d'orange en surface`, async () => {
      const nav = await mountApp();
      fireEvent.click(within(nav).getByRole("button", { name }));
      await screen.findByRole("heading", { level: 1, name });
      expect(actions().length).toBeLessThanOrEqual(1);
      // Aucune surface orange ni abricot : seul `bg-action` est orange, et le
      // bouton destructif passe par `bg-danger` (prune en Peps), jamais `bg-destructive`.
      const html = document.body.innerHTML;
      expect(html).not.toMatch(/\bbg-(?:destructive|abricot|apricot|orange)\b/);
      expect(html).not.toMatch(/\bbg-primary-soft\b/);
    });
  }
});

describe("AC-074 — le DOM porte les rôles dont Peps dessine l'identité", () => {
  it("barre latérale et barre de titre : jetons --sidebar*, entrée active en pilule calcaire", async () => {
    const nav = await mountApp();
    const aside = nav.closest("aside")!;
    expect(aside).toHaveClass("bg-sidebar", "text-sidebar-foreground", "border-sidebar-border");
    const active = within(nav).getByRole("button", { name: "Installation" });
    expect(active).toHaveAttribute("aria-current", "page");
    expect(active).toHaveClass("rounded-[var(--radius-nav)]", "bg-sidebar-active");
    expect(within(nav).getByRole("button", { name: "Réglages" })).not.toHaveClass(
      "bg-sidebar-active",
    );
  });

  it("boutons : rayon, contour et épaisseur viennent des jetons de rôle (pilule à contour en Peps)", async () => {
    const nav = await mountApp();
    fireEvent.click(within(nav).getByRole("button", { name: "Réglages" }));
    await screen.findByRole("heading", { level: 1, name: "Réglages" });
    const outline = screen.getAllByRole("button").find((b) => b.className.includes("border-line"));
    expect(outline).toBeDefined();
    expect(outline!.className).toContain("rounded-[var(--radius-button)]");
    expect(outline!.className).toContain("border-[length:var(--control-border-width)]");
  });

  it("cartes : rayon de carte et contour par jetons, ombre portée par le jeton --shadow-card (nulle en Peps)", async () => {
    const nav = await mountApp();
    fireEvent.click(within(nav).getByRole("button", { name: "Réglages" }));
    await screen.findByRole("heading", { level: 1, name: "Réglages" });
    const card = document.querySelector('[class*="var(--radius-card)"]');
    expect(card).not.toBeNull();
    expect(card!.className).toContain("border-card-edge");
    expect(card!.className).toContain("shadow-card");
  });
});
