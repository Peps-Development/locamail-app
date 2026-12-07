/**
 * Flux complet du bouton de téléchargement gardé par Turnstile (REQ-039,
 * LOT-V2-13) : script chargé seulement à la demande, succès, échec annoncé.
 * `window.turnstile` et `fetch` sont entièrement mockés — aucun appel réseau
 * réel, aucune dépendance à un compte Cloudflare.
 */
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { GatedDownloadButton } from "@/download/GatedDownloadButton";
import { TURNSTILE_TOKEN_DEADLINE_MS } from "@/download/obtainTurnstileToken";
import type { TurnstileApi, TurnstileRenderOptions } from "@/download/turnstileTypes";

const SCRIPT_ID = "cf-turnstile-script";

type FakeOutcome =
  | { token: string }
  | { error: string }
  | { callback: "expired-callback" | "unsupported-callback" }
  /** Cloudflare exige une interaction, puis le défi expire sans réponse. */
  | { interactiveThen: "timeout-callback" }
  /** Cloudflare exige une interaction et le visiteur ne répond jamais. */
  | { interactiveForever: true }
  /** Le widget ne déclenche jamais aucun callback. */
  | { never: true };

/**
 * Simule la résolution du widget Turnstile : `render()` mémorise les
 * options, `execute()` déclenche le(s) callback(s) approprié(s) de façon
 * asynchrone (fidèle au vrai cycle `execution: "execute"`).
 */
function fakeTurnstileApi(outcome: FakeOutcome): TurnstileApi & { removed: string[] } {
  let savedOptions: TurnstileRenderOptions | undefined;
  const removed: string[] = [];
  return {
    removed,
    render: (_container, options) => {
      savedOptions = options;
      return "widget-de-test";
    },
    execute: (container) => {
      queueMicrotask(() => {
        if ("token" in outcome) {
          savedOptions?.callback?.(outcome.token);
        } else if ("error" in outcome) {
          savedOptions?.["error-callback"]?.(outcome.error);
        } else if ("callback" in outcome) {
          savedOptions?.[outcome.callback]?.();
        } else if ("interactiveThen" in outcome || "interactiveForever" in outcome) {
          // Cloudflare insère son défi interactif dans le conteneur.
          (container as HTMLElement).appendChild(document.createElement("iframe"));
          savedOptions?.["before-interactive-callback"]?.();
          if ("interactiveThen" in outcome) {
            savedOptions?.["timeout-callback"]?.();
          }
        }
      });
    },
    reset: () => {},
    remove: (widgetId) => {
      removed.push(String(widgetId));
    },
  };
}

/** Observateurs actifs — tous déconnectés après chaque test (aucune fuite entre tests). */
const activeObservers: MutationObserver[] = [];

/** Observe l'ajout du `<script>` Turnstile et simule son chargement réseau. */
function installFakeScriptLoad(api: TurnstileApi): MutationObserver {
  const observer = new MutationObserver((mutations) => {
    for (const mutation of mutations) {
      for (const node of Array.from(mutation.addedNodes)) {
        if (node instanceof HTMLScriptElement && node.id === SCRIPT_ID) {
          window.turnstile = api;
          node.dispatchEvent(new Event("load"));
        }
      }
    }
  });
  observer.observe(document.head, { childList: true });
  activeObservers.push(observer);
  return observer;
}

beforeEach(() => {
  document.getElementById(SCRIPT_ID)?.remove();
  delete window.turnstile;
  // jsdom n'implémente pas createObjectURL/revokeObjectURL, et logue un
  // avertissement "navigation to another Document" sur un vrai .click() —
  // on vérifie le déclenchement du téléchargement sans dépendre de la
  // navigation réelle (hors de portée de jsdom, pas du comportement testé ici).
  URL.createObjectURL = vi.fn(() => "blob:fake-url");
  URL.revokeObjectURL = vi.fn();
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
});

afterEach(() => {
  activeObservers.splice(0).forEach((observer) => observer.disconnect());
  document.getElementById(SCRIPT_ID)?.remove();
  delete window.turnstile;
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

function renderAndClick(): void {
  render(<GatedDownloadButton artifactFilenameFallback="LocaMail.dmg" productName="LocaMail" />);
  fireEvent.click(screen.getByRole("button", { name: /Télécharger LocaMail/ }));
}

describe("GatedDownloadButton — REQ-039 (Turnstile invisible, cookieless)", () => {
  it("ne charge le script Turnstile qu'après un clic (jamais au rendu initial)", () => {
    render(<GatedDownloadButton artifactFilenameFallback="LocaMail.dmg" productName="LocaMail" />);

    expect(document.getElementById(SCRIPT_ID)).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: /Télécharger LocaMail/ }));

    expect(document.getElementById(SCRIPT_ID)).not.toBeNull();
    const script = document.getElementById(SCRIPT_ID) as HTMLScriptElement;
    expect(script.src).toBe("https://challenges.cloudflare.com/turnstile/v0/api.js");
  });

  it("jeton valide → appelle /verify-turnstile sans cookie (credentials: omit) et déclenche le téléchargement", async () => {
    const observer = installFakeScriptLoad(fakeTurnstileApi({ token: "jeton-valide" }));
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(new Blob(["contenu"]), {
        status: 200,
        headers: { "content-disposition": 'attachment; filename="LocaMail.dmg"' },
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    render(<GatedDownloadButton artifactFilenameFallback="LocaMail.dmg" productName="LocaMail" />);
    fireEvent.click(screen.getByRole("button", { name: /Télécharger LocaMail/ }));

    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(1));
    expect(fetchMock).toHaveBeenCalledWith(
      "/verify-turnstile",
      expect.objectContaining({ method: "POST", credentials: "omit" }),
    );
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(JSON.parse(init.body as string)).toEqual({ token: "jeton-valide" });

    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    observer.disconnect();
  });

  it("vérification refusée par la fonction edge → message d'erreur annoncé (role=alert), bouton réactivé", async () => {
    const observer = installFakeScriptLoad(fakeTurnstileApi({ token: "jeton-quelconque" }));
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(
        JSON.stringify({ error: "jeton_invalide", message: "Vérification anti-robot échouée." }),
        { status: 403, headers: { "content-type": "application/json" } },
      ),
    );
    vi.stubGlobal("fetch", fetchMock);

    render(<GatedDownloadButton artifactFilenameFallback="LocaMail.dmg" productName="LocaMail" />);
    fireEvent.click(screen.getByRole("button", { name: /Télécharger LocaMail/ }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/Vérification anti-robot échouée/);
    expect(screen.getByRole("button", { name: /Télécharger LocaMail/ })).not.toBeDisabled();
    observer.disconnect();
  });

  it("échec du widget Turnstile lui-même (error-callback) → message d'erreur annoncé, aucun appel réseau", async () => {
    const observer = installFakeScriptLoad(fakeTurnstileApi({ error: "network-error" }));
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    render(<GatedDownloadButton artifactFilenameFallback="LocaMail.dmg" productName="LocaMail" />);
    fireEvent.click(screen.getByRole("button", { name: /Télécharger LocaMail/ }));

    await screen.findByRole("alert");
    expect(fetchMock).not.toHaveBeenCalled();
    observer.disconnect();
  });

  it("annonce l'état de vérification via une région aria-live polite pendant le chargement", () => {
    installFakeScriptLoad(fakeTurnstileApi({ token: "jeton-valide" }));
    vi.stubGlobal("fetch", vi.fn().mockReturnValue(new Promise(() => {})));

    render(<GatedDownloadButton artifactFilenameFallback="LocaMail.dmg" productName="LocaMail" />);
    fireEvent.click(screen.getByRole("button", { name: /Télécharger LocaMail/ }));

    expect(screen.getByRole("status")).toHaveTextContent(/Vérification anti-robot invisible en cours/);
  });

  it("le conteneur du widget n'est pas masqué par sr-only (un défi interactif doit pouvoir s'afficher)", () => {
    render(<GatedDownloadButton artifactFilenameFallback="LocaMail.dmg" productName="LocaMail" />);

    const container = screen.getByTestId("turnstile-conteneur");
    expect(container).not.toHaveClass("sr-only");
  });

  it("Cloudflare exige une interaction → défi visible dans le conteneur et consigne affichée/annoncée", async () => {
    installFakeScriptLoad(fakeTurnstileApi({ interactiveForever: true }));
    vi.stubGlobal("fetch", vi.fn());

    renderAndClick();

    expect(await screen.findByText(/Une vérification manuelle est requise/)).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent(/Vérification manuelle requise/);
    expect(screen.getByTestId("turnstile-conteneur").querySelector("iframe")).not.toBeNull();
  });

  it("défi interactif expiré (timeout-callback) → message d'erreur, bouton réactivé, widget retiré, aucun appel réseau (H-01)", async () => {
    const api = fakeTurnstileApi({ interactiveThen: "timeout-callback" });
    installFakeScriptLoad(api);
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    renderAndClick();

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/n'a pas abouti à temps/);
    expect(screen.getByRole("button", { name: /Télécharger LocaMail/ })).not.toBeDisabled();
    expect(screen.queryByText(/Une vérification manuelle est requise/)).toBeNull();
    expect(api.removed).toContain("widget-de-test");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("jeton expiré avant usage (expired-callback) → message d'erreur, bouton réactivé", async () => {
    installFakeScriptLoad(fakeTurnstileApi({ callback: "expired-callback" }));
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    renderAndClick();

    await screen.findByRole("alert");
    expect(screen.getByRole("button", { name: /Télécharger LocaMail/ })).not.toBeDisabled();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("navigateur non supporté (unsupported-callback) → message dédié", async () => {
    installFakeScriptLoad(fakeTurnstileApi({ callback: "unsupported-callback" }));
    vi.stubGlobal("fetch", vi.fn());

    renderAndClick();

    expect(await screen.findByRole("alert")).toHaveTextContent(/navigateur n'est pas pris en charge/);
  });

  it("widget muet (aucun callback) → délai maximal côté client dépassé, message d'erreur, bouton réactivé", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    installFakeScriptLoad(fakeTurnstileApi({ never: true }));
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    renderAndClick();
    expect(screen.getByRole("button", { name: /Vérification en cours/ })).toBeDisabled();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(TURNSTILE_TOKEN_DEADLINE_MS);
    });

    expect(screen.getByRole("alert")).toHaveTextContent(/n'a pas abouti à temps/);
    expect(screen.getByRole("button", { name: /Télécharger LocaMail/ })).not.toBeDisabled();
    expect(fetchMock).not.toHaveBeenCalled();
  });
});
