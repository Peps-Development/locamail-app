/**
 * LOT-26 — render-truth des jetons visuels (AC-065, AC-068) ; LOT-28 : le
 * même contrôle pour l'apparence Peps (AC-071, AC-073).
 *
 * Les jetons sont lus tels que livrés dans `src/index.css` (`:root`, `.dark`
 * et `.peps`), convertis OKLCH → sRGB et mesurés au contraste WCAG : aucune
 * valeur recopiée ici, une dérive du CSS fait échouer le test.
 */
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const root = path.resolve(__dirname, "../..");
const css = readFileSync(path.join(root, "src/index.css"), "utf8");
const tailwindConfig = readFileSync(path.join(root, "tailwind.config.ts"), "utf8");

/** Contenu du bloc `selector { … }` (accolades équilibrées, un seul niveau). */
function block(selector: string): string {
  const start = css.indexOf(`${selector} {`);
  if (start < 0) throw new Error(`bloc ${selector} introuvable dans index.css`);
  const end = css.indexOf("\n  }", start);
  return css.slice(start, end);
}

type Rgb = readonly [number, number, number];

function parseTokens(source: string): Map<string, Rgb> {
  const tokens = new Map<string, Rgb>();
  const re = /--([a-z-]+):\s*oklch\(\s*([\d.]+)\s+([\d.]+)\s+([\d.]+)\s*\)\s*;/g;
  for (const m of source.matchAll(re)) {
    tokens.set(m[1]!, oklchToSrgb(Number(m[2]), Number(m[3]), Number(m[4])));
  }
  return tokens;
}

/** OKLCH → sRGB linéaire borné (Björn Ottosson). */
function oklchToSrgb(l: number, c: number, hDeg: number): Rgb {
  const h = (hDeg * Math.PI) / 180;
  const a = c * Math.cos(h);
  const b = c * Math.sin(h);
  const l_ = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m_ = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s_ = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const lin = [
    4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
    -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
    -0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_,
  ];
  const clamp = (v: number) => Math.min(1, Math.max(0, v));
  return [clamp(lin[0]!), clamp(lin[1]!), clamp(lin[2]!)];
}

function luminance([r, g, b]: Rgb): number {
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi! + 0.05) / (lo! + 0.05);
}

const toGamma = (v: number) => (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055);
const toLinear = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);

/** Couleur `fg` à l'opacité `alpha` posée sur `bg` (composition en sRGB, comme le navigateur). */
function over(fg: Rgb, bg: Rgb, alpha: number): Rgb {
  const mix = (i: 0 | 1 | 2) => toLinear(alpha * toGamma(fg[i]) + (1 - alpha) * toGamma(bg[i]));
  return [mix(0), mix(1), mix(2)];
}

const light = parseTokens(block(":root"));
const dark = new Map([...light, ...parseTokens(block(".dark"))]);
const peps = new Map([...light, ...parseTokens(block(".peps"))]);

/**
 * Jetons de rôle du LOT-29 (D-019) : bloc `:root, .dark` qui suit celui de
 * l'action. En Clair et Sombre ce sont des alias (`var(--x)`) résolus ici contre
 * le jeu du thème ; Peps les redéfinit en OKLCH.
 */
const rolesStart = css.indexOf(":root,\n  .dark {", css.indexOf("LOT-29 (D-019) : jetons de rôle"));
const rolesBlock = css.slice(rolesStart, css.indexOf("\n  }", rolesStart));

/** Déclarations `--nom: valeur;` d'un bloc, commentaires retirés. */
function parseDecls(source: string): Map<string, string> {
  const decls = new Map<string, string>();
  const bare = source.replace(/\/\*[\s\S]*?\*\//g, "");
  for (const m of bare.matchAll(/--([a-z-]+):\s*([^;]+);/g)) decls.set(m[1]!, m[2]!.trim());
  return decls;
}
const ROLE_DECLS = parseDecls(rolesBlock);

function withRoles(tokens: Map<string, Rgb>): Map<string, Rgb> {
  const out = new Map(tokens);
  for (const [name, value] of ROLE_DECLS) {
    const alias = /^var\(--([a-z-]+)\)$/.exec(value);
    if (!out.has(name) && alias && out.has(alias[1]!)) out.set(name, out.get(alias[1]!)!);
  }
  return out;
}

/** `--action` (LOT-28) : = `--primary` en Clair et Sombre (alias CSS), orange en Peps. */
function withAction(tokens: Map<string, Rgb>, ownAction: boolean): Map<string, Rgb> {
  const out = new Map(tokens);
  if (!ownAction) {
    out.set("action", tokens.get("primary")!);
    out.set("action-foreground", tokens.get("primary-foreground")!);
    out.set("action-hover", tokens.get("primary-hover")!);
  }
  return out;
}

/** [premier plan, fond, seuil] : 4,5 pour le texte, 3 pour contours et pictogrammes. */
const TEXT_PAIRS: ReadonlyArray<readonly [string, string]> = [
  ["foreground", "background"],
  ["foreground", "card"],
  ["foreground", "secondary"],
  ["foreground", "primary-soft"],
  ["card-foreground", "card"],
  ["popover-foreground", "popover"],
  ["secondary-foreground", "secondary"],
  ["muted-foreground", "background"],
  ["muted-foreground", "card"],
  ["muted-foreground", "secondary"],
  // Sujet et résumé de la ligne sélectionnée (MailList.tsx : bg-primary-soft).
  ["muted-foreground", "primary-soft"],
  ["primary-foreground", "primary"],
  ["primary-foreground", "primary-hover"],
  // Bouton d'action principal (`bg-action text-action-foreground`, LOT-28).
  ["action-foreground", "action"],
  ["action-foreground", "action-hover"],
  ["primary-ink", "background"],
  ["primary-ink", "card"],
  ["primary-ink", "secondary"],
  ["primary-ink", "primary-soft"],
  ["destructive", "card"],
  ["destructive", "background"],
  ["destructive-foreground", "destructive"],
  ["success", "card"],
  ["success", "success-muted"],
  ["success-foreground", "success"],
  // LOT-29 : ligne choisie et survol (jetons de rôle `--selected`, `--hover`).
  ["foreground", "selected"],
  ["muted-foreground", "selected"],
  ["primary-ink", "selected"],
  ["foreground", "hover"],
  ["muted-foreground", "hover"],
  // LOT-29 : barre latérale et barre de titre (`--sidebar*`).
  ["sidebar-foreground", "sidebar"],
  ["sidebar-muted", "sidebar"],
  ["sidebar-foreground", "sidebar-hover"],
  ["sidebar-active-foreground", "sidebar-active"],
  ["sidebar-accent", "sidebar"],
  // LOT-29 : encart produit par l'IA, titres de section, brouillon.
  ["ia-surface-foreground", "ia-surface"],
  ["ia-surface-label", "ia-surface"],
  ["section-title", "card"],
  ["draft-label", "card"],
  ["ink-band-foreground", "ink-band"],
  ["ink-band-muted", "ink-band"],
  ["ink-band-accent", "ink-band"],
  ["background", "foreground"],
];

/**
 * Pastilles des boîtes (`--tray-*`) : en Clair et Sombre elles portent du texte
 * (la pastille est un fond) ; en Peps ce sont des points pleins de 12 px nommés
 * par leur libellé, mesurés plus bas comme pictogrammes.
 */
const TRAY_TEXT_PAIRS: ReadonlyArray<readonly [string, string]> = [
  ["foreground", "tray-act"],
  ["foreground", "tray-keep"],
  ["foreground", "tray-read"],
  ["primary-ink", "tray-act"],
];

const NON_TEXT_PAIRS: ReadonlyArray<readonly [string, string]> = [
  ["input", "card"],
  ["input", "background"],
  ["ring", "background"],
  ["ring", "card"],
  ["primary", "card"],
  ["primary", "background"],
  // LOT-29 : contour du brouillon, coches et focus de la barre latérale.
  ["draft-edge", "card"],
  ["sidebar-check", "sidebar"],
  ["sidebar-check-active", "sidebar-active"],
  ["sidebar-ring", "sidebar"],
];

/** Contours des contrôles de Peps (pilules à contour prune, ligne choisie, pastilles) : ≥ 3:1. */
const PEPS_NON_TEXT_PAIRS: ReadonlyArray<readonly [string, string]> = [
  ["line", "card"],
  ["line", "background"],
  ["selected-edge", "selected"],
  ["selected-edge", "card"],
  ["tray-act", "background"],
  ["tray-keep", "background"],
  ["tray-act-active", "foreground"],
  ["tray-keep", "foreground"],
  ["tray-read", "foreground"],
];

describe("AC-068 — contraste des paires de jetons, clair et sombre", () => {
  it("la mesure est juste : blanc/noir = 21:1, un gris moyen n'atteint pas 4,5 sur lui-même", () => {
    expect(contrast(oklchToSrgb(1, 0, 0), oklchToSrgb(0, 0, 0))).toBeCloseTo(21, 0);
    expect(contrast(oklchToSrgb(0.6, 0, 0), oklchToSrgb(0.62, 0, 0))).toBeLessThan(1.1);
  });

  it("les deux thèmes déclarent les mêmes jetons de couleur", () => {
    const lightOnly = [...parseTokens(block(":root")).keys()];
    const darkKeys = new Set(parseTokens(block(".dark")).keys());
    // Le thème sombre redéfinit chaque couleur ; seuls les jetons qui ne
    // changent pas de valeur (aucun aujourd'hui hors alpha/ombres) pourraient manquer.
    const missing = lightOnly.filter((k) => !darkKeys.has(k));
    expect(missing).toEqual([]);
  });

  for (const [name, tokens] of [
    ["clair", withAction(withRoles(light), false)],
    ["sombre", withAction(withRoles(dark), false)],
    ["peps", withAction(withRoles(peps), true)],
  ] as const) {
    describe(`apparence ${name}`, () => {
      it("compteur de l'onglet actif (text-background/75 sur l'encre pleine) ≥ 4,5:1", () => {
        const text = over(tokens.get("background")!, tokens.get("foreground")!, 0.75);
        const ratio = contrast(text, tokens.get("foreground")!);
        expect(ratio, `background/75 / foreground = ${ratio.toFixed(2)}`).toBeGreaterThanOrEqual(
          4.5,
        );
      });

      it.each(TEXT_PAIRS)("texte %s sur %s ≥ 4,5:1", (fg, bg) => {
        const ratio = contrast(tokens.get(fg)!, tokens.get(bg)!);
        expect(ratio, `${fg} / ${bg} = ${ratio.toFixed(2)}`).toBeGreaterThanOrEqual(4.5);
      });

      it.each(NON_TEXT_PAIRS)("contour ou pictogramme %s sur %s ≥ 3:1", (fg, bg) => {
        const ratio = contrast(tokens.get(fg)!, tokens.get(bg)!);
        expect(ratio, `${fg} / ${bg} = ${ratio.toFixed(2)}`).toBeGreaterThanOrEqual(3);
      });

      // Pastilles : du texte dessus en Clair et Sombre, des points pleins en Peps.
      const trayPairs = name === "peps" ? [] : TRAY_TEXT_PAIRS;
      it.each(trayPairs)("texte %s sur la pastille %s ≥ 4,5:1", (fg, bg) => {
        const ratio = contrast(tokens.get(fg)!, tokens.get(bg)!);
        expect(ratio, `${fg} / ${bg} = ${ratio.toFixed(2)}`).toBeGreaterThanOrEqual(4.5);
      });

      const pepsPairs = name === "peps" ? PEPS_NON_TEXT_PAIRS : [];
      it.each(pepsPairs)("Peps : contour ou point %s sur %s ≥ 3:1", (fg, bg) => {
        const ratio = contrast(tokens.get(fg)!, tokens.get(bg)!);
        expect(ratio, `${fg} / ${bg} = ${ratio.toFixed(2)}`).toBeGreaterThanOrEqual(3);
      });
    });
  }
});

/** HEX de la charte Pep's Development (`peps-design/tokens/tokens.css`) → sRGB linéaire. */
function hex(value: string): Rgb {
  const n = (i: number) => toLinear(Number.parseInt(value.slice(i, i + 2), 16) / 255);
  return [n(1), n(3), n(5)];
}

describe("AC-071 / AC-073 — apparence Peps : couleurs de la charte, contraste, règles d'usage", () => {
  const pepsBlock = block(".peps");

  it("chaque jeton Peps reprend le HEX de la charte (mêmes couleurs, à 1/255 près)", () => {
    const charter: Record<string, string> = {
      background: "#F2EDE3", // calcaire
      foreground: "#2E1424", // prune
      card: "#FFFFFF",
      "card-foreground": "#2E1424",
      popover: "#FFFFFF",
      primary: "#7A1F3D", // bordeaux
      "primary-foreground": "#F1DCE3", // texte sur bordeaux
      "primary-ink": "#7A1F3D",
      secondary: "#D9CFC0", // filet
      "muted-foreground": "#5E4A55", // prune adouci
      destructive: "#B43A0A", // orange profond
      success: "#1F6B3B", // vert profond
      "success-muted": "#DCE8D3", // sauge
      border: "#D9CFC0",
      ring: "#2E1424",
      "tray-act": "#2E1424", // point prune (LOT-29 : plus d'abricot)
      "tray-keep": "#2F8A4F", // point vert
      "tray-read": "#FFD23F", // point tournesol
      "ink-band": "#2E1424",
      "ink-band-foreground": "#F2EDE3",
      "ink-band-muted": "#BFAFB8",
      "ink-band-accent": "#FFD23F", // tournesol
      action: "#F0642F", // orange · action
      "action-foreground": "#2E1424",
    };
    const tokens = withAction(peps, true);
    for (const [name, value] of Object.entries(charter)) {
      const got = tokens.get(name)!.map((v) => Math.round(toGamma(v) * 255));
      const want = hex(value).map((v) => Math.round(toGamma(v) * 255));
      for (let i = 0; i < 3; i += 1) {
        expect(Math.abs(got[i]! - want[i]!), `--${name} ${value}`).toBeLessThanOrEqual(1);
      }
    }
  });

  it("Peps redéfinit tous les jetons de couleur de :root, plus l'action", () => {
    const rootKeys = [...parseTokens(block(":root")).keys()];
    const pepsKeys = new Set(parseTokens(pepsBlock).keys());
    expect(rootKeys.filter((k) => !pepsKeys.has(k))).toEqual([]);
    for (const k of ["action", "action-foreground", "action-hover"]) {
      expect(pepsKeys.has(k), `--${k}`).toBe(true);
    }
  });

  it("Peps ne change que couleurs, ombres, rayons et contours des contrôles : ni police, ni espacement, ni mise en page", () => {
    const names = [...pepsBlock.matchAll(/--([a-z-]+):/g)].map((m) => m[1]!);
    expect(names.length).toBeGreaterThan(30);
    // Rayons et épaisseur : seulement les jetons de rôle du LOT-29 (jamais --radius lui-même).
    const shape = new Set([
      "radius-button",
      "radius-button-sm",
      "radius-nav",
      "radius-card",
      "control-border-width",
      "eyebrow-weight",
    ]);
    expect(names.filter((n) => /radius|width|weight/.test(n) && !shape.has(n))).toEqual([]);
    expect(names.filter((n) => /font|space|size|height|gap/.test(n))).toEqual([]);
    expect(pepsBlock).not.toMatch(/font-family|font-size|letter-spacing/);
  });

  it("Clair et Sombre sont inchangés : les blocs :root et .dark sont ceux d'avant LOT-28", () => {
    const sha = (text: string) => createHash("sha256").update(text).digest("hex");
    expect(sha(block(":root"))).toBe(
      "65bbf1287b492290fb0d65862744f314b122d7f2aa6b953d6946b1cef1057766",
    );
    expect(sha(block(".dark"))).toBe(
      "7a7c152374721788f2e4acba573e154ba45724cb2e202b3028c6c4b3c9ec80d1",
    );
  });

  it("l'action vaut --primary en Clair et Sombre (le bouton y est identique à avant)", () => {
    const alias = css.slice(css.indexOf(":root,\n  .dark {"), css.indexOf("/*\n   * Apparence"));
    expect(alias).toContain("--action: var(--primary);");
    expect(alias).toContain("--action-foreground: var(--primary-foreground);");
    expect(alias).toContain("--action-hover: var(--primary-hover);");
  });

  it("jamais de blanc sur l'orange (texte du bouton d'action = prune, 4,5:1 mesuré)", () => {
    const tokens = withAction(peps, true);
    const white = oklchToSrgb(1, 0, 90);
    const label = tokens.get("action-foreground")!;
    expect(contrast(label, tokens.get("action")!)).toBeGreaterThanOrEqual(4.5);
    expect(contrast(white, tokens.get("action")!)).toBeLessThan(4.5);
    expect(luminance(label)).toBeLessThan(0.05);
    // Idem sur le tournesol des bandeaux : le texte y est prune (jamais blanc).
    expect(contrast(tokens.get("foreground")!, hex("#FFD23F"))).toBeGreaterThanOrEqual(4.5);
  });

  it("règles de la charte sur fond clair : ocre ou prune sur tournesol pâle, vert profond, pas de vert vif ni de tournesol en texte", () => {
    const tokens = withAction(peps, true);
    const paleSunflower = hex("#FBEBB0");
    const ochre = hex("#8A5A00");
    expect(contrast(ochre, paleSunflower)).toBeGreaterThanOrEqual(4.5);
    expect(contrast(tokens.get("foreground")!, paleSunflower)).toBeGreaterThanOrEqual(4.5);
    // Le vert du succès est le vert profond, pas le vert #2F8A4F (4,31:1 sur blanc, interdit en petit texte).
    expect(contrast(tokens.get("success")!, tokens.get("card")!)).toBeGreaterThanOrEqual(6);
    expect(contrast(hex("#2F8A4F"), tokens.get("card")!)).toBeLessThan(4.5);
    // Aucun jeton de texte n'est le tournesol (#FFD23F) : il n'écrit jamais sur fond clair.
    for (const name of ["foreground", "card-foreground", "muted-foreground", "primary-ink"]) {
      expect(contrast(tokens.get(name)!, tokens.get("background")!), name).toBeGreaterThanOrEqual(
        4.5,
      );
    }
  });

  it("le texte d'erreur (orange profond) et les liens (bordeaux) tiennent sur le calcaire et le blanc", () => {
    const tokens = withAction(peps, true);
    for (const bg of ["background", "card"]) {
      expect(contrast(tokens.get("destructive")!, tokens.get(bg)!)).toBeGreaterThanOrEqual(4.5);
      expect(contrast(tokens.get("primary-ink")!, tokens.get(bg)!)).toBeGreaterThanOrEqual(4.5);
    }
  });
});

describe("AC-065 — charte du site : OKLCH uniquement, polices embarquées", () => {
  it("aucune couleur hexadécimale, hsl() ou rgb() dans index.css ni tailwind.config.ts", () => {
    // Les commentaires peuvent citer le HEX d'origine de la charte Peps (LOT-28) : seules les déclarations comptent.
    for (const source of [css, tailwindConfig]) {
      const code = source.replace(/\/\*[\s\S]*?\*\//g, "").replace(/^\s*\/\/.*$/gm, "");
      expect(code).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
      expect(code).not.toMatch(/\b(?:hsla?|rgba?)\(/);
    }
  });

  it("Fraunces (titres) et Atkinson Hyperlegible Next (texte) sont les familles du thème", () => {
    expect(tailwindConfig).toMatch(/display:\s*\[\s*"Fraunces Variable"/);
    expect(tailwindConfig).toMatch(/sans:\s*\[\s*"Atkinson Hyperlegible Next"/);
    for (const banned of [
      "Inter",
      "Geist",
      "Poppins",
      "Montserrat",
      "Roboto",
      "DM Sans",
      "Open Sans",
    ]) {
      expect(tailwindConfig).not.toContain(`"${banned}"`);
    }
  });

  it("les polices viennent de paquets locaux (@fontsource), aux versions du site", () => {
    const main = readFileSync(path.join(root, "src/main.tsx"), "utf8");
    expect(main).toContain("@fontsource-variable/fraunces");
    expect(main).toContain("@fontsource/atkinson-hyperlegible-next");
    const app = JSON.parse(readFileSync(path.join(root, "package.json"), "utf8")) as {
      dependencies: Record<string, string>;
    };
    const site = JSON.parse(readFileSync(path.join(root, "site/package.json"), "utf8")) as {
      dependencies: Record<string, string>;
    };
    for (const pkg of ["@fontsource-variable/fraunces", "@fontsource/atkinson-hyperlegible-next"]) {
      expect(app.dependencies[pkg]).toBeDefined();
      expect(app.dependencies[pkg]).toBe(site.dependencies[pkg]);
    }
  });

  it("aucun composant n'utilise la palette par défaut de Tailwind : seulement les jetons de la charte", () => {
    const palette =
      /\b(?:bg|text|border|ring|fill|stroke|from|to|via|divide|outline)-(?:red|blue|gray|grey|slate|green|neutral|zinc|stone|amber|orange|yellow|purple|pink|indigo|violet|white|black)(?:-\d+)?\b/;
    const offenders: string[] = [];
    const walk = (dir: string) => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) walk(full);
        else if (/\.tsx?$/.test(entry.name) && !/\.test\.tsx?$/.test(entry.name)) {
          if (palette.test(readFileSync(full, "utf8"))) offenders.push(path.relative(root, full));
        }
      }
    };
    walk(path.join(root, "src"));
    expect(offenders).toEqual([]);
  });

  it("aucune ressource distante : pas d'URL http(s) dans index.html, index.css ni les sources de l'app", () => {
    const files: string[] = [path.join(root, "index.html"), path.join(root, "src/index.css")];
    const walk = (dir: string) => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) walk(full);
        else if (/\.(tsx?|css)$/.test(entry.name) && !/\.test\.tsx?$/.test(entry.name))
          files.push(full);
      }
    };
    walk(path.join(root, "src"));
    const remote = files.filter((f) =>
      /(?:src|href|url\()\s*[="']*\s*https?:\/\//.test(readFileSync(f, "utf8")),
    );
    expect(remote).toEqual([]);
  });
});

/** Valeur OKLCH littérale d'un jeton déclaré dans un bloc (L, C, H), ou `undefined`. */
function rawOklch(source: string, name: string): readonly [number, number, number] | undefined {
  const m = new RegExp(
    `--${name}:\\s*oklch\\(\\s*([\\d.]+)\\s+([\\d.]+)\\s+([\\d.]+)\\s*\\)\\s*;`,
  ).exec(source);
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : undefined;
}

describe("AC-074 — identité Peps à la manière du site (D-019) : rien ne change hors Peps", () => {
  /** Valeur de chaque jeton de rôle en Clair et en Sombre : alias ou littéral d'avant LOT-29. */
  const EXPECTED_ROLES: Record<string, string> = {
    sidebar: "var(--secondary)",
    "sidebar-foreground": "var(--foreground)",
    "sidebar-muted": "var(--muted-foreground)",
    "sidebar-border": "var(--border)",
    "sidebar-hover": "var(--card)",
    "sidebar-active": "var(--foreground)",
    "sidebar-active-foreground": "var(--background)",
    "sidebar-check": "var(--success)",
    "sidebar-check-active": "var(--background)",
    "sidebar-accent": "var(--primary-ink)",
    "sidebar-ring": "var(--ring)",
    logo: "var(--primary)",
    "logo-foreground": "var(--primary-foreground)",
    selected: "var(--primary-soft)",
    "selected-edge": "var(--primary)",
    hover: "var(--secondary)",
    "tray-act-active": "var(--tray-act)",
    line: "var(--border)",
    "control-border-width": "1px",
    "radius-button": "0.75rem",
    "radius-button-sm": "var(--radius)",
    "radius-nav": "0.75rem",
    "badge-border": "color-mix(in oklch, var(--foreground) 25%, transparent)",
    "radius-card": "1.5rem",
    "card-edge": "var(--border)",
    "section-title": "var(--foreground)",
    "ia-surface": "var(--secondary)",
    "ia-surface-foreground": "var(--secondary-foreground)",
    "ia-surface-label": "var(--primary-ink)",
    "eyebrow-weight": "600",
    "draft-edge": "var(--input)",
    "draft-label": "var(--primary-ink)",
    danger: "var(--destructive)",
    "danger-foreground": "var(--destructive-foreground)",
  };

  it("Clair et Sombre : chaque jeton de rôle vaut exactement la valeur d'avant (alias ou littéral épinglé)", () => {
    expect(Object.fromEntries(ROLE_DECLS)).toEqual(EXPECTED_ROLES);
  });

  it("les blocs :root et .dark ne contiennent aucun jeton de rôle : ils sont restés intacts", () => {
    for (const sel of [":root", ".dark"]) {
      const names = [...block(sel).matchAll(/--([a-z-]+):/g)].map((m) => m[1]!);
      expect(names.filter((n) => n in EXPECTED_ROLES)).toEqual([]);
    }
  });

  it("Peps ne redéfinit que des jetons qui existent (aucun jeton orphelin)", () => {
    const known = new Set([...parseDecls(block(":root")).keys(), ...ROLE_DECLS.keys()]);
    const extras = ["action", "action-foreground", "action-hover", "eyebrow-dot"];
    const orphans = [...parseDecls(block(".peps")).keys()].filter(
      (n) => !known.has(n) && !extras.includes(n),
    );
    expect(orphans).toEqual([]);
  });

  it("aucune surface orange ni abricot en Peps : seul --action est orange", () => {
    const pepsBlock = block(".peps");
    const surfaces = [
      "background",
      "card",
      "popover",
      "secondary",
      "primary-soft",
      "selected",
      "hover",
      "sidebar",
      "sidebar-hover",
      "sidebar-active",
      "logo",
      "ia-surface",
      "ink-band",
      "success-muted",
      "danger",
      "tray-act",
      "tray-keep",
      "tray-read",
      "tray-act-active",
    ];
    for (const name of surfaces) {
      const v = rawOklch(pepsBlock, name);
      if (!v) continue; // alias hérité : couvert par le jeton aliasé
      const [l, c, h] = v;
      // Orange et abricot : teinte 20°-70°, assez saturés pour se lire en couleur.
      const orangeOrApricot = h >= 20 && h <= 70 && c >= 0.03 && l >= 0.5;
      expect(orangeOrApricot, `--${name} oklch(${l} ${c} ${h})`).toBe(false);
    }
    // L'action, elle, est bien l'orange de la charte.
    const [, c, h] = rawOklch(pepsBlock, "action")!;
    expect(h).toBeGreaterThanOrEqual(20);
    expect(h).toBeLessThanOrEqual(70);
    expect(c).toBeGreaterThan(0.15);
  });

  it("jamais de blanc sur l'orange ni sur le tournesol ; le tournesol n'écrit qu'en grand sur la prune", () => {
    const tokens = withAction(withRoles(peps), true);
    const white = oklchToSrgb(1, 0, 90);
    const action = tokens.get("action")!;
    expect(contrast(tokens.get("action-foreground")!, action)).toBeGreaterThanOrEqual(4.5);
    expect(contrast(white, action)).toBeLessThan(4.5);
    expect(contrast(white, tokens.get("sidebar-accent")!)).toBeLessThan(4.5);
    expect(contrast(tokens.get("sidebar-accent")!, tokens.get("sidebar")!)).toBeGreaterThanOrEqual(
      7,
    );
  });

  it("l'encart de l'IA est tournesol pâle, le brouillon de l'humain vert profond, la barre latérale prune", () => {
    const tokens = withAction(withRoles(peps), true);
    const near = (name: string, value: string) => {
      const got = tokens.get(name)!.map((v) => Math.round(toGamma(v) * 255));
      const want = hex(value).map((v) => Math.round(toGamma(v) * 255));
      for (let i = 0; i < 3; i += 1) {
        expect(Math.abs(got[i]! - want[i]!), `--${name} ${value}`).toBeLessThanOrEqual(1);
      }
    };
    near("ia-surface", "#FBEBB0");
    near("draft-edge", "#1F6B3B");
    near("sidebar", "#2E1424");
    near("section-title", "#7A1F3D");
    near("selected-edge", "#7A1F3D");
  });

  it("la pastille du surtitre, la pilule et les cartes à plat n'existent qu'en Peps", () => {
    expect(css).toMatch(/\.peps \.eyebrow-dot::before\s*\{/);
    expect(css.replace(/\.peps \.eyebrow-dot/g, "")).not.toMatch(/\.eyebrow-dot/);
    const pepsBlock = block(".peps");
    expect(pepsBlock).toContain("--radius-button: 999px;");
    expect(pepsBlock).toContain("--control-border-width: 2px;");
    expect(pepsBlock).toContain("--card-edge: transparent;");
    expect(pepsBlock).toContain("--shadow-card: none;");
    // Un seul --shadow-card dans Peps (un second gagnerait en silence).
    expect(pepsBlock.match(/--shadow-card:/g)).toHaveLength(1);
  });

  it("le bouton destructif n'est jamais une surface orange : il passe par --danger", () => {
    const source = readFileSync(path.join(root, "src/components/ui/button.tsx"), "utf8");
    expect(source).toContain("bg-danger text-danger-foreground");
    expect(source).not.toMatch(/bg-destructive\b/);
  });

  it("les composants prennent rayon et contour par les jetons de rôle, plus en dur", () => {
    const button = readFileSync(path.join(root, "src/components/ui/button.tsx"), "utf8");
    expect(button).toContain("rounded-[var(--radius-button)]");
    expect(button).toContain("border-[length:var(--control-border-width)]");
    const card = readFileSync(path.join(root, "src/components/ui/card.tsx"), "utf8");
    expect(card).toContain("rounded-[var(--radius-card)]");
    expect(card).toContain("border-card-edge");
  });
});
