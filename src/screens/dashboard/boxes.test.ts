import { describe, expect, it } from "vitest";
import type { ClassifiedEmail, EmailCategory } from "@/ipc";
import { countByBox, filterBox } from "./boxes";

function mail(id: string, category: EmailCategory): ClassifiedEmail {
  return {
    gmail_id: id,
    email_meta_id: 1,
    sender: `${id}@client.fr`,
    subject: `Objet ${id}`,
    date: "2026-09-25T08:00:00Z",
    classification: { category, confidence: 0.9, summary: "", actions: [], needs_reply: false },
  };
}

describe("boxes — regroupement en 3 boîtes (REQ-048)", () => {
  const items: ClassifiedEmail[] = [
    mail("urgent1", "urgent"),
    mail("repondre1", "a_repondre"),
    mail("autre1", "autre"),
    mail("verifier1", "a_verifier"),
    mail("revoir1", "a_revoir"),
    mail("facture1", "facture"),
    mail("info1", "info"),
    mail("newsletter1", "newsletter"),
  ];

  it("route chaque catégorie vers sa boîte, replis et « autre » par défaut vers « à traiter »", () => {
    expect(countByBox(items)).toEqual({ a_traiter: 5, a_garder: 2, lecture: 1 });
  });

  it("trie « À traiter » avec Urgent en tête", () => {
    const aTraiter = filterBox(items, "a_traiter");
    expect(aTraiter[0].gmail_id).toBe("urgent1");
    expect(aTraiter.map((m) => m.gmail_id).sort()).toEqual(
      ["urgent1", "repondre1", "autre1", "verifier1", "revoir1"].sort(),
    );
  });

  it("conserve l'ordre reçu (déjà par date) pour les boîtes sans tri prescrit", () => {
    const aGarder = filterBox(items, "a_garder");
    expect(aGarder.map((m) => m.gmail_id)).toEqual(["facture1", "info1"]);
  });

  it("renvoie toujours les 3 clés, même à 0 (AC-V2-101)", () => {
    expect(countByBox([])).toEqual({ a_traiter: 0, a_garder: 0, lecture: 0 });
  });
});
