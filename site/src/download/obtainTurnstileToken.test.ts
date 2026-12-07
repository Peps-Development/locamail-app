/**
 * Toutes les voies de non-résolution du widget Turnstile rejettent la Promise
 * (correctif H-01 de la revue LOT-V2-13) — y compris le délai maximal côté
 * client, réarmé quand Cloudflare exige une interaction.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  obtainTurnstileToken,
  TURNSTILE_INTERACTIVE_DEADLINE_MS,
  TURNSTILE_TOKEN_DEADLINE_MS,
  TurnstileTokenError,
} from "@/download/obtainTurnstileToken";
import type { TurnstileApi, TurnstileRenderOptions } from "@/download/turnstileTypes";

function captureOptions(): { api: TurnstileApi; options: () => TurnstileRenderOptions } {
  let saved: TurnstileRenderOptions | undefined;
  const api: TurnstileApi = {
    render: (_container, options) => {
      saved = options;
      return "widget-de-test";
    },
    execute: () => {},
    reset: () => {},
    remove: () => {},
  };
  return {
    api,
    options: () => {
      if (!saved) throw new Error("render() non appelé");
      return saved;
    },
  };
}

function start(api: TurnstileApi, onInteractionChange = vi.fn()) {
  const promise = obtainTurnstileToken({
    turnstile: api,
    container: document.createElement("div"),
    siteKey: "cle-de-test",
    onInteractionChange,
  });
  // Évite un rejet non géré avant que le test n'attache son assertion.
  promise.catch(() => {});
  return promise;
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("obtainTurnstileToken — aucune Promise en suspens (H-01)", () => {
  it("rend le widget en interaction-only + execute (invisible sauf interaction exigée)", () => {
    const { api, options } = captureOptions();
    void start(api);

    expect(options().appearance).toBe("interaction-only");
    expect(options().execution).toBe("execute");
    expect(options()["timeout-callback"]).toBeTypeOf("function");
  });

  it.each([
    ["error-callback", "erreur"],
    ["expired-callback", "jeton_expire"],
    ["timeout-callback", "defi_interactif_expire"],
    ["unsupported-callback", "navigateur_non_supporte"],
  ] as const)("%s → rejet %s", async (callbackName, reason) => {
    const { api, options } = captureOptions();
    const promise = start(api);

    options()[callbackName]?.("code");

    await expect(promise).rejects.toEqual(new TurnstileTokenError(reason));
  });

  it("aucun callback → rejet delai_maximal_depasse au bout du délai nominal", async () => {
    const { api } = captureOptions();
    const promise = start(api);

    await vi.advanceTimersByTimeAsync(TURNSTILE_TOKEN_DEADLINE_MS);

    await expect(promise).rejects.toMatchObject({ reason: "delai_maximal_depasse" });
  });

  it("interaction exigée → délai réarmé (le visiteur a le temps de répondre), puis rejet s'il ne répond jamais", async () => {
    const { api, options } = captureOptions();
    const onInteractionChange = vi.fn();
    const promise = start(api, onInteractionChange);
    let settled = false;
    promise.then(
      () => (settled = true),
      () => (settled = true),
    );

    options()["before-interactive-callback"]?.();
    expect(onInteractionChange).toHaveBeenLastCalledWith(true);

    await vi.advanceTimersByTimeAsync(TURNSTILE_TOKEN_DEADLINE_MS);
    expect(settled).toBe(false);

    await vi.advanceTimersByTimeAsync(TURNSTILE_INTERACTIVE_DEADLINE_MS - TURNSTILE_TOKEN_DEADLINE_MS);
    await expect(promise).rejects.toMatchObject({ reason: "delai_maximal_depasse" });
    expect(onInteractionChange).toHaveBeenLastCalledWith(false);
  });

  it("jeton obtenu → résolu ; un callback tardif est ignoré, le délai est annulé", async () => {
    const { api, options } = captureOptions();
    const promise = start(api);

    options().callback?.("jeton-valide");
    options()["timeout-callback"]?.();
    await vi.advanceTimersByTimeAsync(TURNSTILE_INTERACTIVE_DEADLINE_MS);

    await expect(promise).resolves.toBe("jeton-valide");
    expect(vi.getTimerCount()).toBe(0);
  });

  it("exception levée par render() → rejet erreur (jamais de Promise en suspens)", async () => {
    const api: TurnstileApi = {
      render: () => {
        throw new Error("sitekey invalide");
      },
      execute: () => {},
      reset: () => {},
      remove: () => {},
    };

    await expect(start(api)).rejects.toMatchObject({ reason: "erreur" });
  });
});
