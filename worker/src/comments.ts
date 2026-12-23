import { type Env, jsonResponse } from "./env";
import {
  REVIEW_ID_PATTERN,
  type ValidationResult,
  decideDeleteAction,
} from "./reviews";
import { getSessionUser } from "./session";
import { verifyTurnstile } from "./turnstile";

export const MIN_COMMENT_LENGTH = 2;
export const MAX_COMMENT_LENGTH = 800;
export const MAX_COMMENTS_PER_MINUTE = 5;

export function validateCommentBody(body: unknown): ValidationResult<string> {
  if (typeof body !== "string") {
    return { ok: false, error: "body_must_be_string" };
  }
  const trimmed = body.trim();
  if (trimmed.length < MIN_COMMENT_LENGTH) {
    return { ok: false, error: "body_too_short" };
  }
  if (trimmed.length > MAX_COMMENT_LENGTH) {
    return { ok: false, error: "body_too_long" };
  }
  return { ok: true, value: trimmed };
}

interface CreatedCommentRow {
  id: string;
  review_id: string;
  user_id: string;
  body: string;
  status: string;
  created_at: string;
}

export async function handleCreateComment(
  request: Request,
  env: Env,
  reviewId: string,
  corsHeaders: Headers,
): Promise<Response> {
  if (!REVIEW_ID_PATTERN.test(reviewId)) {
    return jsonResponse(
      { error: "invalid_review_id" },
      { status: 400 },
      corsHeaders,
    );
  }

  const user = await getSessionUser(request, env.DB);
  if (!user) {
    return jsonResponse({ error: "unauthorized" }, { status: 401 }, corsHeaders);
  }

  let payload: Record<string, unknown>;
  try {
    const parsed: unknown = await request.json();
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      throw new Error("not an object");
    }
    payload = parsed as Record<string, unknown>;
  } catch {
    return jsonResponse({ error: "invalid_json" }, { status: 400 }, corsHeaders);
  }

  const body = validateCommentBody(payload.body);
  if (!body.ok) {
    return jsonResponse({ error: body.error }, { status: 400 }, corsHeaders);
  }

  const token = payload.turnstile_token;
  if (typeof token !== "string" || token.length === 0 || token.length > 2048) {
    return jsonResponse(
      { error: "missing_turnstile_token" },
      { status: 400 },
      corsHeaders,
    );
  }

  const turnstile = await verifyTurnstile({
    token,
    remoteIp: request.headers.get("CF-Connecting-IP"),
    secret: env.TURNSTILE_SECRET_KEY,
    requestUrl: request.url,
  });
  if (!turnstile.ok) {
    return jsonResponse(
      { error: "turnstile_failed", codes: turnstile.errorCodes },
      { status: 403 },
      corsHeaders,
    );
  }

  const review = await env.DB.prepare(
    `SELECT id FROM user_reviews WHERE id = ?1 AND status = 'visible'`,
  )
    .bind(reviewId)
    .first<{ id: string }>();

  if (!review) {
    return jsonResponse({ error: "not_found" }, { status: 404 }, corsHeaders);
  }

  const rateRow = await env.DB.prepare(
    `SELECT COUNT(*) AS cnt
     FROM review_comments
     WHERE user_id = ?1 AND created_at >= datetime('now', '-60 seconds')`,
  )
    .bind(user.id)
    .first<{ cnt: number }>();

  if ((rateRow?.cnt ?? 0) >= MAX_COMMENTS_PER_MINUTE) {
    return jsonResponse(
      { error: "rate_limited" },
      { status: 429 },
      corsHeaders,
    );
  }

  const created = await env.DB.prepare(
    `INSERT INTO review_comments (id, review_id, user_id, body, status, created_at)
     VALUES (?1, ?2, ?3, ?4, 'visible', datetime('now'))
     RETURNING id, review_id, user_id, body, status, created_at`,
  )
    .bind(crypto.randomUUID(), reviewId, user.id, body.value)
    .first<CreatedCommentRow>();

  if (!created) {
    return jsonResponse({ error: "save_failed" }, { status: 500 }, corsHeaders);
  }

  return jsonResponse(
    {
      comment: {
        id: created.id,
        review_id: created.review_id,
        body: created.body,
        status: created.status,
        created_at: created.created_at,
        author: {
          id: user.id,
          display_name: user.display_name,
          avatar_url: user.avatar_url,
        },
      },
    },
    { status: 201 },
    corsHeaders,
  );
}

export async function handleDeleteComment(
  request: Request,
  env: Env,
  commentId: string,
  corsHeaders: Headers,
): Promise<Response> {
  if (!REVIEW_ID_PATTERN.test(commentId)) {
    return jsonResponse(
      { error: "invalid_comment_id" },
      { status: 400 },
      corsHeaders,
    );
  }

  const user = await getSessionUser(request, env.DB);
  if (!user) {
    return jsonResponse({ error: "unauthorized" }, { status: 401 }, corsHeaders);
  }

  const comment = await env.DB.prepare(
    `SELECT id, user_id FROM review_comments WHERE id = ?1`,
  )
    .bind(commentId)
    .first<{ id: string; user_id: string }>();

  if (!comment) {
    return jsonResponse({ error: "not_found" }, { status: 404 }, corsHeaders);
  }

  const action = decideDeleteAction(user, comment);

  if (action === "forbidden") {
    return jsonResponse({ error: "forbidden" }, { status: 403 }, corsHeaders);
  }

  if (action === "hide") {
    await env.DB.prepare(
      `UPDATE review_comments SET status = 'hidden' WHERE id = ?1`,
    )
      .bind(commentId)
      .run();
    return jsonResponse(
      { ok: true, id: commentId, action: "hidden" },
      { status: 200 },
      corsHeaders,
    );
  }

  await env.DB.prepare(`DELETE FROM review_comments WHERE id = ?1`)
    .bind(commentId)
    .run();

  return jsonResponse(
    { ok: true, id: commentId, action: "deleted" },
    { status: 200 },
    corsHeaders,
  );
}

export async function handleToggleVote(
  request: Request,
  env: Env,
  reviewId: string,
  corsHeaders: Headers,
): Promise<Response> {
  if (!REVIEW_ID_PATTERN.test(reviewId)) {
    return jsonResponse(
      { error: "invalid_review_id" },
      { status: 400 },
      corsHeaders,
    );
  }

  const user = await getSessionUser(request, env.DB);
  if (!user) {
    return jsonResponse({ error: "unauthorized" }, { status: 401 }, corsHeaders);
  }

  const review = await env.DB.prepare(
    `SELECT id FROM user_reviews WHERE id = ?1 AND status = 'visible'`,
  )
    .bind(reviewId)
    .first<{ id: string }>();

  if (!review) {
    return jsonResponse({ error: "not_found" }, { status: 404 }, corsHeaders);
  }

  const existing = await env.DB.prepare(
    `SELECT 1 AS found FROM review_votes WHERE review_id = ?1 AND user_id = ?2`,
  )
    .bind(reviewId, user.id)
    .first<{ found: number }>();

  let voted: boolean;
  if (existing) {
    await env.DB.prepare(
      `DELETE FROM review_votes WHERE review_id = ?1 AND user_id = ?2`,
    )
      .bind(reviewId, user.id)
      .run();
    voted = false;
  } else {
    await env.DB.prepare(
      `INSERT INTO review_votes (review_id, user_id, vote, created_at)
       VALUES (?1, ?2, 1, datetime('now'))`,
    )
      .bind(reviewId, user.id)
      .run();
    voted = true;
  }

  const countRow = await env.DB.prepare(
    `SELECT COUNT(*) AS votes_count FROM review_votes WHERE review_id = ?1`,
  )
    .bind(reviewId)
    .first<{ votes_count: number }>();

  return jsonResponse(
    {
      review_id: reviewId,
      voted,
      votes_count: countRow?.votes_count ?? 0,
    },
    { status: 200 },
    corsHeaders,
  );
}
