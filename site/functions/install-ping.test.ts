// @vitest-environment node
//
// Environnement `node` explicite, comme `verify-turnstile.test.ts` : la
// fonction s'exécute dans un runtime Workers-like (Fetch API standard).
import { afterEach, describe, expect, it, vi } from "vitest";

import { onRequestPost } from "./install-ping";
import type { AnalyticsEngineDataset, EventContext, InstallPingEnv } from "./types";

function makeRequest(body: string, headers: Record<string, string> = {}): Request {
  return new Request("https://locamail.fr/install-ping", {
    method: "POST",
    headers: { "content-type": "application/json", ...headers },
    body,
  });
}

function makeContext(body: string, env: InstallPingEnv, headers?: Record<string, string>): EventContext<InstallPingEnv> {
  return { request: makeRequest(body, headers), env };
}

function mockCounter() {
  return { writeDataPoint: vi.fn<AnalyticsEngineDataset["writeDataPoint"]>() };
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("POST /install-ping — REQ-040, REQ-042 (LOT-V2-14)", () => {
  it('corps exact {"v":1} → 204 et un seul point de données constant', async () => {
    const counter = mockCounter();

    const response = await onRequestPost(makeContext('{"v":1}', { INSTALL_PING_COUNTER: counter }));

    expect(response.status).toBe(204);
    expect(counter.writeDataPoint).toHaveBeenCalledTimes(1);
    expect(counter.writeDataPoint).toHaveBeenCalledWith({ indexes: ["install"], blobs: ["v1"], doubles: [1] });
  });

  it("IP, User-Agent et cookie présents → jamais repris dans le point de données (REQ-042)", async () => {
    const counter = mockCounter();
    const headers = {
      "CF-Connecting-IP": "203.0.113.7",
      "User-Agent": "LocaMail/2.0 (aleksander@exemple.fr)",
      Cookie: "session=abc",
    };

    const response = await onRequestPost(makeContext('{"v":1}', { INSTALL_PING_COUNTER: counter }, headers));

    expect(response.status).toBe(204);
    const written = JSON.stringify(counter.writeDataPoint.mock.calls);
    for (const value of Object.values(headers)) {
      expect(written).not.toContain(value);
    }
  });

  it.each([
    ["champ supplémentaire (PII)", '{"v":1,"email":"x@exemple.fr"}'],
    ["contenu de mail", '{"v":1,"subject":"Facture"}'],
    ["mauvaise version", '{"v":2}'],
    ["objet vide", "{}"],
    ["JSON invalide", "pas du json"],
    ["corps vide", ""],
  ])("%s → 400, rien n'est compté", async (_label, body) => {
    const counter = mockCounter();

    const response = await onRequestPost(makeContext(body, { INSTALL_PING_COUNTER: counter }));

    expect(response.status).toBe(400);
    expect(counter.writeDataPoint).not.toHaveBeenCalled();
  });

  it("corps au-delà du plafond → 413, rien n'est compté", async () => {
    const counter = mockCounter();

    const response = await onRequestPost(
      makeContext(JSON.stringify({ v: 1, pad: "x".repeat(500) }), { INSTALL_PING_COUNTER: counter }),
    );

    expect(response.status).toBe(413);
    expect(counter.writeDataPoint).not.toHaveBeenCalled();
  });

  it("binding INSTALL_PING_COUNTER absent → 503", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});

    const response = await onRequestPost(makeContext('{"v":1}', {}));

    expect(response.status).toBe(503);
    expect((await response.json()).error).toBe("compteur_non_configure");
  });

  it("écriture Analytics Engine en erreur → 503", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    const counter = mockCounter();
    counter.writeDataPoint.mockImplementation(() => {
      throw new Error("indisponible");
    });

    const response = await onRequestPost(makeContext('{"v":1}', { INSTALL_PING_COUNTER: counter }));

    expect(response.status).toBe(503);
    expect((await response.json()).error).toBe("compteur_indisponible");
  });
});
