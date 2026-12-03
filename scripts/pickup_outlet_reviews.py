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
import json
import os
import re
import sqlite3
import sys
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from collections import Counter
from datetime import date, datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from adapters import canon_platforms, download_cover, is_hub_url, repair_mojibake  # noqa: E402
from collect import (  # noqa: E402
    KNOWN_FEEDS,
    article_url,
    attach,
    decode_response,
    excerpt_of,
    fetch,
    fetch_metadata,
    jsonld_reviews,
    load_catalog_index,
    rating_to_100,
)
from dedupe_reviews import dedupe_database, relax_review_uniqueness, upsert_review  # noqa: E402
from discover_recent import (  # noqa: E402
    author_name,
    collapse_words,
    ensure_column,
    fetch_igdb_window,
    igdb_token,
    mentions,
    reviewed_title,
    same_game,
    slug_hit,
    slugify,
    today_utc,
)

DATA = ROOT / "data"
OUTLETS_PATH = DATA / "outlets.json"
CATALOG_PATH = DATA / "catalog_games.json"
DB_PATH = ROOT / "sourcecritic.db"

REVIEW_IN_PROGRESS = re.compile(r"review-in-progress|in progress", re.I)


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
    return {
        "title": title,
        "released_on": released_on,
        "platforms": platforms,
        "summary": row.get("summary"),
        "aliases": row.get("aliases") or [],
    }


def metadata_for_title(title: str) -> dict | None:
    """IGDB/RAWG metadata including release date when the API provides it."""
    meta = fetch_metadata(title)
    if meta is None:
        return None
    released_on: str | None = None
    token = igdb_token()
    client_id = os.environ.get("TWITCH_CLIENT_ID")
    if token and client_id and meta.get("source") == "igdb" and meta.get("igdb_id"):
        query = f"fields first_release_date; where id = {int(meta['igdb_id'])};"
        request = urllib.request.Request(
            "https://api.igdb.com/v4/games",
            data=query.encode(),
            headers={
                "Client-ID": client_id,
                "Authorization": f"Bearer {token}",
                "Accept": "application/json",
            },
        )
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                rows = json.loads(response.read().decode("utf-8"))
            if rows and isinstance(rows[0], dict) and rows[0].get("first_release_date"):
                ts = int(rows[0]["first_release_date"])
                released_on = datetime.fromtimestamp(ts, timezone.utc).date().isoformat()
        except Exception:  # noqa: BLE001
            pass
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
        "igdb_id": meta.get("igdb_id"),
    }


def ensure_catalog_game(slug: str, game: dict, via: str) -> None:
    if not CATALOG_PATH.exists():
        return
    catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    rows = catalog.setdefault("games", {})
    if slug in rows:
        return
    rows[slug] = {
        "slug": slug,
        "title": game["title"],
        "aliases": game.get("aliases") or [],
        "external": {},
        "discovered_via": [via],
        "status": "active",
        "release_year": int(game["released_on"][:4]) if game.get("released_on") else None,
    }
    if game.get("igdb_id") is not None:
        rows[slug]["igdb_id"] = game["igdb_id"]
    catalog["updated_at"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    CATALOG_PATH.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def upsert_calendar_game(con: sqlite3.Connection, game: dict, cover_path: str | None) -> None:
    slug = slugify(game["title"])
    year = int(game["released_on"][:4]) if game.get("released_on") else None
    platforms = json.dumps(game.get("platforms") or [])
    synopsis = game.get("summary")
    con.execute(
        """INSERT INTO games (slug, title, release_year, platforms, synopsis, review_count, released_on, cover_path)
           VALUES (?, ?, ?, ?, ?, COALESCE((SELECT review_count FROM games WHERE slug=?), 0), ?, ?)
           ON CONFLICT(slug) DO UPDATE SET
             title=excluded.title,
             release_year=COALESCE(excluded.release_year, games.release_year),
             platforms=COALESCE(excluded.platforms, games.platforms),
             synopsis=COALESCE(excluded.synopsis, games.synopsis),
             released_on=COALESCE(excluded.released_on, games.released_on),
             cover_path=COALESCE(excluded.cover_path, games.cover_path)""",
        (slug, game["title"], year, platforms, synopsis, slug, game.get("released_on"), cover_path),
    )


def sync_release_window(con: sqlite3.Connection, today: date) -> tuple[int, dict[str, str]]:
    start, end = release_window_bounds(today)
    print(f"release window {start.isoformat()} .. {(end - timedelta(days=1)).isoformat()}")
    games, versions, igdb_error = fetch_igdb_window(start, end)
    if igdb_error:
        print(f"IGDB: {igdb_error}; release-window sync skipped (no invented dates)")
        return 0, {}
    print(f"IGDB: {len(games)} games in the window")
    count = 0
    for raw in games:
        game = igdb_game_to_row(raw)
        slug = slugify(game["title"])
        cover_path = None
        cover_url = None
        token = igdb_token()
        client_id = os.environ.get("TWITCH_CLIENT_ID")
        if token and client_id and raw.get("igdb_id"):
            query = f"fields cover.url; where id = {int(raw['igdb_id'])};"
            try:
                request = urllib.request.Request(
                    "https://api.igdb.com/v4/games",
                    data=query.encode(),
                    headers={
                        "Client-ID": client_id,
                        "Authorization": f"Bearer {token}",
                        "Accept": "application/json",
                    },
                )
                with urllib.request.urlopen(request, timeout=30) as response:
                    rows = json.loads(response.read().decode("utf-8"))
                if rows:
                    cover = (rows[0].get("cover") or {}).get("url")
                    if isinstance(cover, str):
                        if cover.startswith("//"):
                            cover = "https:" + cover
                        cover_url = cover.replace("t_thumb", "t_cover_big")
            except Exception:  # noqa: BLE001
                pass
        if cover_url:
            cover_path = download_cover(slug, cover_url)
        upsert_calendar_game(con, game, cover_path)
        ensure_catalog_game(slug, {**game, "igdb_id": raw.get("igdb_id")}, "igdb-window")
        count += 1
    con.commit()
    return count, versions


def load_match_games(con: sqlite3.Connection) -> list[dict]:
    games: list[dict] = []
    for slug, title in con.execute("SELECT slug, title FROM games"):
        games.append({"slug": slug, "title": title, "aliases": []})
    if CATALOG_PATH.exists():
        catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
        rows = catalog.get("games") or {}
        if isinstance(rows, dict):
            for entry in rows.values():
                if not isinstance(entry, dict) or entry.get("merged_into"):
                    continue
                slug = entry.get("slug") or slugify(entry.get("title") or "")
                title = entry.get("title") or ""
                if not title:
                    continue
                if any(item.get("slug") == slug for item in games):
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
            if slug and outlet.get("feed"):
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
) -> dict | None:
    for game in games:
        if same_game(review_title, game, versions) or slug_hit(url, game):
            return game
    game, reason = attach(index, review_title, None)
    if game is not None and reason in {"title", "igdb"}:
        return {"slug": game.get("slug") or slugify(game.get("title") or ""), **game}
    return None


def review_from_article(url: str, feed_link: str, outlet: dict) -> dict | None:
    if REVIEW_IN_PROGRESS.search(url):
        return None
    try:
        body = decode_response(fetch(url))
        html = repair_mojibake(body) or body
    except Exception:  # noqa: BLE001
        return None
    scale = float(outlet.get("scale_max") or 100)
    skip_score = (outlet.get("slug") or "") == "kotaku"
    for node in jsonld_reviews(html):
        title = reviewed_title(node, html, url)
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
        return {
            "title": repair_mojibake(title) or title,
            "score": None if score is None else round(score, 2),
            "raw_score": raw,
            "scale_max": best,
            "excerpt": repair_mojibake(excerpt_of(str(node.get("reviewBody") or node.get("description") or ""))) or "",
            "author": author_name(node),
            "date": node.get("datePublished"),
            "url": canonical.split("#", 1)[0],
            "outlet_slug": outlet.get("slug"),
            "outlet_name": outlet.get("name"),
        }
    return None


def create_game_from_meta(con: sqlite3.Connection, title: str, meta: dict) -> str:
    game = {
        "title": meta.get("title") or title,
        "released_on": meta.get("released_on"),
        "platforms": meta.get("platforms") or [],
        "summary": meta.get("summary"),
        "aliases": [],
    }
    slug = slugify(game["title"])
    cover_path = download_cover(slug, meta.get("cover_url"))
    upsert_calendar_game(con, game, cover_path)
    ensure_catalog_game(slug, {**game, "igdb_id": meta.get("igdb_id")}, "outlet-pickup")
    con.commit()
    return slug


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
    reasons: Counter[str] = Counter()
    added = 0
    feed = outlet.get("feed")
    if not feed:
        return 0, added, reasons
    slug = outlet.get("slug") or "outlet"
    if slug == "kotaku":
        return 0, added, reasons
    cutoff = datetime(today.year, today.month, today.day, tzinfo=timezone.utc) - timedelta(days=days)
    try:
        root = ET.fromstring(fetch(feed))
    except Exception:  # noqa: BLE001
        reasons["feed-error"] += 1
        return 0, added, reasons
    found = 0
    seen_urls: set[str] = set()
    for item in iter_feed_items(root):
        link = (item.get("link") or "").split("#", 1)[0]
        title = item.get("title") or ""
        if not link.startswith("http"):
            reasons["no-link"] += 1
            continue
        if not re.search(r"review", link, re.I) and not re.search(r"review", title, re.I):
            reasons["not-review"] += 1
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
            parsed = review_from_article(link, link, outlet)
        except Exception:  # noqa: BLE001
            reasons["fetch-error"] += 1
            continue
        if parsed is None:
            reasons["no-jsonld"] += 1
            continue
        url = parsed.get("url")
        if not url or is_hub_url(url):
            reasons["hub"] += 1
            continue
        if parsed.get("score") is None:
            reasons["no-score"] += 1
            continue
        matched = match_game(parsed.get("title") or title, url, games, versions, index)
        if matched is None:
            meta = metadata_for_title(parsed.get("title") or title)
            if meta is None:
                reasons["unmatched-no-meta"] += 1
                continue
            game_slug = create_game_from_meta(con, parsed.get("title") or title, meta)
            new_games.add(game_slug)
            games.append(
                {
                    "slug": game_slug,
                    "title": meta.get("title") or parsed.get("title") or title,
                    "aliases": [],
                }
            )
        else:
            game_slug = matched.get("slug") or slugify(matched.get("title") or "")
            if slug_hit(url, matched) or mentions(parsed.get("title") or "", matched.get("title") or "", matched.get("aliases")):
                pass
            elif not same_game(parsed.get("title") or "", matched, versions):
                reasons["wrong-game"] += 1
                continue
        upsert_review(con, game_slug, parsed)
        con.commit()
        added += 1
    return found, added, reasons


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
    start, end = release_window_bounds(date(2026, 12, 3))
    assert start.weekday() == 0
    assert (end - start).days >= 35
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
        versions: dict[str, str] = {}
        calendar_count = 0
        if not skip_releases:
            calendar_count, versions = sync_release_window(con, today)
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
    args = parser.parse_args()
    if args.self_check:
        self_check()
        return
    outlet_filter = set(args.outlet) if args.outlet else None
    run(
        args.db,
        days=args.days,
        outlet_filter=outlet_filter,
        skip_releases=args.skip_releases,
        skip_reviews=args.skip_reviews,
    )


if __name__ == "__main__":
    main()