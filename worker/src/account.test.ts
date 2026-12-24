import { describe, expect, it } from "vitest";
import {
  handleDeleteAccountMe,
  validateDisplayName,
} from "./account";
import type { Env } from "./env";
import type { SessionUser } from "./session";

describe("validateDisplayName", () => {
  it("trims and accepts 2..40 characters", () => {
    expect(validateDisplayName("  Jo  ")).toEqual({ ok: true, value: "Jo" });
    const max = "a".repeat(40);
    expect(validateDisplayName(max)).toEqual({ ok: true, value: max });
  });

  it("rejects too-short, too-long, non-string, and control characters", () => {
    expect(validateDisplayName("a")).toEqual({
      ok: false,
      error: "display_name_too_short",
    });
    expect(validateDisplayName("   x   ")).toEqual({
      ok: false,
      error: "display_name_too_short",
    });
    expect(validateDisplayName("a".repeat(41))).toEqual({
      ok: false,
      error: "display_name_too_long",
    });
    expect(validateDisplayName(42)).toEqual({
      ok: false,
      error: "display_name_must_be_string",
    });
    expect(validateDisplayName("ab\ncd")).toEqual({
      ok: false,
      error: "display_name_invalid",
    });
    expect(validateDisplayName("ab\u0000cd")).toEqual({
      ok: false,
      error: "display_name_invalid",
    });
    expect(validateDisplayName("ab\u007Fcd")).toEqual({
      ok: false,
      error: "display_name_invalid",
    });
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
  constructor(private readonly sessionUser: SessionUser | null) {}
  prepare(sql: string) {
    return new FakeStatement(this, sql);
  }
  answer(sql: string) {
    if (sql.includes("FROM sessions")) return this.sessionUser;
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

const user: SessionUser = {
  id: "u1",
  display_name: "Alice",
  avatar_url: null,
  role: "user",
};
const deleteUrl = "https://sourcecritic-api.example/account/me";

function deleteRequest(body?: unknown, headers: Record<string, string> = {}) {
  return new Request(deleteUrl, {
    method: "DELETE",
    headers: {
      Cookie: "sc_session=token",
      "Content-Type": "application/json",
      ...headers,
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
}

describe("DELETE /account/me confirmation", () => {
  it("returns 401 without a session", async () => {
    const db = new FakeDb(null);
    const res = await handleDeleteAccountMe(
      new Request(deleteUrl, { method: "DELETE" }),
      makeEnv(db),
      new Headers(),
    );
    expect(res.status).toBe(401);
    expect(db.writes).toHaveLength(0);
  });

  it("returns 400 without confirm: true and performs no delete", async () => {
    const db = new FakeDb(user);
    const missing = await handleDeleteAccountMe(
      deleteRequest(),
      makeEnv(db),
      new Headers(),
    );
    expect(missing.status).toBe(400);
    expect(await missing.json()).toEqual({ error: "confirmation_required" });

    const denied = await handleDeleteAccountMe(
      deleteRequest({ confirm: false }),
      makeEnv(db),
      new Headers(),
    );
    expect(denied.status).toBe(400);
    expect(await denied.json()).toEqual({ error: "confirmation_required" });
    expect(db.writes).toHaveLength(0);
  });

  it("deletes the user when the body has confirm: true and clears the session cookie", async () => {
    const db = new FakeDb(user);
    const res = await handleDeleteAccountMe(
      deleteRequest({ confirm: true }),
      makeEnv(db),
      new Headers(),
    );
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ deleted: true });
    expect(db.writes).toEqual(["DELETE FROM users WHERE id = ?1"]);
    expect(res.headers.get("Set-Cookie")).toContain("sc_session=");
    expect(res.headers.get("Set-Cookie")).toContain("Max-Age=0");
  });

  it("deletes the user when X-Confirm is true", async () => {
    const db = new FakeDb(user);
    const res = await handleDeleteAccountMe(
      deleteRequest(undefined, { "X-Confirm": "true" }),
      makeEnv(db),
      new Headers(),
    );
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ deleted: true });
    expect(db.writes).toEqual(["DELETE FROM users WHERE id = ?1"]);
  });
});
