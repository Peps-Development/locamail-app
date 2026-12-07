import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it } from "vitest";

import { isDeploymentPlaceholder, SITE_CONFIG } from "@/config";
import Download from "@/pages/Download";

function renderDownload() {
  return render(
    <MemoryRouter>
      <Download />
    </MemoryRouter>,
  );
}

describe("Page de téléchargement (REQ-038, REQ-039 — Turnstile invisible cookieless)", () => {
  it("propose un bouton de téléchargement gardé, jamais un lien direct vers l'artefact", () => {
    renderDownload();
    const bouton = screen.getByRole("button", { name: new RegExp(`Télécharger ${SITE_CONFIG.productName}`) });
    expect(bouton).toBeVisible();
    // REQ-039 : l'emplacement de l'artefact ne doit apparaître dans aucun
    // attribut `href` du DOM rendu (il n'existe plus dans SITE_CONFIG — voir
    // src/config.ts — donc rien à y pointer côté client).
    expect(document.querySelector('a[download]')).toBeNull();
  });

  it("ne charge jamais le script Turnstile au simple rendu de la page (seulement à la demande, au clic)", () => {
    renderDownload();
    expect(document.getElementById("cf-turnstile-script")).toBeNull();
    expect(document.querySelector('script[src*="challenges.cloudflare.com"]')).toBeNull();
  });

  it("explique la vérification anti-robot et lie la politique de confidentialité", () => {
    renderDownload();
    expect(screen.getByText(/vérification anti-robot invisible/i)).toBeVisible();
    const lien = screen.getByRole("link", { name: /politique de confidentialité/i });
    expect(lien).toHaveAttribute("href", "/confidentialite");
  });

  it("lie le dépôt public dédié (D-030, AC-084) — jamais de lien mort", () => {
    renderDownload();
    expect(isDeploymentPlaceholder(SITE_CONFIG.sourceRepoUrl)).toBe(false);
    const lien = screen.getByRole("link", { name: "Consultez le dépôt" });
    expect(lien).toHaveAttribute("href", "https://github.com/Peps-Development/locamail-app");
  });

  it("ne demande ni compte ni paiement", () => {
    renderDownload();
    expect(screen.getByText("Sans compte")).toBeVisible();
    expect(screen.getByText("Sans paiement")).toBeVisible();
  });
});
