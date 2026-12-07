/**
 * LOT-26 — Réglages : choix d'apparence (AC-067) et ordre des sections (D-011),
 * vérifiés sur l'écran réel monté.
 */
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ipc = vi.hoisted(() => ({
  exportData: vi.fn(),
  purgeAllData: vi.fn(),
  getRetentionDays: vi.fn(),
  setRetentionDays: vi.fn(),
  uninstall: vi.fn(),
  getControls: vi.fn(),
  getJournal: vi.fn(),
  setPause: vi.fn(),
  addExclusion: vi.fn(),
  removeExclusion: vi.fn(),
  startStyleAnalysis: vi.fn(),
  getStyleAnalysisState: vi.fn(),
  onStyleProgress: vi.fn(),
  exportLogs: vi.fn(),
  getTelemetrySetting: vi.fn(),
  setTelemetrySetting: vi.fn(),
  reportInstallPing: vi.fn(),
  openPrivacyPolicy: vi.fn(),
}));

vi.mock("@/ipc", () => ({
  ...ipc,
  isAppError: (e: unknown) => typeof e === "object" && e !== null && "kind" in e,
  errorMessage: (e: unknown) => (e as { message?: string }).message ?? "Erreur",
}));

const { default: Settings } = await import("./Settings");
const { setAppearance } = await import("@/lib/theme");

beforeEach(() => {
  vi.clearAllMocks();
  setAppearance("clair");
  window.localStorage.clear();
  document.documentElement.className = "";
  ipc.getRetentionDays.mockResolvedValue(90);
  ipc.getControls.mockResolvedValue({ paused: false, exclusions: [] });
  ipc.getJournal.mockResolvedValue([]);
  ipc.getStyleAnalysisState.mockResolvedValue({ status: "not_started" });
  ipc.onStyleProgress.mockResolvedValue(() => {});
  ipc.getTelemetrySetting.mockResolvedValue(false);
  ipc.reportInstallPing.mockResolvedValue(null);
});

describe("Réglages — Apparence (AC-067, AC-071)", () => {
  it("propose exactement Peps, Clair et Sombre, dans cet ordre, sans Automatique (AC-071)", () => {
    render(<Settings />);
    const group = screen.getByRole("radiogroup", { name: "Apparence" });
    const radios = screen.getAllByRole("radio");
    expect(radios.map((r) => r.textContent)).toEqual(["Peps", "Clair", "Sombre"]);
    expect(screen.queryByRole("radio", { name: "Automatique" })).toBeNull();
    expect(screen.queryByText(/Automatique/)).toBeNull();
    expect(group).toBeVisible();
    expect(screen.getByRole("radio", { name: "Clair" })).toBeChecked();
    expect(
      screen.getByText("Peps reprend les couleurs de la charte Pep's Development."),
    ).toBeVisible();
  });

  it("« Peps » : appliqué immédiatement (classe peps, pas de dark), coché, et conservé (AC-071)", () => {
    render(<Settings />);
    fireEvent.click(screen.getByRole("radio", { name: "Peps" }));
    expect(document.documentElement).toHaveClass("peps");
    expect(document.documentElement).not.toHaveClass("dark");
    expect(screen.getByRole("radio", { name: "Peps" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Clair" })).not.toBeChecked();
    expect(window.localStorage.getItem("locamail-apparence")).toBe("peps");
  });

  it("« Clair » après « Peps » retire la classe peps", () => {
    render(<Settings />);
    fireEvent.click(screen.getByRole("radio", { name: "Peps" }));
    fireEvent.click(screen.getByRole("radio", { name: "Clair" }));
    expect(document.documentElement).not.toHaveClass("peps");
    expect(document.documentElement).not.toHaveClass("dark");
  });

  it("« Sombre » : appliqué immédiatement (classe dark), coché, et conservé", () => {
    render(<Settings />);
    fireEvent.click(screen.getByRole("radio", { name: "Sombre" }));
    expect(document.documentElement).toHaveClass("dark");
    expect(screen.getByRole("radio", { name: "Sombre" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Clair" })).not.toBeChecked();
    expect(window.localStorage.getItem("locamail-apparence")).toBe("sombre");
  });

  it("« Clair » après « Sombre » retire la classe dark", () => {
    render(<Settings />);
    fireEvent.click(screen.getByRole("radio", { name: "Sombre" }));
    fireEvent.click(screen.getByRole("radio", { name: "Clair" }));
    expect(document.documentElement).not.toHaveClass("dark");
    expect(window.localStorage.getItem("locamail-apparence")).toBe("clair");
  });

  it("au clavier : les flèches changent d'option", () => {
    render(<Settings />);
    const clair = screen.getByRole("radio", { name: "Clair" });
    clair.focus();
    fireEvent.keyDown(clair, { key: "ArrowLeft" });
    expect(screen.getByRole("radio", { name: "Peps" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Peps" })).toHaveFocus();
    expect(document.documentElement).toHaveClass("peps");
  });
});

describe("Réglages — ordre des sections (D-011)", () => {
  it("Apparence, Style d'écriture, Journal, Exporter, Rétention, Confidentialité, Effacer, Désinstaller", () => {
    render(<Settings />);
    const titles = screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent);
    expect(titles).toEqual([
      "Apparence",
      "Style d'écriture",
      "Journal",
      "Exporter mes données",
      "Rétention des données de tri",
      "Confidentialité",
      "Effacer toutes mes données",
      "Désinstaller LocaMail",
    ]);
  });
});
