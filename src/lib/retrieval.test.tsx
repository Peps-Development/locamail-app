import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SimulationResult, SyncOutcome } from "@/ipc";

const m = vi.hoisted(() => ({
  runMiniSimulation: vi.fn(),
  runSync: vi.fn(),
  onSimulationProgress: vi.fn(),
}));

vi.mock("@/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/ipc")>()),
  ...m,
}));

const { RetrievalProvider, useRetrieval } = await import("./retrieval");

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function setup() {
  return renderHook(() => useRetrieval(), { wrapper: RetrievalProvider });
}

const unlisten = vi.fn();

beforeEach(() => {
  vi.clearAllMocks();
  m.onSimulationProgress.mockResolvedValue(unlisten);
});

describe("useRetrieval — contexte partagé de récupération (hotfix LOT-V2-03c)", () => {
  it("doit être utilisé sous RetrievalProvider", () => {
    expect(() => renderHook(() => useRetrieval())).toThrow(/RetrievalProvider/);
  });

  it("start() : idle → loading → success, progression mise à jour via l'événement", async () => {
    const fin = deferred<SimulationResult>();
    m.runMiniSimulation.mockReturnValue(fin.promise);
    let progressCb: ((p: { processed: number; total: number }) => void) | undefined;
    m.onSimulationProgress.mockImplementation(async (cb: typeof progressCb) => {
      progressCb = cb;
      return unlisten;
    });

    const { result } = setup();
    expect(result.current.state).toEqual({ status: "idle" });

    // Laisse l'abonnement (chaîne de microtâches) du fournisseur se poser
    // avant de déclencher un événement de progression.
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    act(() => result.current.start());
    expect(result.current.state).toEqual({ status: "loading" });
    expect(m.runMiniSimulation).toHaveBeenCalledTimes(1);

    await act(async () => {
      progressCb?.({ processed: 12, total: 26 });
    });
    expect(result.current.processed).toBe(12);
    expect(result.current.total).toBe(26);

    const data: SimulationResult = { count: 1, items: [], gmail_writes: 0 };
    await act(async () => fin.resolve(data));
    expect(result.current.state).toEqual({ status: "success", data });
    expect(result.current.successCount).toBe(1);
  });

  it("garde anti-parallèle : un second start() pendant un run en cours n'appelle pas runMiniSimulation à nouveau", async () => {
    const fin = deferred<SimulationResult>();
    m.runMiniSimulation.mockReturnValue(fin.promise);
    const { result } = setup();

    act(() => result.current.start());
    act(() => result.current.start());
    act(() => result.current.start());
    expect(m.runMiniSimulation).toHaveBeenCalledTimes(1);

    await act(async () => fin.resolve({ count: 0, items: [], gmail_writes: 0 }));
    expect(result.current.state.status).toBe("success");

    // Une fois terminé, un nouveau start() est de nouveau accepté.
    act(() => result.current.start());
    expect(m.runMiniSimulation).toHaveBeenCalledTimes(2);
  });

  // --- Hotfix LOT-V2-03e : refresh() (actualisation incrémentale, `run_sync`) --
  it("refresh() : idle → loading → success, busy pendant le run, successCount non modifié", async () => {
    const fin = deferred<SyncOutcome>();
    m.runSync.mockReturnValue(fin.promise);
    const { result } = setup();
    expect(result.current.refreshState).toEqual({ status: "idle" });
    expect(result.current.busy).toBe(false);

    act(() => result.current.refresh());
    expect(result.current.refreshState).toEqual({ status: "loading" });
    expect(result.current.busy).toBe(true);
    expect(m.runSync).toHaveBeenCalledTimes(1);
    // `start()` reste intact (jamais déclenché par `refresh()`).
    expect(result.current.state).toEqual({ status: "idle" });

    const data: SyncOutcome = {
      new_count: 3,
      history_id: "h2",
      resynced_30d: false,
      account_status: "connected",
    };
    await act(async () => fin.resolve(data));
    expect(result.current.refreshState).toEqual({ status: "success", data });
    expect(result.current.busy).toBe(false);
    // Seul `start()` incrémente `successCount` (REQ-036 ne doit jamais
    // réapparaître sur une actualisation).
    expect(result.current.successCount).toBe(0);
  });

  it("garde anti-parallèle commune : start() et refresh() ne peuvent jamais être en vol en même temps", async () => {
    const finStart = deferred<SimulationResult>();
    const finSync = deferred<SyncOutcome>();
    m.runMiniSimulation.mockReturnValue(finStart.promise);
    m.runSync.mockReturnValue(finSync.promise);
    const { result } = setup();

    act(() => result.current.start());
    expect(m.runMiniSimulation).toHaveBeenCalledTimes(1);

    // refresh() pendant que start() tourne encore : no-op (même garde).
    act(() => result.current.refresh());
    expect(m.runSync).not.toHaveBeenCalled();
    expect(result.current.refreshState).toEqual({ status: "idle" });

    await act(async () => finStart.resolve({ count: 0, items: [], gmail_writes: 0 }));
    expect(result.current.busy).toBe(false);

    // Une fois le premier run terminé, refresh() est de nouveau accepté.
    act(() => result.current.refresh());
    expect(m.runSync).toHaveBeenCalledTimes(1);

    // Et, symétriquement, start() est alors refusé pendant le refresh en cours.
    act(() => result.current.start());
    expect(m.runMiniSimulation).toHaveBeenCalledTimes(1);

    await act(async () =>
      finSync.resolve({
        new_count: 0,
        history_id: "h",
        resynced_30d: false,
        account_status: "connected",
      }),
    );
    expect(result.current.busy).toBe(false);
  });

  it("erreur typée sur refresh() → refreshState error ; not_implemented → unavailable, sans toucher state", async () => {
    m.runSync.mockRejectedValueOnce({ kind: "gmail", message: "Gmail injoignable." });
    const { result } = setup();

    await act(async () => result.current.refresh());
    expect(result.current.refreshState).toEqual({ status: "error", message: "Gmail injoignable." });
    expect(result.current.state).toEqual({ status: "idle" });

    m.runSync.mockRejectedValueOnce({
      kind: "not_implemented",
      message: "Pas encore implémenté.",
    });
    await act(async () => result.current.refresh());
    expect(result.current.refreshState).toEqual({ status: "unavailable" });
  });

  it("erreur typée → status error, message FR ; not_implemented → unavailable", async () => {
    m.runMiniSimulation.mockRejectedValueOnce({ kind: "gmail", message: "Gmail injoignable." });
    const { result } = setup();

    await act(async () => result.current.start());
    expect(result.current.state).toEqual({ status: "error", message: "Gmail injoignable." });

    m.runMiniSimulation.mockRejectedValueOnce({
      kind: "not_implemented",
      message: "Pas encore implémenté.",
    });
    await act(async () => result.current.start());
    expect(result.current.state).toEqual({ status: "unavailable" });
  });

  it("successCount ne s'incrémente que sur un succès, jamais sur une erreur, et ne redescend jamais", async () => {
    m.runMiniSimulation
      .mockRejectedValueOnce({ kind: "gmail", message: "Gmail injoignable." })
      .mockResolvedValueOnce({ count: 0, items: [], gmail_writes: 0 })
      .mockResolvedValueOnce({ count: 2, items: [], gmail_writes: 0 });
    const { result } = setup();

    await act(async () => result.current.start());
    expect(result.current.successCount).toBe(0);

    await act(async () => result.current.start());
    expect(result.current.successCount).toBe(1);

    await act(async () => result.current.start());
    expect(result.current.successCount).toBe(2);
  });
});
