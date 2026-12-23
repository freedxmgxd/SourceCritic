export const TURNSTILE_VERIFY_URL =
  "https://challenges.cloudflare.com/turnstile/v0/siteverify";

export interface TurnstileResult {
  ok: boolean;
  skipped: boolean;
  errorCodes: string[];
}

export interface VerifyTurnstileOptions {
  token: string;
  remoteIp: string | null;
  secret: string | undefined;
  requestUrl: string;
  fetchImpl?: typeof fetch;
}

export function isLocalRequest(requestUrl: string): boolean {
  try {
    const { hostname } = new URL(requestUrl);
    return hostname === "127.0.0.1" || hostname === "localhost";
  } catch {
    return false;
  }
}

export async function verifyTurnstile({
  token,
  remoteIp,
  secret,
  requestUrl,
  fetchImpl = fetch,
}: VerifyTurnstileOptions): Promise<TurnstileResult> {
  if (!secret) {
    if (isLocalRequest(requestUrl)) {
      return { ok: true, skipped: true, errorCodes: [] };
    }
    return { ok: false, skipped: false, errorCodes: ["missing-secret"] };
  }

  const form = new URLSearchParams({ secret, response: token });
  if (remoteIp) {
    form.set("remoteip", remoteIp);
  }

  let res: Response;
  try {
    res = await fetchImpl(TURNSTILE_VERIFY_URL, { method: "POST", body: form });
  } catch {
    return { ok: false, skipped: false, errorCodes: ["siteverify-unreachable"] };
  }

  if (!res.ok) {
    return { ok: false, skipped: false, errorCodes: [`siteverify-http-${res.status}`] };
  }

  const data = (await res.json()) as {
    success?: boolean;
    "error-codes"?: string[];
  };

  return {
    ok: data.success === true,
    skipped: false,
    errorCodes: data["error-codes"] ?? [],
  };
}
