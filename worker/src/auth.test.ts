import { describe, expect, it } from "vitest";
import {
  DEFAULT_RETURN_TO,
  appendAuthFragment,
  extractBearerToken,
  generateRandomToken,
  getCorsHeaders,
  hashSessionToken,
  isAllowedOrigin,
  validateReturnTo,
} from "./auth";

describe("validateReturnTo", () => {
  it("defaults to https://sourcecritic.com/ when missing or empty", () => {
    expect(validateReturnTo(null)).toBe(DEFAULT_RETURN_TO);
    expect(validateReturnTo(undefined)).toBe(DEFAULT_RETURN_TO);
    expect(validateReturnTo("")).toBe(DEFAULT_RETURN_TO);
  });

  it("allows sourcecritic.com, www.sourcecritic.com, localhost, and 127.0.0.1", () => {
    expect(validateReturnTo("https://sourcecritic.com/games/celeste/")).toBe(
      "https://sourcecritic.com/games/celeste/",
    );
    expect(
      validateReturnTo("https://www.sourcecritic.com/games/celeste/?tab=users"),
    ).toBe("https://www.sourcecritic.com/games/celeste/?tab=users");
    expect(validateReturnTo("http://localhost:8080/games/celeste/")).toBe(
      "http://localhost:8080/games/celeste/",
    );
    expect(validateReturnTo("http://127.0.0.1:4173/")).toBe(
      "http://127.0.0.1:4173/",
    );
  });

  it("blocks open redirects to external or spoofed domains", () => {
    expect(validateReturnTo("https://evil.com/phish")).toBe(DEFAULT_RETURN_TO);
    expect(validateReturnTo("https://sourcecritic.com.evil.com/")).toBe(
      DEFAULT_RETURN_TO,
    );
    expect(validateReturnTo("https://sourcecritic.com@evil.com/")).toBe(
      DEFAULT_RETURN_TO,
    );
    expect(validateReturnTo("http://sourcecritic.com/")).toBe(
      DEFAULT_RETURN_TO,
    );
    expect(validateReturnTo("javascript:alert(1)")).toBe(DEFAULT_RETURN_TO);
    expect(validateReturnTo("//evil.com/path")).toBe(DEFAULT_RETURN_TO);
  });
});

describe("CORS header matching", () => {
  it("matches allowed production and local development origins", () => {
    expect(isAllowedOrigin("https://sourcecritic.com")).toBe(true);
    expect(isAllowedOrigin("https://www.sourcecritic.com")).toBe(true);
    expect(isAllowedOrigin("http://127.0.0.1:8000")).toBe(true);
    expect(isAllowedOrigin("http://localhost:3000")).toBe(true);
  });

  it("rejects untrusted origins", () => {
    expect(isAllowedOrigin("https://evil.com")).toBe(false);
    expect(isAllowedOrigin("https://sourcecritic.com.evil.com")).toBe(false);
    expect(isAllowedOrigin("http://sourcecritic.com")).toBe(false);
    expect(isAllowedOrigin("https://sourcecritic.com/")).toBe(false);
    expect(isAllowedOrigin(null)).toBe(false);
  });

  it("sets Access-Control-Allow-Origin and Credentials only for allowed origins", () => {
    const allowed = getCorsHeaders("https://sourcecritic.com");
    expect(allowed.get("Access-Control-Allow-Origin")).toBe(
      "https://sourcecritic.com",
    );
    expect(allowed.get("Access-Control-Allow-Credentials")).toBe("true");
    expect(allowed.get("Access-Control-Allow-Headers")).toContain("Authorization");
    expect(allowed.get("Access-Control-Allow-Headers")).toContain("X-Confirm");
    expect(allowed.get("Vary")).toBe("Origin");

    const denied = getCorsHeaders("https://evil.com");
    expect(denied.get("Access-Control-Allow-Origin")).toBeNull();
    expect(denied.get("Access-Control-Allow-Credentials")).toBeNull();
    expect(denied.get("Vary")).toBe("Origin");
  });
});

describe("session token hashing", () => {
  it("hashes tokens deterministically with SHA-256 hex", async () => {
    const hash = await hashSessionToken("test-token");
    // Known SHA-256 of "test-token"
    expect(hash).toBe(
      "4c5dc9b7708905f77f5e5d16316b5dfb425e68cb326dcd55a860e90a7707031e",
    );
    expect(hash).toHaveLength(64);
  });

  it("generates 32-byte random tokens as 64-char hex strings", () => {
    const a = generateRandomToken(32);
    const b = generateRandomToken(32);
    expect(a).toMatch(/^[0-9a-f]{64}$/);
    expect(b).toMatch(/^[0-9a-f]{64}$/);
    expect(a).not.toBe(b);
  });

  it("extracts Bearer tokens from Authorization headers", () => {
    expect(extractBearerToken("Bearer abc123")).toBe("abc123");
    expect(extractBearerToken("bearer deadbeef_01")).toBe("deadbeef_01");
    expect(extractBearerToken("Basic abc123")).toBeNull();
    expect(extractBearerToken("Bearer ")).toBeNull();
    expect(extractBearerToken(null)).toBeNull();
  });

  it("appends sc_auth fragment to return_to URLs", () => {
    expect(
      appendAuthFragment("https://sourcecritic.com/game/celeste/#user-reviews", "tok123"),
    ).toBe("https://sourcecritic.com/game/celeste/#sc_auth=tok123&sc_tab=user-reviews");
  });
});
