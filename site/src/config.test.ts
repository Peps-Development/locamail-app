import { describe, expect, it } from "vitest";
import { isDeploymentPlaceholder, SITE_CONFIG } from "@/config";

describe("SITE_CONFIG — module unique pour les URL externes PUBLIQUES (REQ-038/042)", () => {
  it("le lien « Code source » vise le dépôt public dédié (D-030, AC-084), pas un placeholder", () => {
    expect(SITE_CONFIG.sourceRepoUrl).toBe("https://github.com/Peps-Development/locamail-app");
    expect(isDeploymentPlaceholder(SITE_CONFIG.sourceRepoUrl)).toBe(false);
  });

  it("le contact est aleksander@peps-development.com, plus l'ancienne boîte locamail.fr (D-030, AC-084)", () => {
    expect(SITE_CONFIG.contactEmail).toBe("aleksander@peps-development.com");
  });

  it("isDeploymentPlaceholder détecte le domaine .invalid et ne détecte pas une vraie URL", () => {
    expect(isDeploymentPlaceholder("https://depot-git.invalid/a-renseigner-au-deploiement")).toBe(true);
    expect(isDeploymentPlaceholder("https://github.com/exemple/locamail")).toBe(false);
  });

  it("n'expose plus d'URL d'artefact de téléchargement (LOT-V2-13, REQ-039) — son emplacement réel ne doit jamais atteindre le bundle client", () => {
    expect(SITE_CONFIG).not.toHaveProperty("downloadArtifactUrl");
  });
});
