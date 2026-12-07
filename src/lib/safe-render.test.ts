import { describe, expect, it } from "vitest";
import { splitPlainText, toPlainText } from "./safe-render";

describe("safe-render", () => {
  it("garde le HTML tel quel, en texte", () => {
    expect(toPlainText("<b>x</b>")).toBe("<b>x</b>");
    expect(toPlainText(null)).toBe("");
  });

  it("retire les caractères de contrôle et marques bidi", () => {
    expect(toPlainText("a‮b\u0000c\nd")).toBe("abc\nd");
  });

  it("isole les URL (dont javascript:) en segments de lien neutralisé", () => {
    expect(splitPlainText("Voir https://evil.fr/x et javascript:alert(1) fin")).toEqual([
      { kind: "text", value: "Voir " },
      { kind: "link", value: "https://evil.fr/x" },
      { kind: "text", value: " et " },
      { kind: "link", value: "javascript:alert(1)" },
      { kind: "text", value: " fin" },
    ]);
  });
});
