/**
 * Fumée de routage + garde-fou transverse REQ-042 : quelle que soit la route,
 * aucun champ de saisie ne doit apparaître sur le site (le site ne collecte
 * aucune adresse email — newsletter retirée du projet le 2026-10-23).
 */
import { render, screen, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { describe, expect, it } from "vitest";

import { SiteFooter } from "@/components/SiteFooter";
import { SiteHeader } from "@/components/SiteHeader";
import { SITE_CONFIG } from "@/config";
import Download from "@/pages/Download";
import Home from "@/pages/Home";
import LegalNotice from "@/pages/LegalNotice";
import NotFound from "@/pages/NotFound";
import Privacy from "@/pages/Privacy";

function renderRoute(path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <SiteHeader />
      <main>
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/telechargement" element={<Download />} />
          <Route path="/confidentialite" element={<Privacy />} />
          <Route path="/mentions-legales" element={<LegalNotice />} />
          <Route path="*" element={<NotFound />} />
        </Routes>
      </main>
      <SiteFooter />
    </MemoryRouter>,
  );
}

describe("Routage du site", () => {
  it("affiche la vitrine sur /", () => {
    renderRoute("/");
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(/Gmail/i);
  });

  it("affiche la page de téléchargement sur /telechargement", () => {
    renderRoute("/telechargement");
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(
      "Téléchargement direct",
    );
  });

  it("affiche la page confidentialité sur /confidentialite", () => {
    renderRoute("/confidentialite");
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Politique de confidentialité de LocaMail");
  });

  it("affiche une page 404 sur une route inconnue", () => {
    renderRoute("/une-route-qui-n-existe-pas");
    expect(screen.getByText(/404/)).toBeVisible();
  });

  it("affiche les mentions légales (éditeur et hébergeur) sur /mentions-legales", () => {
    renderRoute("/mentions-legales");
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Mentions légales");
    expect(screen.getByRole("heading", { level: 2, name: "Hébergement" })).toBeVisible();
    expect(screen.getAllByText(SITE_CONFIG.publisherName).length).toBeGreaterThan(0);
  });

  it("les mentions légales nomment OVH comme hébergeur du site et GitHub pour le seul fichier, sans Cloudflare (D-032, AC-085)", () => {
    renderRoute("/mentions-legales");
    const bloc = screen.getByRole("heading", { level: 2, name: "Hébergement" }).closest("section");
    expect(bloc).not.toBeNull();
    const hebergement = within(bloc as HTMLElement);
    expect(hebergement.getByText(/OVH SAS, 2 rue Kellermann, 59100 Roubaix, France/)).toBeVisible();
    expect(hebergement.getByRole("link", { name: "www.ovhcloud.com" })).toHaveAttribute("href", "https://www.ovhcloud.com");
    expect(hebergement.getByText(/publié sur GitHub \(GitHub, Inc\./)).toBeVisible();
    expect(hebergement.queryByText(/Cloudflare|Turnstile/)).toBeNull();
  });

  it("le pied de page porte le contact peps-development.com et le lien « Code source » du dépôt dédié (D-030, AC-084)", () => {
    renderRoute("/");
    const pied = within(screen.getByRole("contentinfo"));
    expect(pied.getByRole("link", { name: "aleksander@peps-development.com" })).toHaveAttribute(
      "href",
      "mailto:aleksander@peps-development.com",
    );
    expect(pied.getByRole("link", { name: "Code source" })).toHaveAttribute(
      "href",
      "https://github.com/Peps-Development/locamail-app",
    );
    expect(pied.queryByText(/locamail\.fr$/)).toBeNull();
  });

  it("le pied de page lie les mentions légales", () => {
    renderRoute("/");
    expect(screen.getByRole("link", { name: "Mentions légales" })).toHaveAttribute("href", "/mentions-legales");
  });

  it("le pied de page lie la page /confidentialite", () => {
    renderRoute("/");
    const liens = screen.getAllByRole("link", { name: "Confidentialité" });
    expect(liens.length).toBeGreaterThan(0);
    for (const lien of liens) {
      expect(lien).toHaveAttribute("href", "/confidentialite");
    }
  });
});

describe("Séparation stricte des données (REQ-042) — garde-fou transverse", () => {
  it.each(["/", "/telechargement", "/confidentialite", "/mentions-legales"])(
    "ne contient aucun champ de saisie (aucun <input>, aucun <textarea>) sur %s",
    (path) => {
      const { container } = renderRoute(path);
      expect(within(container).queryAllByRole("textbox")).toHaveLength(0);
      expect(container.querySelectorAll("input, textarea")).toHaveLength(0);
    },
  );
});
