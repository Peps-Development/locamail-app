import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it, vi } from "vitest";

import { isDeploymentPlaceholder, SITE_CONFIG } from "@/config";
import Home from "@/pages/Home";

function renderHome() {
  return render(
    <MemoryRouter>
      <Home />
    </MemoryRouter>,
  );
}

describe("Page d'accueil (AC-V2-062)", () => {
  it("propose un lien de téléchargement direct, sans compte ni paiement", () => {
    renderHome();
    const liens = screen.getAllByRole("link", { name: /Télécharger/i });
    expect(liens.length).toBeGreaterThan(0);
    for (const lien of liens) {
      expect(lien).toHaveAttribute("href", "/telechargement");
    }
    expect(screen.getByText(/Sans compte\. Sans paiement\./i)).toBeVisible();
  });

  it("lie le dépôt public dédié (D-030, AC-084) — jamais de lien mort", () => {
    renderHome();
    expect(isDeploymentPlaceholder(SITE_CONFIG.sourceRepoUrl)).toBe(false);
    const lien = screen.getByRole("link", { name: "Voir le code source" });
    expect(lien).toHaveAttribute("href", "https://github.com/Peps-Development/locamail-app");
  });

  it("donne un contact écrit", () => {
    renderHome();
    expect(screen.getByRole("link", { name: SITE_CONFIG.contactEmail })).toHaveAttribute(
      "href",
      `mailto:${SITE_CONFIG.contactEmail}`,
    );
  });

  it("ne charge ni ne contacte l'épreuve de calcul sur l'accueil (REQ-039 — seulement sur /telechargement, au clic)", () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch");
    renderHome();
    expect(document.querySelector("altcha-widget")).toBeNull();
    expect(fetchSpy).not.toHaveBeenCalled();
    fetchSpy.mockRestore();
  });
});
