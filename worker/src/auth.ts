export const DEFAULT_RETURN_TO = "https://sourcecritic.com/";
export const SESSION_COOKIE_NAME = "sc_session";
export const OAUTH_STATE_COOKIE_NAME = "sc_oauth_state";
export const SESSION_MAX_AGE_SECONDS = 2_592_000; // 30 days
export const OAUTH_STATE_MAX_AGE_SECONDS = 600; // 10 minutes

function isAllowedOriginUrl(url: URL): boolean {
  if (url.username || url.password) {
    return false;
  }

  if (url.protocol === "https:") {
    return (
      (url.hostname === "sourcecritic.com" ||
        url.hostname === "www.sourcecritic.com") &&
      url.port === ""
    );
  }

  if (url.protocol === "http:") {
    return url.hostname === "127.0.0.1" || url.hostname === "localhost";
  }

  return false;
}

export function isAllowedOrigin(
  origin: string | null | undefined,
  configuredAllowedOrigin?: string,
): boolean {
  if (!origin) {
    return false;
  }

  let parsed: URL;
  try {
    parsed = new URL(origin);
  } catch {
    return false;
  }

  if (parsed.origin !== origin) {
    return false;
  }

  if (configuredAllowedOrigin && origin === configuredAllowedOrigin) {
    return true;
  }

  return isAllowedOriginUrl(parsed);
}

export function getCorsHeaders(
  origin: string | null | undefined,
  configuredAllowedOrigin?: string,
): Headers {
  const headers = new Headers();
  headers.set("Vary", "Origin");

  if (origin && isAllowedOrigin(origin, configuredAllowedOrigin)) {
    headers.set("Access-Control-Allow-Origin", origin);
    headers.set("Access-Control-Allow-Credentials", "true");
    headers.set(
      "Access-Control-Allow-Methods",
      "GET, POST, PUT, PATCH, DELETE, OPTIONS",
    );
    headers.set(
      "Access-Control-Allow-Headers",
      "Content-Type, Authorization, X-Confirm",
    );
  }

  return headers;
}

export function validateReturnTo(raw: string | null | undefined): string {
  if (!raw) {
    return DEFAULT_RETURN_TO;
  }

  let parsed: URL;
  try {
    parsed = new URL(raw);
  } catch {
    return DEFAULT_RETURN_TO;
  }

  if (!isAllowedOriginUrl(parsed)) {
    return DEFAULT_RETURN_TO;
  }

  return parsed.toString();
}

export function bytesToHex(bytes: Uint8Array): string {
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

export function generateRandomToken(byteLength = 32): string {
  const bytes = new Uint8Array(byteLength);
  crypto.getRandomValues(bytes);
  return bytesToHex(bytes);
}

export async function hashSessionToken(token: string): Promise<string> {
  const encoded = new TextEncoder().encode(token);
  const digest = await crypto.subtle.digest("SHA-256", encoded);
  return bytesToHex(new Uint8Array(digest));
}

export function parseCookies(
  cookieHeader: string | null,
): Record<string, string> {
  const cookies: Record<string, string> = {};
  if (!cookieHeader) {
    return cookies;
  }

  for (const part of cookieHeader.split(";")) {
    const eqIndex = part.indexOf("=");
    if (eqIndex <= 0) {
      continue;
    }
    const name = part.slice(0, eqIndex).trim();
    const value = part.slice(eqIndex + 1).trim();
    if (name) {
      cookies[name] = decodeURIComponent(value);
    }
  }

  return cookies;
}

export function buildSessionCookie(token: string): string {
  return `${SESSION_COOKIE_NAME}=${encodeURIComponent(token)}; HttpOnly; Secure; SameSite=None; Path=/; Max-Age=${SESSION_MAX_AGE_SECONDS}`;
}

export function buildClearSessionCookie(): string {
  return `${SESSION_COOKIE_NAME}=; HttpOnly; Secure; SameSite=None; Path=/; Max-Age=0`;
}

export function buildOAuthStateCookie(state: string, returnTo: string): string {
  const payload = JSON.stringify({ state, returnTo });
  return `${OAUTH_STATE_COOKIE_NAME}=${encodeURIComponent(payload)}; HttpOnly; Secure; SameSite=Lax; Path=/auth/google/callback; Max-Age=${OAUTH_STATE_MAX_AGE_SECONDS}`;
}

export function buildClearOAuthStateCookie(): string {
  return `${OAUTH_STATE_COOKIE_NAME}=; HttpOnly; Secure; SameSite=Lax; Path=/auth/google/callback; Max-Age=0`;
}

export function extractBearerToken(authHeader: string | null): string | null {
  if (!authHeader) {
    return null;
  }
  const match = /^Bearer\s+([A-Za-z0-9._~+/-]+=*)$/i.exec(authHeader.trim());
  return match ? match[1] : null;
}

export function appendAuthFragment(returnTo: string, token: string): string {
  const url = new URL(returnTo);
  url.hash = `sc_auth=${encodeURIComponent(token)}&sc_tab=user-reviews`;
  return url.toString();
}
