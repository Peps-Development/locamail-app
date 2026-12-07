/**
 * LOT-26 — tableau de bord à l'identité du site : render-truth des critères
 * AC-061 à AC-064 sur l'écran réel monté (requêtes par rôle et nom
 * accessible, jamais par classe CSS sauf là où la classe EST le critère
 * visuel : fond terracotta doux de la sélection, papier ligné du brouillon).
 */
import { fireEvent, render as rtlRender, screen, within } from "@testing-library/react";
import { readFileSync } from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ClassifiedEmail, EmailCategory } from "@/ipc";

const ipc = vi.hoisted(() => ({
  runMiniSimulation: vi.fn(),
  getClassifications: vi.fn(),
  getTelemetrySetting: vi.fn(),
  setTelemetrySetting: vi.fn(),
  onSimulationProgress: vi.fn(),
  getStyleAnalysisState: vi.fn(),
  onStyleProgress: vi.fn(),
  correctClassification: vi.fn(),
  correctSenderClassification: vi.fn(),
  undoCorrection: vi.fn(),
  runSync: vi.fn(),
  previewDraft: vi.fn(),
  createGmailDraft: vi.fn(),
  getFullEmail: vi.fn(),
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

function mail(
  id: string,
  category: EmailCategory,
  extra: Partial<ClassifiedEmail> = {},
): ClassifiedEmail {
  return {
    gmail_id: id,
    email_meta_id: id.length * 100 + id.charCodeAt(0),
    sender: `Camille Durand <camille.${id}@client.fr>`,
    subject: `Objet ${id}`,
    date: "2026-09-25T08:00:00Z",
    classification: {
      category,
      confidence: 0.9,
      summary: `Résumé ${id}`,
      actions: [],
      needs_reply: true,
    },
    ...extra,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  ipc.getTelemetrySetting.mockResolvedValue(false);
  ipc.setTelemetrySetting.mockResolvedValue(null);
  ipc.onSimulationProgress.mockImplementation(() => Promise.resolve(() => {}));
  ipc.getStyleAnalysisState.mockResolvedValue({ status: "not_started" });
  ipc.onStyleProgress.mockResolvedValue(() => {});
  ipc.getClassifications.mockResolvedValue([
    mail("u1", "urgent"),
    mail("u2", "a_repondre"),
    mail("f1", "facture"),
    mail("n1", "newsletter"),
  ]);
});

describe("AC-061 — trois onglets en pastille, liste à gauche, panneau à droite", () => {
  it("« À traiter », « À garder », « Lecture » avec leur compteur ; l'onglet actif est marqué", async () => {
    render(<Dashboard />);
    const aTraiter = await screen.findByRole("button", { name: "À traiter, 2 mails" });
    const aGarder = screen.getByRole("button", { name: "À garder, 1 mail" });
    const lecture = screen.getByRole("button", { name: "Lecture, 1 mail" });

    expect(aTraiter).toHaveAttribute("aria-current", "true");
    expect(aGarder).not.toHaveAttribute("aria-current");
    expect(lecture).not.toHaveAttribute("aria-current");
    // Encre pleine pour l'onglet actif, contour pour les autres. Le rayon est celui des
    // boutons d'action (LOT-30, D-021, AC-078) : pilule en Peps (`--radius-button: 999px`).
    expect(aTraiter).toHaveClass(
      "rounded-[var(--radius-button)]",
      "bg-foreground",
      "text-background",
    );
    expect(aGarder).toHaveClass("rounded-[var(--radius-button)]");
    expect(aGarder).not.toHaveClass("bg-foreground");
    expect(within(aTraiter).getByText("2")).toBeVisible();
  });

  it("la liste montre expéditeur, objet et badge ; le panneau de lecture est à côté", async () => {
    render(<Dashboard />);
    const listbox = await screen.findByRole("listbox");
    const row = within(listbox).getAllByRole("option")[0]!;
    expect(within(row).getByText("Camille Durand")).toBeVisible();
    expect(within(row).getByText("Objet u1")).toBeVisible();
    expect(within(row).getByText("Urgent")).toBeVisible();
    // Liste puis séparateur puis panneau : même carte, dans cet ordre.
    const panel = screen.getByLabelText("Panneau de lecture");
    expect(listbox.compareDocumentPosition(panel) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.getByRole("separator")).toBeVisible();
  });

  it("changer d'onglet change la liste et l'onglet actif", async () => {
    render(<Dashboard />);
    fireEvent.click(await screen.findByRole("button", { name: "À garder, 1 mail" }));
    expect(screen.getByRole("button", { name: "À garder, 1 mail" })).toHaveAttribute(
      "aria-current",
      "true",
    );
    expect(await screen.findByText("Objet f1")).toBeVisible();
    expect(screen.queryByText("Objet u1")).toBeNull();
  });
});

describe("AC-062 — sélection : fond terracotta doux, panneau complet", () => {
  it("la ligne sélectionnée prend le fond terracotta doux et le liseré ; les autres non", async () => {
    render(<Dashboard />);
    const rows = await screen.findAllByRole("option");
    fireEvent.click(rows[0]!);

    const selected = screen.getAllByRole("option")[0]!;
    expect(selected).toHaveAttribute("aria-selected", "true");
    expect(selected).toHaveClass("bg-selected");
    expect(selected.className).toContain("inset_3px_0_0_var(--selected-edge)");
    expect(screen.getAllByRole("option")[1]).toHaveAttribute("aria-selected", "false");
    expect(screen.getAllByRole("option")[1]).not.toHaveClass("bg-selected");
  });

  it("le panneau affiche expéditeur, objet en titre (Fraunces), « EN BREF » avec le résumé et « Préparer une réponse »", async () => {
    render(<Dashboard />);
    fireEvent.click((await screen.findAllByRole("option"))[0]!);

    const panel = screen.getByLabelText("Panneau de lecture");
    expect(within(panel).getByText("Camille Durand")).toBeVisible();
    expect(within(panel).getByText("camille.u1@client.fr", { exact: false })).toBeVisible();
    const subject = within(panel).getByRole("heading", { level: 2, name: "Objet u1" });
    // jsdom n'applique pas le CSS : « objet en Fraunces » se prouve en trois maillons.
    // 1. l'objet est un titre h1-h3 ; 2. aucune classe de famille de police ne
    // l'en détourne ; 3. la couche de base livrée donne font-display aux h1-h3 et
    // font-display est Fraunces dans le thème.
    expect(subject.tagName).toBe("H2");
    expect(subject.className).not.toMatch(/\bfont-(?:sans|serif|mono)\b/);
    const css = readFileSync(path.resolve(__dirname, "../index.css"), "utf8");
    expect(css).toMatch(/h1,\s*h2,\s*h3\s*\{[^}]*@apply\s+font-display\s*;/);
    const config = readFileSync(path.resolve(__dirname, "../../tailwind.config.ts"), "utf8");
    expect(config).toMatch(/display:\s*\[\s*"Fraunces Variable"/);
    expect(within(panel).getByRole("heading", { level: 3, name: "En bref" })).toBeVisible();
    expect(within(panel).getByText("Résumé u1")).toBeVisible();
    const prepare = within(panel).getByRole("button", { name: "Préparer une réponse" });
    expect(prepare).toBeVisible();
    // Bouton principal terracotta pour un mail « À traiter ».
    expect(prepare).toHaveClass("bg-action");
  });

  it("pour un mail à garder, « Préparer une réponse » reste disponible mais n'est plus l'action principale", async () => {
    render(<Dashboard />);
    fireEvent.click(await screen.findByRole("button", { name: "À garder, 1 mail" }));
    fireEvent.click(await screen.findByText("Objet f1"));
    const prepare = within(screen.getByLabelText("Panneau de lecture")).getByRole("button", {
      name: "Préparer une réponse",
    });
    expect(prepare).not.toHaveClass("bg-action");
  });
});

describe("AC-063 — brouillon sur papier ligné, mention bouclier, jamais envoyé", () => {
  it("« Préparer une réponse » → feuille « Brouillon, dans votre style », modifiable, mention d'envoi", async () => {
    ipc.previewDraft.mockResolvedValue({ text: "Bonjour,\nMerci.", style_profile_version: 1 });
    render(<Dashboard />);
    fireEvent.click((await screen.findAllByRole("option"))[0]!);
    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));

    const textarea = await screen.findByRole("textbox", { name: "Brouillon, dans votre style" });
    expect(textarea).toHaveValue("Bonjour,\nMerci.");
    expect(textarea).toBeEnabled();
    expect(textarea).toHaveClass("letter-paper");
    // Titre de la feuille visible (pas seulement un nom accessible), et le papier
    // est réellement ligné dans la feuille de style livrée.
    expect(screen.getByText("Brouillon, dans votre style")).toBeVisible();
    expect(screen.getByRole("region", { name: "Brouillon, dans votre style" })).toContainElement(
      textarea,
    );
    const css = readFileSync(path.resolve(__dirname, "../index.css"), "utf8");
    expect(css).toMatch(/\.letter-paper\s*\{[^}]*repeating-linear-gradient/);
    fireEvent.change(textarea, { target: { value: "Bonjour, je modifie." } });
    expect(textarea).toHaveValue("Bonjour, je modifie.");

    expect(
      screen.getByText(
        "Vous pouvez le modifier, puis le placer dans vos brouillons Gmail. Il ne part jamais tout seul : c'est vous qui l'envoyez.",
      ),
    ).toBeVisible();
    // Le bouclier accompagne la mention (pictogramme décoratif dans le même paragraphe).
    const mention = screen.getByText(/Il ne part jamais tout seul/);
    expect(mention.closest("p")?.querySelector("svg")).not.toBeNull();
  });

  it("flux en deux temps inchangé : aperçu d'abord, rien n'est créé dans Gmail avant le second clic ; aucun bouton « Envoyer »", async () => {
    ipc.previewDraft.mockResolvedValue({ text: "Bonjour.", style_profile_version: 1 });
    ipc.createGmailDraft.mockResolvedValue({ draft_id: "d1" });
    render(<Dashboard />);
    fireEvent.click((await screen.findAllByRole("option"))[0]!);
    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    await screen.findByRole("textbox", { name: "Brouillon, dans votre style" });

    expect(ipc.previewDraft).toHaveBeenCalledTimes(1);
    expect(ipc.createGmailDraft).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: /envoyer/i })).toBeNull();
    expect(screen.getByRole("button", { name: "Générer le brouillon Gmail" })).toBeEnabled();
  });
});

describe("AC-064 — aucun mail sélectionné : flèche et invitation", () => {
  it("le panneau droit montre « Choisissez un mail pour voir le résumé que LocaMail en fait. »", async () => {
    render(<Dashboard />);
    await screen.findAllByRole("option");
    const panel = screen.getByLabelText("Panneau de lecture");
    expect(panel).toHaveTextContent("Choisissez un mail pour voir le résumé que LocaMail en fait.");
    expect(within(panel).getByText("Choisissez un mail").tagName).toBe("STRONG");
    expect(panel.querySelector("svg")).not.toBeNull();
    expect(within(panel).queryByRole("button", { name: "Préparer une réponse" })).toBeNull();
  });
});

describe("DESIGN.md — un seul bouton d'action par vue, aucun pourcentage de confiance", () => {
  it("mail « À traiter » sélectionné : « Préparer une réponse » est le seul bouton terre cuite", async () => {
    render(<Dashboard />);
    fireEvent.click((await screen.findAllByRole("option"))[0]!);
    const primaries = screen
      .getAllByRole("button")
      .filter((b) => b.classList.contains("bg-action"));
    expect(primaries.map((b) => b.textContent)).toEqual(["Préparer une réponse"]);
  });

  it("l'aperçu du brouillon : un seul bouton terre cuite, « Générer le brouillon Gmail »", async () => {
    ipc.previewDraft.mockResolvedValue({ text: "Bonjour.", style_profile_version: 1 });
    render(<Dashboard />);
    fireEvent.click((await screen.findAllByRole("option"))[0]!);
    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    await screen.findByRole("textbox", { name: "Brouillon, dans votre style" });
    const primaries = screen
      .getAllByRole("button")
      .filter((b) => b.classList.contains("bg-action"));
    expect(primaries.map((b) => b.textContent)).toEqual(["Générer le brouillon Gmail"]);
  });

  it("la confiance du classifieur (0,9) n'apparaît nulle part, ni en pourcentage ni en décimale", async () => {
    render(<Dashboard />);
    fireEvent.click((await screen.findAllByRole("option"))[0]!);
    const text = document.body.textContent ?? "";
    expect(text).not.toMatch(/\b90\s?%|0[.,]9\b/);
  });
});
