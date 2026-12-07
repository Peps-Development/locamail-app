import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
const listen = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: (...a: unknown[]) => listen(...a) }));

const ipc = await import("./ipc");

describe("ipc — wrappers typés", () => {
  beforeEach(() => {
    invoke.mockReset().mockResolvedValue(undefined);
    listen.mockReset();
  });

  it.each([
    [() => ipc.runPreflight(), "run_preflight", undefined],
    [() => ipc.startInstall(), "start_install", undefined],
    [() => ipc.getInstallState(), "get_install_state", undefined],
    [() => ipc.exportLogs(), "export_logs", undefined],
    [() => ipc.connectGmail(), "connect_gmail", undefined],
    [() => ipc.disconnectGmail(), "disconnect_gmail", undefined],
    [() => ipc.getAccount(), "get_account", undefined],
    [() => ipc.runMiniSimulation(), "run_mini_simulation", undefined],
    [() => ipc.getClassifications(), "get_classifications", undefined],
    [() => ipc.getTelemetrySetting(), "get_telemetry_setting", undefined],
    [() => ipc.setTelemetrySetting(true), "set_telemetry_setting", { enabled: true }],
    [() => ipc.reportInstallPing(), "report_install_ping", undefined],
    [() => ipc.openPrivacyPolicy(), "open_privacy_policy", undefined],
    [() => ipc.startStyleAnalysis(), "start_style_analysis", undefined],
    [() => ipc.getStyleAnalysisState(), "get_style_analysis_state", undefined],
    [() => ipc.previewDraft(42), "preview_draft", { email_meta_id: 42 }],
    [
      () => ipc.createGmailDraft(42, "corps édité"),
      "create_gmail_draft",
      { email_meta_id: 42, body: "corps édité" },
    ],
    [() => ipc.listDrafts(), "list_drafts", undefined],
    [() => ipc.getFullMessageBody("g1"), "get_full_message_body", { gmail_id: "g1" }],
    [
      () => ipc.correctSenderClassification("g1", "facture"),
      "correct_sender_classification",
      { gmail_id: "g1", new_category: "facture" },
    ],
    [() => ipc.undoCorrection("g1"), "undo_correction", { gmail_id: "g1" }],
  ])("appelle la commande Rust attendue (%#)", async (call, cmd, args) => {
    await call();
    if (args === undefined) expect(invoke).toHaveBeenCalledWith(cmd);
    else expect(invoke).toHaveBeenCalledWith(cmd, args);
  });

  it("onInstallProgress relaie le payload InstallState", async () => {
    listen.mockImplementation((_evt: string, handler: (e: { payload: unknown }) => void) => {
      handler({
        payload: { step: "engine", status: "running", progress_pct: 40, message: "Démarrage" },
      });
      return Promise.resolve(() => {});
    });
    const cb = vi.fn();
    await ipc.onInstallProgress(cb);
    expect(listen).toHaveBeenCalledWith("install://progress", expect.any(Function));
    expect(cb).toHaveBeenCalledWith(expect.objectContaining({ step: "engine", progress_pct: 40 }));
  });

  it("reconnaît une AppError sérialisée et en extrait le message", () => {
    const err = { kind: "not_implemented", message: "Pas encore disponible." };
    expect(ipc.isAppError(err)).toBe(true);
    expect(ipc.errorMessage(err)).toBe("Pas encore disponible.");
    expect(ipc.isAppError({ kind: "inconnu", message: "x" })).toBe(false);
    expect(ipc.isAppError("boom")).toBe(false);
    expect(ipc.errorMessage("boom")).toMatch(/erreur inattendue/i);
  });
});
