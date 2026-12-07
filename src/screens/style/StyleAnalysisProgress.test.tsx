import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { StyleAnalysisProgress as StyleAnalysisProgressEvent } from "@/ipc";

const ipc = vi.hoisted(() => ({
  getStyleAnalysisState: vi.fn(),
  onStyleProgress: vi.fn(),
  startStyleAnalysis: vi.fn(),
}));

vi.mock("@/ipc", () => ipc);

const { StyleAnalysisProgress } = await import("./StyleAnalysisProgress");

/** REQ-033/036, AC-V2-056 : barre de progression n/300, rendu réel. */
describe("StyleAnalysisProgress", () => {
  beforeEach(() => {
    ipc.getStyleAnalysisState.mockReset();
    ipc.onStyleProgress.mockReset();
    ipc.onStyleProgress.mockResolvedValue(() => {});
    ipc.startStyleAnalysis.mockReset();
  });

  it("not_started : rien n'est rendu", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "not_started" });
    render(<StyleAnalysisProgress />);
    await act(async () => {});
    expect(screen.queryByTestId("style-analysis-progress")).toBeNull();
  });

  it("done : rien n'est rendu", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "done" });
    render(<StyleAnalysisProgress />);
    await act(async () => {});
    expect(screen.queryByTestId("style-analysis-progress")).toBeNull();
  });

  it("running : barre affichée avec le compte n/300 et le pourcentage (AC-V2-056)", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "running", done: 120, total: 300 });
    render(<StyleAnalysisProgress />);

    const bar = await screen.findByRole("progressbar", {
      name: "Analyse de votre style d'écriture",
    });
    expect(bar).toHaveAttribute("aria-valuenow", "40");
    expect(screen.getByText("120 / 300 mails envoyés étudiés")).toBeVisible();
    expect(
      screen.getByText(
        "L'IA étudie les mails que vous avez envoyés pour apprendre votre ton et votre façon d'écrire",
      ),
    ).toBeVisible();
  });

  it("événement style://progress met à jour la barre en direct", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "running", done: 0, total: 300 });
    let emit!: (p: StyleAnalysisProgressEvent) => void;
    ipc.onStyleProgress.mockImplementation((cb: (p: StyleAnalysisProgressEvent) => void) => {
      emit = cb;
      return Promise.resolve(() => {});
    });
    render(<StyleAnalysisProgress />);
    await screen.findByText("0 / 300 mails envoyés étudiés");

    act(() => emit({ done: 200, total: 300 }));
    expect(screen.getByText("200 / 300 mails envoyés étudiés")).toBeVisible();
  });

  it("total à 0 (lecture des mails envoyés en cours) : 0 %, aucun NaN, texte de préparation", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "running", done: 0, total: 0 });
    render(<StyleAnalysisProgress />);

    const bar = await screen.findByRole("progressbar");
    expect(bar).toHaveAttribute("aria-valuenow", "0");
    expect(screen.getByText("Récupération de vos mails envoyés…")).toBeVisible();
  });

  // --- LOT-V2-24c : plus d'échec silencieux (M-01 revue LOT-V2-09b) ---------

  it("failed : message d'échec visible avec la raison, à la place de la barre", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({
      status: "failed",
      message: "Reconnexion à Gmail nécessaire.",
    });
    render(<StyleAnalysisProgress />);

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "L'analyse de votre style d'écriture s'est arrêtée. Reconnexion à Gmail nécessaire.",
    );
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.getByRole("button", { name: "Réessayer" })).toBeVisible();
  });

  it("Réessayer relance l'analyse et réaffiche la barre", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "failed", message: "Erreur." });
    ipc.startStyleAnalysis.mockResolvedValue({ status: "running", done: 0, total: 0 });
    render(<StyleAnalysisProgress />);

    fireEvent.click(await screen.findByRole("button", { name: "Réessayer" }));
    expect(
      await screen.findByRole("progressbar", { name: "Analyse de votre style d'écriture" }),
    ).toBeVisible();
    expect(ipc.startStyleAnalysis).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("la relance elle-même échoue : l'erreur reste visible", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "failed", message: "Erreur." });
    ipc.startStyleAnalysis.mockRejectedValue({ kind: "store", message: "Base indisponible." });
    render(<StyleAnalysisProgress />);

    fireEvent.click(await screen.findByRole("button", { name: "Réessayer" }));
    expect(await screen.findByText(/Base indisponible\./)).toBeVisible();
  });
});
