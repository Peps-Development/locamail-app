/**
 * LOT-V2-10 (QA M1) — compléments render-truth pour le bloc UX, écrits dans
 * un fichier distinct de `Dashboard.test.tsx` (propriété LOT-V2-22, cf.
 * `code-quality.md`/`qa.md` : « ne pas éditer un fichier de test qu'un agent
 * dev possède encore »).
 *
 * Deux critères couverts ici :
 *
 * 1. AC-V2-095 (« Annuler » restaure la boîte précédente) — le test existant
 *    de LOT-V2-22 (`Dashboard.test.tsx`, « Déplacer vers… … ») prouve que
 *    `undoCorrection` est appelé et que le toast disparaît, mais ne vérifie
 *    jamais que le mail revient visuellement dans sa boîte d'origine. Ce
 *    fichier ajoute cette assertion manquante sur le DOM réel (compteurs de
 *    boîte), seule preuve que la restauration est visible pour
 *    l'utilisateur, pas seulement que l'appel IPC a eu lieu.
 *
 * 2. AC-V2-093 (repère « Pas sûr » → 2 catégories candidates N-best) — preuve
 *    inverse, délibérée : le critère littéral de l'amendement demande « les
 *    2 catégories candidates » pour LE mail en question (un vrai top-2 issu
 *    du modèle). `UNCERTAIN_SHORTCUTS` (`@/lib/categories`) est une paire
 *    FIXE (`Urgent`, `À répondre`), documentée comme telle depuis la revue
 *    LOT-V2-22 (constat H-01) — ce n'est jamais une sortie du modèle pour le
 *    mail affiché. Ce test le prouve sur le DOM réel : deux mails de repli
 *    différents (`a_verifier` et `a_revoir`, résumés différents) affichent
 *    exactement les deux mêmes options, dans le même ordre, sans aucune
 *    dépendance au contenu du mail sélectionné. Décision utilisateur
 *    2026-10-22 (voir `ACCEPTANCE-V2.md`, AC-V2-093) : ce test sert de pièce
 *    au dossier pour documenter l'écart au lieu de forcer un GREEN sur un
 *    critère non tenu littéralement — il n'est volontairement PAS présenté
 *    comme la preuve d'un N-best réel.
 */
import { fireEvent, render as rtlRender, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ClassifiedEmail, EmailCategory } from "@/ipc";

const ipc = vi.hoisted(() => ({
  runMiniSimulation: vi.fn(),
  getClassifications: vi.fn(),
  getTelemetrySetting: vi.fn(),
  setTelemetrySetting: vi.fn(),
  onSimulationProgress: vi.fn(),
  // LOT-V2-09b : deuxième barre (analyse de style) montée par le tableau de bord.
  getStyleAnalysisState: vi.fn(),
  onStyleProgress: vi.fn(),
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

const { default: Dashboard } = await import("@/screens/Dashboard");
const { RetrievalProvider } = await import("@/lib/retrieval");

function render(ui: Parameters<typeof rtlRender>[0]) {
  return rtlRender(<RetrievalProvider>{ui}</RetrievalProvider>);
}

function mail(id: string, category: EmailCategory, summary = `Résumé ${id}`): ClassifiedEmail {
  return {
    gmail_id: id,
    email_meta_id: [...id].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 1_000_000, 7),
    sender: `s${id}@client.fr`,
    subject: `Objet ${id}`,
    date: "2026-09-25T08:00:00Z",
    classification: { category, confidence: 0.4, summary, actions: [], needs_reply: false },
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  ipc.getTelemetrySetting.mockResolvedValue(false);
  ipc.setTelemetrySetting.mockResolvedValue(null);
  ipc.onSimulationProgress.mockImplementation(() => Promise.resolve(() => {}));
  ipc.getStyleAnalysisState.mockResolvedValue({ status: "not_started" });
  ipc.onStyleProgress.mockResolvedValue(() => {});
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

describe("AC-V2-095 — « Annuler » restaure visiblement la boîte précédente", () => {
  it("après Annuler, le mail reclassé optimiste revient dans sa boîte d'origine (compteurs réels, pas seulement l'appel IPC)", async () => {
    ipc.getClassifications.mockResolvedValue([mail("f1", "facture")]);
    render(<Dashboard />);

    fireEvent.click(await screen.findByRole("button", { name: "À garder, 1 mail" }));
    fireEvent.click(await screen.findByText("Objet f1"));
    fireEvent.click(screen.getByRole("button", { name: "Déplacer vers…" }));
    fireEvent.click(screen.getByRole("button", { name: "→ Urgent" }));

    // Déplacement optimiste : bascule immédiate vers « À traiter ».
    expect(await screen.findByRole("button", { name: "À traiter, 1 mail" })).toBeVisible();
    expect(screen.getByRole("button", { name: "À garder, 0 mail" })).toBeVisible();

    const toast = await screen.findByRole("status");
    fireEvent.click(within(toast).getByRole("button", { name: "Annuler" }));

    // Preuve render-truth manquante jusqu'ici : le compteur de boîte revient
    // à l'état d'origine, pas seulement « le toast a disparu ».
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "À garder, 1 mail" })).toBeVisible();
      expect(screen.getByRole("button", { name: "À traiter, 0 mail" })).toBeVisible();
    });
  });
});

describe("AC-V2-093 — écart documenté : le repère « Pas sûr » n'offre jamais de vrai top-2 du modèle", () => {
  it("deux mails de repli différents (a_verifier / a_revoir, résumés distincts) reçoivent exactement les deux mêmes raccourcis, dans le même ordre", async () => {
    ipc.getClassifications.mockResolvedValue([
      mail("u1", "a_verifier", "Résumé totalement différent A"),
      mail("u2", "a_revoir", "Résumé totalement différent B"),
    ]);
    render(<Dashboard />);

    // Les deux replis routent par défaut vers « À traiter » (CATEGORY_TO_BOX).
    fireEvent.click(await screen.findByRole("button", { name: "À traiter, 2 mails" }));

    const badges = await screen.findAllByRole("button", { name: "Pas sûr" });
    expect(badges).toHaveLength(2);

    const optionsFor = async (badgeIndex: number) => {
      fireEvent.click(badges[badgeIndex]);
      const group = await screen.findAllByRole("group", { name: "Catégorie incertaine" });
      const panel = group[group.length - 1];
      const labels = within(panel)
        .getAllByRole("button")
        .map((b) => b.textContent);
      fireEvent.click(badges[badgeIndex]); // referme pour ne pas polluer l'assertion suivante
      return labels;
    };

    const optionsA = await optionsFor(0);
    const optionsB = await optionsFor(1);

    // Même paire, même ordre, indépendamment du contenu réel du mail —
    // preuve que ce n'est PAS un top-2 calculé par mail (le critère littéral
    // AC-V2-093 n'est donc pas tenu ; voir ACCEPTANCE-V2.md pour la décision
    // de ne pas forcer le GREEN).
    expect(optionsA).toEqual(optionsB);
    expect(optionsA).toHaveLength(2);
  });
});
