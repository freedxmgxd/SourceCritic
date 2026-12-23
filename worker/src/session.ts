import { SESSION_COOKIE_NAME, hashSessionToken, parseCookies } from "./auth";

export interface SessionUser {
  id: string;
  display_name: string;
  avatar_url: string | null;
  role: string;
}

export async function getSessionUser(
  request: Request,
  db: D1Database,
): Promise<SessionUser | null> {
  const cookies = parseCookies(request.headers.get("Cookie"));
  const sessionToken = cookies[SESSION_COOKIE_NAME];
  if (!sessionToken) {
    return null;
  }

  const tokenHash = await hashSessionToken(sessionToken);
  const user = await db
    .prepare(
      `SELECT u.id, u.display_name, u.avatar_url, u.role
       FROM sessions s
       INNER JOIN users u ON u.id = s.user_id
       WHERE s.token_hash = ?1 AND s.expires_at > ?2
       LIMIT 1`,
    )
    .bind(tokenHash, new Date().toISOString())
    .first<SessionUser>();

  return user ?? null;
}
