import {
  act,
  fireEvent,
  render as rtlRender,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  ClassifiedEmail,
  EmailCategory,
  SimulationProgress,
  SimulationResult,
  SyncOutcome,
} from "@/ipc";

const ipc = vi.hoisted(() => ({
  runMiniSimulation: vi.fn(),
  // LOT-V2-09b : deuxième barre (analyse de style) sous celle de la récupération.
  getStyleAnalysisState: vi.fn(),
  onStyleProgress: vi.fn(),
  getClassifications: vi.fn(),
  getTelemetrySetting: vi.fn(),
  setTelemetrySetting: vi.fn(),
  onSimulationProgress: vi.fn(),
  correctClassification: vi.fn(),
  correctSenderClassification: vi.fn(),
  undoCorrection: vi.fn(),
  runSync: vi.fn(),
}));

vi.mock("@/ipc", () => ({
  ...ipc,
  isAppError: (e: unknown) => typeof e === "object" && e !== null && "kind" in e,
  errorMessage: (e: unknown) => (e as { message?: string }).message ?? "Erreur",
}));

const { default: Dashboard } = await import("./Dashboard");
const { RetrievalProvider, useRetrieval } = await import("@/lib/retrieval");

/**
 * Enveloppe systématique par `RetrievalProvider` (hotfix LOT-V2-03c) : le
 * bouton « Actualiser » lit désormais l'état partagé de récupération via
 * `useRetrieval()`, qui lève une erreur hors provider.
 */
function render(ui: Parameters<typeof rtlRender>[0]) {
  return rtlRender(<RetrievalProvider>{ui}</RetrievalProvider>);
}

/**
 * Sonde de test (hotfix LOT-V2-03e, même esprit que `ConnectGmail.test.tsx`) :
 * « Actualiser » ne déclenche plus jamais la récupération initiale
 * (`start`/`run_mini_simulation`), seulement l'actualisation incrémentale
 * (`refresh`/`run_sync`) — ce bouton isolé permet de continuer à exercer
 * `start()` (et donc le message de premier lancement, REQ-036) depuis un
 * test, exactement comme le ferait l'étape 3 de l'onboarding en conditions
 * réelles.
 */
function StartProbe() {
  const { start } = useRetrieval();
  return <button onClick={start}>Démarrer (sonde de test)</button>;
}

function mail(
  id: string,
  category: EmailCategory,
  confidence = 0.9,
  summary = `Résumé ${id}`,
  actions: string[] = [],
): ClassifiedEmail {
  return {
    gmail_id: id,
    // Id local distinct par mail (revue LOT-V2-09, M-01) : un id constant
    // rendrait aveugle tout test de changement de mail.
    email_meta_id: [...id].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 1_000_000, 7),
    sender: `s${id}@client.fr`,
    subject: `Objet ${id}`,
    date: "2026-09-25T08:00:00Z",
    classification: { category, confidence, summary, actions, needs_reply: false },
  };
}

function simulation(n: number): SimulationResult {
  const items = Array.from({ length: n }, (_, i) => mail(String(i), "info"));
  return { count: n, items, gmail_writes: 0 };
}

describe("Dashboard — reclassement à la demande", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipc.getClassifications.mockResolvedValue([]);
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "not_started" });
    ipc.onStyleProgress.mockResolvedValue(() => {});
    ipc.getTelemetrySetting.mockResolvedValue(false);
    ipc.setTelemetrySetting.mockResolvedValue(null);
    ipc.correctClassification.mockResolvedValue(null);
    ipc.correctSenderClassification.mockResolvedValue(null);
    ipc.undoCorrection.mockResolvedValue(null);
    ipc.runSync.mockResolvedValue({
      new_count: 0,
      history_id: "h",
      resynced_30d: false,
      account_status: "connected",
    });
    ipc.onSimulationProgress.mockImplementation(() => Promise.resolve(() => {}));
  });

  it("affiche en permanence la garantie « rien n'est modifié dans Gmail », sans bandeau « mode simulation » (hotfix LOT-V2-03b)", async () => {
    render(<Dashboard />);
    expect(screen.getByText(/Rien n'est jamais modifié dans Gmail\./)).toBeVisible();
    expect(screen.queryByText(/Mode simulation/i)).toBeNull();
    expect(screen.queryByText(/Verrou d'écriture/i)).toBeNull();
    expect(await screen.findByText(/Aucun mail dans « À traiter »/)).toBeVisible();
  });

  it("recharge la liste dès la fin du premier tri, sans attendre la synchro périodique (recette LOT-V2-24)", async () => {
    ipc.runMiniSimulation.mockResolvedValue(simulation(1));
    render(
      <>
        <StartProbe />
        <Dashboard />
      </>,
    );
    expect(await screen.findByText(/Aucun mail dans « À traiter »/)).toBeVisible();
    ipc.getClassifications.mockResolvedValue([mail("u1", "urgent")]);
    fireEvent.click(screen.getByRole("button", { name: "Démarrer (sonde de test)" }));
    expect(await screen.findByText("su1@client.fr")).toBeVisible();
  });

  it("exactement 3 boîtes (À traiter / À garder / Lecture), aucune boîte « À vérifier », compteurs exacts (AC-V2-101)", async () => {
    ipc.getClassifications.mockResolvedValue([
      mail("u", "urgent"),
      mail("r", "a_repondre"),
      mail("f", "facture"),
      mail("i", "info"),
      mail("n", "newsletter"),
    ]);
    render(<Dashboard />);

    expect(await screen.findByRole("button", { name: "À traiter, 2 mails" })).toBeVisible();
    expect(screen.getByRole("button", { name: "À garder, 2 mails" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Lecture, 1 mail" })).toBeVisible();
    expect(screen.queryByText("À vérifier")).toBeNull();
    expect(screen.queryByText(/À vérifier/)).toBeNull();

    // Vue par défaut = « À traiter » : les 2 mails de cette boîte sont listés.
    const liste = screen.getByRole("listbox", { name: "À traiter" });
    expect(within(liste).getByText("Objet u")).toBeVisible();
    expect(within(liste).getByText("Objet r")).toBeVisible();
  });

  it("aucun pourcentage de confiance nulle part, mail de repli affiché avec « Pas sûr » dans sa boîte la plus probable (AC-V2-091/092)", async () => {
    ipc.getClassifications.mockResolvedValue([mail("low", "a_verifier", 0.42)]);
    render(<Dashboard />);

    const liste = await screen.findByRole("listbox", { name: /^À traiter/ });
    expect(within(liste).getByText("Objet low")).toBeVisible();
    expect(within(liste).getByText("Pas sûr")).toBeVisible();
    expect(screen.queryByText(/%/)).toBeNull();
  });

  it("« Pas sûr » propose 2 catégories candidates (N-best) sans pourcentage (AC-V2-093)", async () => {
    ipc.getClassifications.mockResolvedValue([mail("low", "a_verifier", 0.42)]);
    render(<Dashboard />);

    fireEvent.click(await screen.findByRole("button", { name: "Pas sûr" }));
    expect(screen.getByRole("button", { name: "→ Urgent" })).toBeVisible();
    expect(screen.getByRole("button", { name: "→ À répondre" })).toBeVisible();
  });

  it("« Pas sûr » n'affirme jamais un diagnostic du modèle (correctif revue, constat H-01)", async () => {
    // Le texte affiché ne doit plus jamais prétendre que « LocaMail hésite
    // entre » 2 catégories précises : ce ne sont pas de vraies candidates du
    // modèle (`UNCERTAIN_SHORTCUTS`, @/lib/categories), seulement 2
    // raccourcis UI — voir le HANDOFF (dette backend, top-2 réel non
    // disponible).
    ipc.getClassifications.mockResolvedValue([mail("low", "a_verifier", 0.42)]);
    render(<Dashboard />);

    fireEvent.click(await screen.findByRole("button", { name: "Pas sûr" }));
    expect(screen.queryByText(/hésite entre/i)).toBeNull();
    expect(
      screen.getByText(
        "LocaMail n'est pas sûr du classement de ce mail. Choisissez une catégorie, ou utilisez « Déplacer vers… » pour les autres.",
      ),
    ).toBeVisible();
  });

  it("le repère « Pas sûr » : panneau sans rôle de widget composite non implémenté, cible ≥ 24 px (correctif revue, constats M-03/H-02)", async () => {
    // M-03 : `role="dialog"` promettait une sémantique (aria-modal, piège de
    // focus, focus initial) jamais implémentée — remplacé par `role="group"`
    // (même convention que `MoveMenu`/le menu contextuel de `MailList`, déjà
    // jugée correcte par la revue).
    // H-02 : le bouton déclencheur doit porter une classe garantissant une
    // cible ≥ 24×24 px (WCAG 2.5.8) — jsdom ne calcule pas de vraie mise en
    // page (`getBoundingClientRect` y est toujours nul), ce test documente
    // donc la preuve au niveau classe plutôt qu'au niveau pixel mesuré (écart
    // déjà documenté dans le HANDOFF LOT-V2-22 pour le reste du split view).
    ipc.getClassifications.mockResolvedValue([mail("low", "a_verifier", 0.42)]);
    render(<Dashboard />);

    const trigger = await screen.findByRole("button", { name: "Pas sûr" });
    expect(trigger).toHaveClass("min-h-6");
    fireEvent.click(trigger);

    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("group", { name: "Catégorie incertaine" })).toBeVisible();
  });

  it("rend résumé et actions en texte brut, liens non cliquables (REQ-030)", async () => {
    const piege =
      '<a href="javascript:alert(1)">clic</a> <img src=x onerror=alert(1)> voir https://evil.example/login';
    ipc.getClassifications.mockResolvedValue([
      mail("x", "urgent", 0.95, piege, ["Répondre via javascript:alert(2)"]),
    ]);
    const { container } = render(<Dashboard />);
    await screen.findByText("Objet x");
    fireEvent.click(screen.getByText("Objet x"));

    expect(container.querySelector("a, img, script, [href], [onerror]")).toBeNull();
    expect(container.textContent).toContain('<a href="javascript:alert(1)">clic</a>');
    const liens = [...container.querySelectorAll("[data-neutralized-link]")].map(
      (n) => n.textContent,
    );
    expect(liens).toEqual(
      expect.arrayContaining([
        "javascript:alert(1)",
        "https://evil.example/login",
        "javascript:alert(2)",
      ]),
    );
  });

  it("affiche l'erreur typée de l'actualisation", async () => {
    // Hotfix LOT-V2-03e : « Actualiser » appelle désormais `run_sync`.
    ipc.runSync.mockRejectedValue({ kind: "gmail", message: "Gmail injoignable." });
    render(<Dashboard />);
    fireEvent.click(screen.getByRole("button", { name: "Actualiser" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Gmail injoignable.");
  });

  it("n'affiche ni taux de correction ni statistiques d'usage (retirés, LOT-V2-24)", () => {
    render(<Dashboard />);
    expect(screen.queryByText(/Taux de correction/)).toBeNull();
    expect(screen.queryByText(/Statistiques d'usage anonymes/)).toBeNull();
    expect(screen.queryByRole("switch")).toBeNull();
  });
});

describe("Dashboard — split view liste + panneau de lecture (REQ-049, AC-V2-103/104)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipc.getTelemetrySetting.mockResolvedValue(false);
    ipc.setTelemetrySetting.mockResolvedValue(null);
    ipc.onSimulationProgress.mockImplementation(() => Promise.resolve(() => {}));
    ipc.correctClassification.mockResolvedValue(null);
    ipc.correctSenderClassification.mockResolvedValue(null);
    ipc.undoCorrection.mockResolvedValue(null);
    ipc.runSync.mockResolvedValue({
      new_count: 0,
      history_id: "h",
      resynced_30d: false,
      account_status: "connected",
    });
  });

  it("sélectionner un mail l'affiche dans le panneau de droite, sélection persistante, pas de sélecteur permanent sur la ligne", async () => {
    ipc.getClassifications.mockResolvedValue([mail("f1", "facture", 0.9, "Résumé facture")]);
    render(<Dashboard />);

    // « facture » est routée vers « À garder » (REQ-048) — pas la vue par
    // défaut (« À traiter ») ; on attend la résolution de `getClassifications`
    // avant d'inspecter le panneau de lecture (monté seulement après succès).
    fireEvent.click(await screen.findByRole("button", { name: "À garder, 1 mail" }));

    expect(screen.getByLabelText("Panneau de lecture")).toHaveTextContent(
      "Choisissez un mail pour voir le résumé que LocaMail en fait.",
    );
    // Pas de `<select>` par ligne (ancien sélecteur de correction permanent).
    expect(screen.queryByRole("combobox")).toBeNull();

    fireEvent.click(await screen.findByText("Objet f1"));

    const panneau = screen.getByLabelText("Panneau de lecture");
    expect(within(panneau).getByText("Résumé facture")).toBeVisible();
    // « Lire le mail complet » est rempli par LOT-V2-23 (bouton repliable,
    // activé — voir FullMailReader.test.tsx pour son comportement détaillé) ;
    // « Préparer une réponse » est actif dès que le mail porte son
    // `email_meta_id` (LOT-V2-09, branchement ReadingPane).
    expect(within(panneau).getByRole("button", { name: "Lire le mail complet" })).toBeEnabled();
    expect(within(panneau).getByRole("button", { name: "Préparer une réponse" })).toBeEnabled();
    expect(within(panneau).getByRole("button", { name: "Déplacer vers…" })).toBeVisible();
  });

  it("les actions suggérées ne portent plus de case à cocher décorative non fonctionnelle (correctif revue, constat M-02)", async () => {
    // L'ancienne case (non contrôlée, sans état ni persistance) laissait
    // croire à un suivi de progression inexistant.
    ipc.getClassifications.mockResolvedValue([
      mail("f1", "facture", 0.9, "Résumé facture", ["Payer la facture avant le 30"]),
    ]);
    render(<Dashboard />);

    fireEvent.click(await screen.findByRole("button", { name: "À garder, 1 mail" }));
    fireEvent.click(await screen.findByText("Objet f1"));

    const panneau = screen.getByLabelText("Panneau de lecture");
    expect(within(panneau).getByText("Payer la facture avant le 30")).toBeVisible();
    expect(within(panneau).queryByRole("checkbox")).toBeNull();
  });

  it("« Déplacer vers… » déplace immédiatement (optimiste), affiche un toast Annuler/Toujours (AC-V2-094/095)", async () => {
    ipc.getClassifications.mockResolvedValue([mail("f1", "facture")]);
    render(<Dashboard />);

    fireEvent.click(await screen.findByRole("button", { name: "À garder, 1 mail" }));
    fireEvent.click(await screen.findByText("Objet f1"));
    fireEvent.click(screen.getByRole("button", { name: "Déplacer vers…" }));
    fireEvent.click(screen.getByRole("button", { name: "→ Urgent" }));

    expect(ipc.correctClassification).toHaveBeenCalledWith("f1", "urgent");
    const toast = await screen.findByRole("status");
    expect(toast).toHaveTextContent("Déplacé vers Urgent");
    // Déplacement optimiste : le mail bascule immédiatement dans « À traiter ».
    expect(screen.getByRole("button", { name: "À traiter, 1 mail" })).toBeVisible();
    expect(screen.getByRole("button", { name: "À garder, 0 mail" })).toBeVisible();

    fireEvent.click(within(toast).getByRole("button", { name: "Annuler" }));
    expect(ipc.undoCorrection).toHaveBeenCalledWith("f1");
    await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
  });

  it("« Toujours pour cet expéditeur » appelle correct_sender_classification (AC-V2-095)", async () => {
    ipc.getClassifications.mockResolvedValue([mail("f1", "facture")]);
    render(<Dashboard />);

    fireEvent.click(await screen.findByRole("button", { name: "À garder, 1 mail" }));
    fireEvent.click(await screen.findByText("Objet f1"));
    fireEvent.click(screen.getByRole("button", { name: "Déplacer vers…" }));
    fireEvent.click(screen.getByRole("button", { name: "→ Urgent" }));

    const toast = await screen.findByRole("status");
    fireEvent.click(within(toast).getByRole("button", { name: "Toujours pour cet expéditeur" }));
    expect(ipc.correctSenderClassification).toHaveBeenCalledWith("f1", "urgent");
  });

  it("glisser-déposer un mail vers une boîte le reclasse (AC-V2-094)", async () => {
    ipc.getClassifications.mockResolvedValue([mail("f1", "facture")]);
    render(<Dashboard />);
    await screen.findByRole("button", { name: "À garder, 1 mail" });

    const dataTransfer = { getData: () => "f1", setData: vi.fn() };
    fireEvent.drop(screen.getByRole("button", { name: "À traiter, 0 mail" }), { dataTransfer });

    expect(ipc.correctClassification).toHaveBeenCalledWith("f1", "urgent");
  });

  it("menu contextuel (clic droit) sur une ligne propose « Déplacer vers… » (AC-V2-094)", async () => {
    ipc.getClassifications.mockResolvedValue([mail("f1", "facture")]);
    render(<Dashboard />);
    fireEvent.click(await screen.findByRole("button", { name: "À garder, 1 mail" }));

    const row = (await screen.findByText("Objet f1")).closest('[role="option"]');
    fireEvent.contextMenu(row!);
    fireEvent.click(screen.getByRole("button", { name: "→ Urgent" }));

    expect(ipc.correctClassification).toHaveBeenCalledWith("f1", "urgent");
  });

  it("« Déplacer vers… » restitue le focus clavier au déclencheur à la fermeture (correctif revue, constat M-03)", async () => {
    // Avant ce correctif, aucune des 3 disclosures maison (MoveMenu,
    // NotSureBadge, menu contextuel de MailList) ne rendait la main au
    // clavier à la fermeture : le focus retombait sur <body>, désorientant
    // la navigation clavier/lecteur d'écran (WCAG 2.4.7).
    ipc.getClassifications.mockResolvedValue([mail("f1", "facture")]);
    render(<Dashboard />);

    fireEvent.click(await screen.findByRole("button", { name: "À garder, 1 mail" }));
    fireEvent.click(await screen.findByText("Objet f1"));
    const trigger = screen.getByRole("button", { name: "Déplacer vers…" });
    trigger.focus();
    fireEvent.click(trigger);
    expect(screen.getByRole("button", { name: "→ Urgent" })).toBeVisible();

    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("button", { name: "→ Urgent" })).toBeNull();
    expect(document.activeElement).toBe(trigger);
  });

  it("navigation clavier ↓ met à jour la sélection et le panneau de lecture (WCAG 2.1.1)", async () => {
    ipc.getClassifications.mockResolvedValue([mail("u1", "urgent"), mail("u2", "a_repondre")]);
    render(<Dashboard />);

    const liste = await screen.findByRole("listbox", { name: "À traiter" });
    fireEvent.keyDown(liste, { key: "ArrowDown" });

    const panneau = screen.getByLabelText("Panneau de lecture");
    expect(within(panneau).getByText("Objet u2")).toBeVisible();
  });
});

describe("Dashboard — progression du reclassement (F19)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipc.getClassifications.mockResolvedValue([]);
    ipc.getTelemetrySetting.mockResolvedValue(false);
    ipc.setTelemetrySetting.mockResolvedValue(null);
    ipc.runSync.mockResolvedValue({
      new_count: 0,
      history_id: "h",
      resynced_30d: false,
      account_status: "connected",
    });
  });

  it("plusieurs « Actualiser » successifs : le résumé ne revient jamais au résultat de la récupération initiale (Review LOT-V2-03e, H-01)", async () => {
    ipc.runMiniSimulation.mockResolvedValue(simulation(47));
    const outcome = (new_count: number): SyncOutcome => ({
      new_count,
      history_id: `h${new_count}`,
      resynced_30d: false,
      account_status: "connected",
    });
    const pending: Array<(r: SyncOutcome) => void> = [];
    ipc.runSync.mockResolvedValueOnce(outcome(0)).mockImplementation(
      () =>
        new Promise<SyncOutcome>((resolve) => {
          pending.push(resolve);
        }),
    );
    const summary = () => screen.getByTestId("simulation-summary");

    render(
      <>
        <StartProbe />
        <Dashboard />
      </>,
    );

    fireEvent.click(await screen.findByRole("button", { name: "Démarrer (sonde de test)" }));
    await waitFor(() => expect(summary()).toHaveTextContent("47 mails analysés"));

    fireEvent.click(screen.getByRole("button", { name: "Actualiser" }));
    await waitFor(() => expect(pending).toHaveLength(1));
    await act(async () => pending[0](outcome(2)));
    await waitFor(() => expect(summary()).toHaveTextContent("2 nouveaux mails classés"));

    fireEvent.click(screen.getByRole("button", { name: "Actualiser" }));
    await waitFor(() => expect(pending).toHaveLength(2));
    expect(screen.getByRole("button", { name: "Actualisation en cours…" })).toBeDisabled();
    expect(summary()).toHaveTextContent("2 nouveaux mails classés");
    expect(summary()).not.toHaveTextContent("47 mails analysés");
    await act(async () => pending[1](outcome(0)));
    await waitFor(() => expect(summary()).toHaveTextContent("Aucun nouveau mail."));
    // AC-V2-089/090 : le résultat de l'actualisation est annoncé (WCAG 4.1.3).
    expect(summary()).toHaveAttribute("role", "status");

    fireEvent.click(screen.getByRole("button", { name: "Actualiser" }));
    await waitFor(() => expect(pending).toHaveLength(3));
    expect(screen.getByRole("button", { name: "Actualisation en cours…" })).toBeDisabled();
    expect(summary()).toHaveTextContent("Aucun nouveau mail.");
    expect(summary()).not.toHaveTextContent("47 mails analysés");
    await act(async () => pending[2](outcome(5)));
    await waitFor(() => expect(summary()).toHaveTextContent("5 nouveaux mails classés"));
    expect(summary()).not.toHaveTextContent("47 mails analysés");
  });

  it("affiche « 24/50 » reçu via simulation://progress pendant l'actualisation", async () => {
    let progressCb: ((p: SimulationProgress) => void) | undefined;
    ipc.onSimulationProgress.mockImplementation((cb: (p: SimulationProgress) => void) => {
      progressCb = cb;
      return Promise.resolve(() => {});
    });
    let resolveSync!: (r: SyncOutcome) => void;
    ipc.runSync.mockImplementation(
      () =>
        new Promise<SyncOutcome>((resolve) => {
          resolveSync = resolve;
        }),
    );

    render(<Dashboard />);
    fireEvent.click(screen.getByRole("button", { name: "Actualiser" }));

    await waitFor(() => expect(progressCb).toBeDefined());
    act(() => {
      progressCb?.({ processed: 24, total: 50 });
    });

    expect(await screen.findByText("24 / 50 mails · 48 %")).toBeVisible();

    resolveSync({
      new_count: 1,
      history_id: "h2",
      resynced_30d: false,
      account_status: "connected",
    });
    expect(await screen.findByTestId("gmail-writes")).toBeVisible();
  });
});

describe("Dashboard — reprise « connecté mais jamais récupéré » (M1, revue LOT-V2-03)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipc.getTelemetrySetting.mockResolvedValue(false);
    ipc.setTelemetrySetting.mockResolvedValue(null);
    ipc.onSimulationProgress.mockImplementation(() => Promise.resolve(() => {}));
    ipc.runSync.mockResolvedValue({
      new_count: 0,
      history_id: "h",
      resynced_30d: false,
      account_status: "connected",
    });
  });

  it("premier succès sans classification préexistante : message de premier lancement affiché (REQ-036)", async () => {
    ipc.getClassifications.mockResolvedValue([]);
    ipc.runMiniSimulation.mockResolvedValue(simulation(1));
    render(
      <>
        <StartProbe />
        <Dashboard />
      </>,
    );

    fireEvent.click(await screen.findByRole("button", { name: "Démarrer (sonde de test)" }));
    expect(
      await screen.findByText("Votre style d'écriture s'apprend en arrière-plan"),
    ).toBeVisible();

    fireEvent.click(screen.getByRole("button", { name: "Démarrer (sonde de test)" }));
    await waitFor(() => expect(ipc.runMiniSimulation).toHaveBeenCalledTimes(2));
    expect(screen.queryByText("Votre style d'écriture s'apprend en arrière-plan")).toBeNull();
  });

  it("analyse de style en cours : deuxième barre affichée sous celle de la récupération (LOT-V2-09b)", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "running", done: 120, total: 300 });
    render(<Dashboard />);

    const barre = await screen.findByRole("progressbar", {
      name: "Analyse de votre style d'écriture",
    });
    expect(barre).toBeVisible();
    expect(screen.getByText("120 / 300 mails envoyés étudiés")).toBeVisible();
  });

  it("analyse de style terminée ou pas commencée : aucune deuxième barre", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "done" });
    render(<Dashboard />);
    await waitFor(() => expect(ipc.getStyleAnalysisState).toHaveBeenCalled());
    expect(screen.queryByTestId("style-analysis-progress")).toBeNull();
  });

  it("des classifications existent déjà : pas de message de premier lancement", async () => {
    ipc.getClassifications.mockResolvedValue([mail("prev", "info")]);
    ipc.runMiniSimulation.mockResolvedValue(simulation(1));
    render(
      <>
        <StartProbe />
        <Dashboard />
      </>,
    );

    fireEvent.click(await screen.findByRole("button", { name: "Démarrer (sonde de test)" }));
    await waitFor(() => expect(ipc.runMiniSimulation).toHaveBeenCalledTimes(1));
    expect(screen.queryByText("Votre style d'écriture s'apprend en arrière-plan")).toBeNull();
  });

  it("« Actualiser » (actualisation incrémentale) n'affiche jamais le message de premier lancement", async () => {
    ipc.getClassifications.mockResolvedValue([]);
    ipc.runSync.mockResolvedValue({
      new_count: 3,
      history_id: "h2",
      resynced_30d: true,
      account_status: "connected",
    });
    render(<Dashboard />);

    fireEvent.click(await screen.findByRole("button", { name: "Actualiser" }));
    await screen.findByTestId("gmail-writes");
    expect(screen.queryByText("Votre style d'écriture s'apprend en arrière-plan")).toBeNull();
  });
});
