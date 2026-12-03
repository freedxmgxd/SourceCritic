#!/usr/bin/env python3
"""Pull the IGDB release window and attach outlet reviews.

Every run:
  * games released in the last 45 days, plus releases in the next 30 days
  * critic reviews from outlet RSS feeds and schema.org JSON-LD
  * a game page only when at least one critic review matched

Edition suffixes (Deluxe, Remastered, …) are stripped only when IGDB marks
that name as a version of the same game. A port or remaster IGDB lists on
its own keeps its own page and the year of its own first release.

OpenCritic and Metacritic are not requested.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sqlite3
import sys
import time
import unicodedata
import urllib.parse
import urllib.request
from datetime import date, datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from adapters import is_hub_url, repair_mojibake  # noqa: E402
from dedupe_reviews import dedupe_database, dedupe_key, prefer_review, relax_review_uniqueness, upsert_review  # noqa: E402
from collect import (  # noqa: E402
    KNOWN_FEEDS,
    decode_response,
    excerpt_of,
    fetch,
    jsonld_reviews,
    norm_title,
    rating_to_100,
)

DATA = ROOT / "data"
OUTLETS_PATH = DATA / "outlets.json"
CATALOG_PATH = DATA / "catalog_games.json"
SEED_PATH = DATA / "seed_reviews.json"
DB_PATH = ROOT / "sourcecritic.db"

# Reviews that have already left the short RSS window. Each URL is an outlet
# article; the score is read from its JSON-LD on every build.
SUPPLEMENTAL_URLS = [
    "https://www.pcgamer.com/games/sports/football-manager-27-review/",
    "https://www.destructoid.com/reviews/football-manager-27-review-high-potential-ability-stuck-with-silver-stars/",
    "https://www.cubed3.com/games/reviews/pc/football-manager-2027",
    "https://www.thegamer.com/football-manager-27-review/",
    "https://www.pcgamer.com/games/roguelike/warhammer-survivors-review/",
    "https://www.shacknews.com/article/151331/warhammer-survivors-review-score",
    "https://www.dualshockers.com/warhammer-survivors-review-a-brutal-new-bullet-heaven-game/",
    "https://www.thesixthaxis.com/2026/11/11/warhammer-survivors-review/",
    "https://www.thegamer.com/warhammer-survivors-review/",
    "https://www.pcgamer.com/games/world-of-warcraft/world-of-warcraft-forever-review/",
    "https://www.gamesradar.com/games/world-of-warcraft/world-of-warcraft-forever-review/",
    "https://www.noobfeed.com/reviews/world-of-warcraft-forever-review",
]

# Used only when IGDB cannot be queried. Dates are the edition's first release.
FALLBACK_GAMES = [
    {
        "title": "Football Manager 27",
        "released_on": "2026-11-10",
        "platforms": ["pc", "ps5", "xbox-series"],
        "aliases": ["football manager 2027"],
    },
    {
        "title": "Warhammer Survivors",
        "released_on": "2026-11-10",
        "platforms": ["pc", "ps5", "xbox-series", "switch"],
        "aliases": [],
    },
    {
        "title": "World of Warcraft: Forever",
        "released_on": "2026-11-04",
        "platforms": ["pc"],
        "aliases": ["wow forever"],
    },
]

WATCH = [game["title"] for game in FALLBACK_GAMES]

EDITION_SUFFIX = re.compile(
    r"\b(?:deluxe|remastered|remaster|definitive edition|goty|game of the year|"
    r"complete edition|gold edition|ultimate edition|enhanced edition|anniversary edition)\b.*$",
    re.I,
)

# UTF-8 bytes that were decoded as Windows-1252. The build rejects these.
MOJIBAKE_SEQUENCES = ("Ã©", "Ã¡", "Ã­", "Ã³", "Ãº", "Ã±", "Ã£", "Ã§", "â€™", "â€œ", "â€“", "â€”")


def today_utc() -> date:
    return datetime.now(timezone.utc).date()


def slugify(title: str) -> str:
    text = unicodedata.normalize("NFKD", title)
    text = "".join(ch for ch in text if not unicodedata.combining(ch))
    text = text.replace("'", "").replace("’", "").replace("ʼ", "")
    text = re.sub(r"[^a-zA-Z0-9]+", "-", text.lower()).strip("-")
    return text or "game"


def collapse_words(value: str) -> str:
    words = norm_title(value).split()
    kept: list[str] = []
    for word in words:
        if not kept or kept[-1] != word:
            kept.append(word)
    return " ".join(kept)


def mentions(text: str, title: str, aliases: list[str] | None = None) -> bool:
    """True when text is the title, or the title with a publisher in front of it."""
    hay = collapse_words(text)
    names = [title, *(aliases or [])]
    for name in names:
        needle = collapse_words(name)
        if not hay or not needle:
            continue
        if hay == needle or hay.endswith(" " + needle):
            return True
    return False


def slug_hit(url: str, game: dict) -> bool:
    """The article path contains this game's slug, not a longer edition slug."""
    path = urllib.parse.urlparse(url).path.lower()
    slugs = [slugify(game["title"])]
    if game.get("slug"):
        slugs.append(game["slug"])
    slugs.extend(slugify(alias) for alias in game.get("aliases") or [])
    for slug in slugs:
        if slug and re.search(rf"(^|/){re.escape(slug)}(/|$|-review)", path):
            return True
    return False


def edition_key(title: str) -> str:
    stripped = EDITION_SUFFIX.sub("", title)
    return collapse_words(stripped)


def same_game(review_title: str, game: dict, versions: dict[str, str]) -> bool:
    """Match a review title. Strip Deluxe/Remastered only when IGDB says so."""
    if mentions(review_title, game["title"], game.get("aliases")):
        return True
    review_norm = collapse_words(review_title)
    parent = versions.get(review_norm)
    if parent and parent == collapse_words(game["title"]):
        stripped = edition_key(review_title)
        if stripped and stripped != review_norm and mentions(stripped, game["title"], game.get("aliases")):
            return True
    return False


# IGDB allows 4 requests/sec. Leave a little headroom between POSTs.
_IGDB_MIN_INTERVAL = 0.26
_igdb_last_call = 0.0

# game_type.type strings (and legacy numeric ids) we keep for the calendar.
_ALLOWED_GAME_TYPE_NAMES = frozenset(
    {"main_game", "remake", "remaster", "expanded_game", "port"}
)
_ALLOWED_GAME_TYPE_IDS = frozenset({0, 8, 9, 10, 11})


def igdb_token() -> str | None:
    client_id = os.environ.get("TWITCH_CLIENT_ID")
    secret = os.environ.get("TWITCH_CLIENT_SECRET")
    if not client_id or not secret:
        return None
    body = urllib.parse.urlencode(
        {"client_id": client_id, "client_secret": secret, "grant_type": "client_credentials"}
    ).encode()
    request = urllib.request.Request("https://id.twitch.tv/oauth2/token", data=body)
    with urllib.request.urlopen(request, timeout=30) as response:
        payload = json.loads(response.read().decode("utf-8"))
    return payload.get("access_token")


def _igdb_throttle() -> None:
    global _igdb_last_call
    wait = _IGDB_MIN_INTERVAL - (time.monotonic() - _igdb_last_call)
    if wait > 0:
        time.sleep(wait)
    _igdb_last_call = time.monotonic()


def igdb_post(path: str, body: str, *, token: str, client_id: str, timeout: int = 40) -> list:
    """POST Apicalypse to IGDB. Respects 4 req/s. Raises on HTTP errors."""
    _igdb_throttle()
    url = path if path.startswith("http") else f"https://api.igdb.com/v4/{path.lstrip('/')}"
    request = urllib.request.Request(
        url,
        data=body.encode("utf-8"),
        headers={
            "Client-ID": client_id,
            "Authorization": f"Bearer {token}",
            "Accept": "application/json",
        },
        method="POST",
    )
    with urllib.request.urlopen(request, timeout=timeout) as response:
        payload = json.loads(response.read().decode("utf-8"))
    if not isinstance(payload, list):
        return []
    return payload


def _unix_day(day: date) -> int:
    return int(datetime(day.year, day.month, day.day, tzinfo=timezone.utc).timestamp())


def _iso_from_unix(value: object) -> str | None:
    if isinstance(value, (int, float)):
        return datetime.fromtimestamp(int(value), timezone.utc).date().isoformat()
    return None


def _cover_url_from_image_id(image_id: object) -> str | None:
    if not isinstance(image_id, str) or not image_id.strip():
        return None
    return f"https://images.igdb.com/igdb/image/upload/t_cover_big/{image_id.strip()}.jpg"


def load_allowed_game_type_ids(token: str, client_id: str) -> set[int]:
    """Map /game_types ids whose type is a main game / remake / remaster / etc."""
    allowed = set(_ALLOWED_GAME_TYPE_IDS)
    try:
        rows = igdb_post(
            "game_types",
            "fields id,type; limit 50;",
            token=token,
            client_id=client_id,
        )
    except Exception as error:  # noqa: BLE001
        print(f"IGDB: game_types lookup failed ({error}); using legacy type ids")
        return allowed
    for row in rows:
        if not isinstance(row, dict):
            continue
        type_name = str(row.get("type") or "").strip().lower()
        if type_name in _ALLOWED_GAME_TYPE_NAMES and isinstance(row.get("id"), int):
            allowed.add(int(row["id"]))
    return allowed


def _game_type_allowed(game: dict, allowed_ids: set[int]) -> bool:
    raw = game.get("game_type")
    if isinstance(raw, dict):
        type_name = str(raw.get("type") or "").strip().lower()
        if type_name:
            return type_name in _ALLOWED_GAME_TYPE_NAMES
        raw = raw.get("id")
    if isinstance(raw, int):
        return raw in allowed_ids
    if raw is None:
        # Some rows omit type; keep them if they have a real platform (checked separately).
        return True
    return False


def fetch_igdb_window(start: date, end: date) -> tuple[list[dict], dict[str, str], str | None]:
    """Return (games, version->parent title, error) from /release_dates.

    Dates are Unix seconds. Filters to main/remake/remaster/expanded/port titles
    that have a real platform. Pages at 500 with 4 req/s.
    """
    token = igdb_token()
    client_id = os.environ.get("TWITCH_CLIENT_ID")
    if not token or not client_id:
        return [], {}, "IGDB credentials are not set"
    start_unix = _unix_day(start)
    end_unix = _unix_day(end)
    try:
        allowed_types = load_allowed_game_type_ids(token, client_id)
    except Exception as error:  # noqa: BLE001
        return [], {}, f"IGDB request failed ({error})"

    # Aggregate by igdb game id: earliest date in window, union of platforms.
    by_id: dict[int, dict] = {}
    versions: dict[str, str] = {}
    offset = 0
    page_size = 500
    total_raw = 0
    try:
        while True:
            query = (
                "fields date, human, platform.name, game.id, game.name, game.slug,"
                " game.cover.image_id, game.game_type, game.summary, game.hypes,"
                " game.version_parent.id, game.version_parent.name;"
                f" where date >= {start_unix} & date < {end_unix};"
                f" sort date asc; limit {page_size}; offset {offset};"
            )
            try:
                rows = igdb_post("release_dates", query, token=token, client_id=client_id)
            except Exception as error:  # noqa: BLE001
                print(f"IGDB release_dates request failed; body={query!r}")
                return [], {}, f"IGDB request failed ({error})"
            raw_count = len(rows)
            total_raw += raw_count
            if raw_count == 0:
                print(f"IGDB: raw count 0 for offset {offset}; body={query!r}")
                break
            print(f"IGDB: release_dates page offset={offset} raw={raw_count}")
            for row in rows:
                if not isinstance(row, dict):
                    continue
                game = row.get("game") if isinstance(row.get("game"), dict) else None
                if not game or not game.get("name") or not isinstance(game.get("id"), int):
                    continue
                platform = row.get("platform") if isinstance(row.get("platform"), dict) else None
                platform_name = platform.get("name") if platform else None
                if not platform_name:
                    continue
                if not _game_type_allowed(game, allowed_types):
                    continue
                gid = int(game["id"])
                released_on = _iso_from_unix(row.get("date"))
                if not released_on:
                    continue
                parent = (
                    game.get("version_parent")
                    if isinstance(game.get("version_parent"), dict)
                    else None
                )
                title = str(game["name"])
                canonical_id = gid
                if parent and parent.get("name"):
                    versions[collapse_words(title)] = collapse_words(str(parent["name"]))
                    title = str(parent["name"])
                    if isinstance(parent.get("id"), int):
                        canonical_id = int(parent["id"])
                entry = by_id.get(canonical_id)
                if entry is None:
                    hypes = game.get("hypes")
                    by_id[canonical_id] = {
                        "title": title,
                        "released_on": released_on,
                        "platforms": [str(platform_name)],
                        "summary": game.get("summary"),
                        "aliases": [],
                        "igdb_id": canonical_id,
                        "slug": game.get("slug"),
                        "cover_url": _cover_url_from_image_id(
                            (game.get("cover") or {}).get("image_id")
                            if isinstance(game.get("cover"), dict)
                            else None
                        ),
                        "game_type": game.get("game_type"),
                        "hypes": int(hypes) if isinstance(hypes, (int, float)) else 0,
                    }
                else:
                    if released_on < (entry.get("released_on") or released_on):
                        entry["released_on"] = released_on
                    plats = entry.setdefault("platforms", [])
                    if str(platform_name) not in plats:
                        plats.append(str(platform_name))
                    if not entry.get("summary") and game.get("summary"):
                        entry["summary"] = game.get("summary")
                    if not entry.get("cover_url"):
                        entry["cover_url"] = _cover_url_from_image_id(
                            (game.get("cover") or {}).get("image_id")
                            if isinstance(game.get("cover"), dict)
                            else None
                        )
                    hypes = game.get("hypes")
                    if isinstance(hypes, (int, float)):
                        entry["hypes"] = max(int(entry.get("hypes") or 0), int(hypes))
            if raw_count < page_size:
                break
            offset += page_size
    except Exception as error:  # noqa: BLE001
        return [], {}, f"IGDB request failed ({error})"

    if total_raw == 0:
        print(
            f"IGDB: 0 release_dates in window unix=[{start_unix},{end_unix}) "
            f"({start.isoformat()} .. {end.isoformat()})"
        )

    # One page per title. A version folded above shares the parent's row.
    deduped: dict[str, dict] = {}
    for game in by_id.values():
        key = collapse_words(game["title"])
        existing = deduped.get(key)
        if existing is None:
            deduped[key] = game
            continue
        # Prefer the row with an earlier date; merge platforms.
        if (game.get("released_on") or "") < (existing.get("released_on") or ""):
            game["platforms"] = sorted(
                set(existing.get("platforms") or []) | set(game.get("platforms") or [])
            )
            deduped[key] = game
        else:
            existing["platforms"] = sorted(
                set(existing.get("platforms") or []) | set(game.get("platforms") or [])
            )
            if existing.get("igdb_id") is None and game.get("igdb_id") is not None:
                existing["igdb_id"] = game["igdb_id"]
    return list(deduped.values()), versions, None


def backfill_released_on_from_igdb(
    con: sqlite3.Connection,
    *,
    catalog_path: Path | None = None,
    batch_size: int = 40,
) -> int:
    """Fill missing released_on / platforms / igdb_id via /games first_release_date batches.

    Matches catalog/DB rows by igdb_id first, then IGDB slug, then exact name.
    Returns the number of games updated in SQLite.
    """
    token = igdb_token()
    client_id = os.environ.get("TWITCH_CLIENT_ID")
    if not token or not client_id:
        print("IGDB: backfill skipped (credentials are not set)")
        return 0

    path = catalog_path or CATALOG_PATH
    catalog = None
    catalog_games: dict = {}
    if path.exists():
        catalog = json.loads(path.read_text(encoding="utf-8"))
        catalog_games = catalog.setdefault("games", {})

    rows = con.execute(
        "SELECT id, slug, title, released_on, platforms, release_year FROM games"
    ).fetchall()
    missing = [
        {
            "id": row[0],
            "slug": row[1],
            "title": row[2],
            "released_on": row[3],
            "platforms": row[4],
            "release_year": row[5],
            "igdb_id": (catalog_games.get(row[1]) or {}).get("igdb_id")
            if isinstance(catalog_games.get(row[1]), dict)
            else None,
        }
        for row in rows
        if not row[3]
    ]
    if not missing:
        print("IGDB backfill: nothing missing released_on")
        return 0

    # Index fetched IGDB games for assignment.
    fetched: dict[int, dict] = {}
    by_slug: dict[str, dict] = {}
    by_name: dict[str, dict] = {}

    def remember(row: dict) -> None:
        if not isinstance(row, dict) or not isinstance(row.get("id"), int):
            return
        fetched[int(row["id"])] = row
        slug = row.get("slug")
        if isinstance(slug, str) and slug:
            by_slug.setdefault(slug, row)
        name = row.get("name")
        if isinstance(name, str) and name:
            by_name.setdefault(collapse_words(name), row)

    # 1) Batch by known igdb_id.
    id_batches: list[list[int]] = []
    known_ids = sorted(
        {
            int(item["igdb_id"])
            for item in missing
            if item.get("igdb_id") is not None
        }
    )
    for i in range(0, len(known_ids), batch_size):
        id_batches.append(known_ids[i : i + batch_size])
    for batch in id_batches:
        id_list = ",".join(str(i) for i in batch)
        query = (
            "fields id,name,slug,first_release_date,platforms.name;"
            f" where id = ({id_list}); limit {len(batch)};"
        )
        print(f"IGDB games backfill by id: {query}")
        try:
            for row in igdb_post("games", query, token=token, client_id=client_id):
                remember(row)
        except Exception as error:  # noqa: BLE001
            print(f"IGDB backfill id batch failed ({error})")

    # 2) Batch by slug for the rest.
    need_slug = [
        item
        for item in missing
        if item.get("igdb_id") is None or int(item["igdb_id"]) not in fetched
    ]
    slugs = sorted({item["slug"] for item in need_slug if item.get("slug")})
    for i in range(0, len(slugs), batch_size):
        batch = slugs[i : i + batch_size]
        quoted = ",".join(f'"{slug.replace(chr(34), "")}"' for slug in batch)
        query = (
            "fields id,name,slug,first_release_date,platforms.name;"
            f" where slug = ({quoted}); limit {len(batch)};"
        )
        print(f"IGDB games backfill by slug: count={len(batch)}")
        try:
            rows_out = igdb_post("games", query, token=token, client_id=client_id)
            if len(rows_out) == 0:
                print(f"IGDB: raw count 0 for slug batch; body={query!r}")
            for row in rows_out:
                remember(row)
        except Exception as error:  # noqa: BLE001
            print(f"IGDB backfill slug batch failed ({error})")

    # 3) Exact name lookup for leftovers (still no igdb hit), small batches via where name.
    still = [
        item
        for item in missing
        if (item.get("igdb_id") is None or int(item["igdb_id"]) not in fetched)
        and item["slug"] not in by_slug
        and collapse_words(item["title"] or "") not in by_name
    ]
    for i in range(0, len(still), 10):
        batch = still[i : i + 10]
        clauses = []
        for item in batch:
            title = (item.get("title") or "").replace('"', "")
            if title:
                clauses.append(f'name = "{title}"')
        if not clauses:
            continue
        query = (
            "fields id,name,slug,first_release_date,platforms.name;"
            f" where {' | '.join(clauses)}; limit {len(clauses)};"
        )
        print(f"IGDB games backfill by name: count={len(clauses)}")
        try:
            rows_out = igdb_post("games", query, token=token, client_id=client_id)
            if len(rows_out) == 0:
                print(f"IGDB: raw count 0 for name batch; body={query!r}")
            for row in rows_out:
                remember(row)
        except Exception as error:  # noqa: BLE001
            print(f"IGDB backfill name batch failed ({error})")

    updated = 0
    catalog_changed = False
    for item in missing:
        hit = None
        if item.get("igdb_id") is not None:
            hit = fetched.get(int(item["igdb_id"]))
        if hit is None:
            hit = by_slug.get(item["slug"])
        if hit is None:
            hit = by_name.get(collapse_words(item["title"] or ""))
        if hit is None:
            continue
        released_on = _iso_from_unix(hit.get("first_release_date"))
        if not released_on:
            continue
        platforms = []
        for plat in hit.get("platforms") or []:
            if isinstance(plat, dict) and plat.get("name"):
                platforms.append(str(plat["name"]))
        year = int(released_on[:4])
        platforms_json = json.dumps(platforms) if platforms else item["platforms"]
        con.execute(
            """UPDATE games
               SET released_on=COALESCE(?, released_on),
                   release_year=COALESCE(?, release_year),
                   platforms=CASE
                     WHEN platforms IS NULL OR platforms IN ('', '[]') THEN ?
                     ELSE platforms
                   END
               WHERE id=?""",
            (released_on, year, platforms_json, item["id"]),
        )
        updated += 1
        entry = catalog_games.get(item["slug"])
        if isinstance(entry, dict) and not entry.get("merged_into"):
            if entry.get("igdb_id") is None:
                entry["igdb_id"] = hit.get("id")
                catalog_changed = True
            if not entry.get("released_on"):
                entry["released_on"] = released_on
                catalog_changed = True
            if not entry.get("platforms") and platforms:
                entry["platforms"] = platforms
                catalog_changed = True
            if entry.get("release_year") is None:
                entry["release_year"] = year
                catalog_changed = True
    con.commit()
    if catalog_changed and catalog is not None:
        catalog["updated_at"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        path.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"IGDB backfill: updated {updated}/{len(missing)} games missing released_on")
    return updated


def backfill_igdb_hypes(
    con: sqlite3.Connection,
    *,
    catalog_path: Path | None = None,
    batch_size: int = 40,
) -> int:
    """Fill games.hypes from IGDB for catalog rows that have an igdb_id.

    Used by the home week carousel (top 3 by expectation). Returns rows updated.
    """
    token = igdb_token()
    client_id = os.environ.get("TWITCH_CLIENT_ID")
    if not token or not client_id:
        print("IGDB: hypes backfill skipped (credentials are not set)")
        return 0

    ensure_column(con, "games", "hypes", "INTEGER NOT NULL DEFAULT 0")
    path = catalog_path or CATALOG_PATH
    catalog = None
    catalog_games: dict = {}
    if path.exists():
        catalog = json.loads(path.read_text(encoding="utf-8"))
        catalog_games = catalog.setdefault("games", {})

    # Prefer catalog igdb_id; fall back to any already stored on the row via catalog sync.
    targets: list[tuple[int, str, int]] = []  # (igdb_id, slug, game_row_id)
    for row in con.execute("SELECT id, slug, COALESCE(hypes, 0) FROM games"):
        game_id, slug, current = row[0], row[1], int(row[2] or 0)
        entry = catalog_games.get(slug) if isinstance(catalog_games.get(slug), dict) else {}
        igdb_id = entry.get("igdb_id") if entry else None
        if igdb_id is None:
            continue
        try:
            igdb_int = int(igdb_id)
        except (TypeError, ValueError):
            continue
        targets.append((igdb_int, slug, game_id))

    if not targets:
        print("IGDB hypes: no catalog igdb_id matches to refresh")
        return 0

    by_id: dict[int, int] = {}
    unique_ids = sorted({item[0] for item in targets})
    for i in range(0, len(unique_ids), batch_size):
        batch = unique_ids[i : i + batch_size]
        id_list = ",".join(str(n) for n in batch)
        query = f"fields id,hypes; where id = ({id_list}); limit {len(batch)};"
        print(f"IGDB hypes backfill: count={len(batch)}")
        try:
            rows_out = igdb_post("games", query, token=token, client_id=client_id)
        except Exception as error:  # noqa: BLE001
            print(f"IGDB hypes batch failed ({error})")
            continue
        if len(rows_out) == 0:
            print(f"IGDB: raw count 0 for hypes batch; body={query!r}")
        for row in rows_out:
            if not isinstance(row, dict) or not isinstance(row.get("id"), int):
                continue
            hypes = row.get("hypes")
            by_id[int(row["id"])] = int(hypes) if isinstance(hypes, (int, float)) else 0

    updated = 0
    catalog_changed = False
    for igdb_id, slug, game_id in targets:
        if igdb_id not in by_id:
            continue
        hypes = by_id[igdb_id]
        con.execute("UPDATE games SET hypes=? WHERE id=?", (hypes, game_id))
        updated += 1
        entry = catalog_games.get(slug)
        if isinstance(entry, dict) and not entry.get("merged_into"):
            if entry.get("hypes") != hypes:
                entry["hypes"] = hypes
                catalog_changed = True
    con.commit()
    if catalog_changed and catalog is not None:
        catalog["updated_at"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        path.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"IGDB hypes: updated {updated}/{len(targets)} games")
    return updated


def author_name(node: dict) -> str | None:
    author = node.get("author")
    if isinstance(author, list):
        author = author[0] if author else None
    if isinstance(author, dict):
        name = author.get("name")
        return str(name) if name else None
    if isinstance(author, str):
        return author
    return None


def reviewed_title(node: dict, html: str, url: str) -> str:
    item = node.get("itemReviewed") if isinstance(node.get("itemReviewed"), dict) else {}
    name = item.get("name") or ""
    if name and "review" not in str(name).lower():
        return str(name)
    title_match = re.search(r"<title>(.*?)</title>", html, flags=re.I | re.S)
    headline = re.sub(r"\s+", " ", title_match.group(1)).strip() if title_match else ""
    headline = re.split(r"\s+[|–—-]\s+", headline)[0]
    headline = re.sub(r"\breview\b.*$", "", headline, flags=re.I).strip(" :-")
    return headline or str(name) or url


def review_from_page(url: str, outlet: dict) -> dict | None:
    if "review-in-progress" in url.lower():
        return None
    try:
        html = decode_response(fetch(url))
    except Exception as error:  # noqa: BLE001
        print(f"  page skip {url}: {error}")
        return None
    html = repair_mojibake(html) or html
    scale = float(outlet.get("scale_max") or 100)
    for node in jsonld_reviews(html):
        title = reviewed_title(node, html, url)
        if "in progress" in title.lower():
            continue
        score = rating_to_100(node, scale)
        if score is None or not title:
            continue
        rating = node.get("reviewRating") if isinstance(node.get("reviewRating"), dict) else {}
        try:
            raw = float(rating.get("ratingValue"))
            best = float(rating.get("bestRating") or scale)
        except (TypeError, ValueError):
            continue
        return {
            "title": repair_mojibake(title) or title,
            "score": round(score, 2),
            "raw_score": raw,
            "scale_max": best,
            "excerpt": repair_mojibake(excerpt_of(str(node.get("reviewBody") or node.get("description") or ""))) or "",
            "author": author_name(node),
            "date": node.get("datePublished"),
            "url": url.split("#", 1)[0],
            "outlet_slug": outlet.get("slug"),
            "outlet_name": outlet.get("name"),
        }
    return None


def outlet_by_host(outlets: list[dict]) -> dict[str, dict]:
    index = {}
    for outlet in outlets:
        domain = (outlet.get("domain") or "").lower()
        if domain:
            index[domain] = outlet
    for slug, known in KNOWN_FEEDS.items():
        index.setdefault(known["domain"], {"slug": slug, "name": slug, "domain": known["domain"], "scale_max": float(known["scale_max"])})
    return index


def outlet_for(url: str, index: dict[str, dict]) -> dict | None:
    host = (urllib.parse.urlparse(url).hostname or "").lower().removeprefix("www.")
    if host in index:
        return index[host]
    parts = host.split(".")
    while len(parts) > 2:
        parts = parts[1:]
        candidate = ".".join(parts)
        if candidate in index:
            return index[candidate]
    return None


def rss_review_links(games: list[dict]) -> list[str]:
    """Review links whose feed title or URL already names a game in the window."""
    import xml.etree.ElementTree as ET

    links = []
    for slug, known in KNOWN_FEEDS.items():
        feed = known.get("feed")
        if not feed:
            continue
        try:
            root = ET.fromstring(fetch(feed))
        except Exception as error:  # noqa: BLE001
            print(f"  feed skip {slug}: {error}")
            continue
        current_title = ""
        for item in root.iter():
            tag = item.tag.rsplit("}", 1)[-1]
            if tag == "title":
                current_title = (item.text or "").strip()
            elif tag == "link":
                href = (item.attrib.get("href") or item.text or "").strip()
                if not href.startswith("http"):
                    continue
                href = href.split("#", 1)[0]
                if not re.search(r"review", href, re.I) and not re.search(r"review", current_title, re.I):
                    continue
                if any(slug_hit(href, game) or mentions(current_title, game["title"], game.get("aliases")) for game in games):
                    links.append(href)
    return links


def attach_reviews(games: list[dict], versions: dict[str, str], reviews: list[dict]) -> dict[str, dict]:
    grouped: dict[str, dict] = {}
    for game in games:
        key = collapse_words(game["title"])
        grouped[key] = {**game, "reviews": []}
    for review in reviews:
        if is_hub_url(review.get("url")):
            review["url"] = None
        if not review.get("url"):
            continue
        matched = None
        for key, game in grouped.items():
            if same_game(review.get("title") or "", game, versions) or slug_hit(review.get("url") or "", game):
                matched = key
                break
        if matched is None:
            continue
        bucket = grouped[matched]["reviews"]
        # Same outlet and the same URL is one review. A different URL is a second one.
        key = dedupe_key(review.get("outlet_slug") or "", review.get("url"), review.get("score"), review.get("author"))
        match = next(
            (
                index
                for index, item in enumerate(bucket)
                if dedupe_key(item.get("outlet_slug") or "", item.get("url"), item.get("score"), item.get("author")) == key
            ),
            None,
        )
        if match is None:
            bucket.append(review)
        else:
            bucket[match] = prefer_review(bucket[match], review)
    return grouped


def recent_enough(released_on: str | None, today: date, days: int = 30) -> bool:
    if not released_on:
        return False
    try:
        released = date.fromisoformat(released_on[:10])
    except ValueError:
        return False
    age = (today - released).days
    return 0 <= age <= days


def earns_page(game: dict, today: date) -> bool:
    """Any game with at least one matched critic review earns a page."""
    del today  # kept for call-site compatibility
    return bool(game.get("reviews"))


def report(grouped: dict[str, dict], igdb_error: str | None, today: date, watched_missing: list[str]) -> list[dict]:
    """Print a line for each watched title and return games that earn a page."""
    publish = []
    for game in grouped.values():
        if earns_page(game, today):
            publish.append(game)
    for title in WATCH:
        game = next((item for item in grouped.values() if item["title"] == title), None)
        if title in watched_missing or game is None:
            if igdb_error:
                print(f"skipped: {title} - never discovered ({igdb_error})")
            else:
                print(f"skipped: {title} - never discovered (not in the IGDB release window)")
            continue
        count = len(game["reviews"])
        if earns_page(game, today):
            note = f"{count} critic reviews"
            if igdb_error:
                note += f"; IGDB window was not pulled ({igdb_error}); release date {game.get('released_on')}"
            print(f"included: {title} - {note}")
        else:
            print(f"skipped: {title} - discovered but its reviews were not matched")
    return publish


def ensure_column(con: sqlite3.Connection, table: str, column: str, decl: str) -> None:
    have = {row[1] for row in con.execute(f"PRAGMA table_info({table})")}
    if column not in have:
        con.execute(f"ALTER TABLE {table} ADD COLUMN {column} {decl}")


def repair_database(con: sqlite3.Connection) -> None:
    ensure_column(con, "games", "released_on", "TEXT")
    for table, columns in (("games", ("title", "synopsis")), ("reviews", ("excerpt",)), ("outlets", ("name",))):
        rows = con.execute(f"SELECT id, {', '.join(columns)} FROM {table}").fetchall()
        for row in rows:
            changed = False
            values = []
            for value in row[1:]:
                fixed = repair_mojibake(value) if isinstance(value, str) else value
                if fixed != value:
                    changed = True
                values.append(fixed)
            if changed:
                assignments = ", ".join(f"{column}=?" for column in columns)
                con.execute(f"UPDATE {table} SET {assignments} WHERE id=?", (*values, row[0]))
    cleared = 0
    for rid, url in con.execute("SELECT id, review_url FROM reviews WHERE review_url IS NOT NULL"):
        if is_hub_url(url):
            con.execute("UPDATE reviews SET review_url=NULL WHERE id=?", (rid,))
            cleared += 1
    # Re-release under the same name: the edition's first release, not the year-list year.
    con.execute(
        """UPDATE games
           SET release_year=?, released_on=?, platform_years=?
           WHERE slug=?""",
        (
            2021,
            "2021-06-10",
            json.dumps({"ps5": 2021, "pc": 2021, "switch-2": 2026}),
            "final-fantasy-vii-remake-intergrade",
        ),
    )
    con.commit()
    if cleared:
        print(f"cleared {cleared} homepage or hub review URLs")


def repair_seed_text(path: Path) -> None:
    if not path.exists():
        return
    text = path.read_text(encoding="utf-8")
    original = text

    def repl_url(match: re.Match[str]) -> str:
        url = match.group(1)
        if is_hub_url(url):
            return '"url": null'
        return match.group(0)

    text = re.sub(r'"url": "(https?://[^"]+)"', repl_url, text)
    fixed = repair_mojibake(text)
    if fixed:
        text = fixed
    start = text.find('  "final-fantasy-vii-remake-intergrade":')
    if start != -1:
        nxt = text.find('\n  "', start + 10)
        window_end = nxt if nxt != -1 else len(text)
        year_at = text.find('"release_year": 2026', start, window_end)
        if year_at != -1:
            text = text[:year_at] + '"release_year": 2021' + text[year_at + len('"release_year": 2026') :]
    if text != original:
        path.write_text(text, encoding="utf-8")
        print(f"repaired {path.name}")


def store_games(con: sqlite3.Connection, games: list[dict]) -> None:
    from game_identity import find_canonical_game, list_db_games, load_catalog_igdb_index

    relax_review_uniqueness(con)
    catalog_igdb = load_catalog_igdb_index()
    for game in games:
        existing = list_db_games(con)
        for row in existing:
            for igdb_id, slug in catalog_igdb.items():
                if slug == row["slug"]:
                    row["igdb_id"] = igdb_id
        hit = find_canonical_game(
            existing,
            title=game.get("title"),
            igdb_id=game.get("igdb_id"),
            catalog_igdb=catalog_igdb,
        )
        slug = hit["slug"] if hit is not None else slugify(game["title"])
        year = None
        if game.get("released_on"):
            year = int(game["released_on"][:4])
        platforms = json.dumps(game.get("platforms") or [])
        synopsis = game.get("summary")
        con.execute(
            """INSERT INTO games (slug, title, release_year, platforms, synopsis, review_count, released_on)
               VALUES (?, ?, ?, ?, ?, COALESCE((SELECT review_count FROM games WHERE slug=?), 0), ?)
               ON CONFLICT(slug) DO UPDATE SET
                 title=COALESCE(excluded.title, games.title),
                 release_year=COALESCE(excluded.release_year, games.release_year),
                 platforms=CASE
                   WHEN excluded.platforms IS NOT NULL AND excluded.platforms NOT IN ('', '[]')
                     THEN excluded.platforms
                   ELSE games.platforms
                 END,
                 synopsis=COALESCE(games.synopsis, excluded.synopsis),
                 released_on=COALESCE(excluded.released_on, games.released_on)""",
            (slug, game["title"], year, platforms, synopsis, slug, game.get("released_on")),
        )
        for review in game["reviews"]:
            upsert_review(con, slug, review)
    con.commit()


def remember_catalog(games: list[dict]) -> None:
    from game_identity import find_canonical_game, load_catalog_igdb_index

    if not CATALOG_PATH.exists():
        return
    catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    rows = catalog.setdefault("games", {})
    catalog_igdb = load_catalog_igdb_index()
    active = [
        {
            "slug": entry.get("slug") or slug,
            "title": entry.get("title") or "",
            "aliases": entry.get("aliases") or [],
            "igdb_id": entry.get("igdb_id"),
        }
        for slug, entry in rows.items()
        if isinstance(entry, dict)
        and entry.get("status") != "merged_into"
        and not entry.get("merged_into")
    ]
    changed = False
    for game in games:
        hit = find_canonical_game(
            active,
            title=game.get("title"),
            igdb_id=game.get("igdb_id"),
            catalog_igdb=catalog_igdb,
        )
        slug = hit["slug"] if hit is not None else slugify(game["title"])
        if slug in rows and rows[slug].get("status") != "merged_into":
            entry = rows[slug]
            if game.get("igdb_id") is not None and entry.get("igdb_id") is None:
                entry["igdb_id"] = game["igdb_id"]
                changed = True
            if game.get("released_on") and not entry.get("released_on"):
                entry["released_on"] = game["released_on"]
                changed = True
            if game.get("released_on") and entry.get("release_year") is None:
                entry["release_year"] = int(str(game["released_on"])[:4])
                changed = True
            if game.get("platforms") and not entry.get("platforms"):
                entry["platforms"] = list(game["platforms"])
                changed = True
            continue
        rows[slug] = {
            "slug": slug,
            "title": game["title"],
            "aliases": game.get("aliases") or [],
            "external": {},
            "discovered_via": ["igdb-window"],
            "status": "active",
            "release_year": int(game["released_on"][:4]) if game.get("released_on") else None,
        }
        if game.get("igdb_id") is not None:
            rows[slug]["igdb_id"] = game["igdb_id"]
        if game.get("released_on"):
            rows[slug]["released_on"] = game["released_on"]
        if game.get("platforms"):
            rows[slug]["platforms"] = list(game["platforms"])
        active.append(rows[slug])
        changed = True
    if changed:
        catalog["updated_at"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        CATALOG_PATH.write_text(
            json.dumps(catalog, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )


def collect_reviews(outlets: list[dict], games: list[dict]) -> list[dict]:
    index = outlet_by_host(outlets)
    urls = []
    seen = set()
    for url in rss_review_links(games) + SUPPLEMENTAL_URLS:
        if url in seen or is_hub_url(url):
            continue
        seen.add(url)
        urls.append(url)
    reviews = []
    for url in urls:
        outlet = outlet_for(url, index)
        if outlet is None:
            host = (urllib.parse.urlparse(url).hostname or "").lower().removeprefix("www.")
            outlet = {"slug": slugify(host), "name": host, "scale_max": 100, "domain": host}
        found = review_from_page(url, outlet)
        if found:
            reviews.append(found)
    return reviews


def run(db_path: Path) -> None:
    today = today_utc()
    start = today - timedelta(days=45)
    end = today + timedelta(days=30)
    print(f"discovery window {start.isoformat()} .. {end.isoformat()}")
    games, versions, igdb_error = fetch_igdb_window(start, end)
    watched_missing: list[str] = []
    if igdb_error:
        print(f"IGDB: {igdb_error}; using the known recent-release list")
        games = [dict(game) for game in FALLBACK_GAMES]
    else:
        print(f"IGDB: {len(games)} games in the window")
        have = {collapse_words(game["title"]) for game in games}
        for fallback in FALLBACK_GAMES:
            if collapse_words(fallback["title"]) not in have:
                watched_missing.append(fallback["title"])
    outlets = []
    if OUTLETS_PATH.exists():
        outlets = json.loads(OUTLETS_PATH.read_text(encoding="utf-8")).get("outlets") or []
    reviews = collect_reviews(outlets, games)
    print(f"read {len(reviews)} scored critic reviews from outlet pages")
    grouped = attach_reviews(games, versions, reviews)
    publish = report(grouped, igdb_error, today, watched_missing)
    # Never store a game that has no critic reviews.
    publish = [game for game in publish if game["reviews"]]
    con = sqlite3.connect(db_path)
    try:
        dedupe_database(con)
        repair_database(con)
        store_games(con, publish)
        dedupe_database(con)
    finally:
        con.close()
    repair_seed_text(SEED_PATH)
    remember_catalog(publish)
    leftover = []
    if db_path.exists():
        con = sqlite3.connect(db_path)
        try:
            for (excerpt,) in con.execute("SELECT excerpt FROM reviews WHERE excerpt IS NOT NULL"):
                if any(marker in excerpt for marker in MOJIBAKE_SEQUENCES):
                    leftover.append(excerpt[:80])
                    break
        finally:
            con.close()
    if leftover:
        raise SystemExit(f"mojibake remains in the database: {leftover[0]}")


def self_check() -> None:
    assert repair_mojibake("not clichÃ©d") == "not clichéd"
    assert repair_mojibake("clichï¿½") == "cliché"
    assert repair_mojibake("already fine") == "already fine"
    assert is_hub_url("https://easyallies.com")
    assert is_hub_url("https://easyallies.com/")
    assert is_hub_url("https://www.ign.com/xbox")
    assert is_hub_url("https://www.ign.com/playstation")
    assert not is_hub_url("https://www.ign.com/articles/bioshock-review")
    assert not is_hub_url("https://ztgd.com/the-legend-of-zelda-breath-of-the-wild/review")
    assert is_hub_url("https://www.cubed3.com/games/reviews")
    assert not is_hub_url("https://gamefocus.ca?nav=reviewCard&fid=9463")
    game = {"title": "Hades II", "aliases": []}
    versions = {collapse_words("Hades II Deluxe"): collapse_words("Hades II")}
    assert same_game("Hades II Deluxe", game, versions)
    assert not same_game("Hades II Remastered", game, {})
    assert mentions("Sega Football Manager 27", "Football Manager 27", ["football manager 2027"])
    fm = {"title": "Football Manager 27", "aliases": ["football manager 2027"]}
    assert slug_hit("https://www.cubed3.com/games/reviews/pc/football-manager-2027", fm)
    assert slug_hit("https://www.pcgamer.com/games/sports/football-manager-27-review/", fm)
    assert not slug_hit("https://example.com/hades-ii-deluxe-review", {"title": "Hades II", "aliases": []})
    assert recent_enough("2026-11-10", date(2026, 11, 26))
    assert not recent_enough("2026-10-01", date(2026, 11, 26))
    print("discover self-check ok")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", type=Path, default=DB_PATH)
    parser.add_argument("--self-check", action="store_true")
    parser.add_argument(
        "--backfill-hypes",
        action="store_true",
        help="Refresh games.hypes from IGDB for the home week carousel",
    )
    args = parser.parse_args()
    if args.self_check:
        self_check()
        return
    if args.backfill_hypes:
        con = sqlite3.connect(args.db)
        try:
            backfill_igdb_hypes(con, catalog_path=CATALOG_PATH)
        finally:
            con.close()
        return
    run(args.db)


if __name__ == "__main__":
    main()
