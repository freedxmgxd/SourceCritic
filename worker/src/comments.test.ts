import { describe, expect, it } from "vitest";
import {
  handleCreateComment,
  handleDeleteComment,
  handleToggleVote,
  validateCommentBody,
} from "./comments";
import type { Env } from "./env";
import type { SessionUser } from "./session";

describe("validateCommentBody", () => {
  it("trims and accepts 2..800 characters", () => {
    expect(validateCommentBody("  ok  ")).toEqual({ ok: true, value: "ok" });
    const max = "x".repeat(800);
    expect(validateCommentBody(max)).toEqual({ ok: true, value: max });
  });

  it("rejects too-short, too-long, and non-string bodies", () => {
    expect(validateCommentBody("a")).toEqual({ ok: false, error: "body_too_short" });
    expect(validateCommentBody("   a   ")).toEqual({ ok: false, error: "body_too_short" });
    expect(validateCommentBody("x".repeat(801))).toEqual({
      ok: false,
      error: "body_too_long",
    });
    expect(validateCommentBody(null)).toEqual({
      ok: false,
      error: "body_must_be_string",
    });
  });
});

class FakeStatement {
  args: unknown[] = [];
  constructor(
    private readonly db: FakeCommunityDb,
    readonly sql: string,
  ) {}
  bind(...args: unknown[]) {
    this.args = args;
    return this;
  }
  async first() {
    return this.db.first(this.sql, this.args);
  }
  async run() {
    this.db.run(this.sql, this.args);
    return { success: true };
  }
}

class FakeCommunityDb {
  writes: string[] = [];
  votes = new Set<string>();
  recentCommentCount = 0;

  constructor(
    private readonly sessionUser: SessionUser | null,
    private readonly visibleReviewExists: boolean,
    private readonly comment: { id: string; user_id: string } | null = null,
  ) {}

  prepare(sql: string) {
    return new FakeStatement(this, sql);
  }

  first(sql: string, args: unknown[]) {
    if (sql.includes("FROM sessions")) return this.sessionUser;
    if (sql.includes("FROM user_reviews WHERE id")) {
      return this.visibleReviewExists ? { id: String(args[0]) } : null;
    }
    if (sql.includes("FROM review_comments WHERE id")) return this.comment;
    if (sql.includes("COUNT(*) AS cnt") && sql.includes("FROM review_comments")) {
      return { cnt: this.recentCommentCount };
    }
    if (sql.includes("INSERT INTO review_comments")) {
      this.writes.push(sql);
      return {
        id: String(args[0]),
        review_id: String(args[1]),
        user_id: String(args[2]),
        body: String(args[3]),
        status: "visible",
        created_at: "2026-12-23 16:00:00",
      };
    }
    if (sql.includes("SELECT 1 AS found FROM review_votes")) {
      const key = `${args[0]}:${args[1]}`;
      return this.votes.has(key) ? { found: 1 } : null;
    }
    if (sql.includes("COUNT(*) AS votes_count FROM review_votes")) {
      const prefix = `${args[0]}:`;
      let count = 0;
      for (const key of this.votes) {
        if (key.startsWith(prefix)) count++;
      }
      return { votes_count: count };
    }
    return null;
  }

  run(sql: string, args: unknown[]) {
    this.writes.push(sql);
    if (sql.includes("INSERT INTO review_votes")) {
      this.votes.add(`${args[0]}:${args[1]}`);
    } else if (sql.includes("DELETE FROM review_votes")) {
      this.votes.delete(`${args[0]}:${args[1]}`);
    }
  }
}

function makeEnv(db: FakeCommunityDb): Env {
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

const author: SessionUser = { id: "u1", display_name: "Alice", avatar_url: null, role: "user" };
const stranger: SessionUser = { id: "u2", display_name: "Bob", avatar_url: null, role: "user" };
const admin: SessionUser = { id: "u3", display_name: "Mod", avatar_url: null, role: "admin" };

describe("POST /reviews/:id/comments", () => {
  const localUrl = "http://localhost:8787/reviews/rev-1/comments";

  it("creates a comment and returns 201 with author info", async () => {
    const db = new FakeCommunityDb(author, true);
    const res = await handleCreateComment(
      authedRequest("POST", localUrl, { body: "  Great review!  ", turnstile_token: "dev" }),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(res.status).toBe(201);
    const json = (await res.json()) as { comment: { body: string; author: { display_name: string } } };
    expect(json.comment.body).toBe("Great review!");
    expect(json.comment.author.display_name).toBe("Alice");
  });

  it("returns 404 when target review is missing or hidden", async () => {
    const db = new FakeCommunityDb(author, false);
    const res = await handleCreateComment(
      authedRequest("POST", localUrl, { body: "Great review!", turnstile_token: "dev" }),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(res.status).toBe(404);
  });

  it("returns 429 when user has already posted 5 comments in the last 60 seconds", async () => {
    const db = new FakeCommunityDb(author, true);
    db.recentCommentCount = 5;
    const res = await handleCreateComment(
      authedRequest("POST", localUrl, { body: "Spam comment", turnstile_token: "dev" }),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(res.status).toBe(429);
    expect(db.writes).toHaveLength(0);
  });
});

describe("DELETE /comments/:id permissions", () => {
  const url = "https://sourcecritic-api.example/comments/c-1";
  const comment = { id: "c-1", user_id: "u1" };

  it("lets the author delete their own comment", async () => {
    const db = new FakeCommunityDb(author, true, comment);
    const res = await handleDeleteComment(
      authedRequest("DELETE", url),
      makeEnv(db),
      "c-1",
      new Headers(),
    );
    expect(res.status).toBe(200);
    expect(await res.json()).toMatchObject({ action: "deleted" });
    expect(db.writes).toEqual(["DELETE FROM review_comments WHERE id = ?1"]);
  });

  it("lets an admin hide someone else's comment", async () => {
    const db = new FakeCommunityDb(admin, true, comment);
    const res = await handleDeleteComment(
      authedRequest("DELETE", url),
      makeEnv(db),
      "c-1",
      new Headers(),
    );
    expect(res.status).toBe(200);
    expect(await res.json()).toMatchObject({ action: "hidden" });
    expect(db.writes).toEqual([
      "UPDATE review_comments SET status = 'hidden' WHERE id = ?1",
    ]);
  });

  it("forbids non-author non-admins with 403", async () => {
    const db = new FakeCommunityDb(stranger, true, comment);
    const res = await handleDeleteComment(
      authedRequest("DELETE", url),
      makeEnv(db),
      "c-1",
      new Headers(),
    );
    expect(res.status).toBe(403);
    expect(db.writes).toHaveLength(0);
  });
});

describe("POST /reviews/:id/vote toggle", () => {
  const url = "https://sourcecritic-api.example/reviews/rev-1/vote";

  it("toggles vote on then off and returns updated votes_count", async () => {
    const db = new FakeCommunityDb(author, true);
    db.votes.add("rev-1:u2"); // another user already voted

    const first = await handleToggleVote(
      authedRequest("POST", url),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(first.status).toBe(200);
    expect(await first.json()).toEqual({
      review_id: "rev-1",
      voted: true,
      votes_count: 2,
    });

    const second = await handleToggleVote(
      authedRequest("POST", url),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(second.status).toBe(200);
    expect(await second.json()).toEqual({
      review_id: "rev-1",
      voted: false,
      votes_count: 1,
    });
  });

  it("returns 404 for a non-visible or missing review", async () => {
    const db = new FakeCommunityDb(author, false);
    const res = await handleToggleVote(
      authedRequest("POST", url),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(res.status).toBe(404);
  });

  it("returns 401 without a session", async () => {
    const db = new FakeCommunityDb(null, true);
    const res = await handleToggleVote(
      new Request(url, { method: "POST" }),
      makeEnv(db),
      "rev-1",
      new Headers(),
    );
    expect(res.status).toBe(401);
  });
});
