import {
  act,
  fireEvent,
  render as rtlRender,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AccountInfo, SimulationResult, WriteGate } from "@/ipc";

vi.mock("@/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/ipc")>()),
  connectGmail: vi.fn(),
  disconnectGmail: vi.fn(),
  getAccount: vi.fn(),
  getClassifications: vi.fn(),
  getWriteGate: vi.fn(),
  runMiniSimulation: vi.fn(),
  onSimulationProgress: vi.fn(),
  // LOT-V2-09b : deuxième barre (analyse de style) après la récupération.
  getStyleAnalysisState: vi.fn(),
  onStyleProgress: vi.fn(),
}));

const ipc = await import("@/ipc");
const { default: ConnectGmail } = await import("./ConnectGmail");
const { RetrievalProvider, useRetrieval } = await import("@/lib/retrieval");
const m = vi.mocked(ipc);

/**
 * Sonde de test (re-revue) : simule le bouton « Actualiser » du tableau de
 * bord, qui partage le même `RetrievalProvider` que cet écran — sert à
 * déclencher un 2ᵉ run (ou plus) sans passer par `Dashboard.tsx`, pour
 * prouver que ni le bandeau REQ-036 (H-01) ni la barre de progression
 * (nouveau High) ne dépendent du nombre de runs déjà réussis.
 */
function ActualiserProbe() {
  const { start } = useRetrieval();
  return <button onClick={start}>Actualiser (sonde de test)</button>;
}

const DISCONNECTED: AccountInfo = { email: null, status: "disconnected" };
const CONNECTED: AccountInfo = { email: "a@client.fr", status: "connected" };
const NOT_IMPL = { kind: "not_implemented", message: "Pas encore implémenté." };
const NEVER_RUN: WriteGate = {
  simulation_count: 0,
  simulation_validated: false,
  writing_unlocked: false,
};

/**
 * Enveloppe systématique par `RetrievalProvider` (hotfix LOT-V2-03d) : cet
 * écran porte désormais le clic 3/3 (récupération) et lit l'état partagé via
 * `useRetrieval()`, qui lève une erreur hors provider.
 */
function render(ui: Parameters<typeof rtlRender>[0]) {
  return rtlRender(<RetrievalProvider>{ui}</RetrievalProvider>);
}

beforeEach(() => {
  vi.resetAllMocks();
  m.getAccount.mockResolvedValue(DISCONNECTED);
  m.getClassifications.mockResolvedValue([]);
  m.getWriteGate.mockResolvedValue(NEVER_RUN);
  m.runMiniSimulation.mockRejectedValue(NOT_IMPL);
  m.onSimulationProgress.mockResolvedValue(vi.fn());
  m.getStyleAnalysisState.mockResolvedValue({ status: "not_started" });
  m.onStyleProgress.mockResolvedValue(vi.fn());
});

describe("ConnectGmail — connexion (REQ-008 V2 : tout compte Gmail, REQ-010)", () => {
  it("connecte la boîte en un clic et affiche l'adresse", async () => {
    m.connectGmail.mockResolvedValue({
      email: "a@client.fr",
      status: "connected",
    });
    render(<ConnectGmail />);
    fireEvent.click(await screen.findByRole("button", { name: "Connecter ma boîte" }));
    expect(m.connectGmail).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("a@client.fr")).toBeVisible();
    expect(screen.getByRole("button", { name: "Déconnecter" })).toBeVisible();
  });

  it("invalid_grant → « Reconnecter ma boîte » sans afficher le détail technique", async () => {
    m.connectGmail
      .mockRejectedValueOnce({ kind: "oauth", message: "invalid_grant: token ya29.SECRET" })
      .mockResolvedValueOnce({ email: "a@client.fr", status: "connected" });
    render(<ConnectGmail />);
    fireEvent.click(await screen.findByRole("button", { name: "Connecter ma boîte" }));
    const reco = await screen.findByRole("button", { name: "Reconnecter ma boîte" });
    expect(screen.queryByText(/ya29|invalid_grant/)).toBeNull();
    fireEvent.click(reco);
    expect(await screen.findByText("a@client.fr")).toBeVisible();
  });

  it("échec OAuth générique (ni invalid_grant) : jamais le détail technique brut (M2)", async () => {
    m.connectGmail.mockRejectedValue({
      kind: "oauth",
      message: "access_denied: state mismatch, raw provider payload {secret: 1}",
    });
    render(<ConnectGmail />);
    fireEvent.click(await screen.findByRole("button", { name: "Connecter ma boîte" }));
    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent("La connexion à Google n'a pas abouti. Réessayez.");
    expect(screen.queryByText(/access_denied|state mismatch|secret/)).toBeNull();
    expect(screen.getByRole("button", { name: "Connecter ma boîte" })).toBeEnabled();
  });

  it("compte au statut needs_reconnect au chargement → écran de reconnexion", async () => {
    m.getAccount.mockResolvedValue({
      email: "a@client.fr",
      status: "needs_reconnect",
    });
    render(<ConnectGmail />);
    expect(await screen.findByRole("button", { name: "Reconnecter ma boîte" })).toBeVisible();
    expect(screen.getByRole("alert")).toHaveTextContent("Reconnexion nécessaire");
  });

  it("needs_reconnect : clic sur « Reconnecter ma boîte » → connected fait disparaître l'écran de reconnexion (LOT-22.2)", async () => {
    m.getAccount.mockResolvedValue({
      email: "a@client.fr",
      status: "needs_reconnect",
    });
    m.connectGmail.mockResolvedValue({
      email: "a@client.fr",
      status: "connected",
    });
    render(<ConnectGmail />);
    fireEvent.click(await screen.findByRole("button", { name: "Reconnecter ma boîte" }));
    expect(m.connectGmail).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("a@client.fr")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Reconnecter ma boîte" })).toBeNull();
    expect(screen.queryByText(/opération n'est effectuée/)).toBeNull();
  });

  it("compte @gmail.com grand public accepté (V2, REQ-009 retiré)", async () => {
    m.connectGmail.mockResolvedValue({ email: "moi@gmail.com", status: "connected" });
    render(<ConnectGmail />);
    fireEvent.click(await screen.findByRole("button", { name: "Connecter ma boîte" }));
    expect(await screen.findByText("moi@gmail.com")).toBeVisible();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("aucun import de config avant la connexion (REQ-007 retiré)", async () => {
    render(<ConnectGmail />);
    expect(await screen.findByRole("button", { name: "Connecter ma boîte" })).toBeEnabled();
    expect(screen.queryByText(/configuration/i)).toBeNull();
  });

  it("déconnecte la boîte", async () => {
    m.getAccount.mockResolvedValue({
      email: "a@client.fr",
      status: "connected",
    });
    m.disconnectGmail.mockResolvedValue(null);
    render(<ConnectGmail />);
    fireEvent.click(await screen.findByRole("button", { name: "Déconnecter" }));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Connecter ma boîte" })).toBeVisible(),
    );
    expect(screen.queryByText("a@client.fr")).toBeNull();
  });

  it("connect_gmail non implémenté → « Pas encore disponible », pas d'alerte", async () => {
    m.connectGmail.mockRejectedValue(NOT_IMPL);
    render(<ConnectGmail />);
    fireEvent.click(await screen.findByRole("button", { name: "Connecter ma boîte" }));
    expect(await screen.findByText("Pas encore disponible")).toBeVisible();
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("ConnectGmail — clic 3/3 récupérer mes mails (hotfix LOT-V2-03d, revue LOT-V2-03c H-02 non renoncé)", () => {
  it("boîte déjà connectée, jamais récupéré : le clic 3/3 apparaît, annoncé et focalisé (M3)", async () => {
    m.getAccount.mockResolvedValue(CONNECTED);
    render(<ConnectGmail />);
    const etape3 = await screen.findByText("Étape 3 sur 3 · Récupérer mes mails");
    // Le focus est posé par un effet passif, après le rendu de l'étape.
    await vi.waitFor(() => expect(etape3).toHaveFocus());
    expect(etape3).toHaveAttribute("role", "status");
    expect(screen.getByRole("button", { name: "Récupérer mes mails" })).toBeVisible();
  });

  it("clic sur « Récupérer mes mails » : démarre le run partagé et invoque onRetrieved immédiatement (bascule tableau de bord)", async () => {
    m.getAccount.mockResolvedValue(CONNECTED);
    m.runMiniSimulation.mockResolvedValue({ count: 0, items: [], gmail_writes: 0 });
    const onRetrieved = vi.fn();
    render(<ConnectGmail onRetrieved={onRetrieved} />);
    fireEvent.click(await screen.findByRole("button", { name: "Récupérer mes mails" }));
    expect(onRetrieved).toHaveBeenCalledTimes(1);
    expect(m.runMiniSimulation).toHaveBeenCalledTimes(1);
    await screen.findByText("Aucun mail à classer pour l'instant.");
  });

  it("onConnected est invoqué dès que la boîte est connectée (coche de progression de la barre latérale)", async () => {
    m.connectGmail.mockResolvedValue(CONNECTED);
    const onConnected = vi.fn();
    render(<ConnectGmail onConnected={onConnected} />);
    expect(onConnected).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByRole("button", { name: "Connecter ma boîte" }));
    await screen.findByText("a@client.fr");
    // `onConnected` part d'un effet passif, posé après le rendu de l'adresse :
    // sous charge, `findByText` peut se résoudre avant cet effet.
    await vi.waitFor(() => expect(onConnected).toHaveBeenCalledTimes(1));
  });

  it("message de premier lancement de l'analyse de style (REQ-036) uniquement au tout premier succès de la séance, jamais au 2ᵉ run (H-01, re-revue)", async () => {
    m.getAccount.mockResolvedValue(CONNECTED);
    let resolveRun2!: (r: SimulationResult) => void;
    m.runMiniSimulation
      .mockResolvedValueOnce({ count: 0, items: [], gmail_writes: 0 })
      .mockImplementationOnce(() => new Promise((resolve) => (resolveRun2 = resolve)));
    render(
      <>
        <ActualiserProbe />
        <ConnectGmail />
      </>,
    );

    // Run #1 : premier succès de la séance — le bandeau REQ-036 est correct.
    fireEvent.click(await screen.findByRole("button", { name: "Récupérer mes mails" }));
    expect(await screen.findByText("Mails récupérés")).toBeVisible();
    expect(screen.getByText("Votre style d'écriture s'apprend en arrière-plan")).toBeVisible();

    // Run #2 (ex. « Actualiser » du tableau de bord, même contexte partagé) :
    // une fois ce 2ᵉ run terminé, le bandeau ne doit plus réapparaître — seul
    // le bandeau de complétion (« Mails récupérés ») reste correct à chaque
    // succès (preuve demandée par la re-revue : la moitié « disparaît »
    // n'était pas testée jusqu'ici).
    fireEvent.click(screen.getByRole("button", { name: "Actualiser (sonde de test)" }));
    await act(async () => resolveRun2({ count: 3, items: [], gmail_writes: 0 }));
    expect(await screen.findByText("Mails récupérés")).toBeVisible();
    expect(screen.queryByText("Votre style d'écriture s'apprend en arrière-plan")).toBeNull();
  });

  it("après la récupération, la barre d'analyse de style prend le relais au même endroit (LOT-V2-09b)", async () => {
    m.getAccount.mockResolvedValue(CONNECTED);
    m.runMiniSimulation.mockResolvedValue({ count: 0, items: [], gmail_writes: 0 });
    m.getStyleAnalysisState.mockResolvedValue({ status: "running", done: 0, total: 300 });
    render(<ConnectGmail />);

    fireEvent.click(await screen.findByRole("button", { name: "Récupérer mes mails" }));
    expect(await screen.findByText("Mails récupérés")).toBeVisible();
    expect(
      await screen.findByRole("progressbar", {
        name: "Analyse de votre style d'écriture",
      }),
    ).toBeVisible();
  });

  it("la progression d'un 2ᵉ run (déclenché depuis le tableau de bord) reste visible sur cet onglet, jamais aucun indicateur masqué (nouveau High, re-revue)", async () => {
    m.getAccount.mockResolvedValue(CONNECTED);
    let resolveRun2!: (r: SimulationResult) => void;
    m.runMiniSimulation
      .mockResolvedValueOnce({ count: 0, items: [], gmail_writes: 0 })
      .mockImplementationOnce(() => new Promise((resolve) => (resolveRun2 = resolve)));
    render(
      <>
        <ActualiserProbe />
        <ConnectGmail />
      </>,
    );

    // Run #1 terminé : plus de bouton clic 3/3 (déjà récupéré cette séance).
    fireEvent.click(await screen.findByRole("button", { name: "Récupérer mes mails" }));
    await screen.findByText("Mails récupérés");
    expect(screen.queryByRole("button", { name: "Récupérer mes mails" })).toBeNull();

    // Run #2, en cours, pendant que cet onglet est affiché : la barre
    // complète doit rester visible — jamais zéro indicateur sur cet onglet
    // (le compact de la barre latérale est, lui, masqué par construction
    // sur cet onglet, `RetrievalIndicator.tsx`).
    fireEvent.click(screen.getByRole("button", { name: "Actualiser (sonde de test)" }));
    expect(await screen.findByRole("progressbar")).toBeVisible();
    expect(screen.queryAllByRole("progressbar")).toHaveLength(1);
    // Le bandeau de complétion du run précédent disparaît pendant ce 2ᵉ run.
    expect(screen.queryByText("Mails récupérés")).toBeNull();

    await act(async () => resolveRun2({ count: 3, items: [], gmail_writes: 0 }));
    expect(await screen.findByText("Mails récupérés")).toBeVisible();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });

  it("boîte déjà connectée et déjà récupérée dans une séance précédente : aucun clic 3/3 proposé, pas de re-déclenchement (revisite, pas de cul-de-sac)", async () => {
    m.getAccount.mockResolvedValue(CONNECTED);
    m.getClassifications.mockResolvedValue([
      {
        gmail_id: "1",
        email_meta_id: 1,
        sender: "x@y.fr",
        subject: "Objet",
        date: "2026-09-25T08:00:00Z",
        classification: {
          category: "info",
          confidence: 0.9,
          summary: "Résumé",
          actions: [],
          needs_reply: false,
        },
      },
    ]);
    render(<ConnectGmail />);
    await screen.findByText("a@client.fr");
    expect(screen.queryByRole("button", { name: "Récupérer mes mails" })).toBeNull();
    expect(screen.queryByText("Étape 3 sur 3 · Récupérer mes mails")).toBeNull();
    expect(m.runMiniSimulation).not.toHaveBeenCalled();
  });

  it("échec de la récupération au clic 3 : message typé affiché, « Réessayer » relance avec succès", async () => {
    m.getAccount.mockResolvedValue(CONNECTED);
    m.runMiniSimulation
      .mockRejectedValueOnce({ kind: "gmail", message: "Gmail injoignable." })
      .mockResolvedValueOnce({ count: 0, items: [], gmail_writes: 0 });
    render(<ConnectGmail />);
    fireEvent.click(await screen.findByRole("button", { name: "Récupérer mes mails" }));
    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent("Gmail injoignable.");
    fireEvent.click(within(alerte).getByRole("button", { name: "Réessayer" }));
    expect(await screen.findByText("Aucun mail à classer pour l'instant.")).toBeVisible();
  });

  it("reconnexion (needs_reconnect) continue de fonctionner, inchangée par ce hotfix", async () => {
    m.getAccount.mockResolvedValue({ email: "a@client.fr", status: "needs_reconnect" });
    m.connectGmail.mockResolvedValue(CONNECTED);
    render(<ConnectGmail />);
    fireEvent.click(await screen.findByRole("button", { name: "Reconnecter ma boîte" }));
    expect(await screen.findByText("a@client.fr")).toBeVisible();
  });
});
