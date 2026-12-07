import { describe, expect, it } from "vitest";
import { senderDisplayName } from "./senderDisplayName";

describe("senderDisplayName (recette LOT-V2-24)", () => {
  it("garde le nom et retire l'adresse", () => {
    expect(senderDisplayName("Emilie martin <emilie.martin@exemple.fr>")).toBe("Emilie martin");
    expect(senderDisplayName('"Revolut" <no-reply@revolut.com>')).toBe("Revolut");
  });

  it("renvoie l'adresse telle quelle quand il n'y a pas de nom", () => {
    expect(senderDisplayName("s1@client.fr")).toBe("s1@client.fr");
    expect(senderDisplayName("<no-name@x.fr>")).toBe("<no-name@x.fr>");
  });
});
