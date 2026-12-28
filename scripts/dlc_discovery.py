"""Discover major reviewed DLCs/expansions from IGDB and link them to their base game (issue #35)."""

from __future__ import annotations

import json
import os
import re
import sqlite3
from pathlib import Path

from game_identity import (
    dlc_identity_key,
    fold_series_tokens,
    list_db_games,
    load_catalog_igdb_index,
    match_key,
    slugify,
)
from review_scope import DLC_MARKER, blocks_with_context, is_dlc_marked, url_text

# IGDB files some reviewed expansions (e.g. Silksong's Sea of Sorrow) as "Update".
DLC_GAME_TYPE_NAMES = frozenset(
    {"expansion", "standalone_expansion", "dlc_addon", "dlc", "pack", "update"}
)
DLC_GAME_TYPE_IDS = frozenset({1, 2, 4, 13, 14})

_igdb_cache: dict[str, object] = {}


def _key(title: str) -> str:
    return fold_series_tokens(dlc_identity_key(title))


def clean_dlc_title(title: str) -> str:
    text = re.sub(r"\s*\([^)]*\)\s*", " ", title or "")
    text = re.sub(r"^(?:mini\s+)?reviews?\s*[:\-–—]\s*", "", text, flags=re.I)
    text = re.sub(r"\s+\breview\b.*$", "", text, flags=re.I)
    text = re.split(r"\s+\|\s+", text)[0]
    # "Base - Name - DLC Worth Plundering": drop a trailing tagline that carries the DLC marker.
    seps = list(re.finditer(r"\s+[-–—]\s+", text))
    if len(seps) >= 2 and is_dlc_marked(text[seps[-1].end():]):
        text = text[: seps[-1].start()]
    text = re.sub(r"\s+(?:dlc|expansion)\s*$", "", text, flags=re.I)
    return re.sub(r"\s+", " ", text).strip(" :-–—")


def blocked_base_game(review_title: str, url: str, games: list[dict], dlc_context: dict | None) -> dict | None:
    """The base game that rejected this review as a DLC/expansion review."""
    best = None
    best_len = 0
    for game in games:
        if game.get("parent_slug"):
            continue
        title = game.get("title") or ""
        if len(title) <= best_len:
            continue
        if blocks_with_context(title, review_title, url, dlc_context):
            best = game
            best_len = len(title)
    return best


def looks_like_dlc(review_title: str, url: str, dlc_context: dict | None) -> bool:
    ctx = dlc_context or {}
    return (
        is_dlc_marked(review_title)
        or is_dlc_marked(url_text(url))
        or is_dlc_marked(ctx.get("headline"))
        or any(is_dlc_marked(x) for x in ctx.get("extra") or [])
        or any(is_dlc_marked(k) for k in ctx.get("keywords") or [])
    )


def find_existing_dlc(games: list[dict], title: str, *, base_slug: str | None = None) -> dict | None:
    """Reuse an existing DLC page, applying the #14 DLC identity key."""
    wanted = _key(clean_dlc_title(title))
    if len(wanted.split()) < 2:
        return None
    for game in games:
        if base_slug and game.get("slug") == base_slug:
            continue
        names = [game.get("title") or "", *(game.get("aliases") or [])]
        for name in names:
            if name and _key(name) == wanted:
                return game
    if base_slug:
        # Headlines often trail a tagline after the expansion's name.
        for game in games:
            if game.get("parent_slug") != base_slug:
                continue
            own = _key(game.get("title") or "")
            if own and wanted.startswith(own + " "):
                return game
    return None


def _igdb_session() -> tuple[str, str] | None:
    client_id = os.environ.get("TWITCH_CLIENT_ID")
    if not client_id or not os.environ.get("TWITCH_CLIENT_SECRET"):
        return None
    if "token" not in _igdb_cache:
        from discover_recent import igdb_token

        try:
            _igdb_cache["token"] = igdb_token()
        except Exception:  # noqa: BLE001
            _igdb_cache["token"] = None
    token = _igdb_cache.get("token")
    return (str(token), client_id) if token else None


def is_dlc_igdb_row(row: dict) -> bool:
    raw = row.get("game_type")
    if isinstance(raw, dict):
        name = re.sub(r"[^a-z0-9]+", "_", str(raw.get("type") or "").strip().lower()).strip("_")
        if name:
            return name in DLC_GAME_TYPE_NAMES
        raw = raw.get("id")
    if isinstance(raw, int):
        return raw in DLC_GAME_TYPE_IDS
    cat = row.get("category")
    return isinstance(cat, int) and cat in DLC_GAME_TYPE_IDS


def select_igdb_dlc(rows: list[dict], review_title: str, base_game: dict | None = None) -> dict | None:
    """Pick the IGDB DLC/expansion row that names the reviewed expansion."""
    wanted = _key(clean_dlc_title(review_title))
    if not wanted:
        return None
    base_key = _key((base_game or {}).get("title") or "")
    base_id = (base_game or {}).get("igdb_id")
    wanted_tail = wanted[len(base_key):].strip() if base_key and wanted.startswith(base_key + " ") else wanted
    wanted_tail = re.sub(r"\s+", " ", DLC_MARKER.sub(" ", wanted_tail)).strip()
    if not wanted_tail:
        return None

    candidates: list[tuple[int, dict]] = []
    for row in rows:
        if not isinstance(row, dict) or not row.get("name") or not is_dlc_igdb_row(row):
            continue
        parent = row.get("parent_game") if isinstance(row.get("parent_game"), dict) else {}
        parent_id = parent.get("id") if parent else row.get("parent_game")
        parent_key = _key(parent.get("name") or "") if parent else ""
        if base_game is not None:
            same_parent = (base_id is not None and parent_id == base_id) or (parent_key and parent_key == base_key)
            if not same_parent:
                continue
        row_key = _key(str(row["name"]))
        prefix = parent_key or base_key
        row_tail = row_key[len(prefix):].strip() if prefix and row_key.startswith(prefix + " ") else row_key
        row_tail = re.sub(r"\s+", " ", DLC_MARKER.sub(" ", row_tail)).strip()
        if not row_tail:
            continue
        if row_key == wanted or row_tail == wanted_tail:
            candidates.append((0, row))
        elif len(row_tail.split()) >= 2 and (wanted_tail.startswith(row_tail + " ") or row_tail.startswith(wanted_tail + " ")):
            candidates.append((1, row))
    if not candidates:
        return None
    candidates.sort(key=lambda pair: pair[0])
    return candidates[0][1]


def fetch_igdb_dlc(review_title: str, base_game: dict | None = None) -> dict | None:
    cache_key = f"{_key(review_title)}|{(base_game or {}).get('slug') or ''}"
    if cache_key not in _igdb_cache:
        _igdb_cache[cache_key] = _fetch_igdb_dlc(review_title, base_game)
    return _igdb_cache[cache_key]  # type: ignore[return-value]


def _fetch_igdb_dlc(review_title: str, base_game: dict | None = None) -> dict | None:
    session = _igdb_session()
    if session is None:
        return None
    token, client_id = session
    from discover_recent import _iso_from_unix, igdb_post

    fields = (
        "id,name,slug,summary,first_release_date,cover.image_id,platforms.name,"
        "game_type.id,game_type.type,parent_game.id,parent_game.name,parent_game.slug,hypes"
    )
    rows: list[dict] = []
    base_id = (base_game or {}).get("igdb_id")
    try:
        if base_id is not None:
            rows.extend(
                igdb_post(
                    "games",
                    f"fields {fields}; where parent_game = {int(base_id)}; sort first_release_date desc; limit 100;",
                    token=token,
                    client_id=client_id,
                )
            )
        hit = select_igdb_dlc(rows, review_title, base_game)
        if hit is None:
            query_title = clean_dlc_title(review_title).replace('"', "")
            more = igdb_post(
                "games",
                f'search "{query_title}"; fields {fields}; limit 20;',
                token=token,
                client_id=client_id,
            )
            hit = select_igdb_dlc(more, review_title, base_game)
    except Exception as err:  # noqa: BLE001
        print(f"  dlc igdb lookup failed for {review_title!r}: {err}")
        return None
    if hit is None:
        return None
    parent = hit.get("parent_game") if isinstance(hit.get("parent_game"), dict) else {}
    image_id = (hit.get("cover") or {}).get("image_id") if isinstance(hit.get("cover"), dict) else None
    released_on = _iso_from_unix(hit.get("first_release_date"))
    from adapters import canon_platforms

    return {
        "igdb_id": hit.get("id"),
        "igdb_slug": hit.get("slug"),
        "title": hit.get("name"),
        "summary": hit.get("summary"),
        "platforms": canon_platforms([p.get("name") for p in hit.get("platforms") or [] if isinstance(p, dict)]),
        "cover_url": f"https://images.igdb.com/igdb/image/upload/t_cover_big/{image_id}.jpg" if image_id else None,
        "released_on": released_on,
        "released_on_original": bool(released_on),
        "hypes": hit.get("hypes") or 0,
        "parent_igdb_id": parent.get("id"),
        "parent_title": parent.get("name"),
        "parent_igdb_slug": parent.get("slug"),
    }


def link_existing_dlc_page(
    con: sqlite3.Connection,
    game: dict,
    games: list[dict],
    *,
    catalog_path: Path,
    lookup=None,
) -> bool:
    """When a catalog page is itself an IGDB expansion, record its base game."""
    if game.get("parent_slug"):
        return True
    meta = (lookup or fetch_igdb_dlc)(game.get("title") or "", None)
    if not meta or _key(meta.get("title") or "") != _key(game.get("title") or ""):
        return False
    parent_slug = None
    if meta.get("parent_igdb_id") is not None:
        parent_slug = load_catalog_igdb_index(catalog_path).get(int(meta["parent_igdb_id"]))
    if not parent_slug and meta.get("parent_title"):
        parent_key = _key(meta["parent_title"])
        parent_slug = next((g["slug"] for g in games if _key(g.get("title") or "") == parent_key), None)
    if not parent_slug or parent_slug == game["slug"]:
        return False
    if not con.execute("SELECT 1 FROM games WHERE slug=?", (parent_slug,)).fetchone():
        return False
    ensure_parent_column(con)
    con.execute("UPDATE games SET parent_slug=? WHERE slug=?", (parent_slug, game["slug"]))
    con.commit()
    game["parent_slug"] = parent_slug
    _store_catalog_parent(catalog_path, game["slug"], parent_slug, meta.get("parent_igdb_id"))
    print(f"  dlc-linked: {game['slug']} (parent {parent_slug})")
    return True


def ensure_parent_column(con: sqlite3.Connection) -> None:
    cols = {row[1] for row in con.execute("PRAGMA table_info(games)")}
    if "parent_slug" not in cols:
        con.execute("ALTER TABLE games ADD COLUMN parent_slug TEXT")


def resolve_dlc_game(
    con: sqlite3.Connection,
    review_title: str,
    url: str,
    games: list[dict],
    dlc_context: dict | None,
    *,
    catalog_path: Path,
    outlet: str,
    base_game: dict | None = None,
    lookup=None,
) -> tuple[dict | None, bool]:
    """Find or create the DLC catalog page for a DLC review. Returns (game, created)."""
    base = base_game or blocked_base_game(review_title, url, games, dlc_context)
    if base is None:
        return None, False
    cleaned = clean_dlc_title(review_title)
    existing = find_existing_dlc(games, cleaned, base_slug=base.get("slug"))
    if existing is not None:
        if not existing.get("parent_slug"):
            ensure_parent_column(con)
            con.execute("UPDATE games SET parent_slug=? WHERE slug=?", (base["slug"], existing["slug"]))
            existing["parent_slug"] = base["slug"]
            _store_catalog_parent(catalog_path, existing["slug"], base["slug"], base.get("igdb_id"))
        return existing, False

    meta = (lookup or fetch_igdb_dlc)(cleaned, base)
    if not meta or not meta.get("title"):
        return None, False

    catalog_igdb = load_catalog_igdb_index(catalog_path)
    parent_slug = base["slug"]
    if meta.get("parent_igdb_id") is not None:
        mapped = catalog_igdb.get(int(meta["parent_igdb_id"]))
        if mapped:
            parent_slug = mapped

    ensure_parent_column(con)
    db_games = list_db_games(con)
    hit = None
    if meta.get("igdb_id") is not None and int(meta["igdb_id"]) in catalog_igdb:
        hit_slug = catalog_igdb[int(meta["igdb_id"])]
        hit = next((g for g in db_games if g["slug"] == hit_slug), None)
    if hit is None:
        hit = find_existing_dlc(db_games, meta["title"], base_slug=parent_slug)
    if hit is not None and hit["slug"] != parent_slug:
        con.execute("UPDATE games SET parent_slug=? WHERE slug=?", (parent_slug, hit["slug"]))
        _store_catalog_parent(catalog_path, hit["slug"], parent_slug, meta.get("parent_igdb_id"))
        con.commit()
        game = next((g for g in games if g.get("slug") == hit["slug"]), None)
        if game is None:
            game = {"slug": hit["slug"], "title": hit["title"], "aliases": [], "igdb_id": meta.get("igdb_id")}
            games.append(game)
        game["parent_slug"] = parent_slug
        return game, False

    base_key = _key(base.get("title") or "")
    if base_key and not _key(meta["title"]).startswith(base_key):
        meta = {**meta, "title": f"{base['title']}: {meta['title']}"}
        meta["igdb_slug"] = slugify(meta["title"])

    slug = meta.get("igdb_slug") or slugify(meta["title"])
    slug = re.sub(r"--\d+$", "", slug)
    if slug == parent_slug or con.execute("SELECT 1 FROM games WHERE slug=?", (slug,)).fetchone():
        slug = slugify(meta["title"])
        if slug == parent_slug:
            return None, False

    from adapters import download_cover
    from discover_recent import release_columns

    cover_path = download_cover(slug, meta.get("cover_url")) if meta.get("cover_url") else None
    platforms, released, year, releases = release_columns(con, slug, meta)
    con.execute(
        """INSERT INTO games (
               slug, title, release_year, platforms, synopsis, review_count, released_on,
               cover_path, hypes, platform_releases, parent_slug
           ) VALUES (?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?)
           ON CONFLICT(slug) DO UPDATE SET parent_slug=excluded.parent_slug""",
        (
            slug,
            meta["title"],
            year,
            platforms,
            meta.get("summary"),
            released,
            cover_path,
            int(meta.get("hypes") or 0),
            releases,
            parent_slug,
        ),
    )
    con.commit()
    aliases = [cleaned] if cleaned and match_key(cleaned) != match_key(meta["title"]) else []
    _store_catalog_dlc(catalog_path, slug, meta, parent_slug, aliases, outlet)
    game = {
        "slug": slug,
        "title": meta["title"],
        "aliases": aliases,
        "igdb_id": meta.get("igdb_id"),
        "parent_slug": parent_slug,
    }
    games.append(game)
    print(f"  dlc-created: {outlet} {url} -> {slug} (parent {parent_slug})")
    return game, True


def _load_catalog(path: Path) -> dict | None:
    if not path.exists():
        return None
    return json.loads(path.read_text(encoding="utf-8"))


def _save_catalog(path: Path, catalog: dict) -> None:
    path.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def _store_catalog_parent(path: Path, slug: str, parent_slug: str, parent_igdb_id) -> None:
    catalog = _load_catalog(path)
    if catalog is None:
        return
    entry = (catalog.get("games") or {}).get(slug)
    if not isinstance(entry, dict):
        return
    entry["parent_slug"] = parent_slug
    if parent_igdb_id is not None:
        entry["parent_igdb_id"] = parent_igdb_id
    _save_catalog(path, catalog)


def _store_catalog_dlc(path: Path, slug: str, meta: dict, parent_slug: str, aliases: list[str], outlet: str) -> None:
    catalog = _load_catalog(path)
    if catalog is None:
        return
    rows = catalog.setdefault("games", {})
    entry = {
        "slug": slug,
        "title": meta["title"],
        "aliases": aliases,
        "external": {},
        "discovered_via": [f"dlc-pickup:{outlet}"],
        "status": "active",
        "igdb_id": meta.get("igdb_id"),
        "parent_slug": parent_slug,
        "parent_igdb_id": meta.get("parent_igdb_id"),
        "platforms": list(meta.get("platforms") or []),
        "hypes": int(meta.get("hypes") or 0),
    }
    if meta.get("released_on"):
        entry["released_on"] = meta["released_on"]
        entry["release_year"] = int(str(meta["released_on"])[:4])
    rows[slug] = entry
    _save_catalog(path, catalog)


def stored_dlc_mismatches(report_path: Path, outlet_slug: str) -> list[dict]:
    if not report_path.exists():
        return []
    try:
        rows = json.loads(report_path.read_text(encoding="utf-8")).get("mismatches") or []
    except (OSError, json.JSONDecodeError):
        return []
    return [r for r in rows if r.get("outlet_slug") == outlet_slug and r.get("reason") == "dlc_mismatch"]


__all__ = [
    "blocked_base_game",
    "clean_dlc_title",
    "ensure_parent_column",
    "fetch_igdb_dlc",
    "find_existing_dlc",
    "looks_like_dlc",
    "resolve_dlc_game",
    "select_igdb_dlc",
    "stored_dlc_mismatches",
]
