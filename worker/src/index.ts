import {
  OAUTH_STATE_COOKIE_NAME,
  SESSION_MAX_AGE_SECONDS,
  appendAuthFragment,
  buildClearOAuthStateCookie,
  buildClearSessionCookie,
  buildOAuthStateCookie,
  buildSessionCookie,
  generateRandomToken,
  getCorsHeaders,
  hashSessionToken,
  parseCookies,
  validateReturnTo,
} from "./auth";
import {
  handleDeleteAccountMe,
  handleGetAccountMe,
  handlePatchAccountMe,
} from "./account";
import { type Env, jsonResponse } from "./env";
import {
  handleCreateComment,
  handleDeleteComment,
  handleToggleVote,
} from "./comments";
import {
  handleDeleteReview,
  handleListReviews,
  handleUpsertMyReview,
} from "./reviews";
import { getSessionToken, getSessionUser } from "./session";

export type { Env } from "./env";

interface GoogleTokenResponse {
  access_token?: string;
  error?: string;
  error_description?: string;
}

interface GoogleUserInfo {
  sub?: string;
  name?: string;
  picture?: string;
  email?: string;
  email_verified?: boolean;
}

function handleGoogleAuthStart(request: Request, env: Env): Response {
  const url = new URL(request.url);
  const returnTo = validateReturnTo(url.searchParams.get("return_to"));
  const state = generateRandomToken(32);
  const redirectUri = `${url.origin}/auth/google/callback`;

  const googleAuthUrl = new URL("https://accounts.google.com/o/oauth2/v2/auth");
  googleAuthUrl.searchParams.set("client_id", env.GOOGLE_CLIENT_ID);
  googleAuthUrl.searchParams.set("redirect_uri", redirectUri);
  googleAuthUrl.searchParams.set("response_type", "code");
  googleAuthUrl.searchParams.set("scope", "openid email profile");
  googleAuthUrl.searchParams.set("state", state);
  googleAuthUrl.searchParams.set("prompt", "select_account");

  const headers = new Headers();
  headers.set("Location", googleAuthUrl.toString());
  headers.append("Set-Cookie", buildOAuthStateCookie(state, returnTo));

  return new Response(null, { status: 302, headers });
}

async function handleGoogleAuthCallback(
  request: Request,
  env: Env,
): Promise<Response> {
  const url = new URL(request.url);
  const code = url.searchParams.get("code");
  const state = url.searchParams.get("state");
  const oauthError = url.searchParams.get("error");

  if (oauthError) {
    return jsonResponse(
      { error: "oauth_denied", detail: oauthError },
      { status: 400 },
    );
  }

  if (!code || !state) {
    return jsonResponse(
      { error: "missing_oauth_params" },
      { status: 400 },
    );
  }

  const cookies = parseCookies(request.headers.get("Cookie"));
  const rawStateCookie = cookies[OAUTH_STATE_COOKIE_NAME];
  if (!rawStateCookie) {
    return jsonResponse({ error: "missing_oauth_state" }, { status: 400 });
  }

  let parsedState: { state?: string; returnTo?: string };
  try {
    parsedState = JSON.parse(rawStateCookie) as {
      state?: string;
      returnTo?: string;
    };
  } catch {
    return jsonResponse({ error: "invalid_oauth_state" }, { status: 400 });
  }

  if (!parsedState.state || parsedState.state !== state) {
    return jsonResponse({ error: "state_mismatch" }, { status: 400 });
  }

  const returnTo = validateReturnTo(parsedState.returnTo);
  const redirectUri = `${url.origin}/auth/google/callback`;

  const tokenRes = await fetch("https://oauth2.googleapis.com/token", {
    method: "POST",
    headers: { "Content-Type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams({
      code,
      client_id: env.GOOGLE_CLIENT_ID,
      client_secret: env.GOOGLE_CLIENT_SECRET,
      redirect_uri: redirectUri,
      grant_type: "authorization_code",
    }),
  });

  if (!tokenRes.ok) {
    return jsonResponse({ error: "token_exchange_failed" }, { status: 502 });
  }

  const tokenData = (await tokenRes.json()) as GoogleTokenResponse;
  if (!tokenData.access_token) {
    return jsonResponse({ error: "missing_access_token" }, { status: 502 });
  }

  const userInfoRes = await fetch(
    "https://openidconnect.googleapis.com/v1/userinfo",
    {
      headers: { Authorization: `Bearer ${tokenData.access_token}` },
    },
  );

  if (!userInfoRes.ok) {
    return jsonResponse({ error: "userinfo_fetch_failed" }, { status: 502 });
  }

  const profile = (await userInfoRes.json()) as GoogleUserInfo;
  if (!profile.sub || !profile.email) {
    return jsonResponse({ error: "incomplete_google_profile" }, { status: 502 });
  }

  const isAdmin =
    Boolean(env.ADMIN_EMAIL) &&
    profile.email_verified === true &&
    profile.email.toLowerCase() === env.ADMIN_EMAIL.toLowerCase();
  const displayName = profile.name?.trim() || profile.email.split("@")[0];
  const avatarUrl = profile.picture ?? null;
  const newUserId = crypto.randomUUID();
  const nowIso = new Date().toISOString();

  await env.DB.prepare(
    `INSERT INTO users (id, provider, provider_id, display_name, avatar_url, role, created_at)
     VALUES (?1, 'google', ?2, ?3, ?4, ?5, ?6)
     ON CONFLICT(provider, provider_id) DO UPDATE SET
       display_name = excluded.display_name,
       avatar_url = excluded.avatar_url,
       role = CASE WHEN ?7 = 1 THEN 'admin' ELSE users.role END`,
  )
    .bind(
      newUserId,
      profile.sub,
      displayName,
      avatarUrl,
      isAdmin ? "admin" : "user",
      nowIso,
      isAdmin ? 1 : 0,
    )
    .run();

  const userRow = await env.DB.prepare(
    `SELECT id FROM users WHERE provider = 'google' AND provider_id = ?1`,
  )
    .bind(profile.sub)
    .first<{ id: string }>();

  if (!userRow) {
    return jsonResponse({ error: "user_upsert_failed" }, { status: 500 });
  }

  const sessionToken = generateRandomToken(32);
  const tokenHash = await hashSessionToken(sessionToken);
  const expiresAt = new Date(
    Date.now() + SESSION_MAX_AGE_SECONDS * 1000,
  ).toISOString();

  await env.DB.prepare(
    `INSERT INTO sessions (token_hash, user_id, expires_at, created_at)
     VALUES (?1, ?2, ?3, ?4)`,
  )
    .bind(tokenHash, userRow.id, expiresAt, nowIso)
    .run();

  const headers = new Headers();
  headers.set("Location", appendAuthFragment(returnTo, sessionToken));
  headers.append("Set-Cookie", buildSessionCookie(sessionToken));
  headers.append("Set-Cookie", buildClearOAuthStateCookie());

  return new Response(null, { status: 302, headers });
}

async function handleAuthMe(
  request: Request,
  env: Env,
  corsHeaders: Headers,
): Promise<Response> {
  const user = await getSessionUser(request, env.DB);
  return jsonResponse({ user }, { status: 200 }, corsHeaders);
}

async function handleAuthLogout(
  request: Request,
  env: Env,
  corsHeaders: Headers,
): Promise<Response> {
  const sessionToken = getSessionToken(request);

  if (sessionToken) {
    const tokenHash = await hashSessionToken(sessionToken);
    await env.DB.prepare(`DELETE FROM sessions WHERE token_hash = ?1`)
      .bind(tokenHash)
      .run();
  }

  const headers = new Headers();
  headers.append("Set-Cookie", buildClearSessionCookie());

  return jsonResponse({ ok: true }, { status: 200, headers }, corsHeaders);
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const origin = request.headers.get("Origin");
    const corsHeaders = getCorsHeaders(origin, env.ALLOWED_ORIGIN);

    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: corsHeaders });
    }

    const url = new URL(request.url);
    const { pathname } = url;

    if (request.method === "GET" && pathname === "/health") {
      return jsonResponse(
        { ok: true, service: "sourcecritic-api" },
        { status: 200 },
        corsHeaders,
      );
    }

    if (request.method === "GET" && pathname === "/auth/google") {
      return handleGoogleAuthStart(request, env);
    }

    if (request.method === "GET" && pathname === "/auth/google/callback") {
      return handleGoogleAuthCallback(request, env);
    }

    if (request.method === "GET" && pathname === "/auth/me") {
      return handleAuthMe(request, env, corsHeaders);
    }

    if (request.method === "POST" && pathname === "/auth/logout") {
      return handleAuthLogout(request, env, corsHeaders);
    }

    if (pathname === "/account/me") {
      if (request.method === "GET") {
        return handleGetAccountMe(request, env, corsHeaders);
      }
      if (request.method === "PATCH") {
        return handlePatchAccountMe(request, env, corsHeaders);
      }
      if (request.method === "DELETE") {
        return handleDeleteAccountMe(request, env, corsHeaders);
      }
      return jsonResponse(
        { error: "method_not_allowed" },
        { status: 405 },
        corsHeaders,
      );
    }

    const gameReviewsMatch = pathname.match(/^\/games\/([^/]+)\/reviews$/);
    if (gameReviewsMatch && request.method === "GET") {
      return handleListReviews(request, env, gameReviewsMatch[1], corsHeaders);
    }

    const myReviewMatch = pathname.match(/^\/games\/([^/]+)\/reviews\/me$/);
    if (myReviewMatch && request.method === "PUT") {
      return handleUpsertMyReview(request, env, myReviewMatch[1], corsHeaders);
    }

    const reviewMatch = pathname.match(/^\/reviews\/([^/]+)$/);
    if (reviewMatch && request.method === "DELETE") {
      return handleDeleteReview(request, env, reviewMatch[1], corsHeaders);
    }

    const reviewCommentsMatch = pathname.match(
      /^\/reviews\/([^/]+)\/comments$/,
    );
    if (reviewCommentsMatch && request.method === "POST") {
      return handleCreateComment(
        request,
        env,
        reviewCommentsMatch[1],
        corsHeaders,
      );
    }

    const commentMatch = pathname.match(/^\/comments\/([^/]+)$/);
    if (commentMatch && request.method === "DELETE") {
      return handleDeleteComment(request, env, commentMatch[1], corsHeaders);
    }

    const reviewVoteMatch = pathname.match(/^\/reviews\/([^/]+)\/vote$/);
    if (reviewVoteMatch && request.method === "POST") {
      return handleToggleVote(request, env, reviewVoteMatch[1], corsHeaders);
    }

    if (
      gameReviewsMatch ||
      myReviewMatch ||
      reviewMatch ||
      reviewCommentsMatch ||
      commentMatch ||
      reviewVoteMatch
    ) {
      return jsonResponse(
        { error: "method_not_allowed" },
        { status: 405 },
        corsHeaders,
      );
    }

    return jsonResponse({ error: "not_found" }, { status: 404 }, corsHeaders);
  },
};
