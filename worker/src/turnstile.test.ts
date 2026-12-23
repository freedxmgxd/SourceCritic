import { describe, expect, it, vi } from "vitest";
import { TURNSTILE_VERIFY_URL, isLocalRequest, verifyTurnstile } from "./turnstile";

function fakeFetch(payload: unknown, status = 200) {
  return vi.fn(
    async (_input: RequestInfo | URL, _init?: RequestInit) =>
      new Response(JSON.stringify(payload), { status }),
  );
}

describe("isLocalRequest", () => {
  it("detects localhost and 127.0.0.1", () => {
    expect(isLocalRequest("http://localhost:8787/x")).toBe(true);
    expect(isLocalRequest("http://127.0.0.1:8787/x")).toBe(true);
    expect(isLocalRequest("https://sourcecritic-api.juniorzatchbel.workers.dev/x")).toBe(false);
  });
});

describe("verifyTurnstile", () => {
  it("skips verification only locally when the secret is unset", async () => {
    const fetchImpl = fakeFetch({ success: true });
    const local = await verifyTurnstile({
      token: "t",
      remoteIp: null,
      secret: undefined,
      requestUrl: "http://localhost:8787/games/celeste/reviews/me",
      fetchImpl,
    });
    expect(local).toEqual({ ok: true, skipped: true, errorCodes: [] });
    expect(fetchImpl).not.toHaveBeenCalled();
  });

  it("fails closed in production when the secret is unset", async () => {
    const fetchImpl = fakeFetch({ success: true });
    const res = await verifyTurnstile({
      token: "t",
      remoteIp: null,
      secret: undefined,
      requestUrl: "https://sourcecritic-api.juniorzatchbel.workers.dev/games/celeste/reviews/me",
      fetchImpl,
    });
    expect(res.ok).toBe(false);
    expect(fetchImpl).not.toHaveBeenCalled();
  });

  it("does not skip locally when a secret is configured", async () => {
    const fetchImpl = fakeFetch({ success: false, "error-codes": ["invalid-input-response"] });
    const res = await verifyTurnstile({
      token: "bad",
      remoteIp: null,
      secret: "secret",
      requestUrl: "http://localhost:8787/x",
      fetchImpl,
    });
    expect(res).toEqual({ ok: false, skipped: false, errorCodes: ["invalid-input-response"] });
  });

  it("posts secret, token, and CF-Connecting-IP to siteverify", async () => {
    const fetchImpl = fakeFetch({ success: true });
    const res = await verifyTurnstile({
      token: "client-token",
      remoteIp: "203.0.113.7",
      secret: "secret",
      requestUrl: "https://sourcecritic-api.juniorzatchbel.workers.dev/x",
      fetchImpl,
    });
    expect(res.ok).toBe(true);
    const [url, init] = fetchImpl.mock.calls[0];
    expect(url).toBe(TURNSTILE_VERIFY_URL);
    expect(init?.method).toBe("POST");
    const body = init?.body as URLSearchParams;
    expect(body.get("secret")).toBe("secret");
    expect(body.get("response")).toBe("client-token");
    expect(body.get("remoteip")).toBe("203.0.113.7");
  });

  it("fails when siteverify returns a non-2xx status", async () => {
    const res = await verifyTurnstile({
      token: "t",
      remoteIp: null,
      secret: "secret",
      requestUrl: "https://example.com/x",
      fetchImpl: fakeFetch({}, 500),
    });
    expect(res).toEqual({ ok: false, skipped: false, errorCodes: ["siteverify-http-500"] });
  });
});
