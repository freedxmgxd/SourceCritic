export interface Env {
  DB: D1Database;
  ALLOWED_ORIGIN: string;
  TURNSTILE_SITE_KEY: string;
  ADMIN_EMAIL: string;
  GOOGLE_CLIENT_ID: string;
  GOOGLE_CLIENT_SECRET: string;
  TURNSTILE_SECRET_KEY?: string;
}

export function jsonResponse(
  data: unknown,
  init: ResponseInit = {},
  corsHeaders?: Headers,
): Response {
  const headers = new Headers(init.headers);
  headers.set("Content-Type", "application/json; charset=utf-8");
  if (corsHeaders) {
    corsHeaders.forEach((value, key) => headers.set(key, value));
  }
  return new Response(JSON.stringify(data), { ...init, headers });
}
