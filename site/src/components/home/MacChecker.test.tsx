import { fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it } from "vitest";

import { MacChecker } from "@/components/home/MacChecker";

function renderChecker() {
  return render(
    <MemoryRouter>
      <MacChecker />
    </MemoryRouter>,
  );
}

describe("Vérificateur « Mon Mac est-il compatible ? »", () => {
  it("trois « oui » mènent au téléchargement", () => {
    renderChecker();
    for (let i = 0; i < 3; i += 1) fireEvent.click(screen.getByRole("button", { name: "Oui" }));
    expect(screen.getByRole("heading", { name: /votre Mac est prêt/i })).toBeVisible();
    expect(screen.getByRole("link", { name: "Télécharger LocaMail" })).toHaveAttribute("href", "/telechargement");
  });

  it("un Mac Intel reçoit une explication claire, sans lien de téléchargement", () => {
    renderChecker();
    fireEvent.click(screen.getByRole("button", { name: "Non" }));
    expect(screen.getByText(/processeur Intel/i)).toBeVisible();
    expect(screen.queryByRole("link", { name: "Télécharger LocaMail" })).toBeNull();
  });

  it("« Recommencer » revient à la première question", () => {
    renderChecker();
    fireEvent.click(screen.getByRole("button", { name: "Oui" }));
    fireEvent.click(screen.getByRole("button", { name: "Recommencer" }));
    expect(screen.getByText(/Question 1 sur 3/)).toBeVisible();
  });

  it("ne contient aucun champ de saisie (REQ-042)", () => {
    const { container } = renderChecker();
    expect(container.querySelectorAll("input, textarea, select")).toHaveLength(0);
  });
});
