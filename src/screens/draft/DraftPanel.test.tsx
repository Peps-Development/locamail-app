import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ipc = vi.hoisted(() => ({
  previewDraft: vi.fn(),
  createGmailDraft: vi.fn(),
}));

vi.mock("@/ipc", () => ({
  ...ipc,
  isAppError: (e: unknown) => typeof e === "object" && e !== null && "kind" in e,
  errorMessage: (e: unknown) => (e as { message?: string }).message ?? "Erreur",
}));

const { DraftPanel } = await import("./DraftPanel");

const STYLE_REQUIRED = {
  kind: "store",
  message: "Lancez d'abord l'analyse de style avant de générer un brouillon.",
};

/**
 * LOT-V2-09 (REQ-037 amendé) : panneau de brouillon en deux temps —
 * render-truth sur le composant réel. `useDraftPreview.test.ts` couvre déjà
 * la logique en détail ; ces tests couvrent le rendu, les libellés exacts
 * du brief, et l'état « indisponible » quand `emailMetaId` n'est pas fourni
 * (intégration réelle actuelle via `ReadingPane`, voir le HANDOFF).
 */
describe("DraftPanel", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("emailMetaId non fourni (intégration réelle actuelle) : bouton désactivé, aucun appel IPC possible", () => {
    render(<DraftPanel gmailId="g1" />);
    const bouton = screen.getByRole("button", { name: "Préparer une réponse" });
    expect(bouton).toBeDisabled();
    expect(screen.getByText("Indisponible pour ce mail pour l'instant.")).toBeVisible();

    fireEvent.click(bouton);
    expect(ipc.previewDraft).not.toHaveBeenCalled();
  });

  it("une seule action de génération : aucun contrôle de ton/longueur/instruction (AC-V2-060)", () => {
    render(<DraftPanel gmailId="g1" emailMetaId={42} />);
    expect(screen.getAllByRole("button")).toHaveLength(1);
    expect(screen.queryByRole("slider")).toBeNull();
    expect(screen.queryByRole("combobox")).toBeNull();
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("clic « Préparer une réponse » → previewDraft(emailMetaId) appelé, aperçu éditable affiché (AC-V2-098)", async () => {
    ipc.previewDraft.mockResolvedValue({
      text: "Bonjour,\nMerci pour votre message.",
      style_profile_version: 2,
    });
    render(<DraftPanel gmailId="g1" emailMetaId={42} />);

    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    expect(ipc.previewDraft).toHaveBeenCalledTimes(1);
    expect(ipc.previewDraft).toHaveBeenCalledWith(42);

    const textarea = await screen.findByRole("textbox", {
      name: "Brouillon, dans votre style",
    });
    expect(textarea).toHaveValue("Bonjour,\nMerci pour votre message.");
    expect(screen.getByRole("button", { name: "Régénérer" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Ignorer" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Générer le brouillon Gmail" })).toBeEnabled();
    expect(
      screen.getByText(
        "Vous pouvez le modifier, puis le placer dans vos brouillons Gmail. Il ne part jamais tout seul : c'est vous qui l'envoyez.",
      ),
    ).toBeVisible();

    expect(ipc.createGmailDraft).not.toHaveBeenCalled();
  });

  it("état de chargement affiché pendant la génération (non bloquant, texte explicatif)", async () => {
    let resolve!: (v: { text: string; style_profile_version: number | null }) => void;
    ipc.previewDraft.mockImplementationOnce(
      () =>
        new Promise((r) => {
          resolve = r;
        }),
    );
    render(<DraftPanel gmailId="g1" emailMetaId={42} />);

    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Génération du brouillon en cours… cela peut prendre une minute.",
    );

    resolve({ text: "Texte prêt.", style_profile_version: 1 });
    await screen.findByRole("textbox", { name: "Brouillon, dans votre style" });
  });

  it("« Régénérer » → ré-appel previewDraft, aucun createGmailDraft (AC-V2-099)", async () => {
    ipc.previewDraft
      .mockResolvedValueOnce({ text: "Premier jet.", style_profile_version: 1 })
      .mockResolvedValueOnce({ text: "Second jet.", style_profile_version: 1 });
    render(<DraftPanel gmailId="g1" emailMetaId={42} />);

    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    await screen.findByDisplayValue("Premier jet.");

    fireEvent.click(screen.getByRole("button", { name: "Régénérer" }));
    expect(ipc.previewDraft).toHaveBeenCalledTimes(2);
    await screen.findByDisplayValue("Second jet.");
    expect(ipc.createGmailDraft).not.toHaveBeenCalled();
  });

  it("« Ignorer » ferme l'aperçu, aucun appel createGmailDraft, le bouton initial réapparaît (AC-V2-099)", async () => {
    ipc.previewDraft.mockResolvedValue({ text: "Un jet.", style_profile_version: 1 });
    render(<DraftPanel gmailId="g1" emailMetaId={42} />);

    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    await screen.findByDisplayValue("Un jet.");

    fireEvent.click(screen.getByRole("button", { name: "Ignorer" }));
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.getByRole("button", { name: "Préparer une réponse" })).toBeEnabled();
    expect(ipc.createGmailDraft).not.toHaveBeenCalled();
  });

  it("édite l'aperçu puis « Générer le brouillon Gmail » → createGmailDraft(emailMetaId, texteÉdité) (AC-V2-058)", async () => {
    ipc.previewDraft.mockResolvedValue({
      text: "Texte généré par l'IA.",
      style_profile_version: 2,
    });
    ipc.createGmailDraft.mockResolvedValue({
      id: 1,
      email_meta_id: 42,
      status: "created",
      style_profile_version: 2,
      created_at: "2026-10-22T10:00:00Z",
    });
    render(<DraftPanel gmailId="g1" emailMetaId={42} />);

    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    const textarea = await screen.findByRole("textbox", {
      name: "Brouillon, dans votre style",
    });
    fireEvent.change(textarea, { target: { value: "Texte corrigé par l'utilisateur." } });

    fireEvent.click(screen.getByRole("button", { name: "Générer le brouillon Gmail" }));
    expect(ipc.createGmailDraft).toHaveBeenCalledTimes(1);
    expect(ipc.createGmailDraft).toHaveBeenCalledWith(42, "Texte corrigé par l'utilisateur.");

    expect(await screen.findByText("Brouillon enregistré dans Gmail — non envoyé.")).toBeVisible();
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("sans style_profile : le bouton invite à lancer l'analyse d'abord (erreur backend affichée, AC-V2-061)", async () => {
    ipc.previewDraft.mockRejectedValue(STYLE_REQUIRED);
    render(<DraftPanel gmailId="g1" emailMetaId={42} />);

    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    expect(await screen.findByText(STYLE_REQUIRED.message)).toBeVisible();
    expect(screen.getByText("Analyse de style requise")).toBeVisible();
    expect(ipc.createGmailDraft).not.toHaveBeenCalled();
  });

  it("erreur générique : message affiché avec Réessayer et Ignorer", async () => {
    ipc.previewDraft
      .mockRejectedValueOnce({ kind: "gmail", message: "Reconnexion à Gmail nécessaire." })
      .mockResolvedValueOnce({ text: "Texte après reconnexion.", style_profile_version: 1 });
    render(<DraftPanel gmailId="g1" emailMetaId={42} />);

    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    expect(await screen.findByText("Reconnexion à Gmail nécessaire.")).toBeVisible();

    fireEvent.click(screen.getByRole("button", { name: "Réessayer" }));
    await screen.findByDisplayValue("Texte après reconnexion.");
  });

  it("aperçu piégé (HTML/lien) : rendu en texte brut, jamais de lien cliquable ni d'image (REQ-030, AC-V2-041)", async () => {
    ipc.previewDraft.mockResolvedValue({
      text: 'Bonjour,\n<a href="javascript:alert(1)">cliquez</a>\nVoir http://pieges.example/traqueur.gif',
      style_profile_version: 1,
    });
    render(<DraftPanel gmailId="g1" emailMetaId={42} />);

    fireEvent.click(screen.getByRole("button", { name: "Préparer une réponse" }));
    const textarea = await screen.findByRole("textbox", {
      name: "Brouillon, dans votre style",
    });

    expect(textarea).toHaveValue(
      'Bonjour,\n<a href="javascript:alert(1)">cliquez</a>\nVoir http://pieges.example/traqueur.gif',
    );
    expect(screen.queryByRole("link")).toBeNull();
    expect(screen.queryByRole("img")).toBeNull();
    expect(document.querySelector("a[href]")).toBeNull();
    expect(document.querySelector("img[src]")).toBeNull();
  });
});
