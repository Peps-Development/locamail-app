import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
/** Écouteurs Tauri enregistrés par nom d'événement (hotfix LOT-V2-03c, pour
 * déclencher `simulation://progress` à la main dans les tests). */
const listeners: Record<string, (event: { payload: unknown }) => void> = {};
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (event: string, cb: (e: { payload: unknown }) => void) => {
    listeners[event] = cb;
    return Promise.resolve(() => {
      delete listeners[event];
    });
  },
}));

const { default: App } = await import("./App");

const NOT_IMPLEMENTED = { kind: "not_implemented", message: "Pas encore implémenté." };

/** Toutes les commandes renvoient `not_implemented` sauf celles surchargées. */
function mockCommands(overrides: Record<string, () => Promise<unknown>> = {}) {
  invoke.mockImplementation((cmd: string) =>
    overrides[cmd] ? overrides[cmd]() : Promise.reject(NOT_IMPLEMENTED),
  );
}

/** Jeu de commandes standard pour atteindre directement l'étape 3 (IA
 * installée, Gmail déjà connecté, jamais récupéré). */
function readyForStep3(run_mini_simulation: () => Promise<unknown>) {
  return {
    get_install_state: async () => ({
      step: "gpu",
      status: "done",
      progress_pct: 100,
      message: "Installation terminée.",
    }),
    get_account: async () => ({ email: "moi@gmail.com", status: "connected" }),
    get_classifications: async () => [],
    run_mini_simulation,
  };
}

const nav = () => screen.getByRole("navigation", { name: "Navigation principale" });

function deferred<T>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

describe("App — shell & navigation", () => {
  beforeEach(() => {
    invoke.mockReset();
    for (const k of Object.keys(listeners)) delete listeners[k];
    mockCommands();
  });

  it("ouvre l'installation quand l'état est inconnu (commandes non implémentées)", async () => {
    render(<App />);
    expect(await screen.findByRole("heading", { level: 1, name: "Installation" })).toBeVisible();
    expect(within(nav()).getByRole("button", { name: "Installation" })).toHaveAttribute(
      "aria-current",
      "page",
    );
  });

  it("change d'écran au clic dans la barre latérale", async () => {
    render(<App />);
    await screen.findByRole("heading", { level: 1, name: "Installation" });

    fireEvent.click(within(nav()).getByRole("button", { name: "Connexion Gmail" }));
    expect(screen.getByRole("heading", { level: 1, name: "Connexion Gmail" })).toBeVisible();

    fireEvent.click(within(nav()).getByRole("button", { name: "Tableau de bord" }));
    expect(screen.getByRole("heading", { level: 1, name: "Tableau de bord" })).toBeVisible();
  });

  // Hotfix LOT-V2-03e (constat utilisateur) : « Règles » et « Journal »
  // retirés de la barre latérale (4 onglets au lieu de 6) — « Journal »
  // (historique, pause, exclusion) devient une section de « Réglages »,
  // affichée avec le contenu RGPD préexistant sur le même écran.
  it("affiche les 4 écrans M0+M1 dans la barre latérale et navigue vers Réglages (journal + RGPD)", async () => {
    render(<App />);
    await screen.findByRole("heading", { level: 1, name: "Installation" });
    const items = within(nav()).getAllByRole("button");
    expect(items.map((item) => item.textContent)).toEqual([
      "Installation",
      "Connexion Gmail",
      "Tableau de bord",
      "Réglages",
    ]);

    fireEvent.click(within(nav()).getByRole("button", { name: "Réglages" }));
    expect(screen.getByRole("heading", { level: 1, name: "Réglages" })).toBeVisible();
    expect(within(nav()).getByRole("button", { name: "Réglages" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    // LOT-23.12 : écran réel (RGPD + désinstallation).
    expect(await screen.findByRole("button", { name: "Exporter mes données" })).toBeVisible();
    // LOT-23.11 : écran réel (historique, pause, exclusion), désormais niché
    // ici (hotfix LOT-V2-03e) au lieu d'un onglet séparé.
    expect(await screen.findByRole("heading", { name: "Historique des actions" })).toBeVisible();
  });

  it("est navigable au clavier (boutons natifs focalisables)", async () => {
    render(<App />);
    await screen.findByRole("heading", { level: 1, name: "Installation" });
    const items = within(nav()).getAllByRole("button");
    expect(items).toHaveLength(4);
    for (const item of items) {
      expect(item.tagName).toBe("BUTTON");
      expect(item).toHaveAttribute("type", "button");
      expect(item).not.toHaveAttribute("tabindex", "-1");
    }
    items[1].focus();
    expect(items[1]).toHaveFocus();
  });

  it("affiche « Pas encore disponible » (pas d'alerte) pour une erreur not_implemented", async () => {
    render(<App />);
    expect((await screen.findAllByText("Pas encore disponible")).length).toBeGreaterThan(0);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("affiche une vraie erreur typée en alerte avec son message FR", async () => {
    mockCommands({
      get_install_state: () =>
        Promise.reject({ kind: "engine", message: "Le moteur IA ne répond pas." }),
    });
    render(<App />);
    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent("Le moteur IA ne répond pas.");
    expect(within(alerte).getByRole("button", { name: "Réessayer" })).toBeVisible();
  });

  it("IA déjà installée mais jamais connectée : ouvre directement l'onglet Connexion Gmail, pas l'écran de reconnexion autonome (hotfix LOT-V2-03d)", async () => {
    mockCommands({
      get_install_state: async () => ({
        step: "gpu",
        status: "done",
        progress_pct: 100,
        message: "Installation terminée.",
      }),
      get_account: async () => ({ email: null, status: "disconnected" }),
      get_classifications: async () => [],
    });
    render(<App />);
    expect(await screen.findByRole("heading", { level: 1, name: "Connexion Gmail" })).toBeVisible();
    expect(within(nav()).getByRole("button", { name: "Installation" })).not.toHaveAttribute(
      "aria-current",
    );
    expect(await screen.findByRole("button", { name: "Connecter ma boîte" })).toBeVisible();
    // Jamais l'écran de reconnexion autonome (bouton différent) pour une
    // première connexion : constat utilisateur, c'était un cul-de-sac.
    expect(screen.queryByRole("button", { name: "Reconnecter ma boîte" })).toBeNull();
  });

  it("installation puis connexion puis récupération enchaînent automatiquement les onglets jusqu'au tableau de bord (hotfix LOT-V2-03d, H2 non renoncé)", async () => {
    const fin = deferred<unknown>();
    mockCommands({
      get_install_state: async () => ({
        step: "preflight",
        status: "pending",
        progress_pct: 0,
        message: "",
      }),
      get_account: async () => ({ email: null, status: "disconnected" }),
      get_classifications: async () => [],
      run_preflight: async () => ({
        arch_ok: true,
        macos_ok: true,
        ram_gb: 16,
        ram_ok: true,
        free_disk_gb: 120,
        disk_ok: true,
        filevault_ok: true,
        blocking: [],
      }),
      start_install: () => fin.promise,
      connect_gmail: async () => ({ email: "moi@gmail.com", status: "connected" }),
      run_mini_simulation: async () => ({ count: 0, items: [], gmail_writes: 0 }),
    });
    render(<App />);

    // Clic 1/3 : installer. L'onglet actif reste « Installation » tant que
    // ce n'est pas terminé.
    expect(await screen.findByRole("heading", { level: 1, name: "Installation" })).toBeVisible();
    fireEvent.click(await screen.findByRole("button", { name: "Installer mon IA locale" }));
    expect(screen.getByRole("heading", { level: 1, name: "Installation" })).toBeVisible();

    // Terminé → bascule automatiquement sur l'onglet Connexion Gmail.
    await act(async () =>
      fin.resolve({ step: "gpu", status: "done", progress_pct: 100, message: "GPU OK." }),
    );
    expect(await screen.findByRole("heading", { level: 1, name: "Connexion Gmail" })).toBeVisible();
    expect(within(nav()).getByRole("button", { name: "Installation" })).toHaveTextContent(
      "Installation",
    );

    // Clic 2/3 : connecter — reste sur le même onglet, révèle le clic 3/3.
    fireEvent.click(await screen.findByRole("button", { name: "Connecter ma boîte" }));

    // Clic 3/3 : récupérer — bascule automatiquement sur le tableau de bord.
    fireEvent.click(await screen.findByRole("button", { name: "Récupérer mes mails" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Tableau de bord" })).toBeVisible();
  });

  it("coche la progression dans la barre latérale pour les étapes terminées (hotfix LOT-V2-03d)", async () => {
    mockCommands(readyForStep3(async () => ({ count: 0, items: [], gmail_writes: 0 })));
    render(<App />);
    await screen.findByRole("heading", { level: 1, name: "Connexion Gmail" });
    const installationItem = within(nav()).getByRole("button", { name: /Installation/ });
    expect(installationItem.querySelector("svg")).not.toBeNull();
  });

  it("ouvre directement le tableau de bord quand tout est prêt, en texte brut", async () => {
    mockCommands({
      get_install_state: async () => ({
        step: "gpu",
        status: "done",
        progress_pct: 100,
        message: "Installation terminée.",
      }),
      get_account: async () => ({ email: "a@client.fr", status: "connected" }),
      get_classifications: async () => [
        {
          gmail_id: "1",
          sender: "x@y.fr",
          subject: "<img src=x onerror=alert(1)>",
          date: "2026-09-25T08:00:00Z",
          classification: {
            category: "urgent",
            confidence: 0.92,
            summary: "<b>gras</b>",
            actions: [],
            needs_reply: true,
          },
        },
      ],
    });
    const { container } = render(<App />);
    expect(await screen.findByRole("heading", { level: 1, name: "Tableau de bord" })).toBeVisible();
    expect(await screen.findByText("<img src=x onerror=alert(1)>")).toBeVisible();
    expect(screen.getByText("<b>gras</b>")).toBeVisible();
    expect(screen.getByText("Urgent")).toBeVisible();
    expect(container.querySelector("img, b")).toBeNull();
  });

  describe("récupération en tâche de fond visible (hotfix LOT-V2-03c, constat utilisateur)", () => {
    it("clic 3 : bascule immédiatement sur le tableau de bord, qui affiche la progression en direct", async () => {
      let resolveSim!: (r: unknown) => void;
      mockCommands(readyForStep3(() => new Promise((resolve) => (resolveSim = resolve))));
      render(<App />);

      fireEvent.click(await screen.findByRole("button", { name: "Récupérer mes mails" }));
      expect(
        await screen.findByRole("heading", { level: 1, name: "Tableau de bord" }),
      ).toBeVisible();
      expect(screen.getByRole("button", { name: "Actualisation en cours…" })).toBeDisabled();

      await waitFor(() => expect(listeners["simulation://progress"]).toBeDefined());
      act(() => listeners["simulation://progress"]!({ payload: { processed: 12, total: 26 } }));
      expect(await screen.findByText("12 / 26 mails · 46 %")).toBeVisible();

      await act(async () => resolveSim({ count: 12, items: [], gmail_writes: 0 }));
      expect(await screen.findByTestId("gmail-writes")).toBeVisible();
    });

    it("naviguer vers un autre onglet pendant le run puis y revenir : aucun nouveau clic requis, l'état réel est affiché (hotfix LOT-V2-03d)", async () => {
      let resolveSim!: (r: unknown) => void;
      mockCommands(readyForStep3(() => new Promise((resolve) => (resolveSim = resolve))));
      render(<App />);

      fireEvent.click(await screen.findByRole("button", { name: "Récupérer mes mails" }));
      await screen.findByRole("heading", { level: 1, name: "Tableau de bord" });

      // Onglet « Installation » : le clic 3/3 vit désormais sur l'onglet
      // Connexion Gmail, pas ici — seul l'indicateur compact de la barre
      // latérale signale le run en arrière-plan (M-01 : pas de barre
      // complète en double sur cet onglet).
      fireEvent.click(within(nav()).getByRole("button", { name: "Installation" }));
      expect(await screen.findByText("Votre IA est installée")).toBeVisible();
      expect(screen.getByTestId("sidebar-retrieval-indicator")).toHaveTextContent("Préparation…");

      // Onglet « Connexion Gmail » : affiche sa propre barre complète,
      // bouton désactivé — jamais de nouveau clic requis — et plus
      // d'indicateur compact en double (M-01).
      fireEvent.click(within(nav()).getByRole("button", { name: "Connexion Gmail" }));
      expect(
        await screen.findByRole("button", { name: "Récupération et classement en cours…" }),
      ).toBeDisabled();
      expect(screen.queryByRole("button", { name: "Récupérer mes mails" })).toBeNull();
      expect(screen.queryByTestId("sidebar-retrieval-indicator")).toBeNull();

      await act(async () => resolveSim({ count: 0, items: [], gmail_writes: 0 }));
      expect(await screen.findByText("Mails récupérés")).toBeVisible();
      expect(screen.queryByTestId("sidebar-retrieval-indicator")).toBeNull();
    });

    it("échec de la récupération : message affiché sur le tableau de bord, « Réessayer » relance avec succès", async () => {
      const runMiniSimulation = vi
        .fn()
        .mockRejectedValueOnce({ kind: "gmail", message: "Gmail injoignable." })
        .mockResolvedValueOnce({ count: 0, items: [], gmail_writes: 0 });
      mockCommands(readyForStep3(runMiniSimulation));
      render(<App />);

      fireEvent.click(await screen.findByRole("button", { name: "Récupérer mes mails" }));
      await screen.findByRole("heading", { level: 1, name: "Tableau de bord" });

      const alerte = await screen.findByRole("alert");
      expect(alerte).toHaveTextContent("Gmail injoignable.");
      fireEvent.click(within(alerte).getByRole("button", { name: "Réessayer" }));
      expect(await screen.findByTestId("gmail-writes")).toBeVisible();
    });
  });
});
