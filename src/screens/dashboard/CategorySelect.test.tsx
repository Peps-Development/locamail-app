import { render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { CategorySelect } from "./CategorySelect";

/**
 * Render-truth (code-quality.md) pour la revue M1, constat 7 : le sélecteur
 * de correction ne doit proposer QUE les 6 catégories modèle — le backend
 * (`corrections.rs`) rejette systématiquement les 2 replis orchestrateur
 * (`a_verifier`, `a_revoir`) comme cible de correction. Interrogé par rôle
 * sur le composant réellement monté, pas sur la source (`MODEL_CATEGORIES`)
 * ni sur le build.
 */
describe("CategorySelect — render-truth (revue M1, constat 7)", () => {
  it("n'expose que les 6 catégories modèle comme options sélectionnables", () => {
    render(<CategorySelect value="facture" label="Changer la catégorie" onChange={vi.fn()} />);

    const select = screen.getByRole("combobox", { name: "Changer la catégorie" });
    const options = within(select).getAllByRole("option");

    expect(options.map((o) => o.textContent)).toEqual([
      "→ Urgent",
      "→ À répondre",
      "→ Facture",
      "→ Newsletter",
      "→ Info",
      "→ Autre",
    ]);
    expect(options.every((o) => !(o as HTMLOptionElement).disabled)).toBe(true);
  });

  it.each(["a_verifier", "a_revoir"] as const)(
    "affiche correctement la catégorie de repli courante (%s) sans la proposer comme cible",
    (fallback) => {
      render(<CategorySelect value={fallback} label="Changer la catégorie" onChange={vi.fn()} />);

      const select = screen.getByRole("combobox", {
        name: "Changer la catégorie",
      }) as HTMLSelectElement;
      const options = within(select).getAllByRole("option");

      // L'affichage de la sélection courante reste correct : le <select>
      // contrôlé pointe bien vers la catégorie de repli actuelle du mail.
      expect(select.value).toBe(fallback);

      // Toujours exactement les 6 catégories modèle comme cibles valides,
      // plus l'entrée de repli courante, désactivée (non re-sélectionnable).
      const selectable = options.filter((o) => !(o as HTMLOptionElement).disabled);
      expect(selectable).toHaveLength(6);
      expect(selectable.map((o) => (o as HTMLOptionElement).value)).toEqual([
        "urgent",
        "a_repondre",
        "facture",
        "newsletter",
        "info",
        "autre",
      ]);

      const disabledOption = options.find((o) => (o as HTMLOptionElement).disabled);
      expect(disabledOption?.textContent).toBe(
        fallback === "a_verifier" ? "→ À vérifier" : "→ À revoir",
      );
    },
  );
});
