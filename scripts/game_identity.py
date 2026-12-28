#!/usr/bin/env python3
"""Canonical game identity: match keys, DB/catalog resolve, and duplicate merges.

Pickup and discovery must attach reviews to one game page. Prefer IGDB id, then
normalized title keys (punctuation stripped, &/and folded, trailing "review"
dropped, leading "Franchise:" suffix kept as an alternate key). Edition words
like Remastered are only folded when the caller passes an IGDB versions map
that says the names are the same game.
"""

from __future__ import annotations

import json
import re
import sqlite3
import unicodedata
from pathlib import Path
from typing import Any, Iterable

ROOT = Path(__file__).resolve().parents[1]
CATALOG_PATH = ROOT / "data" / "catalog_games.json"

EDITION_SUFFIX = re.compile(
    r"\b(?:deluxe|remastered|remaster|definitive edition|goty|game of the year|"
    r"complete edition|gold edition|ultimate edition|enhanced edition|anniversary edition)\b.*$",
    re.I,
)
TRAILING_REVIEW = re.compile(r"\s+reviews?\s*$", re.I)


def slugify(title: str) -> str:
    text = unicodedata.normalize("NFKD", title)
    text = "".join(ch for ch in text if not unicodedata.combining(ch))
    text = text.replace("'", "").replace("’", "").replace("ʼ", "")
    text = re.sub(r"[^a-zA-Z0-9]+", "-", text.lower()).strip("-")
    return text or "game"


def norm_title(value: str) -> str:
    text = unicodedata.normalize("NFD", value)
    text = "".join(ch for ch in text if unicodedata.category(ch) != "Mn")
    text = text.replace("'", "").replace("’", "").lower()
    text = text.replace("&", " and ")
    text = re.sub(r"[^a-z0-9]+", " ", text)
    text = re.sub(r"\band\b", " ", text)
    return re.sub(r"\s+", " ", text).strip()


def collapse_words(value: str) -> str:
    words = norm_title(value).split()
    kept: list[str] = []
    for word in words:
        if not kept or kept[-1] != word:
            kept.append(word)
    return " ".join(kept)


ROMAN_TO_ARABIC = {
    "ii": "2",
    "iii": "3",
    "iv": "4",
    "v": "5",
    "vi": "6",
    "vii": "7",
    "viii": "8",
    "ix": "9",
    "x": "10",
    "xi": "11",
    "xii": "12",
    "xiii": "13",
    "xiv": "14",
    "xv": "15",
    "xvi": "16",
    "xvii": "17",
    "xviii": "18",
    "xix": "19",
    "xx": "20",
}

# Well-known franchise abbreviations used in outlet headlines (e.g. "GTA 6" / "GTA VI").
FRANCHISE_ABBREVS = {
    "gta": ("grand", "theft", "auto"),
}
_GTA_COMPACT = re.compile(r"^gta(ii|iii|iv|v|vi|vii|viii|ix|x|\d+)$")


def fold_series_tokens(normalized: str) -> str:
    """Fold roman series numerals onto arabic and expand known franchise abbreviations.

    Only folds roman numerals after the first token (so 'V Rising' or 'X' stays intact),
    and preserves the numeric value itself so 'Final Fantasy VII' != 'Final Fantasy VIII'.
    """
    words = normalized.split()
    if not words:
        return ""
    out: list[str] = []
    for idx, word in enumerate(words):
        if idx == 0 and word in FRANCHISE_ABBREVS and len(words) >= 2:
            out.extend(FRANCHISE_ABBREVS[word])
            continue
        if idx == 0:
            compact = _GTA_COMPACT.match(word)
            if compact:
                out.extend(FRANCHISE_ABBREVS["gta"])
                num = compact.group(1)
                out.append(ROMAN_TO_ARABIC.get(num, num))
                continue
        if idx > 0 and word in ROMAN_TO_ARABIC:
            out.append(ROMAN_TO_ARABIC[word])
        else:
            out.append(word)
    return " ".join(out)


def match_key(title: str) -> str:
    """Lowercase, strip punctuation/&/and, drop a trailing 'review' token."""
    cleaned = TRAILING_REVIEW.sub("", title or "").strip()
    return collapse_words(cleaned)


# Subtitles too generic to identify a game on their own ("X: The Game").
GENERIC_SUBTITLES = {
    "the game",
    "the video game",
    "the videogame",
    "complete edition",
    "definitive edition",
    "deluxe edition",
    "ultimate edition",
    "gold edition",
    "enhanced edition",
    "special edition",
    "directors cut",
    "game of the year edition",
    "remastered edition",
    "anniversary edition",
}


def _add_match_key(keys: set[str], key: str) -> None:
    if not key:
        return
    keys.add(key)
    folded = fold_series_tokens(key)
    if folded:
        keys.add(folded)


def title_match_keys(title: str, *, versions: dict[str, str] | None = None) -> set[str]:
    """Keys that identify the same game for matching.

    Includes the full normalized title, a leading-franchise suffix after ':',
    roman/arabic numeral folds (issue #25), and (only when IGDB versions says so)
    the edition-stripped form.
    """
    keys: set[str] = set()
    raw = (title or "").strip()
    if not raw:
        return keys
    primary = match_key(raw)
    _add_match_key(keys, primary)
    if ":" in raw:
        after = raw.split(":", 1)[1].strip()
        after_key = match_key(after)
        # Require at least two tokens so "Mafia" alone does not claim "Omertà: Mafia Novel".
        if after_key and len(after_key.split()) >= 2 and after_key not in GENERIC_SUBTITLES:
            _add_match_key(keys, after_key)
    if versions:
        parent = versions.get(collapse_words(raw)) or versions.get(match_key(raw))
        stripped = match_key(EDITION_SUFFIX.sub("", raw))
        if parent and stripped and stripped != primary:
            _add_match_key(keys, stripped)
            _add_match_key(keys, match_key(parent))
    return keys


def keys_overlap(left: Iterable[str], right: Iterable[str]) -> bool:
    return bool(set(left) & set(right))


def prefer_slug(
    left_slug: str,
    left_id: int | None,
    right_slug: str,
    right_id: int | None,
) -> str:
    """Keep the older row (lower id); ties prefer the shorter slug."""
    if left_slug == right_slug:
        return left_slug
    if left_id is not None and right_id is not None and left_id != right_id:
        return left_slug if left_id < right_id else right_slug
    if len(left_slug) != len(right_slug):
        return left_slug if len(left_slug) < len(right_slug) else right_slug
    return left_slug if left_slug <= right_slug else right_slug


def load_catalog_igdb_index(path: Path | None = None) -> dict[int, str]:
    catalog_path = path or CATALOG_PATH
    index: dict[int, str] = {}
    if not catalog_path.exists():
        return index
    catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
    for slug, entry in (catalog.get("games") or {}).items():
        if not isinstance(entry, dict):
            continue
        if entry.get("status") == "merged_into" or entry.get("merged_into"):
            continue
        igdb_id = entry.get("igdb_id")
        if igdb_id is None:
            continue
        try:
            index[int(igdb_id)] = entry.get("slug") or slug
        except (TypeError, ValueError):
            continue
    return index


def mark_catalog_merged(source_slug: str, target_slug: str, path: Path | None = None) -> None:
    catalog_path = path or CATALOG_PATH
    if not catalog_path.exists() or source_slug == target_slug:
        return
    catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
    games = catalog.setdefault("games", {})
    source = games.get(source_slug)
    target = games.get(target_slug)
    if target is None and source is not None:
        games[target_slug] = {
            **source,
            "slug": target_slug,
            "status": "active",
        }
        games[target_slug].pop("merged_into", None)
        target = games[target_slug]
    if source is None:
        games[source_slug] = {
            "slug": source_slug,
            "title": source_slug,
            "aliases": [],
            "external": {},
            "discovered_via": ["duplicate-merge"],
            "status": "merged_into",
            "merged_into": target_slug,
        }
    else:
        # Fold useful fields onto the survivor.
        if target is not None:
            aliases = list(target.get("aliases") or [])
            for alias in source.get("aliases") or []:
                if alias not in aliases:
                    aliases.append(alias)
            if source.get("title") and source["title"] not in aliases and source["title"] != target.get("title"):
                aliases.append(source["title"])
            target["aliases"] = aliases
            if target.get("igdb_id") is None and source.get("igdb_id") is not None:
                target["igdb_id"] = source["igdb_id"]
            via = list(target.get("discovered_via") or [])
            for item in source.get("discovered_via") or []:
                if item not in via:
                    via.append(item)
            target["discovered_via"] = via
            target["status"] = "active"
            target.pop("merged_into", None)
        games[source_slug] = {
            **source,
            "slug": source_slug,
            "status": "merged_into",
            "merged_into": target_slug,
        }
    catalog_path.write_text(
        json.dumps(catalog, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )


def catalog_redirects(path: Path | None = None) -> list[tuple[str, str]]:
    catalog_path = path or CATALOG_PATH
    if not catalog_path.exists():
        return []
    catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
    redirects: list[tuple[str, str]] = []
    for slug, entry in (catalog.get("games") or {}).items():
        if not isinstance(entry, dict):
            continue
        target = entry.get("merged_into")
        if entry.get("status") == "merged_into" and isinstance(target, str) and target and target != slug:
            redirects.append((slug, target))
    return redirects


def list_db_games(con: sqlite3.Connection) -> list[dict[str, Any]]:
    rows = con.execute(
        "SELECT id, slug, title, released_on, cover_path, synopsis, platforms, release_year FROM games"
    ).fetchall()
    return [
        {
            "id": row[0],
            "slug": row[1],
            "title": row[2],
            "released_on": row[3],
            "cover_path": row[4],
            "synopsis": row[5],
            "platforms": row[6],
            "release_year": row[7],
        }
        for row in rows
    ]


def find_canonical_game(
    games: list[dict[str, Any]],
    *,
    title: str | None = None,
    igdb_id: int | None = None,
    slug_hint: str | None = None,
    versions: dict[str, str] | None = None,
    catalog_igdb: dict[int, str] | None = None,
) -> dict[str, Any] | None:
    """Resolve to an existing game dict (must include slug; id optional)."""
    if igdb_id is not None and catalog_igdb:
        hit_slug = catalog_igdb.get(int(igdb_id))
        if hit_slug:
            for game in games:
                if game.get("slug") == hit_slug:
                    return game
    if slug_hint:
        for game in games:
            if game.get("slug") == slug_hint:
                return game
    if not title:
        return None
    wanted = title_match_keys(title, versions=versions)
    if not wanted:
        return None
    hits: list[dict[str, Any]] = []
    for game in games:
        have = title_match_keys(game.get("title") or "", versions=versions)
        for alias in game.get("aliases") or []:
            have |= title_match_keys(alias, versions=versions)
        # Also accept the stored slug as a key (seed may use a short slug).
        slug = game.get("slug") or ""
        if slug:
            _add_match_key(have, match_key(slug.replace("-", " ")))
        if keys_overlap(wanted, have):
            hits.append(game)
    if not hits:
        return None
    # Prefer older id, then shorter slug.
    hits.sort(
        key=lambda game: (
            game.get("id") if game.get("id") is not None else 10**12,
            len(game.get("slug") or ""),
            game.get("slug") or "",
        )
    )
    return hits[0]


def merge_db_game(con: sqlite3.Connection, source_slug: str, target_slug: str) -> int:
    """Move reviews from source → target, dedupe by outlet+URL, delete source. Returns moved count."""
    if source_slug == target_slug:
        return 0
    source = con.execute(
        "SELECT id, title, cover_path, synopsis, platforms, release_year, released_on FROM games WHERE slug=?",
        (source_slug,),
    ).fetchone()
    target = con.execute(
        "SELECT id, title, cover_path, synopsis, platforms, release_year, released_on FROM games WHERE slug=?",
        (target_slug,),
    ).fetchone()
    if source is None or target is None:
        return 0
    source_id, *_ = source
    target_id = target[0]
    # Fill missing metadata on the survivor.
    con.execute(
        """UPDATE games SET
             cover_path=COALESCE(cover_path, ?),
             synopsis=COALESCE(synopsis, ?),
             platforms=COALESCE(platforms, ?),
             release_year=COALESCE(release_year, ?),
             released_on=COALESCE(released_on, ?),
             title=COALESCE(NULLIF(title, ''), ?)
           WHERE id=?""",
        (
            source[2],
            source[3],
            source[4],
            source[5],
            source[6],
            source[1],
            target_id,
        ),
    )
    existing = {
        (outlet_id, (url or "").split("#", 1)[0])
        for outlet_id, url in con.execute(
            "SELECT outlet_id, COALESCE(review_url, '') FROM reviews WHERE game_id=?",
            (target_id,),
        )
    }
    moved = 0
    for review_id, outlet_id, url in con.execute(
        "SELECT id, outlet_id, COALESCE(review_url, '') FROM reviews WHERE game_id=?",
        (source_id,),
    ):
        key = (outlet_id, url.split("#", 1)[0])
        if key in existing and key[1]:
            con.execute("DELETE FROM reviews WHERE id=?", (review_id,))
            continue
        con.execute("UPDATE reviews SET game_id=? WHERE id=?", (target_id, review_id))
        existing.add(key)
        moved += 1
    con.execute("DELETE FROM games WHERE id=?", (source_id,))
    con.execute(
        """UPDATE games
           SET review_count=(SELECT COUNT(*) FROM reviews WHERE game_id=?)
           WHERE id=?""",
        (target_id, target_id),
    )
    mark_catalog_merged(source_slug, target_slug)
    return moved


def reconcile_titles_from_catalog(con: sqlite3.Connection, path: Path | None = None) -> int:
    """Fix DB titles that collide with another game when the catalog has a distinct name.

    Only rewrites when match_key(db_title) is shared by 2+ games and the catalog title
    for this slug differs — e.g. half-life-2-deathmatch stored as "Half-Life 2".
    """
    catalog_path = path or CATALOG_PATH
    if not catalog_path.exists():
        return 0
    catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
    rows = list(con.execute("SELECT slug, title FROM games"))
    by_key: dict[str, list[tuple[str, str]]] = {}
    for slug, title in rows:
        by_key.setdefault(match_key(title or ""), []).append((slug, title or ""))
    colliding = {key for key, group in by_key.items() if key and len(group) > 1}
    fixed = 0
    for slug, title in rows:
        key = match_key(title)
        if key not in colliding:
            continue
        entry = catalog.get("games", {}).get(slug) or {}
        if not isinstance(entry, dict):
            continue
        if entry.get("status") == "merged_into" or entry.get("merged_into"):
            continue
        catalog_title = (entry.get("title") or "").strip()
        if not catalog_title:
            continue
        if match_key(catalog_title) == key:
            continue
        con.execute("UPDATE games SET title=? WHERE slug=?", (catalog_title, slug))
        fixed += 1
        print(f"title-fix: {slug}: {title!r} -> {catalog_title!r}")
    if fixed:
        con.commit()
    return fixed


# Words that name the same expansion under different catalog titles (issue #14).
DLC_MARKER = re.compile(r"\bexpansion pass\b|\bpart (?:1|one|i)\b")


def _is_dlc_marked(title: str) -> bool:
    return bool(DLC_MARKER.search(norm_title(title or "")))


def _has_dlc_separator(title: str) -> bool:
    return ":" in (title or "") or " - " in (title or "") or " \u2013 " in (title or "")


def dlc_identity_key(title: str) -> str:
    """Key for DLC titles that name one expansion.

    "Pokémon Pokopia Expansion Pass - Part 1: Bubbly Basin" and "Pokemon Pokopia: Bubbly Basin"
    both give "pokemon pokopia bubbly basin". The base game "Pokemon Pokopia" keeps a key
    without the DLC name, so it never matches an expansion.
    """
    text = DLC_MARKER.sub(" ", norm_title(title or ""))
    return re.sub(r"\s+", " ", text).strip()


def dlc_duplicate_groups(games: list[dict[str, Any]]) -> dict[str, list[dict[str, Any]]]:
    """Groups of DB games that are the same expansion page.

    A title must carry an expansion marker or a "Base: Name" separator. At least one member
    must carry the marker. Bare titles such as "Game" never join a group, so an
    "X Expansion Pass" page is not merged into base game "X".
    """
    groups: dict[str, list[dict[str, Any]]] = {}
    for game in games:
        title = game.get("title") or ""
        if not (_is_dlc_marked(title) or _has_dlc_separator(title)):
            continue
        key = dlc_identity_key(title)
        if len(key.split()) < 2:
            continue
        groups.setdefault(key, []).append(game)
    return {
        key: members
        for key, members in groups.items()
        if len(members) > 1 and any(_is_dlc_marked(m.get("title") or "") for m in members)
    }


def _dlc_survivor_order(game: dict[str, Any]) -> tuple:
    """Keep the page with an IGDB id, then the plain (unmarked) title, then the older row."""
    return (
        game.get("igdb_id") is None,
        _is_dlc_marked(game.get("title") or ""),
        game["id"],
        game["slug"],
    )


def merge_dlc_duplicates(con: sqlite3.Connection) -> list[tuple[str, str]]:
    """Merge same-expansion DLC pages (issue #14). Base games are never touched."""
    catalog_igdb = load_catalog_igdb_index()
    games = list_db_games(con)
    for game in games:
        for igdb_id, slug in catalog_igdb.items():
            if slug == game["slug"]:
                game["igdb_id"] = igdb_id
    merges: list[tuple[str, str]] = []
    for group in dlc_duplicate_groups(games).values():
        group.sort(key=_dlc_survivor_order)
        target = group[0]
        for source in group[1:]:
            if con.execute("SELECT 1 FROM games WHERE slug=?", (source["slug"],)).fetchone() is None:
                continue
            merge_db_game(con, source["slug"], target["slug"])
            merges.append((source["slug"], target["slug"]))
            print(f"merged-dlc: {source['slug']} -> {target['slug']}")
    if merges:
        con.commit()
    return merges


def merge_duplicate_games(
    con: sqlite3.Connection,
    *,
    versions: dict[str, str] | None = None,
) -> list[tuple[str, str]]:
    """Collapse DB games that share an IGDB id or the exact same match_key(title).

    Matching reviews to a longer franchise title uses title_match_keys elsewhere.
    Merging pages is stricter: only identical normalized titles (or the same
    IGDB id) become one page, so "Complete Edition" siblings stay separate.
    """
    del versions  # reserved for callers; edition folding is not used for merges
    reconcile_titles_from_catalog(con)
    catalog_igdb = load_catalog_igdb_index()
    games = list_db_games(con)
    for game in games:
        for igdb_id, slug in catalog_igdb.items():
            if slug == game["slug"]:
                game["igdb_id"] = igdb_id
    merges: list[tuple[str, str]] = []

    def apply_group(group: list[dict[str, Any]]) -> None:
        if len(group) < 2:
            return
        group.sort(key=lambda g: (g["id"], len(g["slug"]), g["slug"]))
        target = group[0]
        for source in group[1:]:
            # Skip if source was already deleted by an earlier merge in this pass.
            still = con.execute("SELECT 1 FROM games WHERE slug=?", (source["slug"],)).fetchone()
            if still is None:
                continue
            merge_db_game(con, source["slug"], target["slug"])
            merges.append((source["slug"], target["slug"]))
            print(f"merged-game: {source['slug']} -> {target['slug']}")

    by_igdb: dict[int, list[dict[str, Any]]] = {}
    for game in games:
        igdb_id = game.get("igdb_id")
        if igdb_id is None:
            continue
        by_igdb.setdefault(int(igdb_id), []).append(game)
    for group in by_igdb.values():
        apply_group(group)

    games = list_db_games(con)
    by_title: dict[str, list[dict[str, Any]]] = {}
    for game in games:
        key = match_key(game.get("title") or "")
        if not key:
            continue
        by_title.setdefault(key, []).append(game)
    for group in by_title.values():
        apply_group(group)

    merges.extend(merge_dlc_duplicates(con))

    if merges:
        con.commit()
    return merges
