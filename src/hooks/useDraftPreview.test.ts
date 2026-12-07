import { act, renderHook } from "@testing-library/react";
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

const { useDraftPreview } = await import("./useDraftPreview");

const STYLE_REQUIRED = {
  kind: "store",
  message: "Lancez d'abord l'analyse de style avant de générer un brouillon.",
};

/**
 * LOT-V2-09 (REQ-037 amendé) : brouillon en deux temps. Couverture directe
 * du hook sur `emailMetaId: number` — `DraftPanel.test.tsx` couvre en plus
 * le rendu (render-truth) et l'état "bloqué" (`emailMetaId` non résolu).
 */
describe("useDraftPreview", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("emailMetaId indéfini : generate/createDraft sont des no-op (aucun appel IPC)", () => {
    const { result } = renderHook(() => useDraftPreview(undefined));
    act(() => {
      result.current.generate();
      result.current.createDraft();
    });
    expect(result.current.state).toEqual({ status: "idle" });
    expect(ipc.previewDraft).not.toHaveBeenCalled();
    expect(ipc.createGmailDraft).not.toHaveBeenCalled();
  });

  it("changement de mail pendant la génération : l'aperçu de A n'apparaît jamais sous B, et aucune création sous B (revue LOT-V2-09, C-01)", async () => {
    let resolveA: (v: { text: string; style_profile_version: number }) => void = () => {};
    ipc.previewDraft.mockImplementationOnce(() => new Promise((resolve) => (resolveA = resolve)));
    const { result, rerender } = renderHook(({ id }) => useDraftPreview(id), {
      initialProps: { id: 1 as number | undefined },
    });

    act(() => result.current.generate());
    expect(result.current.state).toEqual({ status: "generating" });

    rerender({ id: 2 });
    expect(result.current.state).toEqual({ status: "idle" });

    await act(async () => resolveA({ text: "Réponse au mail A", style_profile_version: 1 }));
    expect(result.current.state).toEqual({ status: "idle" });

    act(() => result.current.createDraft());
    expect(ipc.createGmailDraft).not.toHaveBeenCalled();
  });

  it("generate() appelle previewDraft(emailMetaId) et affiche l'aperçu éditable, texte brut (AC-V2-098)", async () => {
    ipc.previewDraft.mockResolvedValue({ text: "Bonjour,\nMerci.", style_profile_version: 3 });
    const { result } = renderHook(() => useDraftPreview(42));

    act(() => result.current.generate());
    expect(result.current.state).toEqual({ status: "generating" });
    expect(ipc.previewDraft).toHaveBeenCalledTimes(1);
    expect(ipc.previewDraft).toHaveBeenCalledWith(42);

    await act(async () => {});
    expect(result.current.state).toEqual({
      status: "preview",
      text: "Bonjour,\nMerci.",
      creating: false,
      createError: null,
    });
    expect(ipc.createGmailDraft).not.toHaveBeenCalled();
  });

  it("neutralise les caractères de contrôle/bidi de l'aperçu (REQ-030, safe-render)", async () => {
    ipc.previewDraft.mockResolvedValue({
      text: "Bonjour\u0000‮contrôle",
      style_profile_version: null,
    });
    const { result } = renderHook(() => useDraftPreview(1));

    act(() => result.current.generate());
    await act(async () => {});

    expect(result.current.state).toMatchObject({ status: "preview", text: "Bonjourcontrôle" });
  });

  it("sans style_profile : previewDraft rejette l'erreur typée dédiée → état style_required (AC-V2-061)", async () => {
    ipc.previewDraft.mockRejectedValue(STYLE_REQUIRED);
    const { result } = renderHook(() => useDraftPreview(7));

    act(() => result.current.generate());
    await act(async () => {});

    expect(result.current.state).toEqual({
      status: "style_required",
      message: STYLE_REQUIRED.message,
    });
  });

  it("erreur générique (ex. Gmail injoignable) → état error, message affiché", async () => {
    ipc.previewDraft.mockRejectedValue({ kind: "gmail", message: "Gmail injoignable." });
    const { result } = renderHook(() => useDraftPreview(7));

    act(() => result.current.generate());
    await act(async () => {});

    expect(result.current.state).toEqual({ status: "error", message: "Gmail injoignable." });
  });

  it("regenerate() ré-appelle previewDraft, jamais createGmailDraft (AC-V2-099)", async () => {
    ipc.previewDraft
      .mockResolvedValueOnce({ text: "Premier jet.", style_profile_version: 1 })
      .mockResolvedValueOnce({ text: "Second jet.", style_profile_version: 1 });
    const { result } = renderHook(() => useDraftPreview(5));

    act(() => result.current.generate());
    await act(async () => {});
    expect(result.current.state).toMatchObject({ text: "Premier jet." });

    act(() => result.current.regenerate());
    expect(result.current.state).toEqual({ status: "generating" });
    await act(async () => {});

    expect(result.current.state).toMatchObject({ text: "Second jet." });
    expect(ipc.previewDraft).toHaveBeenCalledTimes(2);
    expect(ipc.createGmailDraft).not.toHaveBeenCalled();
  });

  it("ignore() ferme l'aperçu sans jamais appeler createGmailDraft (AC-V2-099)", async () => {
    ipc.previewDraft.mockResolvedValue({ text: "Un jet.", style_profile_version: 1 });
    const { result } = renderHook(() => useDraftPreview(5));

    act(() => result.current.generate());
    await act(async () => {});
    expect(result.current.state).toMatchObject({ status: "preview" });

    act(() => result.current.ignore());
    expect(result.current.state).toEqual({ status: "idle" });
    expect(ipc.createGmailDraft).not.toHaveBeenCalled();
  });

  it("une réponse previewDraft tardive, obsolète après ignore(), n'écrase pas l'état idle", async () => {
    let resolvePreview!: (v: { text: string; style_profile_version: number | null }) => void;
    ipc.previewDraft.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolvePreview = resolve;
        }),
    );
    const { result } = renderHook(() => useDraftPreview(5));

    act(() => result.current.generate());
    act(() => result.current.ignore());
    expect(result.current.state).toEqual({ status: "idle" });

    await act(async () => {
      resolvePreview({ text: "Trop tard.", style_profile_version: 1 });
    });
    expect(result.current.state).toEqual({ status: "idle" });
  });

  it("editText() modifie le texte édité, sans effet hors de l'état preview", async () => {
    const { result } = renderHook(() => useDraftPreview(5));
    act(() => result.current.editText("ignoré, pas encore en aperçu"));
    expect(result.current.state).toEqual({ status: "idle" });

    ipc.previewDraft.mockResolvedValue({ text: "Texte initial.", style_profile_version: 1 });
    act(() => result.current.generate());
    await act(async () => {});

    act(() => result.current.editText("Texte corrigé par l'utilisateur."));
    expect(result.current.state).toMatchObject({ text: "Texte corrigé par l'utilisateur." });
  });

  it("createDraft() appelle createGmailDraft(emailMetaId, texteÉdité) avec le texte édité (AC-V2-058)", async () => {
    ipc.previewDraft.mockResolvedValue({ text: "Texte généré.", style_profile_version: 2 });
    ipc.createGmailDraft.mockResolvedValue({
      id: 1,
      email_meta_id: 9,
      status: "created",
      style_profile_version: 2,
      created_at: "2026-10-22T10:00:00Z",
    });
    const { result } = renderHook(() => useDraftPreview(9));

    act(() => result.current.generate());
    await act(async () => {});
    act(() => result.current.editText("Texte édité par l'utilisateur avant envoi."));

    act(() => result.current.createDraft());
    expect(result.current.state).toMatchObject({ status: "preview", creating: true });
    expect(ipc.createGmailDraft).toHaveBeenCalledTimes(1);
    expect(ipc.createGmailDraft).toHaveBeenCalledWith(
      9,
      "Texte édité par l'utilisateur avant envoi.",
    );

    await act(async () => {});
    expect(result.current.state).toEqual({
      status: "created",
      info: {
        id: 1,
        email_meta_id: 9,
        status: "created",
        style_profile_version: 2,
        created_at: "2026-10-22T10:00:00Z",
      },
    });
  });

  it("échec de createDraft() : conserve le texte édité, affiche l'erreur, permet un nouvel essai", async () => {
    ipc.previewDraft.mockResolvedValue({ text: "Texte généré.", style_profile_version: 2 });
    ipc.createGmailDraft
      .mockRejectedValueOnce({ kind: "gmail", message: "Reconnexion requise." })
      .mockResolvedValueOnce({
        id: 2,
        email_meta_id: 9,
        status: "created",
        style_profile_version: 2,
        created_at: "2026-10-22T10:00:00Z",
      });
    const { result } = renderHook(() => useDraftPreview(9));

    act(() => result.current.generate());
    await act(async () => {});
    act(() => result.current.createDraft());
    await act(async () => {});

    expect(result.current.state).toEqual({
      status: "preview",
      text: "Texte généré.",
      creating: false,
      createError: "Reconnexion requise.",
    });

    act(() => result.current.createDraft());
    await act(async () => {});
    expect(result.current.state).toMatchObject({ status: "created" });
  });

  it("createDraft() est un no-op si l'état n'est pas preview, ou pendant une création déjà en vol", async () => {
    const { result } = renderHook(() => useDraftPreview(9));
    act(() => result.current.createDraft());
    expect(ipc.createGmailDraft).not.toHaveBeenCalled();

    ipc.previewDraft.mockResolvedValue({ text: "Texte.", style_profile_version: 1 });
    let resolveCreate!: (v: unknown) => void;
    ipc.createGmailDraft.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveCreate = resolve;
        }),
    );
    act(() => result.current.generate());
    await act(async () => {});
    act(() => result.current.createDraft());
    act(() => result.current.createDraft()); // second clic pendant la création en vol

    expect(ipc.createGmailDraft).toHaveBeenCalledTimes(1);
    await act(async () => {
      resolveCreate({
        id: 1,
        email_meta_id: 9,
        status: "created",
        style_profile_version: 1,
        created_at: "2026-10-22T10:00:00Z",
      });
    });
  });
});
