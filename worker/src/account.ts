import { buildClearSessionCookie } from "./auth";
import { type Env, jsonResponse } from "./env";
import { type ValidationResult } from "./reviews";
import { getSessionUser } from "./session";

export const MIN_DISPLAY_NAME_LENGTH = 2;
export const MAX_DISPLAY_NAME_LENGTH = 40;
export const CONFIRM_HEADER_NAME = "X-Confirm";

const CONTROL_CHAR_PATTERN = /[\u0000-\u001F\u007F]/;

export interface AccountUser {
  id: string;
  display_name: string;
  avatar_url: string | null;
  role: string;
  created_at: string;
}

export interface AccountReview {
  id: string;
  game_slug: string;
  score: number;
  platform: string | null;
  body: string;
  status: string;
  created_at: string;
  updated_at: string;
  votes_count: number;
  comments_count: number;
}

export function validateDisplayName(name: unknown): ValidationResult<string> {
  if (typeof name !== "string") {
    return { ok: false, error: "display_name_must_be_string" };
  }
  const trimmed = name.trim();
  if (CONTROL_CHAR_PATTERN.test(trimmed)) {
    return { ok: false, error: "display_name_invalid" };
  }
  if (trimmed.length < MIN_DISPLAY_NAME_LENGTH) {
    return { ok: false, error: "display_name_too_short" };
  }
  if (trimmed.length > MAX_DISPLAY_NAME_LENGTH) {
    return { ok: false, error: "display_name_too_long" };
  }
  return { ok: true, value: trimmed };
}

export function isDeleteConfirmed(
  request: Request,
  payload: Record<string, unknown> | null,
): boolean {
  if (request.headers.get(CONFIRM_HEADER_NAME) === "true") {
    return true;
  }
  return payload?.confirm === true;
}

async function loadAccountUser(
  db: D1Database,
  userId: string,
): Promise<AccountUser | null> {
  return db
    .prepare(
      `SELECT id, display_name, avatar_url, role, created_at
       FROM users WHERE id = ?1`,
    )
    .bind(userId)
    .first<AccountUser>();
}

async function parseJsonObject(
  request: Request,
): Promise<Record<string, unknown> | null> {
  try {
    const parsed: unknown = await request.json();
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      return null;
    }
    return parsed as Record<string, unknown>;
  } catch {
    return null;
  }
}

export async function handleGetAccountMe(
  request: Request,
  env: Env,
  corsHeaders: Headers,
): Promise<Response> {
  const sessionUser = await getSessionUser(request, env.DB);
  if (!sessionUser) {
    return jsonResponse({ error: "unauthorized" }, { status: 401 }, corsHeaders);
  }

  const user = await loadAccountUser(env.DB, sessionUser.id);
  if (!user) {
    return jsonResponse({ error: "unauthorized" }, { status: 401 }, corsHeaders);
  }

  const reviewsResult = await env.DB.prepare(
    `SELECT r.id, r.game_slug, r.score, r.platform, r.body, r.status,
            r.created_at, r.updated_at,
            (SELECT COUNT(*) FROM review_votes v WHERE v.review_id = r.id) AS votes_count,
            (SELECT COUNT(*) FROM review_comments c WHERE c.review_id = r.id) AS comments_count
     FROM user_reviews r
     WHERE r.user_id = ?1
     ORDER BY r.updated_at DESC`,
  )
    .bind(user.id)
    .all<AccountReview>();

  const reviews = (reviewsResult.results ?? []).map((row) => ({
    id: row.id,
    game_slug: row.game_slug,
    score: row.score,
    platform: row.platform ?? null,
    body: row.body,
    status: row.status,
    created_at: row.created_at,
    updated_at: row.updated_at,
    votes_count: row.votes_count,
    comments_count: row.comments_count,
  }));

  return jsonResponse({ user, reviews }, { status: 200 }, corsHeaders);
}

export async function handlePatchAccountMe(
  request: Request,
  env: Env,
  corsHeaders: Headers,
): Promise<Response> {
  const sessionUser = await getSessionUser(request, env.DB);
  if (!sessionUser) {
    return jsonResponse({ error: "unauthorized" }, { status: 401 }, corsHeaders);
  }

  const payload = await parseJsonObject(request);
  if (!payload) {
    return jsonResponse({ error: "invalid_json" }, { status: 400 }, corsHeaders);
  }

  const displayName = validateDisplayName(payload.display_name);
  if (!displayName.ok) {
    return jsonResponse(
      { error: displayName.error },
      { status: 400 },
      corsHeaders,
    );
  }

  const updated = await env.DB.prepare(
    `UPDATE users SET display_name = ?1 WHERE id = ?2
     RETURNING id, display_name, avatar_url, role, created_at`,
  )
    .bind(displayName.value, sessionUser.id)
    .first<AccountUser>();

  if (!updated) {
    return jsonResponse({ error: "save_failed" }, { status: 500 }, corsHeaders);
  }

  return jsonResponse({ user: updated }, { status: 200 }, corsHeaders);
}

export async function handleDeleteAccountMe(
  request: Request,
  env: Env,
  corsHeaders: Headers,
): Promise<Response> {
  const sessionUser = await getSessionUser(request, env.DB);
  if (!sessionUser) {
    return jsonResponse({ error: "unauthorized" }, { status: 401 }, corsHeaders);
  }

  const payload = await parseJsonObject(request);
  if (!isDeleteConfirmed(request, payload)) {
    return jsonResponse(
      { error: "confirmation_required" },
      { status: 400 },
      corsHeaders,
    );
  }

  await env.DB.prepare(`DELETE FROM users WHERE id = ?1`)
    .bind(sessionUser.id)
    .run();

  const headers = new Headers();
  headers.append("Set-Cookie", buildClearSessionCookie());

  return jsonResponse({ deleted: true }, { status: 200, headers }, corsHeaders);
}
