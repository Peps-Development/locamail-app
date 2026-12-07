import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { InstallState, PreflightReport } from "@/ipc";

const m = vi.hoisted(() => ({
  runPreflight: vi.fn(),
  startInstall: vi.fn(),
  getInstallState: vi.fn(),
  exportLogs: vi.fn(),
  onInstallProgress: vi.fn(),
}));

vi.mock("@/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/ipc")>()),
  ...m,
}));

const { default: Onboarding } = await import("./Onboarding");

const NOT_IMPLEMENTED = { kind: "not_implemented", message: "Pas encore implémenté." };

const OK_REPORT: PreflightReport = {
  arch_ok: true,
  macos_ok: true,
  ram_gb: 16,
  ram_ok: true,
  free_disk_gb: 120,
  disk_ok: true,
  filevault_ok: true,
  blocking: [],
};

const st = (
  step: InstallState["step"],
  status: InstallState["status"],
  progress_pct = 0,
  message = "",
): InstallState => ({ step, status, progress_pct, message });

let emit: (s: InstallState) => void = () => {};
const unlisten = vi.fn();

function deferred<T>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

const steps = () => within(screen.getByRole("list", { name: "Étapes de l'installation" }));
const stepStatus = (label: string) =>
  steps().getByText(label).closest("li")?.getAttribute("data-status");

beforeEach(() => {
  vi.clearAllMocks();
  m.runPreflight.mockResolvedValue(OK_REPORT);
  m.getInstallState.mockResolvedValue(st("preflight", "pending"));
  m.startInstall.mockRejectedValue(NOT_IMPLEMENTED);
  m.exportLogs.mockRejectedValue(NOT_IMPLEMENTED);
  m.onInstallProgress.mockImplementation(async (cb: (s: InstallState) => void) => {
    emit = cb;
    return unlisten;
  });
});

describe("Onboarding — installation", () => {
  it("clic « Installer mon IA locale » : 6 étapes en progression puis test final au vert (REQ-002)", async () => {
    const fin = deferred<InstallState>();
    m.startInstall.mockReturnValue(fin.promise);
    render(<Onboarding />);
    expect(await screen.findByText("Ce Mac remplit toutes les conditions.")).toBeVisible();
    expect(steps().getAllByRole("listitem")).toHaveLength(6);

    fireEvent.click(screen.getByRole("button", { name: "Installer mon IA locale" }));
    expect(await screen.findByRole("button", { name: "Installation en cours…" })).toBeDisabled();
    expect(m.startInstall).toHaveBeenCalledTimes(1);

    act(() => emit(st("model", "running", 40, "Téléchargement du modèle : 40 %")));
    expect(stepStatus("Vérification de ce Mac")).toBe("done");
    expect(stepStatus("Démarrage du moteur IA")).toBe("done");
    expect(stepStatus("Téléchargement du modèle")).toBe("running");
    expect(stepStatus("Test final de l'IA")).toBe("pending");
    expect(screen.getByText("Téléchargement du modèle : 40 %")).toBeVisible();
    expect(
      screen.getByRole("progressbar", { name: "Progression de l'étape en cours" }),
    ).toHaveAttribute("aria-valuenow", "40");
    expect(screen.queryByText("Test final réussi : l'IA répond correctement.")).toBeNull();

    act(() => emit(st("inference_test", "done", 100, "Réponse JSON valide.")));
    expect(stepStatus("Test final de l'IA")).toBe("done");
    expect(screen.getByText("Test final réussi : l'IA répond correctement.")).toBeVisible();

    await act(async () => fin.resolve(st("gpu", "done", 100, "GPU OK.")));
    expect(await screen.findByText("Votre IA est installée")).toBeVisible();
    for (const li of steps().getAllByRole("listitem")) {
      expect(li).toHaveAttribute("data-status", "done");
    }
    expect(
      screen.getByRole("progressbar", { name: "Progression de l'installation" }),
    ).toHaveAttribute("aria-valuenow", "100");
    const success = document.querySelector('[data-state="success"]');
    expect(success).not.toBeNull();
    // Token sémantique « succès » (F8), pas la couleur primaire.
    expect(success?.className).toContain("bg-success-muted");
  });

  it("Mac incompatible (RAM 8 Go) : blocage chiffré, bouton inopérant, rien téléchargé (REQ-001)", async () => {
    m.runPreflight.mockResolvedValue({
      ...OK_REPORT,
      ram_gb: 8,
      ram_ok: false,
      blocking: [{ code: "ram", required: "16 Go", actual: "8 Go" }],
    });
    render(<Onboarding />);
    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent("Ce Mac ne peut pas accueillir l'IA locale");
    expect(alerte).toHaveTextContent("Mémoire vive");
    expect(alerte).toHaveTextContent("Requis : 16 Go · Ce Mac : 8 Go");
    expect(alerte).toHaveTextContent("Rien n'a été téléchargé");

    const bouton = screen.getByRole("button", { name: "Installer mon IA locale" });
    expect(bouton).toBeDisabled();
    fireEvent.click(bouton);
    expect(m.startInstall).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Vérifier à nouveau" })).toBeEnabled();
    expect(document.body.textContent).not.toMatch(/terminal|sudo|brew/i);
  });

  it("blocages disque et FileVault affichés avec valeurs et conseil", async () => {
    m.runPreflight.mockResolvedValue({
      ...OK_REPORT,
      blocking: [
        { code: "disk", required: "15 Go", actual: "12 Go" },
        { code: "file_vault", required: "activé", actual: "désactivé" },
      ],
    });
    render(<Onboarding />);
    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent("Requis : 15 Go · Ce Mac : 12 Go");
    expect(alerte).toHaveTextContent("Requis : activé · Ce Mac : désactivé");
    expect(alerte).toHaveTextContent("Activez FileVault");
  });

  it("reprise après relance : état affiché via get_install_state (US-03)", async () => {
    m.getInstallState.mockResolvedValue(st("alias", "pending", 0, "En attente de reprise."));
    render(<Onboarding />);
    expect(await screen.findByText("Installation déjà commencée")).toBeVisible();
    expect(screen.getByRole("button", { name: "Reprendre l'installation" })).toBeEnabled();
    expect(stepStatus("Téléchargement du modèle")).toBe("done");
    expect(stepStatus("Préparation du modèle")).toBe("pending");
  });

  it("VRAM < 95 % : avertissement « performances réduites » + suggestion (REQ-005)", async () => {
    m.getInstallState.mockResolvedValue(
      st("gpu", "done", 100, "Performances réduites : 82 % du modèle en VRAM."),
    );
    render(<Onboarding />);
    expect(await screen.findByText("Performances réduites")).toBeVisible();
    expect(screen.getByText(/profil de modèle plus léger/)).toBeVisible();
  });

  it("échec moteur : message + « Exporter les logs » qui affiche le chemin (REQ-002 crit. 2)", async () => {
    m.startInstall.mockRejectedValue({ kind: "engine", message: "Le moteur IA ne démarre pas." });
    m.exportLogs.mockResolvedValue("/Users/x/Desktop/locamail-logs.txt");
    render(<Onboarding />);
    await screen.findByText("Ce Mac remplit toutes les conditions.");
    fireEvent.click(screen.getByRole("button", { name: "Installer mon IA locale" }));

    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent("L'installation n'a pas abouti");
    expect(alerte).toHaveTextContent("Le moteur IA ne démarre pas.");
    expect(screen.getByRole("button", { name: "Relancer l'installation" })).toBeEnabled();

    fireEvent.click(within(alerte).getByRole("button", { name: "Exporter les logs" }));
    expect(await screen.findByText("/Users/x/Desktop/locamail-logs.txt")).toBeVisible();
  });

  it("étape en échec reçue par événement : bouton d'export présent", async () => {
    const fin = deferred<InstallState>();
    m.startInstall.mockReturnValue(fin.promise);
    render(<Onboarding />);
    await screen.findByText("Ce Mac remplit toutes les conditions.");
    fireEvent.click(screen.getByRole("button", { name: "Installer mon IA locale" }));
    await screen.findByRole("button", { name: "Installation en cours…" });
    act(() => emit(st("engine", "failed", 0, "Le moteur IA ne répond pas.")));
    expect(stepStatus("Démarrage du moteur IA")).toBe("failed");
    expect(
      within(screen.getByRole("alert")).getByRole("button", { name: "Exporter les logs" }),
    ).toBeVisible();
  });

  it("commandes non implémentées : « Pas encore disponible », sans alerte, désabonnement au démontage", async () => {
    m.runPreflight.mockRejectedValue(NOT_IMPLEMENTED);
    m.getInstallState.mockRejectedValue(NOT_IMPLEMENTED);
    const { unmount } = render(<Onboarding />);
    expect((await screen.findAllByText("Pas encore disponible")).length).toBeGreaterThan(0);
    expect(screen.queryByRole("alert")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Installer mon IA locale" }));
    await screen.findAllByText("Pas encore disponible");
    expect(m.startInstall).not.toHaveBeenCalled();
    unmount();
    expect(unlisten).toHaveBeenCalled();
  });

  it("messages Rust rendus en texte brut", async () => {
    m.getInstallState.mockResolvedValue(st("model", "running", 10, "<b>x</b>"));
    const { container } = render(<Onboarding />);
    expect(await screen.findByText("<b>x</b>")).toBeVisible();
    expect(container.querySelector("b")).toBeNull();
  });
});

describe("Onboarding — hotfix LOT-V2-03b (régressions réintégrées, re-revue LOT-V2-03c/03d)", () => {
  it("IA déjà installée mais espace disque devenu insuffisant : jamais de verdict de préflight échoué, juste « Votre IA est installée »", async () => {
    m.getInstallState.mockResolvedValue(st("gpu", "done", 100, "GPU OK."));
    m.runPreflight.mockResolvedValue({
      ...OK_REPORT,
      free_disk_gb: 2,
      disk_ok: false,
      blocking: [{ code: "disk", required: "15 Go", actual: "2 Go" }],
    });

    render(<Onboarding />);
    expect(await screen.findByText("Votre IA est installée")).toBeVisible();
    expect(screen.queryByText("Ce Mac ne peut pas accueillir l'IA locale")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    // L'étape 1 a disparu (installation déjà faite) : plus aucun bouton
    // d'installation — le clic 2/3 vit désormais sur un autre onglet
    // (`ConnectGmail.tsx`, hotfix LOT-V2-03d), hors scope de cet écran.
    expect(screen.queryByRole("button", { name: "Installer mon IA locale" })).toBeNull();
  });

  it("course entre préflight (rapide) et get_install_state (lent) : jamais de bandeau bloquant avant de savoir que l'IA est déjà installée (re-revue H-01)", async () => {
    const installDeferred = deferred<InstallState>();
    m.getInstallState.mockReturnValue(installDeferred.promise);
    m.runPreflight.mockResolvedValue({
      ...OK_REPORT,
      free_disk_gb: 2,
      disk_ok: false,
      blocking: [{ code: "disk", required: "15 Go", actual: "2 Go" }],
    });

    render(<Onboarding />);

    // Le préflight (syscall disque) a eu le temps de répondre ; l'IA n'a
    // elle, pas la moindre réponse de `get_install_state` (déchiffrement
    // SQLCipher, délibérément en attente ici) — exactement la fenêtre de
    // course décrite par la revue.
    await waitFor(() => expect(m.runPreflight).toHaveBeenCalled());
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(screen.queryByText("Ce Mac ne peut pas accueillir l'IA locale")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();

    await act(async () => installDeferred.resolve(st("gpu", "done", 100, "GPU OK.")));
    expect(await screen.findByText("Votre IA est installée")).toBeVisible();
    expect(screen.queryByText("Ce Mac ne peut pas accueillir l'IA locale")).toBeNull();
  });
});

describe("Onboarding — onInstalled (hotfix LOT-V2-03d, les onglets SONT les étapes)", () => {
  it("invoqué une fois l'installation terminée via un clic (REQ-033) — bascule l'app sur l'onglet Connexion Gmail", async () => {
    const fin = deferred<InstallState>();
    m.startInstall.mockReturnValue(fin.promise);
    const onInstalled = vi.fn();
    render(<Onboarding onInstalled={onInstalled} />);
    await screen.findByText("Ce Mac remplit toutes les conditions.");

    fireEvent.click(screen.getByRole("button", { name: "Installer mon IA locale" }));
    expect(onInstalled).not.toHaveBeenCalled();

    await act(async () => fin.resolve(st("gpu", "done", 100, "GPU OK.")));
    expect(await screen.findByText("Votre IA est installée")).toBeVisible();
    expect(onInstalled).toHaveBeenCalledTimes(1);
  });

  it("jamais invoqué au montage d'une IA déjà installée (reprise) : revisiter cet onglet ne fait jamais rebondir ailleurs", async () => {
    m.getInstallState.mockResolvedValue(st("gpu", "done", 100, "GPU OK."));
    const onInstalled = vi.fn();
    render(<Onboarding onInstalled={onInstalled} />);
    expect(await screen.findByText("Votre IA est installée")).toBeVisible();
    expect(onInstalled).not.toHaveBeenCalled();
  });
});
