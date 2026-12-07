/**
 * `useInitialScreen` (re-revue LOT-V2-03b, H-02) : signal « déjà récupéré »
 * au démarrage complet de l'app, combinant `get_classifications` et
 * `get_write_gate` — cf. le commentaire détaillé dans `routes.tsx`.
 */
import { render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AccountInfo, InstallState, WriteGate } from "@/ipc";

const m = vi.hoisted(() => ({
  getInstallState: vi.fn(),
  getAccount: vi.fn(),
  getClassifications: vi.fn(),
  getWriteGate: vi.fn(),
}));

vi.mock("@/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/ipc")>()),
  ...m,
}));

const { useInitialScreen } = await import("./routes");

const INSTALLED: InstallState = { step: "gpu", status: "done", progress_pct: 100, message: "" };
const CONNECTED: AccountInfo = { email: "moi@gmail.com", status: "connected" };
const NEVER_RUN: WriteGate = {
  simulation_count: 0,
  simulation_validated: false,
  writing_unlocked: false,
};

function Probe() {
  const screenId = useInitialScreen();
  return <p>{screenId ?? "…"}</p>;
}

beforeEach(() => {
  vi.clearAllMocks();
  m.getInstallState.mockResolvedValue(INSTALLED);
  m.getAccount.mockResolvedValue(CONNECTED);
  m.getClassifications.mockResolvedValue([]);
  m.getWriteGate.mockResolvedValue(NEVER_RUN);
});

describe("useInitialScreen — re-revue H-02 (angle mort boîte vide)", () => {
  it("connectée, aucune classification persistée, mais une récupération a déjà eu lieu (0 mail classé) : tableau de bord, pas l'onboarding", async () => {
    m.getClassifications.mockResolvedValue([]);
    m.getWriteGate.mockResolvedValue({
      simulation_count: 1,
      simulation_validated: false,
      writing_unlocked: false,
    });

    render(<Probe />);
    expect(await screen.findByText("dashboard")).toBeVisible();
  });

  it("connectée, aucune classification, aucune récupération jamais lancée : onglet « Connexion Gmail » (clic 3/3, hotfix LOT-V2-03d)", async () => {
    m.getClassifications.mockResolvedValue([]);
    m.getWriteGate.mockResolvedValue(NEVER_RUN);

    render(<Probe />);
    expect(await screen.findByText("connect")).toBeVisible();
  });

  it("get_write_gate indisponible (`null`) mais des classifications existent : tableau de bord quand même", async () => {
    m.getClassifications.mockResolvedValue([{ gmail_id: "1" }]);
    m.getWriteGate.mockRejectedValue({
      kind: "not_implemented",
      message: "Pas encore disponible.",
    });

    render(<Probe />);
    expect(await screen.findByText("dashboard")).toBeVisible();
  });
});
