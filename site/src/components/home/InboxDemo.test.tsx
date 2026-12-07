import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { InboxDemo } from "@/components/home/InboxDemo";
import { TRAYS } from "@/content/trays";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("Démonstration interactive (mails fictifs)", () => {
  it("affiche les trois casiers de l'app, « À traiter » par défaut", () => {
    render(<InboxDemo />);
    for (const tray of TRAYS) {
      expect(screen.getByRole("button", { name: new RegExp(tray.label) })).toBeVisible();
    }
    expect(screen.getByRole("button", { name: /À traiter/ })).toHaveAttribute("aria-pressed", "true");
  });

  it("ouvre un mail, montre son résumé, puis prépare un brouillon jamais envoyé", () => {
    render(<InboxDemo />);
    fireEvent.click(screen.getByRole("button", { name: /Martin Plomberie/ }));
    expect(screen.getByText(/1 240 €/)).toBeVisible();

    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    act(() => {
      vi.advanceTimersByTime(5000);
    });
    expect(screen.getByText(/Bonjour Monsieur Martin/)).toBeVisible();
    expect(screen.getByRole("status")).toHaveTextContent(/ne part jamais tout seul/);
    // Aucune action d'envoi n'est proposée, nulle part.
    expect(screen.queryByRole("button", { name: /envoyer/i })).toBeNull();
  });

  it("un mail « À garder » n'appelle pas de réponse", () => {
    render(<InboxDemo />);
    fireEvent.click(screen.getByRole("button", { name: /À garder/ }));
    fireEvent.click(screen.getByRole("button", { name: /facture de novembre/i }));
    expect(screen.getByText(/Pas besoin de répondre/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Préparer une réponse" })).toBeNull();
  });
});
