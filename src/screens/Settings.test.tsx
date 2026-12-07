import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ipc = vi.hoisted(() => ({
  exportData: vi.fn(),
  purgeAllData: vi.fn(),
  getRetentionDays: vi.fn(),
  setRetentionDays: vi.fn(),
  uninstall: vi.fn(),
  // Hotfix LOT-V2-03e : l'écran Journal (REQ-022/023) est désormais nichée
  // dans Réglages (`JournalSection`) — ces fonctions sont donc désormais
  // elles aussi des dépendances transitives de `Settings.tsx`. Couverture
  // détaillée de `Journal` elle-même : `src/screens/Journal.test.tsx`
  // (rendue isolément, inchangé) — ici on ne vérifie que son montage.
  getControls: vi.fn(),
  getJournal: vi.fn(),
  setPause: vi.fn(),
  addExclusion: vi.fn(),
  removeExclusion: vi.fn(),
  // LOT-V2-09, étape 3 : « Relancer l'analyse de style » (`StyleAnalysisSection`)
  // + `StyleAnalysisProgress` qu'elle monte (polling + événement).
  startStyleAnalysis: vi.fn(),
  getStyleAnalysisState: vi.fn(),
  onStyleProgress: vi.fn(),
  // LOT-V2-11 : « Exporter les logs » (section Confidentialité) — lecture des
  // mesures de durée de la recette de performance.
  exportLogs: vi.fn(),
  // LOT-V2-14 : ping d'installation anonyme, opt-in — réutilise le store de
  // télémétrie V1 (`InstallPing.tsx`, seul contrôle depuis LOT-V2-24).
  getTelemetrySetting: vi.fn(),
  setTelemetrySetting: vi.fn(),
  reportInstallPing: vi.fn(),
  // LOT-V2-16 : lien vers la politique de confidentialité publiée.
  openPrivacyPolicy: vi.fn(),
}));

vi.mock("@/ipc", () => ({
  ...ipc,
  isAppError: (e: unknown) => typeof e === "object" && e !== null && "kind" in e,
  errorMessage: (e: unknown) => (e as { message?: string }).message ?? "Erreur",
}));

const { default: Settings } = await import("./Settings");

const NOT_IMPLEMENTED = { kind: "not_implemented", message: "Pas encore implémenté." };

describe("Settings — RGPD (REQ-031) et désinstallation (REQ-006)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipc.getRetentionDays.mockRejectedValue(NOT_IMPLEMENTED);
    ipc.getControls.mockResolvedValue({ paused: false, exclusions: [] });
    ipc.getJournal.mockResolvedValue([]);
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "not_started" });
    ipc.onStyleProgress.mockResolvedValue(() => {});
    ipc.getTelemetrySetting.mockResolvedValue(false);
    ipc.setTelemetrySetting.mockResolvedValue(null);
    ipc.reportInstallPing.mockResolvedValue(null);
  });

  it("le Journal imbriqué garde une hiérarchie h2 > h3 (Review LOT-V2-03e, L-02)", () => {
    render(<Settings />);
    expect(screen.getByRole("heading", { level: 2, name: "Journal" })).toBeVisible();
    expect(screen.getByRole("heading", { level: 3, name: "Contrôles du tri" })).toBeVisible();
    expect(screen.getByRole("heading", { level: 3, name: "Historique des actions" })).toBeVisible();
    expect(screen.queryByRole("heading", { level: 2, name: "Contrôles du tri" })).toBeNull();
  });

  it("exporte mes données et affiche le chemin renvoyé", async () => {
    ipc.exportData.mockResolvedValue("/Users/alice/LocaMail-export.json");
    render(<Settings />);

    fireEvent.click(screen.getByRole("button", { name: "Exporter mes données" }));

    expect(await screen.findByText("/Users/alice/LocaMail-export.json")).toBeVisible();
    expect(ipc.exportData).toHaveBeenCalledTimes(1);
  });

  it("exporte les logs expurgés depuis Réglages et affiche le chemin renvoyé (LOT-V2-11)", async () => {
    ipc.exportLogs.mockResolvedValue("/Users/alice/locamail-support-1.log");
    render(<Settings />);

    fireEvent.click(screen.getByRole("button", { name: "Exporter les logs" }));

    expect(await screen.findByText("/Users/alice/locamail-support-1.log")).toBeVisible();
    expect(ipc.exportLogs).toHaveBeenCalledTimes(1);
  });

  it("« Effacer toutes mes données » exige une saisie de confirmation avant d'invoquer purge_all_data", async () => {
    ipc.purgeAllData.mockResolvedValue(null);
    render(<Settings />);

    fireEvent.click(screen.getByRole("button", { name: "Effacer toutes mes données" }));
    expect(ipc.purgeAllData).not.toHaveBeenCalled();

    const dialog = await screen.findByRole("alertdialog");
    const confirmer = within(dialog).getByRole("button", { name: "Effacer définitivement" });
    expect(confirmer).toBeDisabled();

    const champ = within(dialog).getByLabelText("Tapez SUPPRIMER pour confirmer");
    fireEvent.change(champ, { target: { value: "autre chose" } });
    expect(confirmer).toBeDisabled();
    expect(ipc.purgeAllData).not.toHaveBeenCalled();

    fireEvent.change(champ, { target: { value: "SUPPRIMER" } });
    expect(confirmer).toBeEnabled();
    fireEvent.click(confirmer);

    expect(ipc.purgeAllData).toHaveBeenCalledTimes(1);
    expect(
      await screen.findByText(
        "Toutes les données locales ont été effacées. LocaMail repart d'un état neuf.",
      ),
    ).toBeVisible();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("annuler la purge ne déclenche jamais purge_all_data", async () => {
    render(<Settings />);
    fireEvent.click(screen.getByRole("button", { name: "Effacer toutes mes données" }));
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Annuler" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(ipc.purgeAllData).not.toHaveBeenCalled();
  });

  it("affiche 90 jours par défaut tant que get_retention_days n'est pas disponible", async () => {
    render(<Settings />);
    expect(await screen.findByLabelText("Seuil de rétention (jours)")).toHaveValue(90);
  });

  it("modifie la rétention et invoque set_retention_days(n)", async () => {
    ipc.getRetentionDays.mockResolvedValue(45);
    ipc.setRetentionDays.mockResolvedValue(null);
    render(<Settings />);

    const champ = await screen.findByLabelText("Seuil de rétention (jours)");
    expect(champ).toHaveValue(45);

    fireEvent.change(champ, { target: { value: "30" } });
    fireEvent.click(screen.getByRole("button", { name: "Enregistrer" }));

    expect(ipc.setRetentionDays).toHaveBeenCalledWith(30);
    expect(await screen.findByText("Rétention enregistrée : 30 jours.")).toBeVisible();
  });

  it("« Désinstaller LocaMail » exige une confirmation avant d'invoquer uninstall", async () => {
    ipc.uninstall.mockResolvedValue(null);
    render(<Settings />);

    fireEvent.click(screen.getByRole("button", { name: "Désinstaller LocaMail" }));
    expect(ipc.uninstall).not.toHaveBeenCalled();

    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("arrêter le moteur IA local");
    fireEvent.click(within(dialog).getByRole("button", { name: "Désinstaller" }));

    expect(ipc.uninstall).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("LocaMail a été désinstallé.")).toBeVisible();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("annuler la désinstallation ne déclenche jamais uninstall", async () => {
    render(<Settings />);
    fireEvent.click(screen.getByRole("button", { name: "Désinstaller LocaMail" }));
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Annuler" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(ipc.uninstall).not.toHaveBeenCalled();
  });

  it("ne mentionne plus de statistiques d'usage : seul le ping d'installation reste (LOT-V2-24)", () => {
    render(<Settings />);
    expect(screen.queryByText(/tableau de bord/)).toBeNull();
    expect(screen.queryByText(/Statistiques d'usage/)).toBeNull();
    // Un seul switch dans Réglages : le ping d'installation (LOT-V2-14).
    expect(screen.getAllByRole("switch")).toHaveLength(1);
  });

  // --- LOT-V2-14 : ping d'installation anonyme, opt-in (REQ-040) -----------

  it("le ping d'installation est désactivé par défaut et n'envoie rien", async () => {
    render(<Settings />);
    const toggle = await screen.findByRole("switch", {
      name: "Signaler mon installation (anonyme)",
    });
    expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(ipc.reportInstallPing).not.toHaveBeenCalled();
    // Revue LOT-V2-14 M-01 : le libellé nomme le seul envoi réseau.
    expect(
      screen.getByText(/un comptage anonyme de votre installation à locamail\.fr/),
    ).toBeVisible();
  });

  it("activer le ping d'installation bascule l'opt-in et déclenche une tentative", async () => {
    render(<Settings />);
    const toggle = await screen.findByRole("switch", {
      name: "Signaler mon installation (anonyme)",
    });

    fireEvent.click(toggle);

    expect(ipc.setTelemetrySetting).toHaveBeenCalledWith(true);
    await screen.findByText("Activé", { selector: '[data-testid="install-ping-state"]' });
    expect(ipc.reportInstallPing).toHaveBeenCalledTimes(1);
  });

  // --- LOT-V2-16 : lien vers la politique de confidentialité (REQ-045) ------

  it("« Lire la politique de confidentialité » appelle open_privacy_policy sans argument", async () => {
    ipc.openPrivacyPolicy.mockResolvedValue(null);
    render(<Settings />);

    fireEvent.click(screen.getByRole("button", { name: "Lire la politique de confidentialité" }));

    await waitFor(() => expect(ipc.openPrivacyPolicy).toHaveBeenCalledTimes(1));
    expect(ipc.openPrivacyPolicy).toHaveBeenCalledWith();
  });

  it("un échec d'ouverture affiche le message (avec l'adresse)", async () => {
    ipc.openPrivacyPolicy.mockRejectedValue({
      kind: "config",
      message:
        "Impossible d'ouvrir le navigateur. La politique est consultable sur https://locamail.fr/confidentialite.",
    });
    render(<Settings />);

    fireEvent.click(screen.getByRole("button", { name: "Lire la politique de confidentialité" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "https://locamail.fr/confidentialite",
    );
  });

  // --- LOT-V2-09, étape 3 : « Relancer l'analyse de style » (REQ-033/036) ---

  it("« Relancer l'analyse de style » appelle start_style_analysis, jamais automatiquement", async () => {
    ipc.startStyleAnalysis.mockResolvedValue({ status: "running", done: 0, total: 300 });
    render(<Settings />);

    expect(ipc.startStyleAnalysis).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Relancer l'analyse de style" }));

    expect(ipc.startStyleAnalysis).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("Analyse de style relancée.")).toBeVisible();
  });

  it("affiche la progression n/300 pendant la relance (AC-V2-056)", async () => {
    ipc.startStyleAnalysis.mockResolvedValue({ status: "running", done: 0, total: 300 });
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "running", done: 30, total: 300 });
    render(<Settings />);

    fireEvent.click(screen.getByRole("button", { name: "Relancer l'analyse de style" }));

    expect(await screen.findByText("30 / 300 mails envoyés étudiés")).toBeVisible();
  });

  it("erreur de relance : message affiché", async () => {
    ipc.startStyleAnalysis.mockRejectedValue({
      kind: "engine",
      message: "Moteur IA indisponible.",
    });
    render(<Settings />);

    fireEvent.click(screen.getByRole("button", { name: "Relancer l'analyse de style" }));
    expect(await screen.findByText("Moteur IA indisponible.")).toBeVisible();
  });

  it("après un échec, seul « Réessayer » est proposé (revue LOT-V2-24c, L-02)", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({
      status: "failed",
      message: "Reconnexion à Gmail nécessaire.",
    });
    render(<Settings />);

    expect(await screen.findByRole("button", { name: "Réessayer" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Relancer l'analyse de style" })).toBeNull();
    expect(screen.getByRole("alert")).toHaveTextContent("Reconnexion à Gmail nécessaire.");
  });
});
