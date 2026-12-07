/**
 * L'URL de la Release GitHub n'existe qu'à un endroit côté serveur
 * (`site/php/altcha.php`) ; le client n'accepte que le préfixe dérivé de
 * `SITE_CONFIG.sourceRepoUrl`. Ce test lit le PHP pour que les deux ne
 * divergent jamais (LOT-34, AC-085).
 */
import { readFileSync } from "node:fs";
import path from "node:path";

import { describe, expect, it } from "vitest";

import { DOWNLOAD_URL_PREFIX, isAllowedDownloadUrl } from "@/download/altchaConfig";
import { SITE_CONFIG } from "@/config";

const ALTCHA_PHP = readFileSync(path.resolve(__dirname, "../../php/altcha.php"), "utf8");

describe("URL de téléchargement : client et serveur d'accord", () => {
  it("l'URL servie par altcha.php est acceptée par le client et pointe vers le dépôt public de SITE_CONFIG", () => {
    const match = /const LM_DOWNLOAD_URL = '([^']+)';/.exec(ALTCHA_PHP);
    expect(match).not.toBeNull();
    const url = (match as RegExpExecArray)[1] ?? "";
    expect(isAllowedDownloadUrl(url)).toBe(true);
    expect(url).toBe(`${SITE_CONFIG.sourceRepoUrl}/releases/latest/download/LocaMail.dmg`);
  });

  it("le préfixe accepté est la dernière Release du dépôt public, en https", () => {
    expect(DOWNLOAD_URL_PREFIX).toBe("https://github.com/Peps-Development/locamail-app/releases/latest/download/");
  });

  it("refuse tout ce qui n'est pas une chaîne bien formée du préfixe", () => {
    expect(isAllowedDownloadUrl(undefined)).toBe(false);
    expect(isAllowedDownloadUrl(null)).toBe(false);
    expect(isAllowedDownloadUrl("")).toBe(false);
    expect(isAllowedDownloadUrl(`${DOWNLOAD_URL_PREFIX}LocaMail.dmg#x`)).toBe(false);
    expect(isAllowedDownloadUrl(`${DOWNLOAD_URL_PREFIX}LocaMail.dmg?a=b`)).toBe(false);
  });
});
