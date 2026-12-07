import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Controls, JournalEntry } from "@/ipc";

vi.mock("@/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/ipc")>()),
  getJournal: vi.fn(),
  getControls: vi.fn(),
  setPause: vi.fn(),
  addExclusion: vi.fn(),
  removeExclusion: vi.fn(),
}));

const ipc = await import("@/ipc");
const { default: Journal } = await import("./Journal");
const m = vi.mocked(ipc);

const NOT_IMPL = { kind: "not_implemented", message: "Pas encore implémenté." };

function controls(paused: boolean, exclusions: Controls["exclusions"] = []): Controls {
  return { paused, exclusions };
}

function entry(partial: Partial<JournalEntry>): JournalEntry {
  return {
    id: 1,
    action: "classer",
    target: "facture",
    reversible: false,
    undo_status: "none",
    created_at: "2026-09-25T08:00:00Z",
    ...partial,
  };
}

describe("Journal — historique, pause, liste d'exclusion (REQ-022/023)", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    m.getJournal.mockResolvedValue([]);
    m.getControls.mockResolvedValue(controls(false));
  });

  it("affiche l'historique en français avec horodatage et cible lisibles, sans contenu de mail (AC-041)", async () => {
    m.getJournal.mockResolvedValue([
      entry({ id: 2, action: "classer", target: "facture", created_at: "2026-09-25T08:00:00Z" }),
      entry({ id: 1, action: "corriger", target: "urgent", created_at: "2026-09-24T07:30:00Z" }),
    ]);
    render(<Journal />);

    const liste = await screen.findByRole("list", { name: "Historique des actions" });
    const items = within(liste).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    expect(items[0]).toHaveTextContent("Mail classé");
    expect(items[0]).toHaveTextContent("Cible : facture");
    expect(items[1]).toHaveTextContent("Classification corrigée");
    expect(items[1]).toHaveTextContent("Cible : urgent");
    // Aucun champ de mail brut (sujet/corps/expéditeur) n'est jamais affiché ici.
    expect(screen.queryByText(/sujet|corps/i)).toBeNull();
  });

  it("affiche un état vide explicite quand le journal est vide", async () => {
    render(<Journal />);
    expect(await screen.findByText("Aucune action pour l'instant.")).toBeVisible();
  });

  it("rend la cible en texte brut, jamais de HTML injecté", async () => {
    const piege = "<img src=x onerror=alert(1)> classer@evil.example";
    m.getJournal.mockResolvedValue([entry({ action: "classer", target: piege })]);
    const { container } = render(<Journal />);
    await screen.findByText(/Cible/);

    expect(container.querySelector("img, script, [onerror]")).toBeNull();
    expect(container.textContent).toContain(piege);
  });

  it("affiche l'état « pas encore disponible » si get_journal n'est pas implémenté", async () => {
    m.getJournal.mockRejectedValue(NOT_IMPL);
    render(<Journal />);
    expect(await screen.findAllByText("Pas encore disponible")).not.toHaveLength(0);
  });

  it("met en pause le tri et affiche l'indicateur clair (AC-043)", async () => {
    m.getControls.mockResolvedValueOnce(controls(false)).mockResolvedValueOnce(controls(true));
    m.setPause.mockResolvedValue(null);
    render(<Journal />);

    const bouton = await screen.findByRole("button", { name: "Mettre en pause le tri" });
    fireEvent.click(bouton);

    expect(m.setPause).toHaveBeenCalledWith(true);
    expect(await screen.findByText("Tri en pause — aucune nouvelle action")).toBeVisible();
    expect(await screen.findByRole("button", { name: "Reprendre le tri" })).toBeVisible();
  });

  it("reprend le tri depuis l'état en pause", async () => {
    m.getControls.mockResolvedValueOnce(controls(true)).mockResolvedValueOnce(controls(false));
    m.setPause.mockResolvedValue(null);
    render(<Journal />);

    const bouton = await screen.findByRole("button", { name: "Reprendre le tri" });
    fireEvent.click(bouton);

    expect(m.setPause).toHaveBeenCalledWith(false);
    await waitFor(() => expect(screen.getByText("Tri actif")).toBeVisible());
  });

  it("ajoute une exclusion par expéditeur et l'affiche en texte brut (AC-044)", async () => {
    m.getControls
      .mockResolvedValueOnce(controls(false, []))
      .mockResolvedValueOnce(controls(false, [{ id: 7, kind: "sender", value: "promo@x.fr" }]));
    m.addExclusion.mockResolvedValue(null);
    render(<Journal />);

    await screen.findByText("Aucune exclusion pour l'instant.");
    fireEvent.change(screen.getByLabelText("Valeur"), { target: { value: "promo@x.fr" } });
    fireEvent.click(screen.getByRole("button", { name: "Ajouter" }));

    expect(m.addExclusion).toHaveBeenCalledWith("sender", "promo@x.fr");
    expect(await screen.findByText("promo@x.fr")).toBeVisible();
  });

  it("retire une exclusion existante", async () => {
    m.getControls
      .mockResolvedValueOnce(controls(false, [{ id: 7, kind: "label", value: "Spam interne" }]))
      .mockResolvedValueOnce(controls(false, []));
    m.removeExclusion.mockResolvedValue(null);
    render(<Journal />);

    await screen.findByText("Spam interne");
    fireEvent.click(screen.getByRole("button", { name: "Retirer" }));

    expect(m.removeExclusion).toHaveBeenCalledWith(7);
    await waitFor(() => expect(screen.getByText("Aucune exclusion pour l'instant.")).toBeVisible());
  });

  it("n'ajoute pas d'exclusion vide : le bouton reste désactivé", async () => {
    render(<Journal />);
    await screen.findByText("Aucune exclusion pour l'instant.");
    expect(screen.getByRole("button", { name: "Ajouter" })).toBeDisabled();
  });

  it("affiche une erreur typée si l'ajout d'exclusion échoue", async () => {
    m.addExclusion.mockRejectedValue({ kind: "store", message: "Base de données indisponible." });
    render(<Journal />);
    await screen.findByText("Aucune exclusion pour l'instant.");
    fireEvent.change(screen.getByLabelText("Valeur"), { target: { value: "promo@x.fr" } });
    fireEvent.click(screen.getByRole("button", { name: "Ajouter" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Base de données indisponible.");
  });
});
