import { readFileSync } from "node:fs";
import path from "node:path";

import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it } from "vitest";

import Privacy from "@/pages/Privacy";

const PRIVACY_MD = readFileSync(path.resolve(__dirname, "../../../PRIVACY.md"), "utf8");

function renderPrivacy() {
  return render(
    <MemoryRouter>
      <Privacy />
    </MemoryRouter>,
  );
}

describe("Politique de confidentialité publiée (REQ-045, AC-V2-079/080 — LOT-V2-16)", () => {
  it("affiche chaque section de PRIVACY.md (source unique, aucune divergence)", () => {
    renderPrivacy();
    const titres = [...PRIVACY_MD.matchAll(/^## (.+)$/gm)].map((m) => m[1]);
    expect(titres.length).toBeGreaterThanOrEqual(10);
    for (const titre of titres) {
      expect(screen.getByRole("heading", { level: 2, name: titre })).toBeVisible();
    }
    expect(screen.getByRole("heading", { level: 1, name: "Politique de confidentialité de LocaMail" })).toBeVisible();
  });

  it("énonce le modèle sur le poste et le rôle de l'éditeur (pas sous-traitant du contenu des mails)", () => {
    renderPrivacy();
    expect(screen.getByText(/Le contenu de vos mails ne quitte jamais votre poste/)).toBeVisible();
    expect(screen.getByText(/Il n'est/).closest("p")).toHaveTextContent(/pas sous-traitant du contenu de vos mails/);
    expect(screen.getAllByText("Aleksander Brogowski").length).toBeGreaterThan(0);
  });

  it("porte l'engagement Limited Use de Google, avec le lien vers la politique Google", () => {
    renderPrivacy();
    expect(screen.getByText(/including the Limited Use requirements/)).toBeVisible();
    expect(screen.getByRole("link", { name: "Google API Services User Data Policy" })).toHaveAttribute(
      "href",
      "https://developers.google.com/terms/api-services-user-data-policy",
    );
  });

  it("donne le contact et la voie de réclamation CNIL", () => {
    renderPrivacy();
    expect(screen.getAllByText("aleksander@peps-development.com").length).toBeGreaterThan(0);
    expect(screen.getByRole("link", { name: "www.cnil.fr" })).toHaveAttribute("href", "https://www.cnil.fr");
  });

  it("ouvre les liens externes dans un nouvel onglet sans transmettre de referrer", () => {
    renderPrivacy();
    for (const lien of screen.getAllByRole("link").filter((a) => a.getAttribute("href")?.startsWith("https://"))) {
      expect(lien).toHaveAttribute("rel", "noopener noreferrer");
      expect(lien).toHaveAttribute("target", "_blank");
    }
  });

  it("propose un lien de retour à l'accueil", () => {
    renderPrivacy();
    expect(screen.getByRole("link", { name: /Retour à l'accueil/i })).toHaveAttribute("href", "/");
  });
});

describe("Vérification anti-robot Turnstile (REQ-039, AC-V2-066)", () => {
  it("nomme Cloudflare Turnstile, sa finalité anti-abus et sa base légale (intérêt légitime)", () => {
    renderPrivacy();
    expect(screen.getByText(/Vérification anti-robot \(Cloudflare Turnstile\)/)).toBeVisible();
    expect(screen.getByText(/téléchargements automatisés abusifs/)).toBeVisible();
    expect(screen.getByText("intérêt légitime")).toBeVisible();
  });

  it("lie le DPA Cloudflare", () => {
    renderPrivacy();
    expect(
      screen.getByRole("link", { name: "Accord de traitement des données Cloudflare (DPA)" }),
    ).toHaveAttribute("href", "https://www.cloudflare.com/cloudflare-customer-dpa/");
  });

  it("précise le mode sans cookie (pas de cf_clearance)", () => {
    renderPrivacy();
    expect(screen.getByText("sans cookie")).toBeVisible();
    expect(screen.getByText("cf_clearance")).toBeVisible();
  });
});

describe("Comptage d'installation (REQ-040)", () => {
  it("décrit le message exact, l'opt-in désactivé par défaut et la base légale (consentement)", () => {
    renderPrivacy();
    expect(screen.getByText('{"v":1}')).toBeVisible();
    expect(screen.getByText("désactivé par défaut")).toBeVisible();
    // LOT-V2-24 : les statistiques d'usage locales n'existent plus.
    expect(screen.queryByText(/Statistiques d'usage/)).toBeNull();
    expect(screen.getByText("consentement")).toBeVisible();
  });
});

describe("Hébergeur OVH, Cloudflare réduit à Turnstile (D-030, AC-084)", () => {
  it("nomme OVH comme hébergeur du site, des téléchargements et du compteur, en France", () => {
    renderPrivacy();
    expect(screen.getByText(/Le site est hébergé par/)).toHaveTextContent(/OVH SAS.*données traitées en France/);
    expect(screen.getByText(/Le programme qui le reçoit/)).toHaveTextContent(/fichier privé sur l'hébergement OVH/);
    const ovh = screen.getByRole("cell", { name: /^OVH SAS \(Roubaix, France\)$/ }).closest("tr");
    expect(ovh).not.toBeNull();
    expect(ovh as HTMLElement).toHaveTextContent(/hébergement du site, service du téléchargement, compteur d'installation/);
  });

  it("limite Cloudflare à la vérification Turnstile (ni hébergement, ni compteur)", () => {
    renderPrivacy();
    const cloudflare = screen.getByRole("cell", { name: /^Cloudflare, Inc\.$/ }).closest("tr");
    expect(cloudflare).not.toBeNull();
    expect(cloudflare as HTMLElement).toHaveTextContent(/vérification Turnstile uniquement/);
    expect(cloudflare as HTMLElement).not.toHaveTextContent(/hébergement|compteur/);
    expect(screen.queryByText(/Cloudflare Pages|Workers Analytics Engine/)).toBeNull();
  });

  it("ne dit plus que l'éditeur n'active aucune journalisation : OVH tient les journaux d'accès", () => {
    renderPrivacy();
    expect(screen.getByRole("cell", { name: "Journaux techniques d'accès du site" })).toBeVisible();
  });
});
