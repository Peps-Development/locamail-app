/**
 * REQ-043 crit. 2 (AC-V2-074) : partout où la licence est décrite, la formulation
 * est « source-available », jamais « open source » à l'affirmative. Une mention
 * « open source » n'est admise que niée (« pas open source », « not open source »,
 * « ce n'est pas un logiciel libre au sens « open source »), ou comme nom de la
 * définition OSI que la licence écarte.
 *
 * Périmètre : les endroits publics où la licence est décrite (LICENSE, README,
 * PRIVACY.md, site/src, index.html du site). Les SPEC, ledgers et outputs ne
 * sont pas des surfaces publiques de description de la licence.
 */
// @vitest-environment node
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const root = path.resolve(__dirname, "../..");

function walk(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const full = path.join(dir, e.name);
    if (e.isDirectory()) return e.name === "node_modules" ? [] : walk(full);
    return /\.(tsx?|html|md)$/.test(e.name) && !/\.test\.tsx?$/.test(e.name) ? [full] : [];
  });
}

const surfaces = [
  path.join(root, "LICENSE"),
  path.join(root, "README.md"),
  path.join(root, "PRIVACY.md"),
  path.join(root, "site/index.html"),
  ...walk(path.join(root, "site/src")),
];

/** Les 120 caractères qui précèdent chaque mention, retours à la ligne aplatis. */
function contexts(text: string): string[] {
  const flat = text.replace(/\s+/g, " ");
  return [...flat.matchAll(/open[ -]?source/gi)].map((m) =>
    flat.slice(Math.max(0, (m.index ?? 0) - 120), (m.index ?? 0) + m[0].length),
  );
}

const NEGATION = /(pas|not|n['’]est pas|jamais|ni |without|isn['’]t|aren['’]t|distinct)/i;

describe("REQ-043 : « source-available », jamais « open source » à l'affirmative (AC-V2-074)", () => {
  it("les surfaces publiques décrivent bien la licence comme source-available", () => {
    const text = surfaces.map((f) => readFileSync(f, "utf8")).join("\n");
    expect(text).toMatch(/source-available/i);
  });

  it.each(surfaces.map((f) => [path.relative(root, f), f]))("%s : chaque « open source » est une négation", (_name, file) => {
    for (const ctx of contexts(readFileSync(file, "utf8"))) {
      expect(ctx, `mention affirmative possible : « ${ctx} »`).toMatch(NEGATION);
    }
  });
});
