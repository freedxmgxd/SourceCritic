import { describe, expect, it } from "vitest";
import type { Env } from "./env";
import {
  decideDeleteAction,
  handleDeleteReview,
  handleUpsertMyReview,
  isValidSlug,
  summarizeScores,
  validateBody,
  validatePlatform,
  validateScore,
} from "./reviews";
import type { SessionUser } from "./session";

describe("validateScore", () => {
  it("accepts integers within 0..100 inclusive", () => {
    expect(validateScore(0)).toEqual({ ok: true, value: 0 });
    expect(validateScore(100)).toEqual({ ok: true, value: 100 });
    expect(validateScore(73)).toEqual({ ok: true, value: 73 });
  });

  it("rejects out-of-range values", () => {
    expect(validateScore(-1)).toEqual({ ok: false, error: "score_out_of_range" });
    expect(validateScore(101)).toEqual({ ok: false, error: "score_out_of_range" });
  });

  it("rejects non-integers and non-numbers", () => {
    for (const bad of [50.5, "50", null, undefined, Number.NaN, Infinity, true]) {
      expect(validateScore(bad)).toEqual({ ok: false, error: "score_must_be_integer" });
    }
  });
});

describe("validateBody", () => {
  it("trims and accepts 10..2000 characters", () => {
    expect(validateBody("  1234567890  ")).toEqual({ ok: true, value: "1234567890" });
    const max = "a".repeat(2000);
    expect(validateBody(max)).toEqual({ ok: true, value: max });
  });

  it("rejects too-short (after trimming), too-long, and non-string bodies", () => {
    expect(validateBody("short")).toEqual({ ok: false, error: "body_too_short" });
    expect(validateBody(`   ${"x".repeat(9)}   `)).toEqual({
      ok: false,
      error: "body_too_short",
    });
    expect(validateBody("a".repeat(2001))).toEqual({ ok: false, error: "body_too_long" });
    expect(validateBody(42)).toEqual({ ok: false, error: "body_must_be_string" });
  });
});

describe("isValidSlug", () => {
  it("accepts lowercase alphanumerics and hyphens", () => {
    expect(isValidSlug("celeste")).toBe(true);
    expect(isValidSlug("hollow-knight-silksong")).toBe(true);
    expect(isValidSlug("2064-read-only-memories")).toBe(true);
  });

  it("rejects empty, uppercase, path traversal, and other characters", () => {
    for (const bad of ["", "Celeste", "../etc", "a/b", "a_b", "a b", "a%20b", "é"]) {
      expect(isValidSlug(bad)).toBe(false);
    }
  });
});

describe("validatePlatform", () => {
  it("normalizes missing or empty platform to null", () => {
    expect(validatePlatform(undefined)).toEqual({ ok: true, value: null });
    expect(validatePlatform(null)).toEqual({ ok: true, value: null });
    expect(validatePlatform("")).toEqual({ ok: true, value: null });
    expect(validatePlatform("   ")).toEqual({ ok: true, value: null });
  });

  it("accepts valid lowercase platform keys", () => {
    expect(validatePlatform("pc")).toEqual({ ok: true, value: "pc" });
    expect(validatePlatform("ps5")).toEqual({ ok: true, value: "ps5" });
    expect(validatePlatform("switch-2")).toEqual({ ok: true, value: "switch-2" });
    expect(validatePlatform("xbox-series")).toEqual({ ok: true, value: "xbox-series" });
  });

  it("rejects invalid platform values", () => {
    for (const bad of ["PS5", "pc/steam", "a_b", "a".repeat(33), 123, true]) {
      expect(validatePlatform(bad)).toEqual({ ok: false, error: "invalid_platform" });
    }
  });
});

describe("summarizeScores", () => {
  it("returns null average and provisional for zero reviews", () => {
    expect(summarizeScores([])).toEqual({ count: 0, average: null, provisional: true });
  });

  it("rounds the average to one decimal", () => {
    expect(summarizeScores([80, 85, 90]).average).toBe(85);
    expect(summarizeScores([70, 71, 71]).average).toBe(70.7);
    expect(summarizeScores([33, 34]).average).toBe(33.5);
  });

  it("is provisional below 10 reviews and not at 10 or more", () => {
    expect(summarizeScores(Array(9).fill(50)).provisional).toBe(true);
    expect(summarizeScores(Array(10).fill(50))).toEqual({
      count: 10,
      average: 50,
      provisional: false,
    });
  });
});

describe("decideDeleteAction", () => {
  const review = { user_id: "author" };

  it("lets the author delete their own review", () => {
    expect(decideDeleteAction({ id: "author", role: "user" }, review)).toBe("delete");
    expect(decideDeleteAction({ id: "author", role: "admin" }, review)).toBe("delete");
  });

  it("lets admins hide someone else's review", () => {
    expect(decideDeleteAction({ id: "mod", role: "admin" }, review)).toBe("hide");
  });

  it("forbids non-author non-admins", () => {
    expect(decideDeleteAction({ id: "other", role: "user" }, review)).toBe("forbidden");
  });
});

class FakeStatement {
  args: unknown[] = [];
  constructor(
    private readonly db: FakeDb,
    readonly sql: string,
  ) {}
  bind(...args: unknown[]) {
    this.args = args;
    return this;
  }
  async first() {
    return this.db.answer(this.sql);
  }
  async run() {
    this.db.writes.push(this.sql);
    return { success: true };
  }
}

class FakeDb {
  writes: string[] = [];
  constructor(
    private readonly sessionUser: SessionUser | null,
    private readonly review: {
      id: string;
      user_id: string;
      status?: string;
    } | null,
  ) {}
  prepare(sql: string) {
    return new FakeStatement(this, sql);
  }
  async batch(statements: FakeStatement[]) {
    for (const s of statements) this.writes.push(s.sql);
    return statements.map(() => ({ results: [] }));
  }
  answer(sql: string) {
    if (sql.includes("FROM sessions")) return this.sessionUser;
    if (sql.includes("FROM user_reviews WHERE id")) return this.review;
    if (sql.includes("SELECT status FROM user_reviews")) {
      return this.review ? { status: this.review.status ?? "visible" } : null;
    }
    return null;
  }
}

function makeEnv(db: FakeDb): Env {
  return {
    DB: db as unknown as D1Database,
    ALLOWED_ORIGIN: "https://sourcecritic.com",
    TURNSTILE_SITE_KEY: "site-key",
    ADMIN_EMAIL: "admin@example.com",
    GOOGLE_CLIENT_ID: "id",
    GOOGLE_CLIENT_SECRET: "secret",
  };
}

function authedRequest(method: string, url: string, body?: unknown) {
  return new Request(url, {
    method,
    headers: { Cookie: "sc_session=token", "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
}

const author: SessionUser = { id: "author", display_name: "A", avatar_url: null, role: "user" };
const stranger: SessionUser = { id: "other", display_name: "O", avatar_url: null, role: "user" };
const admin: SessionUser = { id: "mod", display_name: "M", avatar_url: null, role: "admin" };
const review = { id: "rev-1", user_id: "author" };
const deleteUrl = "https://sourcecritic-api.example/reviews/rev-1";

describe("DELETE /reviews/:id authorization", () => {
  it("returns 401 without a session", async () => {
    const db = new FakeDb(null, review);
    const res = await handleDeleteReview(
      new Request(deleteUrl, { method: "DELETE" }),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(res.status).toBe(401);
    expect(db.writes).toHaveLength(0);
  });

  it("forbids a non-author non-admin and performs no writes", async () => {
    const db = new FakeDb(stranger, review);
    const res = await handleDeleteReview(
      authedRequest("DELETE", deleteUrl),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(res.status).toBe(403);
    expect(db.writes).toHaveLength(0);
  });

  it("lets an admin hide (not delete) someone else's review", async () => {
    const db = new FakeDb(admin, review);
    const res = await handleDeleteReview(
      authedRequest("DELETE", deleteUrl),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(res.status).toBe(200);
    expect(await res.json()).toMatchObject({ action: "hidden" });
    expect(db.writes).toHaveLength(1);
    expect(db.writes[0]).toContain("SET status = 'hidden'");
    expect(db.writes.some((sql) => sql.startsWith("DELETE"))).toBe(false);
  });

  it("lets the author delete the review along with its comments and votes", async () => {
    const db = new FakeDb(author, review);
    const res = await handleDeleteReview(
      authedRequest("DELETE", deleteUrl),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(res.status).toBe(200);
    expect(await res.json()).toMatchObject({ action: "deleted" });
    expect(db.writes).toEqual([
      "DELETE FROM review_votes WHERE review_id = ?1",
      "DELETE FROM review_comments WHERE review_id = ?1",
      "DELETE FROM user_reviews WHERE id = ?1",
    ]);
  });

  it("returns 404 for an unknown review", async () => {
    const db = new FakeDb(admin, null);
    const res = await handleDeleteReview(
      authedRequest("DELETE", deleteUrl),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(res.status).toBe(404);
  });
});

describe("PUT /games/:slug/reviews/me guards", () => {
  const url = "https://sourcecritic-api.example/games/celeste/reviews/me";

  it("returns 401 without a session", async () => {
    const db = new FakeDb(null, null);
    const res = await handleUpsertMyReview(
      new Request(url, { method: "PUT", body: "{}" }),
      makeEnv(db),
      "celeste",
      new Headers(),
    );
    expect(res.status).toBe(401);
  });

  it("returns 400 for an invalid score before touching Turnstile or the DB", async () => {
    const db = new FakeDb(author, null);
    const res = await handleUpsertMyReview(
      authedRequest("PUT", url, { score: 101, body: "a valid body here", turnstile_token: "t" }),
      makeEnv(db),
      "celeste",
      new Headers(),
    );
    expect(res.status).toBe(400);
    expect(await res.json()).toEqual({ error: "score_out_of_range" });
    expect(db.writes).toHaveLength(0);
  });

  it("returns 400 when the Turnstile token is missing", async () => {
    const db = new FakeDb(author, null);
    const res = await handleUpsertMyReview(
      authedRequest("PUT", url, { score: 80, body: "a valid body here" }),
      makeEnv(db),
      "celeste",
      new Headers(),
    );
    expect(res.status).toBe(400);
    expect(await res.json()).toEqual({ error: "missing_turnstile_token" });
  });

  it("returns 403 in production when TURNSTILE_SECRET_KEY is unset", async () => {
    const db = new FakeDb(author, null);
    const res = await handleUpsertMyReview(
      authedRequest("PUT", url, { score: 80, body: "a valid body here", turnstile_token: "t" }),
      makeEnv(db),
      "celeste",
      new Headers(),
    );
    expect(res.status).toBe(403);
    expect(db.writes).toHaveLength(0);
  });

  it("returns 400 for an invalid slug", async () => {
    const db = new FakeDb(author, null);
    const res = await handleUpsertMyReview(
      authedRequest("PUT", url, { score: 80, body: "a valid body here", turnstile_token: "t" }),
      makeEnv(db),
      "Bad_Slug",
      new Headers(),
    );
    expect(res.status).toBe(400);
  });

  it("returns 403 when the author's existing review was hidden by a moderator", async () => {
    const db = new FakeDb(author, {
      id: "rev-1",
      user_id: "author",
      status: "hidden",
    });
    const res = await handleUpsertMyReview(
      authedRequest("PUT", url, {
        score: 80,
        body: "a valid body here",
        turnstile_token: "t",
      }),
      makeEnv(db),
      "celeste",
      new Headers(),
    );
    expect(res.status).toBe(403);
    expect(await res.json()).toEqual({
      error: "This review was hidden by a moderator and cannot be republished.",
    });
    expect(db.writes).toHaveLength(0);
  });

  it("returns 400 for an invalid platform before touching Turnstile or the DB", async () => {
    const db = new FakeDb(author, null);
    const res = await handleUpsertMyReview(
      authedRequest("PUT", url, {
        score: 80,
        body: "a valid body here",
        platform: "Bad Platform!",
        turnstile_token: "t",
      }),
      makeEnv(db),
      "celeste",
      new Headers(),
    );
    expect(res.status).toBe(400);
    expect(await res.json()).toEqual({ error: "invalid_platform" });
    expect(db.writes).toHaveLength(0);
  });
});
