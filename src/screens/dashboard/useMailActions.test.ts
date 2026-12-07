import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ipc = vi.hoisted(() => ({
  correctClassification: vi.fn(),
  correctSenderClassification: vi.fn(),
  undoCorrection: vi.fn(),
}));

vi.mock("@/ipc", () => ({
  ...ipc,
  isAppError: (e: unknown) => typeof e === "object" && e !== null && "kind" in e,
  errorMessage: (e: unknown) => (e as { message?: string }).message ?? "Erreur",
}));

const { useMailActions } = await import("./useMailActions");

/**
 * Correctif revue LOT-V2-22 (constat M-01) : `move()` n'avait pas de jeton de
 * séquence par `gmailId` — un appel plus ancien qui échoue APRÈS qu'un appel
 * plus récent a déjà réussi annulait à tort l'état déjà commité côté
 * backend. Test de régression direct sur le hook (plutôt que via
 * `Dashboard.test.tsx`) : seul point où l'ordre de résolution des 2 promesses
 * peut être contrôlé précisément.
 */
describe("useMailActions — course dans move() (correctif revue, constat M-01)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("l'échec tardif du 1er appel ne doit pas annuler le 2e appel déjà réussi pour le même mail", async () => {
    let rejectFirst!: (e: unknown) => void;
    let resolveSecond!: (v: null) => void;
    ipc.correctClassification
      .mockImplementationOnce(() => new Promise((_resolve, reject) => (rejectFirst = reject)))
      .mockImplementationOnce(() => new Promise((resolve) => (resolveSecond = resolve)));

    const resync = vi.fn();
    const { result } = renderHook(() => useMailActions(resync));

    act(() => {
      result.current.move("f1", "urgent"); // 1er appel : restera en attente puis échouera
    });
    act(() => {
      result.current.move("f1", "a_repondre"); // 2e appel : réussira avant le 1er
    });

    // Le 2e appel (le plus récent) réussit d'abord.
    await act(async () => resolveSecond(null));
    expect(result.current.corrections.f1).toBe("a_repondre");

    // Le 1er appel échoue ensuite — son `.catch` est obsolète, il ne doit ni
    // annuler la correction ni afficher d'erreur pour le 2e appel déjà réussi.
    await act(async () => rejectFirst({ kind: "gmail", message: "Gmail injoignable." }));
    await waitFor(() => {
      expect(result.current.corrections.f1).toBe("a_repondre");
    });
    expect(result.current.error).toBeNull();
    expect(resync).not.toHaveBeenCalled();
  });

  it("l'échec du SEUL appel en cours pour un mail annule bien la correction optimiste (non-régression)", async () => {
    let reject!: (e: unknown) => void;
    ipc.correctClassification.mockImplementationOnce(
      () => new Promise((_resolve, r) => (reject = r)),
    );
    const resync = vi.fn();
    const { result } = renderHook(() => useMailActions(resync));

    act(() => {
      result.current.move("f1", "urgent");
    });
    expect(result.current.corrections.f1).toBe("urgent");

    await act(async () => reject({ kind: "gmail", message: "Gmail injoignable." }));
    await waitFor(() => {
      expect(result.current.corrections.f1).toBeUndefined();
    });
    expect(result.current.error).toBe("Gmail injoignable.");
  });
});
