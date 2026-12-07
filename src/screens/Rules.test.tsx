import { fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SortingRule } from "@/ipc";

vi.mock("@/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/ipc")>()),
  getRules: vi.fn(),
  setRule: vi.fn(),
  deleteRule: vi.fn(),
}));

const ipc = await import("@/ipc");
const { default: Rules } = await import("./Rules");
const m = vi.mocked(ipc);

function rule(category: SortingRule["category"], rule_text: string): SortingRule {
  return { category, rule_text, updated_at: "2026-10-01T00:00:00Z" };
}

describe("Rules — règles de tri en langage naturel (REQ-024)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    m.getRules.mockResolvedValue([]);
  });

  it("affiche une ligne pour chacune des 6 catégories modèle, jamais À vérifier / À revoir", async () => {
    render(<Rules />);
    for (const label of ["Urgent", "À répondre", "Facture", "Newsletter", "Info", "Autre"]) {
      expect(await screen.findByRole("region", { name: label })).toBeVisible();
    }
    expect(screen.queryByRole("region", { name: "À vérifier" })).toBeNull();
    expect(screen.queryByRole("region", { name: "À revoir" })).toBeNull();
    expect(screen.getAllByRole("button", { name: "Enregistrer" })).toHaveLength(6);
  });

  it("enregistre une règle pour Urgent (invoque set_rule) et la réaffiche au rechargement", async () => {
    const texte = "Un client demande quelque chose avec une échéance.";
    m.setRule.mockResolvedValue(rule("urgent", texte));
    const { unmount } = render(<Rules />);
    const urgent = await screen.findByRole("region", { name: "Urgent" });

    fireEvent.change(within(urgent).getByRole("textbox"), { target: { value: texte } });
    expect(within(urgent).getByRole("button", { name: "Enregistrer" })).toBeEnabled();
    fireEvent.click(within(urgent).getByRole("button", { name: "Enregistrer" }));

    expect(m.setRule).toHaveBeenCalledWith("urgent", texte);
    await within(urgent).findByDisplayValue(texte);
    unmount();

    // Rechargement (remontage de l'écran) : la règle persistée est réaffichée.
    m.getRules.mockResolvedValue([rule("urgent", texte)]);
    render(<Rules />);
    const urgentReloaded = await screen.findByRole("region", { name: "Urgent" });
    expect(within(urgentReloaded).getByDisplayValue(texte)).toBeVisible();
  });

  it("supprime une règle existante (invoque delete_rule) : la zone redevient vide", async () => {
    m.getRules.mockResolvedValue([rule("facture", "Mentionne un montant à payer.")]);
    m.deleteRule.mockResolvedValue(null);
    render(<Rules />);
    const facture = await screen.findByRole("region", { name: "Facture" });
    expect(within(facture).getByDisplayValue("Mentionne un montant à payer.")).toBeVisible();

    fireEvent.click(within(facture).getByRole("button", { name: "Supprimer" }));

    expect(m.deleteRule).toHaveBeenCalledWith("facture");
    expect(await within(facture).findByRole("textbox")).toHaveValue("");
  });

  it("le bouton Enregistrer reste désactivé tant que le texte n'a pas changé", async () => {
    m.getRules.mockResolvedValue([rule("info", "Infolettres internes.")]);
    render(<Rules />);
    const info = await screen.findByRole("region", { name: "Info" });
    expect(within(info).getByRole("button", { name: "Enregistrer" })).toBeDisabled();
  });

  it("affiche l'erreur typée si l'enregistrement échoue, sans modifier la zone", async () => {
    m.setRule.mockRejectedValue({ kind: "store", message: "Écriture impossible." });
    render(<Rules />);
    const urgent = await screen.findByRole("region", { name: "Urgent" });
    fireEvent.change(within(urgent).getByRole("textbox"), { target: { value: "Test." } });
    fireEvent.click(within(urgent).getByRole("button", { name: "Enregistrer" }));

    expect(await within(urgent).findByRole("alert")).toHaveTextContent("Écriture impossible.");
    expect(within(urgent).getByRole("textbox")).toHaveValue("Test.");
  });

  it("get_rules pas encore disponible : les 6 lignes restent éditables", async () => {
    m.getRules.mockRejectedValue({ kind: "not_implemented", message: "Pas encore implémenté." });
    render(<Rules />);
    expect(await screen.findByRole("region", { name: "Urgent" })).toBeVisible();
    expect(screen.getAllByRole("button", { name: "Enregistrer" })).toHaveLength(6);
  });
});
