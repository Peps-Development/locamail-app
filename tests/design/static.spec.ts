/**
 * Visual TDD, couche statique (LOT-26, qa) : les règles de design que ni
 * `check-design-basics.sh` (OKLCH, police principale, un seul accent) ni les
 * tests de jetons ne regardent. Chaque assertion vient d'une règle écrite
 * (`DESIGN.md` « Anti-patterns du projet », `.claude/rules/design-system.md`
 * Rule 3), pas de ce que le code affiche aujourd'hui.
 *
 * Les anti-patterns de Rule 3 propres à une page d'accueil (héros centré,
 * bento, rangée de trois gros chiffres, carte de statistique, icône décorative
 * de héros) n'ont pas de cible dans une app de bureau sans page d'accueil : la
 * garde « aucun dégradé » ferme leur variante visible (héros sur dégradé).
 */
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const root = path.resolve(__dirname, "../..");

/** Sources de l'app livrées à l'écran (tests exclus), chemin relatif → contenu. */
function appSources(): Map<string, string> {
  const files = new Map<string, string>();
  const walk = (dir: string) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        if (entry.name !== "test") walk(full);
      } else if (/\.(tsx?|css)$/.test(entry.name) && !/\.test\.tsx?$/.test(entry.name)) {
        files.set(path.relative(root, full), readFileSync(full, "utf8"));
      }
    }
  };
  walk(path.join(root, "src"));
  files.set("index.html", readFileSync(path.join(root, "index.html"), "utf8"));
  return files;
}

const sources = appSources();
const tauriConf = readFileSync(path.join(root, "src-tauri/tauri.conf.json"), "utf8");

/** Fichiers (hors `allowed`) dont le contenu correspond au motif. */
function offenders(pattern: RegExp, allowed: readonly string[] = []): string[] {
  return [...sources]
    .filter(([file, text]) => !allowed.includes(file) && pattern.test(text))
    .map(([file]) => file);
}

describe("la couche statique lit bien les sources de l'app", () => {
  it("scanne les écrans, les composants, le CSS et index.html (pas un balayage vide)", () => {
    expect(sources.size).toBeGreaterThan(50);
    expect(sources.has("src/index.css")).toBe(true);
    expect(sources.has("src/screens/Dashboard.tsx")).toBe(true);
  });
});

describe("Rule 3 — anti-patterns globaux", () => {
  it("5 (et 1) : aucun dégradé ; seul le papier ligné trace des lignes avec repeating-linear-gradient", () => {
    expect(offenders(/\b(?:bg-gradient-|from-|via-|radial-gradient|conic-gradient)/)).toEqual([]);
    expect(offenders(/(?<!repeating-)linear-gradient/)).toEqual([]);
    expect(offenders(/repeating-linear-gradient/)).toEqual(["src/index.css"]);
  });

  it("6 : pas de verre dépoli (backdrop-blur, backdrop-filter, vibrancy) ni sur le CSS ni sur la fenêtre", () => {
    expect(offenders(/backdrop-(?:blur|filter)|vibrancy/i)).toEqual([]);
    expect(tauriConf).not.toMatch(/windowEffects|"transparent"\s*:\s*true/);
  });

  it("7 : pas de bulle de discussion ancrée dans un coin", () => {
    expect(offenders(/\bfixed\b[^"'`]*\b(?:bottom|right)-\d/)).toEqual([]);
  });

  it("8 : pas de bandeau de cookies (l'app n'en dépose aucun)", () => {
    expect(offenders(/cookie/i)).toEqual([]);
  });

  it("3 : aucun emoji comme puce ou marqueur (seul le triangle d'avertissement de « Pas sûr » est permis)", () => {
    // Pictogrammes emoji : plans supplémentaires, étincelles, éclair, fusée, coche verte, croix rouge.
    const emoji = /[\u{1F300}-\u{1FAFF}✨⚡✅❌⭐]/u;
    expect(offenders(emoji)).toEqual([]);
  });

  it("2 et 9 : aucune grille de 3 ou 4 cartes identiques ni rangée de gros chiffres", () => {
    expect(offenders(/\bgrid-cols-[34]\b|\blg:grid-cols-[34]\b/)).toEqual([]);
    expect(offenders(/\btext-(?:5|6|7|8|9)xl\b/)).toEqual([]);
  });
});

describe("DESIGN.md — anti-patterns du projet", () => {
  it("pas de police mono ni de pile système en police principale", () => {
    expect(offenders(/\bfont-mono\b|ui-monospace|monospace|SFMono|Menlo/)).toEqual([]);
    expect(offenders(/system-ui|-apple-system|BlinkMacSystemFont|San Francisco/)).toEqual([]);
  });

  it("aucune police bannie codée en dur dans le CSS ou un composant", () => {
    const banned =
      /font-family\s*:[^;}]*\b(?:Inter|Geist|Poppins|Montserrat|Roboto|DM Sans|Open Sans)\b/i;
    expect(offenders(banned)).toEqual([]);
  });

  it("pas d'ombre dure décalée, de bordure d'encre de 2 px ni d'élément incliné", () => {
    expect(offenders(/shadow-\[\d+px_\d+px_0(?:px)?_/)).toEqual([]);
    expect(offenders(/\bborder-2\b|\bborder-\[2px\]/)).toEqual([]);
    expect(offenders(/\b-?(?:rotate|skew)-/)).toEqual([]);
  });

  it("papier ligné (.letter-paper) : réservé au brouillon", () => {
    expect(
      offenders(/letter-paper/, ["src/index.css", "src/screens/draft/DraftPanel.tsx"]),
    ).toEqual([]);
  });

  it("italique WONK 1 : seulement dans le mot-symbole « LocaMail »", () => {
    const wonkOne = /['"]WONK['"][_\s]*1\b/;
    const found = offenders(wonkOne, ["src/components/AppShell.tsx", "src/components/Logo.tsx"]);
    expect(found).toEqual([]);
    const logo =
      sources.get("src/components/AppShell.tsx")! + (sources.get("src/components/Logo.tsx") ?? "");
    expect(logo).toMatch(wonkOne);
  });

  it("la barre de titre est en surimpression et non translucide ; pas de grain de papier", () => {
    expect(tauriConf).toMatch(/"titleBarStyle"\s*:\s*"Overlay"/);
    expect(offenders(/feTurbulence|noise\.(?:png|svg)|grain/i)).toEqual([]);
  });

  it("pas de pourcentage de confiance affiché : aucun composant ne lit `classification.confidence`", () => {
    const readers = offenders(/\.confidence\b|\bconfidence\s*[}:]/, [
      "src/bindings.ts",
      "src/ipc.ts",
    ]);
    expect(readers).toEqual([]);
  });
});
