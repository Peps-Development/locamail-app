import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { StyleAnalysisProgress } from "@/ipc";

const ipc = vi.hoisted(() => ({
  getStyleAnalysisState: vi.fn(),
  onStyleProgress: vi.fn(),
}));

vi.mock("@/ipc", () => ipc);

const { useStyleAnalysisProgress, STYLE_POLL_INTERVAL_MS } =
  await import("./useStyleAnalysisProgress");

describe("useStyleAnalysisProgress (REQ-033/036)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    ipc.getStyleAnalysisState.mockReset();
    ipc.onStyleProgress.mockReset();
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "not_started" });
    ipc.onStyleProgress.mockResolvedValue(() => {});
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("lit l'état au montage", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "done" });
    const { result } = renderHook(() => useStyleAnalysisProgress());

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.state).toEqual({ status: "done" });
    expect(ipc.getStyleAnalysisState).toHaveBeenCalledTimes(1);
  });

  it("l'événement style://progress met à jour l'état immédiatement (n/300)", async () => {
    let emit!: (p: StyleAnalysisProgress) => void;
    ipc.onStyleProgress.mockImplementation((cb: (p: StyleAnalysisProgress) => void) => {
      emit = cb;
      return Promise.resolve(() => {});
    });
    const { result } = renderHook(() => useStyleAnalysisProgress());

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    act(() => emit({ done: 42, total: 300 }));
    expect(result.current.state).toEqual({ status: "running", done: 42, total: 300 });
  });

  it("polling de repli pendant running (couvre la relance manuelle, qui n'émet jamais l'événement)", async () => {
    ipc.getStyleAnalysisState
      .mockResolvedValueOnce({ status: "running", done: 0, total: 300 })
      .mockResolvedValueOnce({ status: "running", done: 50, total: 300 })
      .mockResolvedValueOnce({ status: "done" });
    const { result } = renderHook(() => useStyleAnalysisProgress());

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.state).toEqual({ status: "running", done: 0, total: 300 });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(STYLE_POLL_INTERVAL_MS);
    });
    expect(result.current.state).toEqual({ status: "running", done: 50, total: 300 });
    expect(ipc.getStyleAnalysisState).toHaveBeenCalledTimes(2);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(STYLE_POLL_INTERVAL_MS);
    });
    expect(result.current.state).toEqual({ status: "done" });
  });

  it("arrête le polling une fois not_started/done — aucun appel IPC supplémentaire", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "done" });
    renderHook(() => useStyleAnalysisProgress());

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(ipc.getStyleAnalysisState).toHaveBeenCalledTimes(1);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(STYLE_POLL_INTERVAL_MS * 5);
    });
    expect(ipc.getStyleAnalysisState).toHaveBeenCalledTimes(1);
  });

  it("n'écrit plus d'état après démontage", async () => {
    ipc.getStyleAnalysisState.mockResolvedValue({ status: "running", done: 1, total: 300 });
    const { unmount } = renderHook(() => useStyleAnalysisProgress());

    unmount();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(STYLE_POLL_INTERVAL_MS * 3);
    });
    // Aucune assertion de rendu possible après démontage ; l'absence de throw
    // (setState sur un composant démonté) est la garantie testée ici.
  });
});
