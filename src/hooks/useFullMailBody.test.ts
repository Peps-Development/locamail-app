import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ipc = vi.hoisted(() => ({
  getFullMessageBody: vi.fn(),
}));

vi.mock("@/ipc", () => ({
  ...ipc,
  isAppError: (e: unknown) => typeof e === "object" && e !== null && "kind" in e,
  errorMessage: (e: unknown) => (e as { message?: string }).message ?? "Erreur",
}));

const { useFullMailBody } = await import("./useFullMailBody");

/**
 * LOT-V2-23 (REQ-050, volet UI) : récupération à la demande du corps
 * complet, mémoire React uniquement — voir le commentaire du hook pour
 * l'invariant §7.3 et le motif du jeton de séquence (même convention que
 * `useMailActions.move`, correctif revue LOT-V2-22 constat M-01).
 */
describe("useFullMailBody", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("idle avant tout appel ; load() déclenche getFullMessageBody(gmailId) puis expose le texte en succès", async () => {
    ipc.getFullMessageBody.mockResolvedValue("Corps complet du mail.");
    const { result } = renderHook(() => useFullMailBody("g1"));

    expect(result.current.state).toEqual({ status: "idle" });

    act(() => {
      result.current.load();
    });
    expect(result.current.state).toEqual({ status: "loading" });
    expect(ipc.getFullMessageBody).toHaveBeenCalledWith("g1");

    await waitFor(() => {
      expect(result.current.state).toEqual({ status: "success", data: "Corps complet du mail." });
    });
  });

  it("expose une erreur typée en cas d'échec (message FR, aucune promesse non gérée)", async () => {
    let reject!: (e: unknown) => void;
    ipc.getFullMessageBody.mockImplementation(() => new Promise((_resolve, r) => (reject = r)));
    const { result } = renderHook(() => useFullMailBody("g1"));

    act(() => {
      result.current.load();
    });
    await act(async () => reject({ kind: "gmail", message: "Gmail injoignable." }));

    await waitFor(() => {
      expect(result.current.state).toEqual({ status: "error", message: "Gmail injoignable." });
    });
  });

  it("close() écarte le texte chargé (remis à idle — plus aucune référence au corps)", async () => {
    ipc.getFullMessageBody.mockResolvedValue("Corps complet du mail.");
    const { result } = renderHook(() => useFullMailBody("g1"));

    act(() => {
      result.current.load();
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("success");
    });

    act(() => {
      result.current.close();
    });
    expect(result.current.state).toEqual({ status: "idle" });
  });

  it("changement de gmailId pendant un chargement : la réponse tardive de l'ancien mail est ignorée", async () => {
    let resolveFirst!: (v: string) => void;
    ipc.getFullMessageBody.mockImplementationOnce(
      () => new Promise((resolve) => (resolveFirst = resolve)),
    );
    const { result, rerender } = renderHook(({ gmailId }) => useFullMailBody(gmailId), {
      initialProps: { gmailId: "g1" },
    });

    act(() => {
      result.current.load();
    });
    expect(result.current.state).toEqual({ status: "loading" });

    // L'utilisateur sélectionne un autre mail avant que la 1ère requête ne résolve.
    rerender({ gmailId: "g2" });
    expect(result.current.state).toEqual({ status: "idle" });

    // La réponse tardive du mail g1 arrive : elle ne doit jamais s'afficher
    // pour g2 (ni repasser l'état à "success" avec le mauvais contenu).
    await act(async () => resolveFirst("Corps du mail g1 — ne doit jamais apparaître pour g2."));
    expect(result.current.state).toEqual({ status: "idle" });
  });

  /**
   * Correctif revue (constat H-01) : `snapshot` n'était auparavant que
   * *masqué* par la dérivation d'affichage, jamais réellement réinitialisé
   * — revenir sur un `gmailId` déjà chargé (g1 → g2 → g1) redonnait donc
   * "success" instantanément depuis l'état retenu, sans nouvel appel.
   */
  it("revenir sur un gmailId déjà chargé (g1 → g2 → g1) repasse bien à idle, sans réafficher le corps en cache (correctif revue, constat H-01)", async () => {
    ipc.getFullMessageBody.mockImplementation((id: string) =>
      Promise.resolve(id === "g1" ? "Corps de g1." : "Corps de g2."),
    );
    const { result, rerender } = renderHook(({ gmailId }) => useFullMailBody(gmailId), {
      initialProps: { gmailId: "g1" },
    });

    act(() => {
      result.current.load();
    });
    await waitFor(() => {
      expect(result.current.state).toEqual({ status: "success", data: "Corps de g1." });
    });

    rerender({ gmailId: "g2" });
    expect(result.current.state).toEqual({ status: "idle" });

    // Retour sur g1 : aucun nouveau clic — l'état ne doit pas redevenir
    // "success" avec le corps mis en cache.
    rerender({ gmailId: "g1" });
    expect(result.current.state).toEqual({ status: "idle" });
    expect(ipc.getFullMessageBody).toHaveBeenCalledTimes(1);

    // Un nouveau `load()` explicite relance bien un vrai appel.
    act(() => {
      result.current.load();
    });
    await waitFor(() => {
      expect(result.current.state).toEqual({ status: "success", data: "Corps de g1." });
    });
    expect(ipc.getFullMessageBody).toHaveBeenCalledTimes(2);
  });

  it("close() pendant un chargement en cours invalide la réponse tardive", async () => {
    let resolve!: (v: string) => void;
    ipc.getFullMessageBody.mockImplementationOnce(() => new Promise((r) => (resolve = r)));
    const { result } = renderHook(() => useFullMailBody("g1"));

    act(() => {
      result.current.load();
    });
    act(() => {
      result.current.close();
    });
    expect(result.current.state).toEqual({ status: "idle" });

    await act(async () => resolve("Réponse tardive après repli."));
    expect(result.current.state).toEqual({ status: "idle" });
  });
});
