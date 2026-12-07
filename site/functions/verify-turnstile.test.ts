// @vitest-environment node
//
// Environnement `node` explicite (pas `jsdom`, défini pour le reste de
// `site/` dans vitest.config.ts) : cette fonction s'exécute dans un runtime
// Workers-like (Fetch API standard), jamais dans un DOM — pas de pollution
// par les globals jsdom, Request/Response/fetch/AbortSignal viennent du
// runtime Node natif (>= 18), comme en production Cloudflare Pages.
import { afterEach, describe, expect, it, vi } from "vitest";

import { onRequestPost } from "./verify-turnstile";
import type { Env, EventContext, R2Bucket, R2ObjectBody, RateLimit } from "./types";

const SITEVERIFY_URL = "https://challenges.cloudflare.com/turnstile/v0/siteverify";

function makeRequest(body: unknown, url = "https://locamail.fr/verify-turnstile"): Request {
  return new Request(url, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
}

function makeContext(body: unknown, env: Env, url?: string): EventContext<Env> {
  return { request: makeRequest(body, url), env };
}

function mockBucket(object: R2ObjectBody | null): R2Bucket {
  return { get: vi.fn().mockResolvedValue(object) };
}

function readableStreamFromText(text: string): ReadableStream {
  return new ReadableStream({
    start(controller) {
      controller.enqueue(new TextEncoder().encode(text));
      controller.close();
    },
  });
}

function siteverifyOk(body: Record<string, unknown>) {
  return vi.fn().mockResolvedValue(new Response(JSON.stringify({ success: true, ...body }), { status: 200 }));
}

function bucketWithArtifact(): R2Bucket {
  return mockBucket({
    body: readableStreamFromText("contenu"),
    size: 7,
    httpMetadata: { contentType: "application/octet-stream" },
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("POST /verify-turnstile — REQ-039, REQ-042 (LOT-V2-13)", () => {
  it("jeton absent → refus 400, siteverify jamais appelé", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const response = await onRequestPost(makeContext({}, { TURNSTILE_SECRET_KEY: "secret" }));

    expect(response.status).toBe(400);
    const json = await response.json();
    expect(json.error).toBe("jeton_absent");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("secret absent (TURNSTILE_SECRET_KEY non configuré) → refus 503, siteverify jamais appelé", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);

    const response = await onRequestPost(makeContext({ token: "un-jeton" }, {}));

    expect(response.status).toBe(503);
    const json = await response.json();
    expect(json.error).toBe("configuration_manquante");
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("siteverify success:false → refus 403, aucun artefact servi", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ success: false, "error-codes": ["invalid-input-response"] }), {
        status: 200,
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    const response = await onRequestPost(
      makeContext({ token: "un-jeton" }, { TURNSTILE_SECRET_KEY: "secret" }),
    );

    expect(response.status).toBe(403);
    const json = await response.json();
    expect(json.error).toBe("jeton_invalide");
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledWith(SITEVERIFY_URL, expect.objectContaining({ method: "POST" }));
  });

  it("échec réseau vers siteverify → refus 502 (fail-closed), pas de retry aveugle", async () => {
    const fetchMock = vi.fn().mockRejectedValue(new Error("network down"));
    vi.stubGlobal("fetch", fetchMock);

    const response = await onRequestPost(
      makeContext({ token: "un-jeton" }, { TURNSTILE_SECRET_KEY: "secret" }),
    );

    expect(response.status).toBe(502);
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it("hostname incohérent avec la requête → refus 403", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ success: true, hostname: "un-autre-site.example", action: "download" }), {
        status: 200,
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    const response = await onRequestPost(
      makeContext(
        { token: "un-jeton" },
        { TURNSTILE_SECRET_KEY: "secret" },
        "https://locamail.fr/verify-turnstile",
      ),
    );

    expect(response.status).toBe(403);
    const json = await response.json();
    expect(json.error).toBe("jeton_invalide");
  });

  it("action incohérente (différente de 'download') → refus 403", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ success: true, hostname: "locamail.fr", action: "newsletter" }), {
        status: 200,
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    const response = await onRequestPost(
      makeContext({ token: "un-jeton" }, { TURNSTILE_SECRET_KEY: "secret" }),
    );

    expect(response.status).toBe(403);
  });

  it("jeton valide, hostname et action cohérents, binding R2 configuré → artefact servi (200)", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ success: true, hostname: "locamail.fr", action: "download" }), {
        status: 200,
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    const bucket = mockBucket({
      body: readableStreamFromText("contenu-binaire-simule"),
      size: 23,
      httpMetadata: { contentType: "application/octet-stream" },
    });

    const response = await onRequestPost(
      makeContext(
        { token: "un-jeton" },
        { TURNSTILE_SECRET_KEY: "secret", ARTIFACT_BUCKET: bucket },
      ),
    );

    expect(response.status).toBe(200);
    expect(response.headers.get("content-disposition")).toContain("LocaMail.dmg");
    expect(bucket.get).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledTimes(1); // seul siteverify — pas de second fetch quand R2 est configuré
  });

  it("jeton valide, sans binding R2, avec repli DOWNLOAD_ARTIFACT_URL → artefact proxyfié (200), URL jamais renvoyée au client", async () => {
    const fetchMock = vi.fn().mockImplementation((url: string) => {
      if (url === SITEVERIFY_URL) {
        return Promise.resolve(
          new Response(JSON.stringify({ success: true, hostname: "locamail.fr", action: "download" }), {
            status: 200,
          }),
        );
      }
      return Promise.resolve(
        new Response(readableStreamFromText("artefact-distant"), {
          status: 200,
          headers: { "content-type": "application/x-apple-diskimage" },
        }),
      );
    });
    vi.stubGlobal("fetch", fetchMock);

    const response = await onRequestPost(
      makeContext(
        { token: "un-jeton" },
        { TURNSTILE_SECRET_KEY: "secret", DOWNLOAD_ARTIFACT_URL: "https://interne.example/artefact.dmg" },
      ),
    );

    expect(response.status).toBe(200);
    expect(response.headers.get("content-disposition")).toContain("attachment");
    expect(fetchMock).toHaveBeenCalledTimes(2);
    // L'URL interne n'apparaît dans aucun header exposé au client.
    for (const [, value] of response.headers.entries()) {
      expect(value).not.toContain("interne.example");
    }
  });

  it("jeton valide mais aucun artefact configuré (ni R2 ni URL de repli) → refus 503, fail-closed", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ success: true, hostname: "locamail.fr", action: "download" }), {
        status: 200,
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    const response = await onRequestPost(
      makeContext({ token: "un-jeton" }, { TURNSTILE_SECRET_KEY: "secret" }),
    );

    expect(response.status).toBe(503);
    const json = await response.json();
    expect(json.error).toBe("artefact_non_configure");
  });

  it("ne transmet et ne journalise que le jeton et l'IP (REQ-042) — CF-Connecting-IP relayé à siteverify", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ success: true, hostname: "locamail.fr", action: "download" }), {
        status: 200,
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    const request = new Request("https://locamail.fr/verify-turnstile", {
      method: "POST",
      headers: { "content-type": "application/json", "CF-Connecting-IP": "203.0.113.7" },
      body: JSON.stringify({ token: "un-jeton" }),
    });
    const response = await onRequestPost({ request, env: { TURNSTILE_SECRET_KEY: "secret" } });

    expect(response.status).toBe(503); // pas d'artefact configuré dans ce test, hors sujet ici
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    const sentBody = JSON.parse(init.body as string);
    expect(sentBody).toEqual({ secret: "secret", response: "un-jeton", remoteip: "203.0.113.7" });
    expect(Object.keys(sentBody).sort()).toEqual(["remoteip", "response", "secret"]);
  });

  describe("TURNSTILE_EXPECTED_HOSTNAME défini — hostname exigé (L-01)", () => {
    const env = (): Env => ({
      TURNSTILE_SECRET_KEY: "secret",
      TURNSTILE_EXPECTED_HOSTNAME: "locamail.fr",
      ARTIFACT_BUCKET: bucketWithArtifact(),
    });

    it("hostname absent de la réponse siteverify → refus 403", async () => {
      vi.stubGlobal("fetch", siteverifyOk({ action: "download" }));

      const response = await onRequestPost(makeContext({ token: "un-jeton" }, env()));

      expect(response.status).toBe(403);
      expect((await response.json()).error).toBe("jeton_invalide");
    });

    it("hostname différent de la valeur configurée (même s'il égale l'hôte de la requête) → refus 403", async () => {
      vi.stubGlobal("fetch", siteverifyOk({ hostname: "preprod.locamail.pages.dev", action: "download" }));

      const response = await onRequestPost(
        makeContext({ token: "un-jeton" }, env(), "https://preprod.locamail.pages.dev/verify-turnstile"),
      );

      expect(response.status).toBe(403);
    });

    it("hostname présent et égal → artefact servi (200)", async () => {
      vi.stubGlobal("fetch", siteverifyOk({ hostname: "locamail.fr", action: "download" }));

      const response = await onRequestPost(makeContext({ token: "un-jeton" }, env()));

      expect(response.status).toBe(200);
    });
  });

  it("TURNSTILE_EXPECTED_HOSTNAME non défini et hostname absent (clés de test) → toléré (200)", async () => {
    vi.stubGlobal("fetch", siteverifyOk({ action: "download" }));

    const response = await onRequestPost(
      makeContext({ token: "un-jeton" }, { TURNSTILE_SECRET_KEY: "secret", ARTIFACT_BUCKET: bucketWithArtifact() }),
    );

    expect(response.status).toBe(200);
  });

  describe("DOWNLOAD_ARTIFACT_FILENAME validé avant Content-Disposition (L-02)", () => {
    it.each([
      'LocaMail.dmg"; filename="pirate.exe',
      "LocaMail\r\nSet-Cookie: x=1",
      "Loca Mail.dmg",
      "../LocaMail.dmg",
      ".dmg",
      "",
    ])("valeur hors allowlist %j → repli sur LocaMail.dmg", async (filename) => {
      vi.stubGlobal("fetch", siteverifyOk({ hostname: "locamail.fr", action: "download" }));
      vi.spyOn(console, "error").mockImplementation(() => {});

      const response = await onRequestPost(
        makeContext(
          { token: "un-jeton" },
          { TURNSTILE_SECRET_KEY: "secret", ARTIFACT_BUCKET: bucketWithArtifact(), DOWNLOAD_ARTIFACT_FILENAME: filename },
        ),
      );

      expect(response.status).toBe(200);
      expect(response.headers.get("content-disposition")).toBe('attachment; filename="LocaMail.dmg"');
    });

    it("valeur conforme → utilisée telle quelle", async () => {
      vi.stubGlobal("fetch", siteverifyOk({ hostname: "locamail.fr", action: "download" }));

      const response = await onRequestPost(
        makeContext(
          { token: "un-jeton" },
          {
            TURNSTILE_SECRET_KEY: "secret",
            ARTIFACT_BUCKET: bucketWithArtifact(),
            DOWNLOAD_ARTIFACT_FILENAME: "LocaMail-0.2.0_arm64.dmg",
          },
        ),
      );

      expect(response.headers.get("content-disposition")).toBe('attachment; filename="LocaMail-0.2.0_arm64.dmg"');
    });
  });

  describe("Rate limiting optionnel DOWNLOAD_RATE_LIMITER (M-01)", () => {
    function limiter(success: boolean): RateLimit {
      return { limit: vi.fn().mockResolvedValue({ success }) };
    }

    it("seuil dépassé → 429 avant tout appel à siteverify, clé = IP du client", async () => {
      const fetchMock = vi.fn();
      vi.stubGlobal("fetch", fetchMock);
      const rateLimiter = limiter(false);

      const request = new Request("https://locamail.fr/verify-turnstile", {
        method: "POST",
        headers: { "content-type": "application/json", "CF-Connecting-IP": "203.0.113.7" },
        body: JSON.stringify({ token: "un-jeton" }),
      });
      const response = await onRequestPost({
        request,
        env: { TURNSTILE_SECRET_KEY: "secret", DOWNLOAD_RATE_LIMITER: rateLimiter },
      });

      expect(response.status).toBe(429);
      expect((await response.json()).error).toBe("trop_de_requetes");
      expect(rateLimiter.limit).toHaveBeenCalledWith({ key: "203.0.113.7" });
      expect(fetchMock).not.toHaveBeenCalled();
    });

    it("sous le seuil → vérification normale", async () => {
      vi.stubGlobal("fetch", siteverifyOk({ hostname: "locamail.fr", action: "download" }));

      const response = await onRequestPost(
        makeContext(
          { token: "un-jeton" },
          { TURNSTILE_SECRET_KEY: "secret", ARTIFACT_BUCKET: bucketWithArtifact(), DOWNLOAD_RATE_LIMITER: limiter(true) },
        ),
      );

      expect(response.status).toBe(200);
    });

    it("binding en erreur → limite ignorée (fail-open), Turnstile reste exigé", async () => {
      const fetchMock = vi.fn().mockResolvedValue(new Response(JSON.stringify({ success: false }), { status: 200 }));
      vi.stubGlobal("fetch", fetchMock);
      vi.spyOn(console, "error").mockImplementation(() => {});

      const response = await onRequestPost(
        makeContext(
          { token: "un-jeton" },
          {
            TURNSTILE_SECRET_KEY: "secret",
            ARTIFACT_BUCKET: bucketWithArtifact(),
            DOWNLOAD_RATE_LIMITER: { limit: vi.fn().mockRejectedValue(new Error("indisponible")) },
          },
        ),
      );

      expect(response.status).toBe(403);
      expect(fetchMock).toHaveBeenCalledTimes(1);
    });
  });
});
