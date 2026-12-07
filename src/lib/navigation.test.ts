import { describe, expect, it } from "vitest";
import type { InstallState } from "@/ipc";
import { resolveScreen } from "./navigation";
import { toFailureState } from "./useIpcCall";

const installed: InstallState = { step: "gpu", status: "done", progress_pct: 100, message: "" };

describe("resolveScreen", () => {
  it("installation tant que l'IA n'est pas installée ou état inconnu", () => {
    expect(resolveScreen({ install: null, account: null, retrieved: false })).toBe("onboarding");
    expect(
      resolveScreen({
        install: { ...installed, status: "running" },
        account: null,
        retrieved: false,
      }),
    ).toBe("onboarding");
  });

  it("onglet « Connexion Gmail » tant que la boîte n'a jamais été connectée (V2 : plus de config tenant, hotfix LOT-V2-03d : onglet au lieu de l'écran d'onboarding)", () => {
    expect(resolveScreen({ install: installed, account: null, retrieved: false })).toBe("connect");
    expect(
      resolveScreen({
        install: installed,
        account: { email: null, status: "disconnected" },
        retrieved: false,
      }),
    ).toBe("connect");
  });

  it("écran de reconnexion autonome uniquement sur une session qui a expiré (needs_reconnect, REQ-010)", () => {
    expect(
      resolveScreen({
        install: installed,
        account: { email: null, status: "needs_reconnect" },
        retrieved: false,
      }),
    ).toBe("connect");
    // Même déjà récupéré au moins une fois, une session expirée reste
    // prioritaire sur le tableau de bord.
    expect(
      resolveScreen({
        install: installed,
        account: { email: null, status: "needs_reconnect" },
        retrieved: true,
      }),
    ).toBe("connect");
  });

  it("onglet « Connexion Gmail » (clic 3/3) quand la boîte est connectée mais jamais rien n'a été récupéré (hotfix LOT-V2-03d)", () => {
    expect(
      resolveScreen({
        install: installed,
        account: { email: "a@c.fr", status: "connected" },
        retrieved: false,
      }),
    ).toBe("connect");
  });

  it("tableau de bord quand tout est prêt et qu'une récupération a déjà eu lieu", () => {
    expect(
      resolveScreen({
        install: installed,
        account: { email: "a@c.fr", status: "connected" },
        retrieved: true,
      }),
    ).toBe("dashboard");
  });
});

describe("toFailureState", () => {
  it("not_implemented → indisponible", () => {
    expect(toFailureState({ kind: "not_implemented", message: "x" })).toEqual({
      status: "unavailable",
    });
  });
  it("erreur typée → message FR ; inconnue → message générique", () => {
    expect(toFailureState({ kind: "gmail", message: "Gmail injoignable." })).toEqual({
      status: "error",
      message: "Gmail injoignable.",
    });
    expect(toFailureState(new Error("boom"))).toMatchObject({ status: "error" });
  });
});
