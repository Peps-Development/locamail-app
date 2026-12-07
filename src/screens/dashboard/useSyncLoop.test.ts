import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SyncOutcome } from "@/ipc";

const ipc = vi.hoisted(() => ({ runSync: vi.fn() }));
vi.mock("@/ipc", () => ipc);

const { useSyncLoop, SYNC_INTERVAL_MS } = await import("./useSyncLoop");

function outcome(partial: Partial<SyncOutcome> = {}): SyncOutcome {
  return {
    new_count: 0,
    history_id: "h1",
    resynced_30d: false,
    account_status: "connected",
    ...partial,
  };
}

describe("useSyncLoop — cadence de synchronisation périodique (REQ-012)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    ipc.runSync.mockReset();
    ipc.runSync.mockResolvedValue(outcome());
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("appelle run_sync à t=0 puis toutes les 3 min", async () => {
    renderHook(() => useSyncLoop(() => false));

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(1);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(SYNC_INTERVAL_MS);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(2);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(SYNC_INTERVAL_MS);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(3);
  });

  it("n'invoque jamais deux passes simultanément", async () => {
    let resolveFirst!: (o: SyncOutcome) => void;
    ipc.runSync.mockImplementationOnce(
      () =>
        new Promise<SyncOutcome>((resolve) => {
          resolveFirst = resolve;
        }),
    );
    renderHook(() => useSyncLoop(() => false));

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(1);

    // Deux cadences s'écoulent pendant que le premier appel est toujours en vol.
    await act(async () => {
      await vi.advanceTimersByTimeAsync(SYNC_INTERVAL_MS * 2);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(1);

    await act(async () => {
      resolveFirst(outcome());
      await vi.advanceTimersByTimeAsync(0);
    });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(SYNC_INTERVAL_MS);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(2);
  });

  it("arrête la boucle après un SyncOutcome « reconnexion nécessaire » (AC-021)", async () => {
    ipc.runSync.mockResolvedValue(outcome({ account_status: "needs_reconnect" }));
    renderHook(() => useSyncLoop(() => false));

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(1);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(SYNC_INTERVAL_MS * 3);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(1);
  });

  it("n'appelle plus run_sync après démontage", async () => {
    const { unmount } = renderHook(() => useSyncLoop(() => false));

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(1);

    unmount();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(SYNC_INTERVAL_MS * 3);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(1);
  });

  it("suspend un tic pendant une simulation en cours, sans casser la cadence", async () => {
    const { rerender } = renderHook(({ skip }: { skip: boolean }) => useSyncLoop(() => skip), {
      initialProps: { skip: true },
    });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(ipc.runSync).not.toHaveBeenCalled();

    rerender({ skip: false });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(SYNC_INTERVAL_MS);
    });
    expect(ipc.runSync).toHaveBeenCalledTimes(1);
  });
});
