import { type Env, jsonResponse } from "./env";
import { type SessionUser, getSessionUser } from "./session";
import { verifyTurnstile } from "./turnstile";

export const SLUG_PATTERN = /^[a-z0-9-]+$/;
export const REVIEW_ID_PATTERN = /^[A-Za-z0-9-]{1,64}$/;
export const PLATFORM_PATTERN = /^[a-z0-9-]{1,32}$/;
export const MIN_SCORE = 0;
export const MAX_SCORE = 100;
export const MIN_BODY_LENGTH = 10;
export const MAX_BODY_LENGTH = 2000;
export const PROVISIONAL_THRESHOLD = 10;

export type ValidationResult<T> =
  | { ok: true; value: T }
  | { ok: false; error: string };

export function isValidSlug(slug: string): boolean {
  return slug.length <= 200 && SLUG_PATTERN.test(slug);
}

export function validateScore(score: unknown): ValidationResult<number> {
  if (typeof score !== "number" || !Number.isInteger(score)) {
    return { ok: false, error: "score_must_be_integer" };
  }
  if (score < MIN_SCORE || score > MAX_SCORE) {
    return { ok: false, error: "score_out_of_range" };
  }
  return { ok: true, value: score };
}

export function validateBody(body: unknown): ValidationResult<string> {
  if (typeof body !== "string") {
    return { ok: false, error: "body_must_be_string" };
  }
  const trimmed = body.trim();
  if (trimmed.length < MIN_BODY_LENGTH) {
    return { ok: false, error: "body_too_short" };
  }
  if (trimmed.length > MAX_BODY_LENGTH) {
    return { ok: false, error: "body_too_long" };
  }
  return { ok: true, value: trimmed };
}

export function validatePlatform(
  platform: unknown,
): ValidationResult<string | null> {
  if (platform === undefined || platform === null || platform === "") {
    return { ok: true, value: null };
  }
  if (typeof platform !== "string") {
    return { ok: false, error: "invalid_platform" };
  }
  const trimmed = platform.trim();
  if (trimmed === "") {
    return { ok: true, value: null };
  }
  if (!PLATFORM_PATTERN.test(trimmed)) {
    return { ok: false, error: "invalid_platform" };
  }
  return { ok: true, value: trimmed };
}

export interface ReviewSummary {
  count: number;
  average: number | null;
  provisional: boolean;
}

export function summarizeScores(scores: number[]): ReviewSummary {
  const count = scores.length;
  if (count === 0) {
    return { count, average: null, provisional: true };
  }
  const total = scores.reduce((sum, s) => sum + s, 0);
  return {
    count,
    average: Math.round((total / count) * 10) / 10,
    provisional: count < PROVISIONAL_THRESHOLD,
  };
}

export type DeleteAction = "delete" | "hide" | "forbidden";

export function decideDeleteAction(
  user: Pick<SessionUser, "id" | "role">,
  review: { user_id: string },
): DeleteAction {
  if (review.user_id === user.id) {
    return "delete";
  }
  if (user.role === "admin") {
    return "hide";
  }
  return "forbidden";
}

interface ReviewRow {
  id: string;
  game_slug: string;
  user_id: string;
  score: number;
  body: string;
  platform: string | null;
  status: string;
  created_at: string;
  updated_at: string;
  display_name: string;
  avatar_url: string | null;
  votes_count: number;
  viewer_voted: number;
}

interface CommentRow {
  id: string;
  review_id: string;
  user_id: string;
  body: string;
  created_at: string;
  display_name: string;
  avatar_url: string | null;
}

interface CommentOut {
  id: string;
  body: string;
  created_at: string;
  author: { id: string; display_name: string; avatar_url: string | null };
}

function toReviewOut(
  row: ReviewRow,
  comments: CommentOut[],
  includeViewer: boolean,
) {
  return {
    id: row.id,
    game_slug: row.game_slug,
    score: row.score,
    body: row.body,
    platform: row.platform ?? null,
    status: row.status,
    created_at: row.created_at,
    updated_at: row.updated_at,
    author: {
      id: row.user_id,
      display_name: row.display_name,
      avatar_url: row.avatar_url,
    },
    votes_count: row.votes_count,
    ...(includeViewer ? { viewer_voted: row.viewer_voted === 1 } : {}),
    comments,
  };
}

const REVIEW_SELECT = `
  SELECT r.id, r.game_slug, r.user_id, r.score, r.body, r.platform, r.status,
         r.created_at, r.updated_at, u.display_name, u.avatar_url,
         (SELECT COUNT(*) FROM review_votes v WHERE v.review_id = r.id) AS votes_count,
         EXISTS (
           SELECT 1 FROM review_votes v WHERE v.review_id = r.id AND v.user_id = ?2
         ) AS viewer_voted
  FROM user_reviews r
  INNER JOIN users u ON u.id = r.user_id`;

export async function handleListReviews(
  request: Request,
  env: Env,
  slug: string,
  corsHeaders: Headers,
): Promise<Response> {
  if (!isValidSlug(slug)) {
    return jsonResponse({ error: "invalid_slug" }, { status: 400 }, corsHeaders);
  }

  const viewer = await getSessionUser(request, env.DB);
  const viewerId = viewer?.id ?? null;

  const [reviewsResult, commentsResult, mineResult] = await env.DB.batch([
    env.DB.prepare(
      `${REVIEW_SELECT}
       WHERE r.game_slug = ?1 AND r.status = 'visible'
       ORDER BY votes_count DESC, r.created_at DESC`,
    ).bind(slug, viewerId),
    env.DB.prepare(
      `SELECT c.id, c.review_id, c.user_id, c.body, c.created_at,
              u.display_name, u.avatar_url
       FROM review_comments c
       INNER JOIN user_reviews r ON r.id = c.review_id
       INNER JOIN users u ON u.id = c.user_id
       WHERE r.game_slug = ?1 AND r.status = 'visible' AND c.status = 'visible'
       ORDER BY c.created_at ASC`,
    ).bind(slug),
    env.DB.prepare(
      `${REVIEW_SELECT}
       WHERE r.game_slug = ?1 AND r.user_id = ?2
       LIMIT 1`,
    ).bind(slug, viewerId),
  ]);

  const reviewRows = (reviewsResult.results ?? []) as unknown as ReviewRow[];
  const commentRows = (commentsResult.results ?? []) as unknown as CommentRow[];
  const mineRow = ((mineResult.results ?? []) as unknown as ReviewRow[])[0];

  const commentsByReview = new Map<string, CommentOut[]>();
  for (const c of commentRows) {
    const list = commentsByReview.get(c.review_id) ?? [];
    list.push({
      id: c.id,
      body: c.body,
      created_at: c.created_at,
      author: { id: c.user_id, display_name: c.display_name, avatar_url: c.avatar_url },
    });
    commentsByReview.set(c.review_id, list);
  }

  const includeViewer = viewer !== null;
  const reviews = reviewRows.map((row) =>
    toReviewOut(row, commentsByReview.get(row.id) ?? [], includeViewer),
  );
  const summary = summarizeScores(reviewRows.map((r) => r.score));
  const myReview =
    viewer && mineRow
      ? toReviewOut(mineRow, commentsByReview.get(mineRow.id) ?? [], true)
      : null;

  return jsonResponse(
    {
      game_slug: slug,
      count: summary.count,
      average: summary.average,
      provisional: summary.provisional,
      reviews,
      my_review: myReview,
    },
    { status: 200 },
    corsHeaders,
  );
}

export async function handleUpsertMyReview(
  request: Request,
  env: Env,
  slug: string,
  corsHeaders: Headers,
): Promise<Response> {
  if (!isValidSlug(slug)) {
    return jsonResponse({ error: "invalid_slug" }, { status: 400 }, corsHeaders);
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

  const score = validateScore(payload.score);
  if (!score.ok) {
    return jsonResponse({ error: score.error }, { status: 400 }, corsHeaders);
  }
  const body = validateBody(payload.body);
  if (!body.ok) {
    return jsonResponse({ error: body.error }, { status: 400 }, corsHeaders);
  }
  const platform = validatePlatform(payload.platform);
  if (!platform.ok) {
    return jsonResponse({ error: platform.error }, { status: 400 }, corsHeaders);
  }

  const existing = await env.DB.prepare(
    `SELECT status FROM user_reviews WHERE game_slug = ?1 AND user_id = ?2`,
  )
    .bind(slug, user.id)
    .first<{ status: string }>();
  if (existing?.status === "hidden") {
    return jsonResponse(
      {
        error:
          "This review was hidden by a moderator and cannot be republished.",
      },
      { status: 403 },
      corsHeaders,
    );
  }

  // Validated before Turnstile because siteverify tokens are single-use.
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

  const saved = await env.DB.prepare(
    `INSERT INTO user_reviews (id, game_slug, user_id, score, body, platform, status, created_at, updated_at)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'visible', datetime('now'), datetime('now'))
     ON CONFLICT(game_slug, user_id) DO UPDATE SET
       score = excluded.score,
       body = excluded.body,
       platform = excluded.platform,
       status = 'visible',
       updated_at = datetime('now')
     WHERE user_reviews.status != 'hidden'
     RETURNING id, game_slug, user_id, score, body, platform, status, created_at, updated_at`,
  )
    .bind(
      crypto.randomUUID(),
      slug,
      user.id,
      score.value,
      body.value,
      platform.value,
    )
    .first<Omit<ReviewRow, "display_name" | "avatar_url" | "votes_count" | "viewer_voted">>();

  if (!saved) {
    const current = await env.DB.prepare(
      `SELECT status FROM user_reviews WHERE game_slug = ?1 AND user_id = ?2`,
    )
      .bind(slug, user.id)
      .first<{ status: string }>();
    if (current?.status === "hidden") {
      return jsonResponse(
        {
          error:
            "This review was hidden by a moderator and cannot be republished.",
        },
        { status: 403 },
        corsHeaders,
      );
    }
    return jsonResponse({ error: "save_failed" }, { status: 500 }, corsHeaders);
  }

  return jsonResponse(
    {
      review: {
        id: saved.id,
        game_slug: saved.game_slug,
        score: saved.score,
        body: saved.body,
        platform: saved.platform ?? null,
        status: saved.status,
        created_at: saved.created_at,
        updated_at: saved.updated_at,
        author: {
          id: user.id,
          display_name: user.display_name,
          avatar_url: user.avatar_url,
        },
      },
    },
    { status: 200 },
    corsHeaders,
  );
}

export async function handleDeleteReview(
  request: Request,
  env: Env,
  reviewId: string,
  corsHeaders: Headers,
): Promise<Response> {
  if (!REVIEW_ID_PATTERN.test(reviewId)) {
    return jsonResponse({ error: "invalid_review_id" }, { status: 400 }, corsHeaders);
  }

  const user = await getSessionUser(request, env.DB);
  if (!user) {
    return jsonResponse({ error: "unauthorized" }, { status: 401 }, corsHeaders);
  }

  const review = await env.DB.prepare(
    `SELECT id, user_id FROM user_reviews WHERE id = ?1`,
  )
    .bind(reviewId)
    .first<{ id: string; user_id: string }>();

  if (!review) {
    return jsonResponse({ error: "not_found" }, { status: 404 }, corsHeaders);
  }

  const action = decideDeleteAction(user, review);

  if (action === "forbidden") {
    return jsonResponse({ error: "forbidden" }, { status: 403 }, corsHeaders);
  }

  if (action === "hide") {
    await env.DB.prepare(
      `UPDATE user_reviews SET status = 'hidden', updated_at = datetime('now') WHERE id = ?1`,
    )
      .bind(reviewId)
      .run();
    return jsonResponse(
      { ok: true, id: reviewId, action: "hidden" },
      { status: 200 },
      corsHeaders,
    );
  }

  // Explicit child deletes so this works whether or not the FKs cascade.
  await env.DB.batch([
    env.DB.prepare(`DELETE FROM review_votes WHERE review_id = ?1`).bind(reviewId),
    env.DB.prepare(`DELETE FROM review_comments WHERE review_id = ?1`).bind(reviewId),
    env.DB.prepare(`DELETE FROM user_reviews WHERE id = ?1`).bind(reviewId),
  ]);

  return jsonResponse(
    { ok: true, id: reviewId, action: "deleted" },
    { status: 200 },
    corsHeaders,
  );
}
