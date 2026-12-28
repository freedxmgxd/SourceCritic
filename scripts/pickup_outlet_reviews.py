#!/usr/bin/env python3
"""Daily outlet-first review pickup and release-window sync for the calendar.

Syncs IGDB release-window games into SQLite and catalog_games.json (no review
minimum). Then walks each outlet feed for review articles from the last N days,
scores them from schema.org JSON-LD, and upserts into the database.

OpenCritic and Metacritic are never requested or used as sources.
"""

from __future__ import annotations

import argparse
import email.utils
import gzip
import html as html_lib
import json
import os
import re
import socket
import sqlite3
import sys
import time
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from collections import Counter
from datetime import date, datetime, timedelta, timezone
from pathlib import Path
from urllib.error import HTTPError, URLError

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from adapters import canon_platforms, download_cover, is_hub_url, repair_mojibake  # noqa: E402
from release_guard import keeps_stored_release, known_release_days  # noqa: E402
from review_scope import article_section, blocks_with_context, non_game_reason  # noqa: E402
from series_guard import wrong_series_entry  # noqa: E402
from outlet_sources import (  # noqa: E402
    HTML_FALLBACK_OUTLETS,
    candidate_rejection,
    fallback_review_from_html,
    hobby_consolas_title,
    https_url,
    meta_content,
    outlet_scale,
    page_heading,
    page_rejection,
    review_index_items,
    toms_guide_keywords,
    toms_guide_title,
)
from collect import (  # noqa: E402
    KNOWN_FEEDS,
    KNOWN_REVIEW_INDEXES,
    MIN_INTERVAL_SECONDS,
    USER_AGENT,
    _last_hit,
    article_url,
    attach,
    cache_path,
    decode_response,
    excerpt_of,
    fetch,
    fetch_metadata,
    jsonld_reviews,
    load_catalog_index,
    norm_title,
    rating_to_100,
    robots_allows,
)
from dedupe_reviews import (  # noqa: E402
    dedupe_database,
    relax_review_uniqueness,
    resolve_outlet,
    upsert_review,
)
from discover_recent import (  # noqa: E402
    author_name,
    backfill_igdb_hypes,
    backfill_released_on_from_igdb,
    sync_platform_releases,
    ensure_column,
    fetch_igdb_window,
    verified_igdb_release,
    _month_end_iso,
    igdb_token,
    mentions,
    reviewed_title,
    same_game,
    slug_hit,
    today_utc,
)
from game_identity import (  # noqa: E402
    find_canonical_game,
    list_db_games,
    load_catalog_igdb_index,
    merge_duplicate_games,
    slugify,
    title_match_keys,
)
from recover_review_urls import archive_original, wayback_any  # noqa: E402

DATA = ROOT / "data"
OUTLETS_PATH = DATA / "outlets.json"
CATALOG_PATH = DATA / "catalog_games.json"
DB_PATH = ROOT / "sourcecritic.db"

REVIEW_IN_PROGRESS = re.compile(r"review-in-progress|in progress", re.I)

# Outlets whose article pages sit behind a bot challenge: read the Wayback copy instead.
WAYBACK_FALLBACK_OUTLETS = {"gamespot"}
# Outlets whose JSON-LD itemReviewed can be a franchise stub ("Thief" for a remaster).
HEADLINE_TITLE_OUTLETS = {"gamespot"}
# The Wayback lookup APIs answer 503, and web.archive.org refuses connections for a few
# minutes after a burst of requests from one IP.
WAYBACK_RETRY_DELAYS = (0.0, 60.0, 180.0)
CHALLENGE_PAGE = re.compile(r"<title>\s*Just a moment\.\.\.\s*</title>|window\._cf_chl_opt", re.I)


class ArticleFetchError(Exception):
    """The article could not be downloaded (not the same as a page without a Review node)."""

    def __init__(self, detail: str, *, archivable: bool = False) -> None:
        super().__init__(detail)
        self.detail = detail
        # 403/429/5xx, challenge page or timeout: a Wayback copy may still exist.
        self.archivable = archivable


def is_challenge_page(html: str) -> bool:
    return bool(CHALLENGE_PAGE.search(html[:20000]))


def fetch_error(err: Exception) -> ArticleFetchError:
    if isinstance(err, HTTPError):
        code = int(err.code)
        return ArticleFetchError(f"http-{code}", archivable=code in (403, 429) or code >= 500)
    if isinstance(err, TimeoutError):
        return ArticleFetchError("timeout", archivable=True)
    if isinstance(err, URLError):
        if isinstance(err.reason, (TimeoutError, socket.timeout)):
            return ArticleFetchError("timeout", archivable=True)
        return ArticleFetchError(f"URLError: {err.reason}")
    if isinstance(err, RuntimeError) and "robots.txt" in str(err):
        return ArticleFetchError("robots-disallow")
    return ArticleFetchError(type(err).__name__)


def page_html(url: str, body: bytes, *, gunzip: bool = False) -> str:
    if gunzip and body[:2] == b"\x1f\x8b":
        try:
            body = gzip.decompress(body)
        except (OSError, EOFError) as err:
            raise ArticleFetchError("bad-gzip") from err
    text = decode_response(body)
    if is_challenge_page(text):
        # collect.fetch caches 200 bodies; a cached challenge would block every later run.
        cache_path(url).unlink(missing_ok=True)
        raise ArticleFetchError("challenge", archivable=True)
    return repair_mojibake(text) or text


def fetch_article_html(url: str, *, gunzip: bool = False) -> str:
    try:
        body = fetch(url)
    except Exception as err:  # noqa: BLE001
        raise fetch_error(err) from err
    return page_html(url, body, gunzip=gunzip)


def wayback_raw_url(snapshot: str) -> str:
    """Raw (id_) form of a Wayback snapshot URL, without the archive toolbar or rewritten links."""
    return re.sub(r"(/web/\d+)(?:[a-z]{2}_)?/", r"\1id_/", snapshot, count=1)


def wayback_display_url(snapshot: str) -> str:
    return re.sub(r"(/web/\d+)[a-z]{2}_/", r"\1/", snapshot, count=1)


def _same_article(a: str, b: str) -> bool:
    pa, pb = urllib.parse.urlparse(a), urllib.parse.urlparse(b)
    host_a = (pa.hostname or "").lower().removeprefix("www.")
    host_b = (pb.hostname or "").lower().removeprefix("www.")
    return host_a == host_b and pa.path.rstrip("/") == pb.path.rstrip("/")


def wayback_redirect_fetch(url: str) -> tuple[str, bytes]:
    """GET web/<year>id_/<url>; Wayback redirects to the closest capture. Returns (final_url, body)."""
    target = f"https://web.archive.org/web/{datetime.now(timezone.utc).year}id_/{url}"
    if not robots_allows(target):
        raise RuntimeError(f"robots.txt disallows {target}")
    host = "web.archive.org"
    elapsed = time.time() - _last_hit.get(host, 0.0)
    if elapsed < MIN_INTERVAL_SECONDS:
        time.sleep(MIN_INTERVAL_SECONDS - elapsed)
    request = urllib.request.Request(target, headers={"User-Agent": USER_AGENT, "Accept": "*/*"})
    try:
        with urllib.request.urlopen(request, timeout=60) as response:
            return response.geturl(), response.read()
    finally:
        _last_hit[host] = time.time()


def _archived_article_once(url: str) -> tuple[str, str]:
    snapshot = wayback_any(url)
    if snapshot:
        original = archive_original(snapshot)
        if not original or not _same_article(original, url):
            raise ArticleFetchError("snapshot-other-url")
        try:
            return snapshot, fetch_article_html(wayback_raw_url(snapshot), gunzip=True)
        except ArticleFetchError as err:
            raise ArticleFetchError(f"snapshot-{err.detail}") from err
    # Availability and CDX APIs can be down while snapshots still serve.
    try:
        final, body = wayback_redirect_fetch(url)
    except Exception as err:  # noqa: BLE001
        raise ArticleFetchError(f"no-snapshot (redirect {fetch_error(err).detail})") from err
    original = archive_original(final)
    if not re.search(r"/web/\d{14}", final) or not original or not _same_article(original, url):
        raise ArticleFetchError("no-snapshot")
    try:
        return wayback_display_url(final), page_html(final, body, gunzip=True)
    except ArticleFetchError as err:
        raise ArticleFetchError(f"snapshot-{err.detail}") from err


def archived_article_html(url: str) -> tuple[str, str]:
    """(snapshot_url, html) for the latest Wayback copy of the article."""
    details: list[str] = []
    for delay in WAYBACK_RETRY_DELAYS:
        if delay:
            time.sleep(delay)
        try:
            return _archived_article_once(url)
        except ArticleFetchError as err:
            details.append(err.detail)
    raise ArticleFetchError(" / ".join(dict.fromkeys(details)))


def headline_game_name(html: str, feed_title: str | None = None) -> str | None:
    """Game name from a "<Game> Review - <tagline>" headline (og:title, <title>, feed title)."""
    candidates: list[str] = []
    og = re.search(
        r"<meta[^>]+property=[\"']og:title[\"'][^>]+content=[\"']([^\"']+)[\"']", html, flags=re.I
    )
    if og:
        candidates.append(og.group(1))
    title_tag = re.search(r"<title>(.*?)</title>", html, flags=re.I | re.S)
    if title_tag:
        candidates.append(title_tag.group(1))
    if feed_title:
        candidates.append(feed_title)
    for raw in candidates:
        text = re.sub(r"\s+", " ", html_lib.unescape(raw)).strip()
        match = re.match(r"(.+?)\s+review\b", text, flags=re.I)
        if match:
            name = match.group(1).strip(" :-–—|")
            if name:
                return name
    return None


def prefer_headline_name(item_name: str, headline_name: str | None) -> str:
    """Use the headline's game name when itemReviewed is only its leading words."""
    if not headline_name:
        return item_name
    item_tokens = norm_title(item_name).split()
    head_tokens = norm_title(headline_name).split()
    if item_tokens and len(head_tokens) > len(item_tokens) and head_tokens[: len(item_tokens)] == item_tokens:
        return headline_name
    return item_name


def release_window_bounds(today: date) -> tuple[date, date]:
    """Monday of the current UTC week minus 7 days through today + 28 days (inclusive)."""
    monday = today - timedelta(days=today.weekday())
    start = monday - timedelta(days=7)
    end_inclusive = today + timedelta(days=28)
    end_exclusive = end_inclusive + timedelta(days=1)
    return start, end_exclusive


def parse_feed_datetime(raw: str | None) -> datetime | None:
    if not raw:
        return None
    text = raw.strip()
    try:
        if text.endswith("Z"):
            return datetime.fromisoformat(text.replace("Z", "+00:00"))
        return datetime.fromisoformat(text)
    except ValueError:
        pass
    try:
        parsed = email.utils.parsedate_to_datetime(text)
        if parsed.tzinfo is None:
            parsed = parsed.replace(tzinfo=timezone.utc)
        return parsed
    except (TypeError, ValueError):
        return None


def iter_feed_items(root: ET.Element) -> list[dict]:
    items: list[dict] = []
    for node in root.iter():
        tag = node.tag.rsplit("}", 1)[-1]
        if tag not in ("item", "entry"):
            continue
        title = ""
        link = ""
        updated: datetime | None = None
        for child in node:
            child_tag = child.tag.rsplit("}", 1)[-1]
            if child_tag == "title":
                title = (child.text or "").strip()
            elif child_tag == "link":
                href = child.attrib.get("href") or (child.text or "")
                if href.startswith("http"):
                    link = href.strip()
            elif child_tag in ("pubDate", "published", "updated"):
                updated = parse_feed_datetime(child.text) or updated
        if link or title:
            items.append({"title": title, "link": link, "published": updated})
    return items


def igdb_game_to_row(row: dict) -> dict:
    title = row["title"]
    released_on = row.get("released_on")
    platforms = canon_platforms(row.get("platforms") or [])
    hypes = row.get("hypes")
    try:
        hypes_n = int(hypes) if hypes is not None else 0
    except (TypeError, ValueError):
        hypes_n = 0
    return {
        "title": title,
        "released_on": released_on,
        "released_on_original": bool(row.get("released_on_original")),
        "released_on_imprecise": bool(row.get("released_on_imprecise")),
        "release_approx": row.get("release_approx"),
        "platform_release_approx": row.get("platform_release_approx") or {},
        "precise_days": row.get("precise_days") or [],
        "placeholder_days": row.get("placeholder_days") or [],
        "release_dates_refreshed": bool(row.get("release_dates_refreshed")),
        "platform_releases": row.get("platform_releases") or {},
        "platforms": platforms,
        "summary": row.get("summary"),
        "aliases": row.get("aliases") or [],
        "hypes": hypes_n,
    }


def metadata_for_title(title: str) -> dict | None:
    """IGDB/RAWG metadata including release date when the API provides it."""
    meta = fetch_metadata(title)
    if meta is None:
        return None
    released_on: str | None = None
    release_approx: str | None = None
    token = igdb_token()
    client_id = os.environ.get("TWITCH_CLIENT_ID")
    original_release = False
    if token and client_id and meta.get("source") == "igdb" and meta.get("igdb_id"):
        released_on, release_approx = verified_igdb_release(int(meta["igdb_id"]))
        original_release = bool(released_on)
    if released_on is None and meta.get("source") == "rawg":
        rawg = os.environ.get("RAWG_API_KEY")
        if rawg:
            url = "https://api.rawg.io/api/games?" + urllib.parse.urlencode(
                {"search": title, "key": rawg, "page_size": 1}
            )
            try:
                request = urllib.request.Request(url, headers={"User-Agent": "SourceCriticBot/1.0"})
                with urllib.request.urlopen(request, timeout=30) as response:
                    payload = json.loads(response.read().decode("utf-8"))
                results = payload.get("results") or []
                if results:
                    raw = results[0].get("released")
                    if isinstance(raw, str) and len(raw) >= 10:
                        released_on = raw[:10]
            except Exception:  # noqa: BLE001
                pass
    return {
        "title": meta.get("name") or title,
        "summary": meta.get("summary"),
        "platforms": canon_platforms(meta.get("platforms") or []),
        "cover_url": meta.get("cover_url"),
        "released_on": released_on,
        "released_on_original": original_release,
        "released_on_imprecise": bool(release_approx) and not released_on,
        "release_approx": release_approx,
        "igdb_id": meta.get("igdb_id"),
    }


def _catalog_apply_release_fields(entry: dict, game: dict) -> bool:
    """Write igdb_id / released_on / platforms / hypes onto a catalog row. Returns True if changed."""
    changed = False
    if game.get("igdb_id") is not None and entry.get("igdb_id") is None:
        entry["igdb_id"] = game["igdb_id"]
        changed = True
    released_on = game.get("released_on")
    stored = str(entry.get("released_on") or "")[:10]
    known = known_release_days(game.get("platform_releases") or {}, game.get("precise_days") or [])
    if released_on and game.get("released_on_original") and keeps_stored_release(
        stored, str(released_on)[:10], known
    ):
        # A later IGDB date (1.0 launch) must not move an earlier release day.
        pass
    elif released_on and game.get("released_on_original"):
        original = str(released_on)[:10]
        if entry.get("released_on") != original:
            entry["released_on"] = original
            entry["release_year"] = int(original[:4])
            changed = True
    elif game.get("released_on_imprecise"):
        stored = str(entry.get("released_on") or "")[:10]
        placeholders = {str(day)[:10] for day in (game.get("placeholder_days") or [])}
        precise = {str(day)[:10] for day in (game.get("precise_days") or [])}
        if stored and stored not in precise and (
            stored in placeholders
            or (game.get("precise_days") is not None and _month_end_iso(stored))
        ):
            entry["released_on"] = None
            changed = True
        if game.get("release_approx") and entry.get("release_approx") != game.get("release_approx"):
            entry["release_approx"] = game.get("release_approx")
            changed = True
    elif released_on and entry.get("release_year") is None and game.get("released_on_original"):
        entry["release_year"] = int(str(released_on)[:4])
        changed = True
    platforms = game.get("platforms") or []
    if platforms:
        merged = canon_platforms([*(entry.get("platforms") or []), *platforms])
        if merged and merged != entry.get("platforms"):
            entry["platforms"] = merged
            changed = True
    if game.get("hypes") is not None:
        try:
            hypes = int(game["hypes"])
        except (TypeError, ValueError):
            hypes = None
        if hypes is not None and entry.get("hypes") != hypes:
            entry["hypes"] = hypes
            changed = True
    return changed


def _ensure_catalog_game_in(
    rows: dict,
    slug: str,
    game: dict,
    via: str,
) -> bool:
    """Mutate catalog rows for one game. Returns True when the catalog changed."""
    existing = rows.get(slug)
    if existing and existing.get("status") != "merged_into" and not existing.get("merged_into"):
        return _catalog_apply_release_fields(existing, game)
    # Follow merges so a stale slug does not reopen a duplicate page.
    if existing and existing.get("merged_into"):
        slug = existing["merged_into"]
        existing = rows.get(slug)
        if existing and existing.get("status") != "merged_into":
            return _catalog_apply_release_fields(existing, game)
        return False
    rows[slug] = {
        "slug": slug,
        "title": game["title"],
        "aliases": game.get("aliases") or [],
        "external": {},
        "discovered_via": [via],
        "status": "active",
        "release_year": int(str(game["released_on"])[:4])
        if game.get("released_on_original") and game.get("released_on")
        else None,
    }
    if game.get("igdb_id") is not None:
        rows[slug]["igdb_id"] = game["igdb_id"]
    if game.get("released_on_original") and game.get("released_on"):
        rows[slug]["released_on"] = str(game["released_on"])[:10]
        rows[slug]["release_year"] = int(str(game["released_on"])[:4])
    if game.get("platforms"):
        rows[slug]["platforms"] = list(game["platforms"])
    if game.get("hypes") is not None:
        try:
            rows[slug]["hypes"] = int(game["hypes"])
        except (TypeError, ValueError):
            pass
    return True


def ensure_catalog_game(slug: str, game: dict, via: str) -> None:
    if not CATALOG_PATH.exists():
        return
    catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    rows = catalog.setdefault("games", {})
    if _ensure_catalog_game_in(rows, slug, game, via):
        catalog["updated_at"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        CATALOG_PATH.write_text(
            json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )


def resolve_game_slug(
    con: sqlite3.Connection,
    game: dict,
    *,
    versions: dict[str, str] | None = None,
) -> tuple[str, bool]:
    """Return (canonical_slug, already_existed). Never invent a second page for the same game."""
    catalog_igdb = load_catalog_igdb_index()
    db_games = list_db_games(con)
    for row in db_games:
        for igdb_id, slug in catalog_igdb.items():
            if slug == row["slug"]:
                row["igdb_id"] = igdb_id
    igdb_id = game.get("igdb_id")
    try:
        igdb_int = int(igdb_id) if igdb_id is not None else None
    except (TypeError, ValueError):
        igdb_int = None
    hit = find_canonical_game(
        db_games,
        title=game.get("title"),
        igdb_id=igdb_int,
        slug_hint=game.get("slug"),
        versions=versions,
        catalog_igdb=catalog_igdb,
    )
    if hit is not None:
        return hit["slug"], True
    return slugify(game.get("title") or game.get("slug") or "game"), False


def upsert_calendar_game(
    con: sqlite3.Connection,
    game: dict,
    cover_path: str | None,
    *,
    versions: dict[str, str] | None = None,
) -> str:
    ensure_column(con, "games", "hypes", "INTEGER NOT NULL DEFAULT 0")
    slug, _existed = resolve_game_slug(con, game, versions=versions)
    from discover_recent import release_columns, write_approx_columns

    platforms, released, year, releases = release_columns(con, slug, game)
    synopsis = game.get("summary")
    try:
        hypes = int(game.get("hypes") or 0)
    except (TypeError, ValueError):
        hypes = 0
    con.execute(
        """INSERT INTO games (
               slug, title, release_year, platforms, synopsis, review_count, released_on, cover_path, hypes, platform_releases
           )
           VALUES (?, ?, ?, ?, ?, COALESCE((SELECT review_count FROM games WHERE slug=?), 0), ?, ?, ?, ?)
           ON CONFLICT(slug) DO UPDATE SET
             title=COALESCE(excluded.title, games.title),
             release_year=COALESCE(excluded.release_year, games.release_year),
             platforms=COALESCE(excluded.platforms, games.platforms),
             synopsis=COALESCE(games.synopsis, excluded.synopsis),
             released_on=excluded.released_on,
             cover_path=COALESCE(games.cover_path, excluded.cover_path),
             platform_releases=COALESCE(excluded.platform_releases, games.platform_releases),
             hypes=CASE WHEN excluded.hypes > COALESCE(games.hypes, 0) THEN excluded.hypes ELSE games.hypes END""",
        (slug, game["title"], year, platforms, synopsis, slug, released, cover_path, hypes, releases),
    )
    write_approx_columns(con, slug, game)
    return slug


def sync_release_window(con: sqlite3.Connection, today: date) -> tuple[int, dict[str, str]]:
    start, end = release_window_bounds(today)
    print(f"release window {start.isoformat()} .. {(end - timedelta(days=1)).isoformat()}")
    games, versions, igdb_error = fetch_igdb_window(start, end)
    if igdb_error:
        print(f"IGDB: {igdb_error}; release-window sync skipped (no invented dates)")
        return 0, {}
    print(f"IGDB: {len(games)} games in the window")
    catalog = None
    catalog_rows: dict = {}
    if CATALOG_PATH.exists():
        catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
        catalog_rows = catalog.setdefault("games", {})
    catalog_changed = False
    count = 0
    for raw in games:
        game = igdb_game_to_row(raw)
        game["igdb_id"] = raw.get("igdb_id")
        resolved, _ = resolve_game_slug(con, game, versions=versions)
        cover_path = None
        cover_url = raw.get("cover_url")
        if cover_url:
            cover_path = download_cover(resolved, cover_url)
        resolved = upsert_calendar_game(con, game, cover_path, versions=versions)
        if catalog is not None and _ensure_catalog_game_in(
            catalog_rows, resolved, {**game, "igdb_id": raw.get("igdb_id")}, "igdb-window"
        ):
            catalog_changed = True
        count += 1
    con.commit()
    if catalog is not None and catalog_changed:
        catalog["updated_at"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        CATALOG_PATH.write_text(
            json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )
    return count, versions


def load_match_games(con: sqlite3.Connection) -> list[dict]:
    games: list[dict] = []
    catalog_igdb = load_catalog_igdb_index()
    cols = {row[1] for row in con.execute("PRAGMA table_info(games)")}
    parents = (
        dict(con.execute("SELECT slug, parent_slug FROM games WHERE parent_slug IS NOT NULL").fetchall())
        if "parent_slug" in cols
        else {}
    )
    for row in list_db_games(con):
        item = {
            "id": row["id"],
            "slug": row["slug"],
            "title": row["title"],
            "aliases": [],
            "released_on": row.get("released_on"),
        }
        if row["slug"] in parents:
            item["parent_slug"] = parents[row["slug"]]
        for igdb_id, slug in catalog_igdb.items():
            if slug == row["slug"]:
                item["igdb_id"] = igdb_id
                break
        games.append(item)
    if CATALOG_PATH.exists():
        catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
        rows = catalog.get("games") or {}
        if isinstance(rows, dict):
            for entry in rows.values():
                if not isinstance(entry, dict) or entry.get("merged_into"):
                    continue
                if entry.get("status") == "merged_into":
                    continue
                slug = entry.get("slug") or slugify(entry.get("title") or "")
                title = entry.get("title") or ""
                if not title:
                    continue
                existing = next((item for item in games if item.get("slug") == slug), None)
                if existing is not None:
                    if entry.get("igdb_id") is not None and existing.get("igdb_id") is None:
                        existing["igdb_id"] = entry.get("igdb_id")
                    aliases = list(existing.get("aliases") or [])
                    for alias in entry.get("aliases") or []:
                        if alias not in aliases:
                            aliases.append(alias)
                    existing["aliases"] = aliases
                    continue
                games.append(
                    {
                        "slug": slug,
                        "title": title,
                        "aliases": entry.get("aliases") or [],
                        "igdb_id": entry.get("igdb_id"),
                    }
                )
    return games


def outlet_entries(filter_slugs: set[str] | None) -> list[dict]:
    by_slug: dict[str, dict] = {}
    if OUTLETS_PATH.exists():
        for outlet in json.loads(OUTLETS_PATH.read_text(encoding="utf-8")).get("outlets") or []:
            slug = outlet.get("slug")
            if slug and (outlet.get("feed") or outlet.get("review_index")):
                by_slug[slug] = outlet
    for slug, known in KNOWN_FEEDS.items():
        if not known.get("feed"):
            continue
        by_slug.setdefault(
            slug,
            {
                "slug": slug,
                "name": slug,
                "domain": known["domain"],
                "feed": known["feed"],
                "scale_max": float(known["scale_max"]),
            },
        )
    for slug, known in KNOWN_REVIEW_INDEXES.items():
        if not known.get("review_index"):
            continue
        by_slug.setdefault(
            slug,
            {
                "slug": slug,
                "name": slug,
                "domain": known["domain"],
                "feed": None,
                "review_index": known["review_index"],
                "scale_max": float(known["scale_max"]),
            },
        )
    outlets = list(by_slug.values())
    if filter_slugs:
        outlets = [item for item in outlets if item.get("slug") in filter_slugs]
    return sorted(outlets, key=lambda row: row.get("slug") or "")


def match_game(
    review_title: str,
    url: str,
    games: list[dict],
    versions: dict[str, str],
    index: dict[str, list[dict]],
    *,
    igdb_id: int | None = None,
    dlc_context: dict | None = None,
    guard_title: str | None = None,
) -> dict | None:
    """Catalog game for a review, or None. Never returns a base game a DLC review names.

    guard_title is the parsed page title; pass it when review_title is a metadata
    lookup, so the DLC check still sees what the outlet actually reviewed.
    """
    guard = guard_title or review_title

    def blocked(game: dict) -> bool:
        if game.get("parent_slug"):
            return False
        return blocks_with_context(game.get("title") or "", guard, url, dlc_context)

    hit = find_canonical_game(
        games,
        title=review_title,
        igdb_id=igdb_id,
        versions=versions,
        catalog_igdb=load_catalog_igdb_index(),
    )
    if hit is not None and not blocked(hit):
        return hit
    for game in games:
        if (same_game(review_title, game, versions) or slug_hit(url, game)) and not blocked(game):
            return game
    game, reason = attach(index, review_title, igdb_id)
    if game is not None and reason in {"title", "igdb"}:
        slug = game.get("slug") or slugify(game.get("title") or "")
        # Prefer an already-loaded DB row with the same identity.
        resolved = find_canonical_game(
            games,
            title=game.get("title") or review_title,
            igdb_id=game.get("igdb_id") or igdb_id,
            slug_hint=slug,
            versions=versions,
            catalog_igdb=load_catalog_igdb_index(),
        )
        if resolved is not None:
            return None if blocked(resolved) else resolved
        return None if blocked(game) else {"slug": slug, **game}
    return None


_YEAR_SUFFIX = re.compile(r"\s*\(((?:19|20)\d{2})\)\s*$")


def disambiguate_by_year(matched: dict, games: list[dict], review_date: str | None) -> dict:
    """When a catalog title is disambiguated by year, pick the edition closest to the review."""
    title = matched.get("title") or ""
    found = _YEAR_SUFFIX.search(title)
    if not found or not review_date or not re.match(r"\d{4}", str(review_date)):
        return matched
    from game_identity import fold_series_tokens, match_key

    base = fold_series_tokens(match_key(_YEAR_SUFFIX.sub("", title)))
    year = int(str(review_date)[:4])
    siblings = []
    for game in games:
        other = game.get("title") or ""
        other_year = _YEAR_SUFFIX.search(other)
        if other_year and fold_series_tokens(match_key(_YEAR_SUFFIX.sub("", other))) == base:
            siblings.append((abs(int(other_year.group(1)) - year), game))
    if len(siblings) < 2:
        return matched
    siblings.sort(key=lambda pair: pair[0])
    return siblings[0][1]


def review_from_article(
    url: str, feed_link: str, outlet: dict, *, feed_title: str | None = None
) -> dict | None:
    """Parse the article's Review JSON-LD. None when the page has no usable Review node.

    Raises ArticleFetchError when the page could not be downloaded.
    """
    if REVIEW_IN_PROGRESS.search(url):
        return None
    outlet_slug = outlet.get("slug") or ""
    archive_url = None
    try:
        html = fetch_article_html(url)
    except ArticleFetchError as err:
        if not (err.archivable and outlet_slug in WAYBACK_FALLBACK_OUTLETS):
            raise
        try:
            archive_url, html = archived_article_html(url)
        except ArticleFetchError as wayback_err:
            raise ArticleFetchError(f"{err.detail}; wayback {wayback_err.detail}") from wayback_err
    parsed = review_from_html(html, url, feed_link, outlet, feed_title=feed_title)
    if parsed is not None and archive_url:
        parsed["archive_url"] = archive_url
    return parsed


def dlc_context(node: dict, html: str) -> dict:
    """Signals review_scope uses to tell a DLC review from a base-game review."""
    from review_scope import keyword_list

    item = node.get("itemReviewed") if isinstance(node.get("itemReviewed"), dict) else {}
    title_match = re.search(r"<title>(.*?)</title>", html, flags=re.I | re.S)
    headline = re.sub(r"\s+", " ", title_match.group(1)).strip() if title_match else ""
    extra = [str(item.get("@id") or ""), str(item.get("url") or "")]
    return {
        "headline": headline,
        "extra": [text for text in extra if text],
        "keywords": keyword_list(node.get("keywords")),
    }


def review_from_html(
    html: str, url: str, feed_link: str, outlet: dict, *, feed_title: str | None = None
) -> dict | None:
    scale = outlet_scale(outlet)
    outlet_slug = outlet.get("slug") or ""
    skip_score = outlet_slug == "kotaku"
    headline = headline_game_name(html, feed_title) if outlet_slug in HEADLINE_TITLE_OUTLETS else None
    for node in jsonld_reviews(html):
        title = reviewed_title(node, html, url, site_names=(outlet.get("name") or "",))
        title = html_lib.unescape(title) if title else title
        if headline:
            title = prefer_headline_name(title, headline)
        if outlet_slug == "hobby-consolas":
            from review_scope import is_dlc_marked

            item = node.get("itemReviewed") if isinstance(node.get("itemReviewed"), dict) else {}
            heading = page_heading(html) or feed_title or title
            from_heading = hobby_consolas_title(heading)
            if not item.get("name"):
                title = from_heading
            elif is_dlc_marked(heading) or is_dlc_marked(url.replace("-", " ")):
                # itemReviewed can name the base game on a DLC review.
                title = prefer_headline_name(title, from_heading)
        elif outlet_slug == "tom-s-guide":
            title = toms_guide_title(title, url, toms_guide_keywords(html))
        elif outlet_slug == "metro-gamecentral":
            title = re.sub(r"\s+(?:PS5|PS4|PC|Xbox Series X|Switch 2|Switch|final)$", "", title, flags=re.I).strip()
        if REVIEW_IN_PROGRESS.search(title):
            continue
        score = None if skip_score else rating_to_100(node, scale)
        if not title or (score is None and not skip_score):
            continue
        rating = node.get("reviewRating") if isinstance(node.get("reviewRating"), dict) else {}
        try:
            raw = float(rating.get("ratingValue")) if rating.get("ratingValue") is not None else None
            best = float(rating.get("bestRating") or scale)
        except (TypeError, ValueError):
            raw = None
            best = scale
        canonical = article_url(
            node.get("url") if isinstance(node.get("url"), str) else None,
            feed_link or url,
        )
        if not canonical:
            canonical = article_url(feed_link, url)
        if not canonical or is_hub_url(canonical):
            continue
        excerpt = repair_mojibake(excerpt_of(str(node.get("reviewBody") or node.get("description") or ""))) or ""
        canonical = canonical.split("#", 1)[0]
        if outlet_slug == "shacknews":
            canonical = https_url(canonical)
        from platform_keys import attributed_platforms

        author = author_name(node)
        published = node.get("datePublished")
        if outlet_slug in ("hobby-consolas", "fextralife"):
            published = published or meta_content(html, "article:published_time")
            author = author or meta_content(html, "article:author") or meta_content(html, "author")
        result = {
            "title": repair_mojibake(title) or title,
            "score": None if score is None else round(score, 2),
            "raw_score": raw,
            "scale_max": best,
            "excerpt": excerpt,
            "author": author,
            "date": published,
            "url": canonical,
            "outlet_slug": outlet.get("slug"),
            "outlet_name": outlet.get("name"),
            "platforms": attributed_platforms(canonical, excerpt, html),
            "dlc_context": dlc_context(node, html),
            "section": article_section(html),
        }
        rejection = page_rejection(outlet_slug, html, canonical, result["title"])
        if rejection:
            result["reject_reason"] = rejection
        return result
    if outlet_slug in HTML_FALLBACK_OUTLETS:
        return fallback_review_from_html(html, url, outlet, feed_title=feed_title)
    return None


def create_game_from_meta(
    con: sqlite3.Connection,
    title: str,
    meta: dict,
    *,
    versions: dict[str, str] | None = None,
    outlet: str | None = None,
    url: str | None = None,
) -> tuple[str, bool]:
    """Upsert a game from metadata. Returns (slug, created_new)."""
    game = {
        "title": meta.get("title") or title,
        "released_on": meta.get("released_on"),
        "released_on_original": bool(meta.get("released_on_original")),
        "released_on_imprecise": bool(meta.get("released_on_imprecise")),
        "release_approx": meta.get("release_approx"),
        "platforms": meta.get("platforms") or [],
        "summary": meta.get("summary"),
        "aliases": [],
        "igdb_id": meta.get("igdb_id"),
    }
    slug, existed = resolve_game_slug(con, game, versions=versions)
    cover_stem = slug
    cover_path = download_cover(cover_stem, meta.get("cover_url"))
    upsert_calendar_game(con, game, cover_path, versions=versions)
    ensure_catalog_game(slug, {**game, "igdb_id": meta.get("igdb_id")}, "outlet-pickup")
    con.commit()
    if existed and outlet and url:
        print(f"merged: {outlet} {url} -> {slug}")
    return slug, not existed


def pickup_outlet(
    con: sqlite3.Connection,
    outlet: dict,
    *,
    days: int,
    today: date,
    games: list[dict],
    versions: dict[str, str],
    index: dict[str, list[dict]],
    new_games: set[str],
) -> tuple[int, int, Counter[str]]:
    from dlc_discovery import blocked_base_game, looks_like_dlc, resolve_dlc_game

    reasons: Counter[str] = Counter()
    added = 0
    feed = outlet.get("feed")
    review_index = outlet.get("review_index")
    if not feed and not review_index:
        return 0, added, reasons
    slug = outlet.get("slug") or "outlet"
    if slug == "kotaku":
        return 0, added, reasons
    cutoff = datetime(today.year, today.month, today.day, tzinfo=timezone.utc) - timedelta(days=days)
    from_index = bool(review_index and not feed)
    try:
        if from_index:
            items = review_index_items(outlet, fetch, days=days)
        else:
            items = iter_feed_items(ET.fromstring(fetch(feed)))
    except Exception:  # noqa: BLE001
        reasons["feed-error"] += 1
        return 0, added, reasons
    found = 0
    seen_urls: set[str] = set()
    consecutive_old = 0
    for item in items:
        link = (item.get("link") or "").split("#", 1)[0]
        title = item.get("title") or ""
        if not link.startswith("http"):
            reasons["no-link"] += 1
            continue
        pre_reject = candidate_rejection(slug, link, title)
        if pre_reject:
            reasons[pre_reject] += 1
            continue
        if REVIEW_IN_PROGRESS.search(link) or REVIEW_IN_PROGRESS.search(title):
            reasons["not-review"] += 1
            continue
        if non_game_reason(outlet.get("slug"), link):
            reasons["not-game"] += 1
            continue
        published = item.get("published")
        if published is not None and published < cutoff:
            reasons["old"] += 1
            continue
        if is_hub_url(link):
            reasons["hub"] += 1
            continue
        if link in seen_urls:
            continue
        seen_urls.add(link)
        found += 1
        try:
            parsed = review_from_article(link, link, outlet, feed_title=title)
        except ArticleFetchError as err:
            reasons["fetch-failed"] += 1
            print(f"  fetch-failed {slug} {link}: {err.detail}")
            continue
        except Exception:  # noqa: BLE001
            reasons["fetch-error"] += 1
            continue
        if parsed is None:
            if slug in HTML_FALLBACK_OUTLETS or slug == "metro-gamecentral":
                reasons["no-score"] += 1
                print(f"  no-score {slug} {link}")
            else:
                reasons["no-jsonld"] += 1
                print(f"  no-jsonld {slug} {link}")
            continue
        url = parsed.get("url")
        if not url or is_hub_url(url):
            reasons["hub"] += 1
            continue
        if parsed.get("reject_reason"):
            reasons[parsed["reject_reason"]] += 1
            continue
        if non_game_reason(outlet.get("slug"), url, parsed.get("section")):
            reasons["not-game"] += 1
            continue
        if from_index:
            page_date = parse_feed_datetime(str(parsed.get("date") or ""))
            if page_date is not None:
                if page_date.tzinfo is None:
                    page_date = page_date.replace(tzinfo=timezone.utc)
                if page_date < cutoff:
                    found -= 1
                    reasons["old"] += 1
                    consecutive_old += 1
                    if consecutive_old >= 3:
                        break
                    continue
            consecutive_old = 0
        if parsed.get("score") is None:
            reasons["no-score"] += 1
            continue
        review_title = parsed.get("title") or title
        meta_preview = None
        matched = match_game(
            review_title, url, games, versions, index, dlc_context=parsed.get("dlc_context")
        )
        if matched is None and looks_like_dlc(review_title, url, parsed.get("dlc_context")):
            base = blocked_base_game(review_title, url, games, parsed.get("dlc_context"))
            if base is not None:
                from dlc_discovery import _key as dlc_key, clean_dlc_title, link_existing_dlc_page

                own = dlc_key(base.get("title") or "")
                if own and dlc_key(clean_dlc_title(review_title)) == own and link_existing_dlc_page(
                    con, base, games, catalog_path=CATALOG_PATH
                ):
                    dlc_game, created = base, False
                else:
                    dlc_game, created = resolve_dlc_game(
                        con,
                        review_title,
                        url,
                        games,
                        parsed.get("dlc_context"),
                        catalog_path=CATALOG_PATH,
                        outlet=slug,
                        base_game=base,
                    )
                if dlc_game is None:
                    reasons["dlc-unresolved"] += 1
                    print(f"  dlc-unresolved {slug} {url}")
                    continue
                if created:
                    new_games.add(dlc_game["slug"])
                if stored_review_owner(con, slug, url) == base["slug"]:
                    move_review_to_game(con, slug, url, base["slug"], dlc_game["slug"])
                store_picked_review(con, dlc_game["slug"], parsed)
                added += 1
                continue
        if matched is None:
            meta_preview = metadata_for_title(review_title)
            if slug == "easy-allies" and not parsed.get("date"):
                released = parse_feed_datetime(str((meta_preview or {}).get("released_on") or ""))
                if released is not None and released.tzinfo is None:
                    released = released.replace(tzinfo=timezone.utc)
                if released is None or released < cutoff - timedelta(days=30):
                    found -= 1
                    reasons["old"] += 1
                    continue
            igdb_id = None
            if meta_preview and meta_preview.get("igdb_id") is not None:
                try:
                    igdb_id = int(meta_preview["igdb_id"])
                except (TypeError, ValueError):
                    igdb_id = None
            matched = match_game(
                (meta_preview or {}).get("title") or review_title,
                url,
                games,
                versions,
                index,
                igdb_id=igdb_id,
                dlc_context=parsed.get("dlc_context"),
                guard_title=review_title,
            )
        if matched is not None:
            matched = disambiguate_by_year(matched, games, parsed.get("date"))
        if matched is not None and wrong_series_entry(review_title, url, matched.get("title") or ""):
            reasons["wrong-series-entry"] += 1
            print(f"  wrong-series-entry {slug} {url} -> {matched.get('title')}")
            continue
        if matched is None:
            meta = meta_preview or metadata_for_title(review_title)
            if meta is None:
                reasons["unmatched-no-meta"] += 1
                continue
            if wrong_series_entry(
                review_title,
                url,
                meta.get("title") or "",
                released_on=meta.get("released_on"),
                release_approx=meta.get("release_approx"),
                today=today,
            ):
                reasons["wrong-series-entry"] += 1
                print(f"  wrong-series-entry {slug} {url} -> {meta.get('title')}")
                continue
            game_slug, created = create_game_from_meta(
                con,
                review_title,
                meta,
                versions=versions,
                outlet=slug,
                url=url,
            )
            if created:
                new_games.add(game_slug)
                games.append(
                    {
                        "slug": game_slug,
                        "title": meta.get("title") or review_title,
                        "aliases": [],
                        "igdb_id": meta.get("igdb_id"),
                    }
                )
            else:
                # Resolved onto an existing catalog/DB game — keep match list in sync.
                if not any(item.get("slug") == game_slug for item in games):
                    games.append(
                        {
                            "slug": game_slug,
                            "title": meta.get("title") or review_title,
                            "aliases": [],
                            "igdb_id": meta.get("igdb_id"),
                        }
                    )
        else:
            game_slug = matched.get("slug") or slugify(matched.get("title") or "")
            if slug == "easy-allies" and not parsed.get("date"):
                # Undated Easy Allies index: use the game's release day to bound the window.
                released = parse_feed_datetime(str(matched.get("released_on") or ""))
                if released is not None:
                    if released.tzinfo is None:
                        released = released.replace(tzinfo=timezone.utc)
                    if released < cutoff - timedelta(days=30):
                        found -= 1
                        reasons["old"] += 1
                        continue
            wanted = title_match_keys(review_title, versions=versions)
            have = title_match_keys(matched.get("title") or "", versions=versions)
            for alias in matched.get("aliases") or []:
                have |= title_match_keys(alias, versions=versions)
            if slug_hit(url, matched) or mentions(
                review_title, matched.get("title") or "", matched.get("aliases")
            ):
                pass
            elif wanted & have:
                pass
            elif not same_game(review_title, matched, versions):
                reasons["wrong-game"] += 1
                continue
            # Attached to an existing page whose slug differs from a naive title slugify.
            naive = slugify((meta_preview or {}).get("title") or review_title)
            if naive and naive != game_slug:
                print(f"merged: {slug} {url} -> {game_slug}")
        owner = stored_review_owner(con, slug, url)
        if owner is not None and owner != game_slug:
            reasons["wrong-game"] += 1
            print(f"  already-stored {slug} {url} on {owner}, not {game_slug}")
            continue
        store_picked_review(con, game_slug, parsed)
        added += 1
    return found, added, reasons


def stored_review_owner(con: sqlite3.Connection, outlet_slug: str, url: str) -> str | None:
    """Game slug that already holds this outlet review URL, if any."""
    from dedupe_reviews import normalize_review_url

    norm = normalize_review_url(url, outlet_slug)
    if not norm:
        return None
    path = urllib.parse.urlparse(url).path.rstrip("/")
    for game_slug, existing in con.execute(
        """SELECT g.slug, r.review_url FROM reviews r
           JOIN outlets o ON o.id=r.outlet_id JOIN games g ON g.id=r.game_id
           WHERE o.slug=? AND r.review_url LIKE ?""",
        (outlet_slug, f"%{path}%"),
    ):
        if normalize_review_url(existing, outlet_slug) == norm:
            return game_slug
    return None


def move_review_to_game(con: sqlite3.Connection, outlet_slug: str, url: str, source: str, target: str) -> None:
    """Re-home a stored review URL from one game page to another."""
    from dedupe_reviews import normalize_review_url

    norm = normalize_review_url(url, outlet_slug)
    target_id = con.execute("SELECT id FROM games WHERE slug=?", (target,)).fetchone()
    if not norm or target_id is None:
        return
    for rid, existing in con.execute(
        """SELECT r.id, r.review_url FROM reviews r
           JOIN outlets o ON o.id=r.outlet_id JOIN games g ON g.id=r.game_id
           WHERE o.slug=? AND g.slug=?""",
        (outlet_slug, source),
    ).fetchall():
        if normalize_review_url(existing, outlet_slug) == norm:
            con.execute(
                "UPDATE reviews SET game_id=?, content_ok=1, verifiable=1 WHERE id=?",
                (target_id[0], rid),
            )
    con.commit()


def store_picked_review(con: sqlite3.Connection, game_slug: str, parsed: dict) -> None:
    """Upsert a parsed review, folding an unverifiable URL-less row for the same outlet."""
    from dedupe_reviews import normalize_review_url

    url = parsed.get("url")
    outlet_slug = parsed.get("outlet_slug") or ""
    if url and outlet_slug:
        rows = con.execute(
            """SELECT r.id, r.review_url, r.raw_score_norm, r.verifiable
               FROM reviews r JOIN outlets o ON o.id=r.outlet_id JOIN games g ON g.id=r.game_id
               WHERE o.slug=? AND g.slug=?""",
            (outlet_slug, game_slug),
        ).fetchall()
        norm = normalize_review_url(url, outlet_slug)
        has_same = any(normalize_review_url(r[1], outlet_slug) == norm for r in rows)
        if not has_same:
            for rid, existing_url, existing_score, verifiable in rows:
                if not (existing_url or "").strip() and not verifiable:
                    if parsed.get("score") is not None and abs(float(existing_score) - float(parsed["score"])) <= 5.0:
                        con.execute("UPDATE reviews SET review_url=? WHERE id=?", (url, rid))
                        break
    upsert_review(con, game_slug, parsed)
    if url and outlet_slug and parsed.get("raw_score") is not None and parsed.get("scale_max"):
        # Refresh the stored scale on rows that were previously unverifiable.
        for rid, existing_url, existing_score, verifiable in con.execute(
            """SELECT r.id, r.review_url, r.raw_score_norm, r.verifiable
               FROM reviews r JOIN outlets o ON o.id=r.outlet_id JOIN games g ON g.id=r.game_id
               WHERE o.slug=? AND g.slug=?""",
            (outlet_slug, game_slug),
        ).fetchall():
            if (
                not verifiable
                and normalize_review_url(existing_url, outlet_slug) == normalize_review_url(url, outlet_slug)
                and abs(float(existing_score) - float(parsed["score"])) <= 5.0
            ):
                con.execute(
                    "UPDATE reviews SET raw_score=?, scale_max=?, raw_score_norm=?, review_url=? WHERE id=?",
                    (parsed["raw_score"], parsed["scale_max"], parsed["score"], url, rid),
                )
    if parsed.get("archive_url"):
        store_archive_url(con, game_slug, parsed)
        print(f"  archived copy {outlet_slug} {url} -> {parsed['archive_url']}")
    con.commit()


def store_archive_url(con: sqlite3.Connection, game_slug: str, review: dict) -> None:
    ensure_column(con, "reviews", "archive_url", "TEXT")
    outlet_id, _ = resolve_outlet(
        con, review.get("outlet_slug") or "", review.get("outlet_name") or review.get("outlet_slug") or ""
    )
    con.execute(
        """UPDATE reviews SET archive_url=?
           WHERE outlet_id=? AND review_url=?
             AND game_id=(SELECT id FROM games WHERE slug=?)
             AND (archive_url IS NULL OR trim(archive_url)='')""",
        (review["archive_url"], outlet_id, review.get("url"), game_slug),
    )


def reverify_outlet_reviews(con: sqlite3.Connection, outlet: dict) -> int:
    """Re-check stored reviews of one outlet against the outlet's own pages.

    Confirms game and score before setting verifiable=1, and refreshes the stored
    raw score/scale. For Easy Allies, URL-less rows are looked up in the review index.
    """
    from game_identity import fold_series_tokens, match_key

    slug = outlet.get("slug") or ""
    games = load_match_games(con)
    by_slug = {g["slug"]: g for g in games}
    index = load_catalog_index()
    rows = con.execute(
        """SELECT r.id, g.slug, g.title, r.review_url, r.raw_score_norm, r.verifiable, r.scale_max
           FROM reviews r JOIN outlets o ON o.id=r.outlet_id JOIN games g ON g.id=r.game_id
           WHERE o.slug=?""",
        (slug,),
    ).fetchall()

    ea_index: dict[str, str] = {}
    if slug == "easy-allies" and any(not (r[3] or "").strip() for r in rows):
        from outlet_adapters import easy_allies_collect_index

        for link in easy_allies_collect_index(fetch, max_pages=25):
            key = fold_series_tokens(match_key(link.rsplit("/", 1)[-1].replace("-", " ")))
            ea_index.setdefault(key, link)
            ea_index.setdefault(key.replace(" ", ""), link)

    target_scale = outlet_scale(outlet)
    verified = 0
    for rid, game_slug, game_title, url, score, verifiable, stored_scale in rows:
        url = (url or "").strip()
        if verifiable and (slug != "easy-allies" or stored_scale == target_scale):
            continue
        if verifiable and slug == "easy-allies" and stored_scale == 5.0 and url:
            # Older Easy Allies reviews are genuinely scored out of 5 stars.
            try:
                probe = review_from_article(url, url, outlet)
            except Exception:  # noqa: BLE001
                continue
            if probe and probe.get("scale_max") == stored_scale:
                continue
        if not url and slug == "easy-allies":
            game = by_slug.get(game_slug) or {"slug": game_slug, "title": game_title}
            candidates = [game_title, game_slug.replace("-", " "), *(game.get("aliases") or [])]
            candidates.append(re.sub(r"^Sid Meier'?s\s+", "", game_title, flags=re.I))
            for cand in candidates:
                key = fold_series_tokens(match_key(cand))
                url = (
                    ea_index.get(key, "")
                    or ea_index.get(key.replace(" ", ""), "")
                    or ea_index.get(f"{key} ps4", "")
                    or ea_index.get(f"{key} ps5", "")
                )
                if not url:
                    year_hits = [v for k, v in ea_index.items() if re.fullmatch(rf"{re.escape(key)} (?:19|20)\d\d", k)]
                    if len(year_hits) == 1:
                        url = year_hits[0]
                if url:
                    break
        if not url:
            continue
        try:
            parsed = review_from_article(url, url, outlet)
        except Exception:  # noqa: BLE001
            continue
        if not parsed or parsed.get("reject_reason") or parsed.get("score") is None:
            continue
        if abs(float(parsed["score"]) - float(score)) > 5.0:
            continue
        matched = match_game(parsed["title"], parsed["url"], games, {}, index, dlc_context=parsed.get("dlc_context"))
        if matched is None and slug == "easy-allies":
            from validate_review_content import about_game

            if about_game(game_title, {"titles": [parsed["title"]], "reviewed": [parsed["title"]]}) and not wrong_series_entry(
                re.sub(r"\s*\((?:19|20)\d\d\)\s*$", "", parsed["title"]), "", game_title
            ):
                matched = {"slug": game_slug}
        if matched is None or matched.get("slug") != game_slug:
            continue
        from dedupe_reviews import _platforms_json, normalize_date

        con.execute(
            """UPDATE reviews SET review_url=?, raw_score=?, scale_max=?, raw_score_norm=?,
                   reviewer=COALESCE(reviewer, ?), reviewed_on=COALESCE(reviewed_on, ?),
                   excerpt=COALESCE(NULLIF(excerpt, ''), ?), platforms=COALESCE(platforms, ?),
                   content_ok=1, verifiable=1
               WHERE id=?""",
            (
                parsed["url"],
                parsed["raw_score"],
                parsed["scale_max"],
                parsed["score"],
                parsed.get("author"),
                normalize_date(parsed.get("date")),
                parsed.get("excerpt") or None,
                _platforms_json(parsed),
                rid,
            ),
        )
        con.commit()
        verified += 1
    print(f"reverify {slug}: checked={len(rows)} verified={verified}")
    return verified


def migrate_stored_dlc_reviews(
    con: sqlite3.Connection,
    outlet: dict,
    games: list[dict],
    new_games: set[str],
) -> int:
    """Move stored DLC reviews that were rejected on a base game onto their own DLC page."""
    from dlc_discovery import (
        _key as dlc_key,
        clean_dlc_title,
        link_existing_dlc_page,
        resolve_dlc_game,
        stored_dlc_mismatches,
    )
    from review_scope import is_dlc_marked

    slug = outlet.get("slug") or ""
    rows = stored_dlc_mismatches(DATA / "review_content_mismatches.json", slug)
    if not rows:
        return 0
    by_slug = {g.get("slug"): g for g in games}
    moved = 0
    for entry in rows:
        base = by_slug.get(entry.get("game_slug"))
        url = entry.get("url") or ""
        page_title = entry.get("page_title") or ""
        if base is None or base.get("parent_slug") or not url or not page_title:
            continue
        row = con.execute(
            """SELECT r.id FROM reviews r JOIN outlets o ON o.id=r.outlet_id JOIN games g ON g.id=r.game_id
               WHERE o.slug=? AND g.slug=? AND (r.review_url=? OR r.archive_url=?)""",
            (slug, base["slug"], url, url),
        ).fetchone()
        if row is None:
            continue
        review_title = clean_dlc_title(reviewed_title({}, f"<title>{page_title}</title>", url))
        own = dlc_key(base.get("title") or "")
        seen = dlc_key(review_title)
        if own and (seen == own or (seen.startswith(own + " ") and is_dlc_marked(seen[len(own):]))):
            # The page may already be the expansion itself; then the review stays here.
            if link_existing_dlc_page(con, base, games, catalog_path=CATALOG_PATH):
                con.execute("UPDATE reviews SET content_ok=1, verifiable=1 WHERE id=?", (row[0],))
                con.commit()
                moved += 1
                continue
            if seen == own:
                continue
        dlc_game, created = resolve_dlc_game(
            con,
            review_title,
            url,
            games,
            {"headline": page_title, "extra": [], "keywords": []},
            catalog_path=CATALOG_PATH,
            outlet=slug,
            base_game=base,
        )
        if dlc_game is None or dlc_game.get("slug") == base["slug"]:
            print(f"  dlc-unresolved {slug} {url} ({review_title})")
            continue
        if created:
            new_games.add(dlc_game["slug"])
            by_slug[dlc_game["slug"]] = dlc_game
        target = con.execute("SELECT id FROM games WHERE slug=?", (dlc_game["slug"],)).fetchone()
        if target is None:
            continue
        con.execute(
            "UPDATE reviews SET game_id=?, content_ok=1, verifiable=1 WHERE id=?",
            (target[0], row[0]),
        )
        con.commit()
        moved += 1
        print(f"  dlc-moved: {slug} {url} {base['slug']} -> {dlc_game['slug']}")
    return moved


def pickup_reviews(
    con: sqlite3.Connection,
    outlets: list[dict],
    *,
    days: int,
    today: date,
    versions: dict[str, str],
) -> tuple[int, int, int, int]:
    games = load_match_games(con)
    index = load_catalog_index()
    new_games: set[str] = set()
    total_found = 0
    total_added = 0
    total_rejected = 0
    for outlet in outlets:
        found, added, reasons = pickup_outlet(
            con,
            outlet,
            days=days,
            today=today,
            games=games,
            versions=versions,
            index=index,
            new_games=new_games,
        )
        slug = outlet.get("slug") or "outlet"
        moved = migrate_stored_dlc_reviews(con, outlet, games, new_games)
        if moved:
            print(f"  dlc-migrated {slug}: {moved}")
        # Rejected among found candidates (after review-keyword + date window filters).
        rejected = max(0, found - added)
        total_found += found
        total_added += added
        total_rejected += rejected
        parts = " ".join(f"{key}={value}" for key, value in sorted(reasons.items())) or "none"
        print(f"outlet {slug}: found={found} added={added} rejected={rejected} ({parts})")
    return total_found, total_added, total_rejected, len(new_games)


def self_check() -> None:
    assert parse_feed_datetime("2026-12-01T12:00:00Z") == datetime(2026, 12, 1, 12, 0, tzinfo=timezone.utc)
    assert parse_feed_datetime("Wed, 03 Dec 2025 10:00:00 +0000") is not None
    assert is_hub_url("https://www.ign.com/xbox")
    assert not is_hub_url("https://www.ign.com/articles/foo-review")
    assert canon_platforms(["PlayStation 5", "PC", "Nintendo Switch"]) == ["ps5", "pc", "switch"]
    assert canon_platforms(["PC (Microsoft Windows)", "Xbox Series X|S", "Nintendo 64"]) == [
        "pc",
        "xbox-series",
        "n64",
    ]
    start, end = release_window_bounds(date(2026, 12, 3))
    assert start.weekday() == 0
    assert (end - start).days >= 35
    games = [
        {
            "id": 1,
            "slug": "dawn-of-war-iv",
            "title": "Warhammer 40,000: Dawn of War IV",
            "aliases": [],
        }
    ]
    hit = find_canonical_game(
        games, title="Warhammer 40,000: Dawn of War IV Review"
    )
    assert hit and hit["slug"] == "dawn-of-war-iv"
    hit = find_canonical_game(games, title="Dawn of War IV")
    assert hit and hit["slug"] == "dawn-of-war-iv"
    # Distinct games must not collapse on a weak token.
    assert (
        find_canonical_game(
            [{"id": 2, "slug": "mafia", "title": "Mafia", "aliases": []}],
            title="Omertà: Mafia Novel",
        )
        is None
    )
    print("pickup self-check ok")


def run(
    db_path: Path,
    *,
    days: int,
    outlet_filter: set[str] | None,
    skip_releases: bool,
    skip_reviews: bool,
) -> None:
    today = today_utc()
    con = sqlite3.connect(db_path)
    try:
        dedupe_database(con)
        relax_review_uniqueness(con)
        ensure_column(con, "games", "released_on", "TEXT")
        ensure_column(con, "games", "cover_path", "TEXT")
        ensure_column(con, "games", "parent_slug", "TEXT")
        versions: dict[str, str] = {}
        calendar_count = 0
        if not skip_releases:
            calendar_count, versions = sync_release_window(con, today)
            backfill_released_on_from_igdb(con, catalog_path=CATALOG_PATH)
            backfill_igdb_hypes(con, catalog_path=CATALOG_PATH)
            sync_platform_releases(con, catalog_path=CATALOG_PATH)
        # Collapse any slug twins already in the DB (seed short slug vs title slugify).
        merge_duplicate_games(con, versions=versions or None)
        total_found = total_added = total_rejected = 0
        new_games = 0
        if not skip_reviews:
            outlets = outlet_entries(outlet_filter)
            if not versions:
                start, end = release_window_bounds(today)
                _games, versions, _ = fetch_igdb_window(start, end)
            total_found, total_added, total_rejected, new_games = pickup_reviews(
                con, outlets, days=days, today=today, versions=versions
            )
        merge_duplicate_games(con, versions=versions or None)
        dedupe_database(con)
    finally:
        con.close()
    if skip_reviews:
        print(f"totals: calendar_games={calendar_count}")
    else:
        print(
            f"totals: found={total_found} added={total_added} rejected={total_rejected} "
            f"new_games={new_games} calendar_games={calendar_count}"
        )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", type=Path, default=DB_PATH)
    parser.add_argument("--days", type=int, default=14)
    parser.add_argument("--outlet", action="append", default=[], help="Limit to outlet slug (repeatable)")
    parser.add_argument("--skip-releases", action="store_true")
    parser.add_argument("--skip-reviews", action="store_true")
    parser.add_argument("--self-check", action="store_true")
    parser.add_argument("--reverify", action="store_true", help="Re-verify stored reviews of --outlet")
    args = parser.parse_args()
    if args.self_check:
        self_check()
        return
    outlet_filter = set(args.outlet) if args.outlet else None
    if args.reverify:
        if not outlet_filter:
            parser.error("--reverify requires --outlet")
        con = sqlite3.connect(args.db)
        try:
            for outlet in outlet_entries(outlet_filter):
                reverify_outlet_reviews(con, outlet)
        finally:
            con.close()
        return
    run(
        args.db,
        days=args.days,
        outlet_filter=outlet_filter,
        skip_releases=args.skip_releases,
        skip_reviews=args.skip_reviews,
    )


if __name__ == "__main__":
    main()