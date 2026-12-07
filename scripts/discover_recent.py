#!/usr/bin/env python3
"""Pull the IGDB release window and attach outlet reviews.

Every run:
  * games released in the last 45 days, plus releases in the next 30 days
  * critic reviews from outlet RSS feeds and schema.org JSON-LD
  * a game page only when at least one critic review matched

Edition suffixes (Deluxe, Remastered, …) are stripped only when IGDB marks
that name as a version of the same game. A port attaches to that parent via
version_parent or parent_game and does not open a second page. The game's
released_on stays first_release_date; a later port date is stored per platform.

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
                " game.cover.image_id, game.game_type.type, game.summary, game.hypes,"
                " game.first_release_date,"
                " game.version_parent.id, game.version_parent.name, game.version_parent.first_release_date,"
                " game.parent_game.id, game.parent_game.name, game.parent_game.first_release_date;"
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
                port_date = _iso_from_unix(row.get("date"))
                if not port_date:
                    continue
                parent = _edition_parent(game)
                title = str(game["name"])
                canonical_id = gid
                original_source = game
                if parent and parent.get("name"):
                    versions[collapse_words(title)] = collapse_words(str(parent["name"]))
                    title = str(parent["name"])
                    if isinstance(parent.get("id"), int):
                        canonical_id = int(parent["id"])
                    original_source = parent
                original = _iso_from_unix(original_source.get("first_release_date"))
                from platform_keys import platform_key

                port_key = platform_key(str(platform_name))
                port_releases = {port_key: port_date} if port_key else {}
                entry = by_id.get(canonical_id)
                if entry is None:
                    hypes = game.get("hypes")
                    by_id[canonical_id] = {
                        "title": title,
                        "released_on": original,
                        "released_on_original": bool(original),
                        "platform_releases": port_releases,
                        "platforms": [str(platform_name)],
                        "summary": game.get("summary"),
                        "aliases": [],
                        "igdb_id": canonical_id,
                        "slug": (parent or game).get("slug") or game.get("slug"),
                        "cover_url": _cover_url_from_image_id(
                            (game.get("cover") or {}).get("image_id")
                            if isinstance(game.get("cover"), dict)
                            else None
                        ),
                        "game_type": game.get("game_type"),
                        "hypes": int(hypes) if isinstance(hypes, (int, float)) else 0,
                    }
                else:
                    _note_original_release(entry, original)
                    entry["platform_releases"] = _merge_release_maps(
                        entry.get("platform_releases"), port_releases
                    )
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
        # Keep the original launch. Merge every port the window named.
        if _prefer_original_row(game, existing):
            game["platforms"] = sorted(
                set(existing.get("platforms") or []) | set(game.get("platforms") or [])
            )
            game["platform_releases"] = _merge_release_maps(
                existing.get("platform_releases"), game.get("platform_releases")
            )
            _note_original_release(game, existing.get("released_on") if existing.get("released_on_original") else None)
            deduped[key] = game
        else:
            existing["platforms"] = sorted(
                set(existing.get("platforms") or []) | set(game.get("platforms") or [])
            )
            existing["platform_releases"] = _merge_release_maps(
                existing.get("platform_releases"), game.get("platform_releases")
            )
            _note_original_release(existing, game.get("released_on") if game.get("released_on_original") else None)
            if existing.get("igdb_id") is None and game.get("igdb_id") is not None:
                existing["igdb_id"] = game["igdb_id"]
    return list(deduped.values()), versions, None


def _edition_parent(game: dict) -> dict | None:
    """Port editions hang off version_parent, or parent_game when IGDB types them as a port."""
    version_parent = game.get("version_parent") if isinstance(game.get("version_parent"), dict) else None
    if version_parent and version_parent.get("name"):
        return version_parent
    parent_game = game.get("parent_game") if isinstance(game.get("parent_game"), dict) else None
    game_type = game.get("game_type") if isinstance(game.get("game_type"), dict) else {}
    type_name = str(game_type.get("type") or "").strip().lower()
    if parent_game and parent_game.get("name") and type_name == "port":
        return parent_game
    return None


def _merge_release_maps(left: dict | None, right: dict | None) -> dict:
    merged: dict[str, str] = {}
    for source in (left or {}, right or {}):
        for key, date in source.items():
            if not key or not date:
                continue
            iso = str(date)[:10]
            prev = merged.get(str(key))
            if not prev or iso < prev:
                merged[str(key)] = iso
    return merged


def _note_original_release(entry: dict, original: str | None) -> None:
    if not original:
        return
    current = entry.get("released_on")
    if not entry.get("released_on_original") or not current or original < str(current):
        entry["released_on"] = original
        entry["released_on_original"] = True


def _prefer_original_row(game: dict, existing: dict) -> bool:
    game_original = bool(game.get("released_on_original") and game.get("released_on"))
    existing_original = bool(existing.get("released_on_original") and existing.get("released_on"))
    if game_original and not existing_original:
        return True
    if game_original and existing_original and str(game["released_on"]) < str(existing["released_on"]):
        return True
    return False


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


def _igdb_ref_id(value: object) -> int | None:
    if isinstance(value, int):
        return value
    if isinstance(value, dict) and isinstance(value.get("id"), int):
        return int(value["id"])
    return None


def sync_platform_releases(
    con: sqlite3.Connection,
    *,
    catalog_path: Path | None = None,
    batch_size: int = 40,
) -> int:
    """Store /release_dates per platform and keep released_on as first_release_date.

    Ports (version_parent, or parent_game when the type is port) do not open a
    page and do not overwrite the parent's original launch.
    """
    token = igdb_token()
    client_id = os.environ.get("TWITCH_CLIENT_ID")
    if not token or not client_id:
        print("IGDB: platform release sync skipped (credentials are not set)")
        return 0

    path = catalog_path or CATALOG_PATH
    catalog = None
    catalog_games: dict = {}
    if path.exists():
        catalog = json.loads(path.read_text(encoding="utf-8"))
        catalog_games = catalog.setdefault("games", {})

    slug_by_igdb: dict[int, str] = {}
    row_by_slug: dict[str, int] = {}
    for row in con.execute("SELECT id, slug FROM games"):
        row_by_slug[row[1]] = row[0]
        entry = catalog_games.get(row[1]) if isinstance(catalog_games.get(row[1]), dict) else None
        if not entry or entry.get("igdb_id") is None:
            continue
        try:
            slug_by_igdb[int(entry["igdb_id"])] = row[1]
        except (TypeError, ValueError):
            continue
    if not slug_by_igdb:
        print("IGDB platform releases: no igdb ids")
        return 0

    fetched: dict[int, dict] = {}

    def pull_games(ids: list[int]) -> None:
        for index in range(0, len(ids), batch_size):
            batch = ids[index : index + batch_size]
            id_list = ",".join(str(item) for item in batch)
            query = (
                "fields id,first_release_date,platforms.name,version_parent,parent_game,game_type.type;"
                f" where id = ({id_list}); limit {len(batch)};"
            )
            try:
                rows = igdb_post("games", query, token=token, client_id=client_id)
            except Exception as error:  # noqa: BLE001
                print(f"IGDB platform release games batch failed ({error})")
                continue
            for row in rows:
                if isinstance(row, dict) and isinstance(row.get("id"), int):
                    fetched[int(row["id"])] = row

    pull_games(sorted(slug_by_igdb))
    parent_ids: set[int] = set()
    for row in fetched.values():
        for field in ("version_parent", "parent_game"):
            parent_id = _igdb_ref_id(row.get(field))
            if parent_id and parent_id not in fetched:
                parent_ids.add(parent_id)
    if parent_ids:
        pull_games(sorted(parent_ids))

    def is_port(row: dict) -> int | None:
        version_parent = _igdb_ref_id(row.get("version_parent"))
        if version_parent:
            return version_parent
        game_type = row.get("game_type") if isinstance(row.get("game_type"), dict) else {}
        if str(game_type.get("type") or "").strip().lower() != "port":
            return None
        return _igdb_ref_id(row.get("parent_game"))

    def target_slug(igdb_id: int) -> str | None:
        row = fetched.get(igdb_id)
        if row is None:
            return slug_by_igdb.get(igdb_id)
        parent = is_port(row)
        if parent and parent in slug_by_igdb:
            return slug_by_igdb[parent]
        return slug_by_igdb.get(igdb_id)

    # Release dates for every id we know, routed onto the parent page when this is a port.
    releases_by_slug: dict[str, dict[str, str]] = {}
    platforms_by_slug: dict[str, list[str]] = {}
    original_by_slug: dict[str, str] = {}
    from platform_keys import platform_key

    for igdb_id, row in fetched.items():
        slug = target_slug(igdb_id)
        if not slug or slug not in row_by_slug:
            continue
        parent = is_port(row)
        names = []
        for plat in row.get("platforms") or []:
            if isinstance(plat, dict) and plat.get("name"):
                names.append(str(plat["name"]))
        if names and not (parent and parent in slug_by_igdb and slug == slug_by_igdb.get(parent) and igdb_id != parent):
            platforms_by_slug.setdefault(slug, []).extend(names)
        elif names and slug == slug_by_igdb.get(parent or -1):
            platforms_by_slug.setdefault(slug, []).extend(names)
        if parent and slug == slug_by_igdb.get(parent):
            continue
        original = _iso_from_unix(row.get("first_release_date"))
        if original and not parent:
            previous = original_by_slug.get(slug)
            if not previous or original < previous:
                original_by_slug[slug] = original

    date_ids = sorted(set(fetched) | set(slug_by_igdb))
    for index in range(0, len(date_ids), 20):
        batch = date_ids[index : index + 20]
        offset = 0
        while True:
            id_list = ",".join(str(item) for item in batch)
            query = (
                "fields date,platform.name,game;"
                f" where game = ({id_list}) & date != null;"
                f" sort date asc; limit 500; offset {offset};"
            )
            try:
                rows = igdb_post("release_dates", query, token=token, client_id=client_id)
            except Exception as error:  # noqa: BLE001
                print(f"IGDB release_dates batch failed ({error})")
                break
            if not rows:
                break
            for row in rows:
                if not isinstance(row, dict):
                    continue
                game_id = _igdb_ref_id(row.get("game"))
                platform = row.get("platform") if isinstance(row.get("platform"), dict) else None
                name = platform.get("name") if platform else None
                iso = _iso_from_unix(row.get("date"))
                if game_id is None or not name or not iso:
                    continue
                slug = target_slug(game_id)
                if not slug or slug not in row_by_slug:
                    continue
                key = platform_key(str(name))
                if not key:
                    continue
                bucket = releases_by_slug.setdefault(slug, {})
                previous = bucket.get(key)
                if not previous or iso < previous:
                    bucket[key] = iso
                platforms_by_slug.setdefault(slug, []).append(str(name))
            if len(rows) < 500:
                break
            offset += 500

    updated = 0
    catalog_changed = False
    slugs = set(original_by_slug) | set(releases_by_slug) | set(platforms_by_slug)
    for slug in slugs:
        game_id = row_by_slug.get(slug)
        if game_id is None:
            continue
        original = original_by_slug.get(slug)
        payload = {
            "platforms": platforms_by_slug.get(slug) or [],
            "platform_releases": releases_by_slug.get(slug) or {},
            "released_on": original,
            "released_on_original": bool(original),
        }
        platforms, released, year, releases = release_columns(con, slug, payload)
        con.execute(
            """UPDATE games
               SET platforms=COALESCE(?, platforms),
                   released_on=COALESCE(?, released_on),
                   release_year=COALESCE(?, release_year),
                   platform_releases=COALESCE(?, platform_releases)
               WHERE id=?""",
            (platforms, released, year, releases, game_id),
        )
        updated += 1
        entry = catalog_games.get(slug)
        if isinstance(entry, dict) and not entry.get("merged_into") and original:
            if entry.get("released_on") != original:
                entry["released_on"] = original
                entry["release_year"] = int(original[:4])
                catalog_changed = True
            if payload["platforms"]:
                from platform_keys import canon_platforms

                merged = canon_platforms([*(entry.get("platforms") or []), *payload["platforms"]])
                if merged and merged != entry.get("platforms"):
                    entry["platforms"] = merged
                    catalog_changed = True
    con.commit()
    if catalog_changed and catalog is not None:
        catalog["updated_at"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        path.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"IGDB platform releases: updated {updated} games")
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
        excerpt = repair_mojibake(excerpt_of(str(node.get("reviewBody") or node.get("description") or ""))) or ""
        article = url.split("#", 1)[0]
        from platform_keys import attributed_platforms

        return {
            "title": repair_mojibake(title) or title,
            "score": round(score, 2),
            "raw_score": raw,
            "scale_max": best,
            "excerpt": excerpt,
            "author": author_name(node),
            "date": node.get("datePublished"),
            "url": article,
            "outlet_slug": outlet.get("slug"),
            "outlet_name": outlet.get("name"),
            "platforms": attributed_platforms(article, excerpt, html),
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


def ensure_platform_release_column(con: sqlite3.Connection) -> None:
    ensure_column(con, "games", "platform_releases", "TEXT")


def _parse_json_list(raw: str | None) -> list[str]:
    if not raw:
        return []
    try:
        parsed = json.loads(raw)
    except json.JSONDecodeError:
        return []
    if not isinstance(parsed, list):
        return []
    return [str(item) for item in parsed if isinstance(item, str)]


def _parse_json_map(raw: str | None) -> dict[str, str]:
    if not raw:
        return {}
    try:
        parsed = json.loads(raw)
    except json.JSONDecodeError:
        return {}
    if not isinstance(parsed, dict):
        return {}
    return {str(key): str(value)[:10] for key, value in parsed.items() if value}


def merged_platform_names(existing_json: str | None, incoming: list) -> str | None:
    from platform_keys import canon_platforms

    names = _parse_json_list(existing_json)
    names.extend(str(item) for item in incoming if item)
    merged = canon_platforms(names)
    if not merged:
        return existing_json
    return json.dumps(merged)


def merged_platform_releases(existing_json: str | None, incoming: dict | None) -> str | None:
    from platform_keys import platform_key

    canon: dict[str, str] = {}
    for key, date in _parse_json_map(existing_json).items():
        mapped = platform_key(key)
        if not mapped or len(date) < 10:
            continue
        prev = canon.get(mapped)
        if not prev or date < prev:
            canon[mapped] = date[:10]
    for key, date in (incoming or {}).items():
        mapped = platform_key(str(key))
        iso = str(date)[:10] if date else ""
        if not mapped or len(iso) < 10:
            continue
        prev = canon.get(mapped)
        if not prev or iso < prev:
            canon[mapped] = iso
    if not canon:
        return existing_json
    return json.dumps(canon, sort_keys=True)


def release_columns(con: sqlite3.Connection, slug: str, game: dict) -> tuple[str | None, str | None, int | None, str | None]:
    """Platforms, original released_on, year, and per-port dates to write.

    A port date never replaces released_on. first_release_date does, including
    when a later port date was stored there before.
    """
    ensure_platform_release_column(con)
    row = con.execute(
        "SELECT platforms, released_on, release_year, platform_releases FROM games WHERE slug=?",
        (slug,),
    ).fetchone()
    existing_platforms = row[0] if row else None
    existing_released = row[1] if row else None
    existing_year = row[2] if row else None
    existing_releases = row[3] if row else None
    platforms = merged_platform_names(existing_platforms, game.get("platforms") or [])
    releases = merged_platform_releases(existing_releases, game.get("platform_releases") or {})
    released = existing_released
    year = existing_year
    incoming = game.get("released_on")
    if incoming and game.get("released_on_original"):
        # first_release_date replaces a port day that was stored here earlier.
        released = str(incoming)[:10]
        year = int(released[:4])
    elif incoming and not released:
        # An unflagged date may only fill a blank. It cannot move the calendar.
        released = str(incoming)[:10]
        year = int(released[:4])
    return platforms, released, year, releases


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
        platforms, released, year, releases = release_columns(con, slug, game)
        synopsis = game.get("summary")
        con.execute(
            """INSERT INTO games (
                   slug, title, release_year, platforms, synopsis, review_count, released_on, platform_releases
               )
               VALUES (?, ?, ?, ?, ?, COALESCE((SELECT review_count FROM games WHERE slug=?), 0), ?, ?)
               ON CONFLICT(slug) DO UPDATE SET
                 title=COALESCE(excluded.title, games.title),
                 release_year=COALESCE(excluded.release_year, games.release_year),
                 platforms=COALESCE(excluded.platforms, games.platforms),
                 synopsis=COALESCE(games.synopsis, excluded.synopsis),
                 released_on=COALESCE(excluded.released_on, games.released_on),
                 platform_releases=COALESCE(excluded.platform_releases, games.platform_releases)""",
            (slug, game["title"], year, platforms, synopsis, slug, released, releases),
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
            if game.get("released_on_original") and game.get("released_on"):
                original = str(game["released_on"])[:10]
                if entry.get("released_on") != original:
                    entry["released_on"] = original
                    entry["release_year"] = int(original[:4])
                    changed = True
            elif game.get("released_on") and not entry.get("released_on") and game.get("released_on_original"):
                entry["released_on"] = str(game["released_on"])[:10]
                changed = True
            if game.get("platforms"):
                from platform_keys import canon_platforms

                merged = canon_platforms([*(entry.get("platforms") or []), *game["platforms"]])
                if merged and merged != entry.get("platforms"):
                    entry["platforms"] = merged
                    changed = True
            continue
        rows[slug] = {
            "slug": slug,
            "title": game["title"],
            "aliases": game.get("aliases") or [],
            "external": {},
            "discovered_via": ["igdb-window"],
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
            from platform_keys import canon_platforms

            rows[slug]["platforms"] = canon_platforms(list(game["platforms"]))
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
        games = []
        for game in FALLBACK_GAMES:
            row = dict(game)
            # These dates are each edition's first release, not a later port.
            row["released_on_original"] = True
            games.append(row)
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
    port = {
        "name": "Palia - Switch 2 Edition",
        "game_type": {"type": "port"},
        "parent_game": {"id": 1, "name": "Palia", "first_release_date": 1_702_598_400},
    }
    assert _edition_parent(port)["name"] == "Palia"
    edition = {"version_parent": {"name": "Monster Hunter Wilds", "first_release_date": 1}}
    assert _edition_parent(edition)["name"] == "Monster Hunter Wilds"
    con = sqlite3.connect(":memory:")
    con.execute(
        """CREATE TABLE games (
               slug TEXT PRIMARY KEY, platforms TEXT, released_on TEXT,
               release_year INT, platform_releases TEXT
           )"""
    )
    con.execute(
        "INSERT INTO games VALUES ('palia', ?, '2026-12-01', 2026, NULL)",
        ('["switch-2"]',),
    )
    platforms, released, year, releases = release_columns(
        con,
        "palia",
        {
            "platforms": ["PC (Microsoft Windows)", "Nintendo Switch"],
            "released_on": "2023-08-10",
            "released_on_original": True,
            "platform_releases": {"switch-2": "2026-12-01", "PC (Microsoft Windows)": "2023-08-10"},
        },
    )
    assert released == "2023-08-10", released
    assert year == 2023
    assert json.loads(platforms) == ["switch-2", "pc", "switch"], platforms
    con.execute("UPDATE games SET released_on='2023-08-10', release_year=2023 WHERE slug='palia'")
    _, released, _, releases = release_columns(
        con,
        "palia",
        {
            "released_on": "2026-12-01",
            "released_on_original": False,
            "platform_releases": {"Nintendo Switch 2": "2026-12-01"},
        },
    )
    assert released == "2023-08-10", released
    assert json.loads(releases)["switch-2"] == "2026-12-01"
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
