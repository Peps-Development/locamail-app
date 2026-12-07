/**
 * Flux complet du bouton de téléchargement protégé par l'épreuve de calcul du
 * site (REQ-039, LOT-34, D-032) : widget chargé seulement au clic, succès,
 * refus du serveur, délai dépassé, URL refusée. Le widget ALTCHA (un élément
 * personnalisé) et `fetch` sont remplacés : aucun calcul réel, aucun réseau.
 * Le calcul réel contre le vrai PHP est rejoué par `tests/qa` et la capture
 * Chrome de `outputs/lot/evidence/LOT-34/`.
 */
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ALTCHA_DEADLINE_MS, DOWNLOAD_URL_PREFIX } from "@/download/altchaConfig";
import { GatedDownloadButton } from "@/download/GatedDownloadButton";

const loadAltchaMock = vi.hoisted(() => vi.fn<() => Promise<void>>());
const startDownloadMock = vi.hoisted(() => vi.fn<(url: string) => void>());

vi.mock("@/download/loadAltcha", () => ({ loadAltcha: loadAltchaMock }));
vi.mock("@/download/startDownload", () => ({ startDownload: startDownloadMock }));

const GOOD_URL = `${DOWNLOAD_URL_PREFIX}LocaMail.dmg`;

interface FakeBehavior {
  verify: (options: { controller: AbortController }) => Promise<{ payload: string } | null>;
  configured: Record<string, unknown>[];
  created: number;
  lateMethods: boolean;
  neverReady: boolean;
}

const behavior: FakeBehavior = { verify: async () => ({ payload: "charge-utile" }), configured: [], created: 0, lateMethods: false, neverReady: false };

/**
 * Le vrai widget (élément personnalisé Svelte) n'expose `configure` et `verify` qu'après sa
 * connexion au document, un tour de boucle plus tard : une première version du client les
 * appelait tout de suite et échouait dans Chrome. `behavior.lateMethods` rejoue ce délai.
 */
class FakeAltchaWidget extends HTMLElement {
  configure?: (config: Record<string, unknown>) => Promise<void>;
  verify?: (options: { controller: AbortController }) => Promise<{ payload: string } | null>;

  constructor() {
    super();
    behavior.created += 1;
    const install = (): void => {
      this.configure = async (config) => {
        behavior.configured.push(config);
      };
      this.verify = (options) => behavior.verify(options);
    };
    if (behavior.neverReady) {
      return;
    }
    if (behavior.lateMethods) {
      window.setTimeout(install, 5);
    } else {
      install();
    }
  }
}

if (!customElements.get("altcha-widget")) {
  customElements.define("altcha-widget", FakeAltchaWidget);
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
}

let fetchMock: ReturnType<typeof vi.fn>;

beforeEach(() => {
  behavior.verify = async () => ({ payload: "charge-utile" });
  behavior.configured = [];
  behavior.created = 0;
  behavior.lateMethods = false;
  behavior.neverReady = false;
  loadAltchaMock.mockReset().mockResolvedValue(undefined);
  startDownloadMock.mockReset();
  fetchMock = vi.fn(async () => jsonResponse({ url: GOOD_URL }));
  vi.stubGlobal("fetch", fetchMock);
  vi.stubGlobal("isSecureContext", true);
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

function renderButton(): void {
  render(<GatedDownloadButton productName="LocaMail" />);
}

function clickDownload(): void {
  fireEvent.click(screen.getByRole("button", { name: /Télécharger LocaMail/ }));
}

describe("GatedDownloadButton — REQ-039 (épreuve de calcul hébergée par le site, sans cookie)", () => {
  it("ne charge le widget et ne contacte le site qu'après un clic (jamais au rendu initial)", () => {
    renderButton();
    expect(loadAltchaMock).not.toHaveBeenCalled();
    expect(fetchMock).not.toHaveBeenCalled();
    expect(document.querySelector("altcha-widget")).toBeNull();

    clickDownload();
    expect(loadAltchaMock).toHaveBeenCalledTimes(1);
  });

  it("succès : épreuve invisible sans cookie, solution envoyée à /altcha, navigation vers la Release GitHub", async () => {
    renderButton();
    clickDownload();

    await waitFor(() => expect(startDownloadMock).toHaveBeenCalledWith(GOOD_URL));

    expect(behavior.configured).toHaveLength(1);
    expect(behavior.configured[0]).toMatchObject({
      challenge: "/altcha",
      credentials: "omit",
      display: "invisible",
      auto: "off",
      humanInteractionSignature: false,
    });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/altcha");
    expect(init.method).toBe("POST");
    expect(init.credentials).toBe("omit");
    expect(JSON.parse(String(init.body))).toEqual({ payload: "charge-utile" });
    expect(document.querySelector("altcha-widget")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("button", { name: /Télécharger LocaMail/ })).toBeEnabled();
  });

  it("bloque le bouton pendant le calcul et n'envoie qu'une seule solution", async () => {
    let finish: (value: { payload: string }) => void = () => {};
    behavior.verify = () => new Promise((resolve) => (finish = resolve));
    renderButton();
    clickDownload();

    const bouton = await screen.findByRole("button", { name: /Vérification en cours/ });
    expect(bouton).toBeDisabled();
    fireEvent.click(bouton);
    expect(behavior.created).toBe(1);
    expect(screen.getByRole("status")).toHaveTextContent(/Vérification en cours/);

    await act(async () => finish({ payload: "p" }));
    await waitFor(() => expect(startDownloadMock).toHaveBeenCalledTimes(1));
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it("refus « épreuve expirée » : message d'expiration annoncé, aucun téléchargement", async () => {
    fetchMock.mockResolvedValue(jsonResponse({ error: "epreuve_expiree", message: "x" }, 403));
    renderButton();
    clickDownload();

    expect(await screen.findByRole("alert")).toHaveTextContent(/a expiré/);
    expect(startDownloadMock).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: /Télécharger LocaMail/ })).toBeEnabled();
  });

  it.each([
    ["solution invalide", jsonResponse({ error: "solution_invalide" }, 403)],
    ["épreuve déjà utilisée", jsonResponse({ error: "epreuve_deja_utilisee" }, 403)],
    ["serveur indisponible", jsonResponse({ error: "configuration_manquante" }, 503)],
    ["réponse non JSON", new Response("<html>", { status: 500 })],
  ])("refus du serveur (%s) : message générique, aucun téléchargement", async (_nom, reponse) => {
    fetchMock.mockResolvedValue(reponse);
    renderButton();
    clickDownload();

    expect(await screen.findByRole("alert")).toHaveTextContent(/La vérification n'a pas abouti/);
    expect(startDownloadMock).not.toHaveBeenCalled();
  });

  it.each([
    ["autre domaine", "https://exemple.invalid/LocaMail.dmg"],
    ["http au lieu de https", GOOD_URL.replace("https:", "http:")],
    ["autre dépôt", "https://github.com/autre/depot/releases/latest/download/LocaMail.dmg"],
    ["version figée au lieu de la dernière", "https://github.com/Peps-Development/locamail-app/releases/download/v0/LocaMail.dmg"],
    ["paramètre en plus", `${GOOD_URL}?x=1`],
    ["identifiant dans l'URL", GOOD_URL.replace("https://", "https://u:p@")],
    ["pas une chaîne", 42],
  ])("refuse de naviguer vers une URL inattendue (%s)", async (_nom, url) => {
    fetchMock.mockResolvedValue(jsonResponse({ url }));
    renderButton();
    clickDownload();

    expect(await screen.findByRole("alert")).toBeVisible();
    expect(startDownloadMock).not.toHaveBeenCalled();
  });

  it("refuse une réponse sans URL", async () => {
    fetchMock.mockResolvedValue(jsonResponse({}));
    renderButton();
    clickDownload();

    expect(await screen.findByRole("alert")).toBeVisible();
    expect(startDownloadMock).not.toHaveBeenCalled();
  });

  it("le widget n'expose ses méthodes qu'un tour de boucle après sa connexion : le client attend", async () => {
    behavior.lateMethods = true;
    renderButton();
    clickDownload();

    await waitFor(() => expect(startDownloadMock).toHaveBeenCalledWith(GOOD_URL));
    expect(behavior.configured).toHaveLength(1);
  });

  it("widget qui n'expose jamais ses méthodes : message générique, widget retiré", async () => {
    behavior.lateMethods = true;
    behavior.neverReady = true;
    renderButton();
    clickDownload();

    expect(await screen.findByRole("alert", {}, { timeout: 3000 })).toHaveTextContent(/La vérification n'a pas abouti/);
    expect(fetchMock).not.toHaveBeenCalled();
    expect(document.querySelector("altcha-widget")).toBeNull();
  });

  it("calcul sans résultat : message générique, rien n'est envoyé au serveur", async () => {
    behavior.verify = async () => null;
    renderButton();
    clickDownload();

    expect(await screen.findByRole("alert")).toHaveTextContent(/La vérification n'a pas abouti/);
    expect(fetchMock).not.toHaveBeenCalled();
    expect(document.querySelector("altcha-widget")).toBeNull();
  });

  it("calcul qui lève une erreur : message générique, widget retiré", async () => {
    behavior.verify = async () => {
      throw new Error("calcul impossible");
    };
    renderButton();
    clickDownload();

    expect(await screen.findByRole("alert")).toBeVisible();
    expect(fetchMock).not.toHaveBeenCalled();
    expect(document.querySelector("altcha-widget")).toBeNull();
  });

  it("délai maximal : le calcul est interrompu et le bouton est de nouveau utilisable", async () => {
    vi.useFakeTimers();
    behavior.verify = ({ controller }) =>
      new Promise((resolve) => controller.signal.addEventListener("abort", () => resolve(null)));
    renderButton();
    clickDownload();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(ALTCHA_DEADLINE_MS - 1);
    });
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("button", { name: /Vérification en cours/ })).toBeDisabled();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(2);
    });
    expect(screen.getByRole("alert")).toHaveTextContent(/pas abouti à temps/);
    expect(fetchMock).not.toHaveBeenCalled();
    expect(document.querySelector("altcha-widget")).toBeNull();
    expect(screen.getByRole("button", { name: /Télécharger LocaMail/ })).toBeEnabled();
  });

  it("page non sécurisée : message explicite, rien n'est chargé", async () => {
    vi.stubGlobal("isSecureContext", false);
    renderButton();
    clickDownload();

    expect(await screen.findByRole("alert")).toHaveTextContent(/https:\/\/locamail\.fr/);
    expect(loadAltchaMock).not.toHaveBeenCalled();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("chargement du widget en échec : message générique, nouvel essai possible au clic suivant", async () => {
    loadAltchaMock.mockRejectedValueOnce(new Error("réseau"));
    renderButton();
    clickDownload();

    expect(await screen.findByRole("alert")).toHaveTextContent(/La vérification n'a pas abouti/);
    expect(startDownloadMock).not.toHaveBeenCalled();

    clickDownload();
    await waitFor(() => expect(startDownloadMock).toHaveBeenCalledWith(GOOD_URL));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("ne contient aucune mention de Cloudflare ni de Turnstile", () => {
    renderButton();
    expect(document.body.textContent).not.toMatch(/Cloudflare|Turnstile/i);
    expect(document.querySelector('script[src*="cloudflare"]')).toBeNull();
  });
});
