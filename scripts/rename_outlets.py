#!/usr/bin/env python3
"""Rename outlets to bare official names and store country separately.

Applies an explicit rename map plus Metacritic-style `(Country)` / trailing
region token stripping into outlets.country. Updates SQLite, outlets.json, and
catalog_outlets.json.
"""

from __future__ import annotations

import argparse
import json
import re
import sqlite3
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from adapters import _OUTLET_COUNTRY_SUFFIX  # noqa: E402
from recover_review_urls import ensure_schema  # noqa: E402

DB = ROOT / "sourcecritic.db"
OUTLETS = ROOT / "data" / "outlets.json"
CATALOG = ROOT / "data" / "catalog_outlets.json"

# Explicit official renames: slug -> (bare_name, country_or_None)
RENAME_BY_SLUG: dict[str, tuple[str, str | None]] = {
    "edge-magazine": ("Edge", None),
    "games-master-uk": ("GamesMaster", "UK"),
    "games-tm": ("games™", None),
    "level-czech-republic": ("Level", "Czech Republic"),
    "pelit-finland": ("Pelit", "Finland"),
    "pelaaja-finland": ("Pelaaja", "Finland"),
    "maxi-consolas-portugal": ("Maxi Consolas", "Portugal"),
    "play-poland": ("Play", "Poland"),
    "pc-master-greece": ("PC Master", "Greece"),
    "playstation-the-official-magazine-us": ("Playstation: The Official Magazine", "US"),
    "gamepro-germany": ("GamePro", "Germany"),
    "360-gamer-magazine-uk": ("360 Gamer", "UK"),
    "game-hype-uk": ("Game Hype", "UK"),
    "gamereactor-uk": ("Gamereactor", "UK"),
    "ibtimes-uk": ("IBTimes", "UK"),
    "ign-uk": ("IGN", "UK"),
    "jolt-online-gaming-uk": ("Jolt Online Gaming", "UK"),
    "official-nintendo-magazine-uk": ("Official Nintendo Magazine", "UK"),
    "official-playstation-2-magazine-uk": ("Official Playstation 2 Magazine", "UK"),
    "official-xbox-magazine-uk": ("Official Xbox Magazine", "UK"),
    "otaku-gamers-uk": ("Otaku Gamers", "UK"),
    "pc-gamer-uk": ("PC Gamer", "UK"),
    "pc-zone-uk": ("PC Zone", "UK"),
    "psm2-magazine-uk": ("PSM2", "UK"),
    "psm3-magazine-uk": ("PSM3", "UK"),
    "psw-magazine-uk": ("PSW", "UK"),
    "play-uk": ("Play", "UK"),
    "playstation-official-magazine-uk": ("Playstation Official Magazine", "UK"),
    "playstation-official-magazine-australia": (
        "Playstation Official Magazine",
        "Australia",
    ),
    "pocket-gamer-uk": ("Pocket Gamer", "UK"),
    "pure-magazine-uk": ("Pure", "UK"),
    "rapid-reviews-uk": ("Rapid Reviews", "UK"),
    "wired-uk": ("Wired", "UK"),
    "x-one-magazine-uk": ("X-ONE", "UK"),
    "xbox-one-uk": ("Xbox One", "UK"),
    "xbox-world-360-magazine-uk": ("Xbox World 360", "UK"),
    "n-revolution-magazine-uk": ("n-Revolution", "UK"),
    "official-playstation-magazine-benelux": (
        "Official PlayStation Magazine",
        "Benelux",
    ),
}

# Trailing region tokens not wrapped in parentheses.
_TRAILING_REGION = re.compile(
    r"\s+(UK|US|USA|Australia|Germany|France|Spain|Italy|Brazil|Japan|Canada)\s*$",
    re.I,
)
_MAGAZINE = re.compile(r"\s+Magazine\s*$", re.I)


def split_country(name: str) -> tuple[str, str | None]:
    match = _OUTLET_COUNTRY_SUFFIX.search(name)
    if match:
        country = match.group(0).strip().strip("()")
        bare = _OUTLET_COUNTRY_SUFFIX.sub("", name).strip() or name.strip()
        return bare, country
    match = _TRAILING_REGION.search(name)
    if match:
        country = match.group(1)
        if country.upper() == "USA":
            country = "US"
        bare = _TRAILING_REGION.sub("", name).strip()
        return bare, country
    return name.strip(), None


def resolve(slug: str, name: str) -> tuple[str, str | None]:
    if slug in RENAME_BY_SLUG:
        return RENAME_BY_SLUG[slug]
    bare, country = split_country(name)
    # Drop redundant "Magazine" when the brand is clearer without it and we
    # already special-case Edge; leave other * Magazine titles alone unless
    # country was stripped from a UK/US style suffix above.
    if slug == "edge-magazine":
        return "Edge", country
    return bare, country


def apply_json(path: Path, write: bool) -> int:
    data = json.loads(path.read_text(encoding="utf-8"))
    changed = 0
    if path.name == "outlets.json":
        rows = data.get("outlets") or []
        for row in rows:
            slug = row.get("slug") or ""
            name = row.get("name") or ""
            new_name, country = resolve(slug, name)
            if new_name != name or (country and row.get("country") != country):
                changed += 1
            row["name"] = new_name
            if country:
                row["country"] = country
            elif "country" in row and not row["country"]:
                row.pop("country", None)
    else:
        outlets = data.get("outlets") or {}
        for slug, row in outlets.items():
            if not isinstance(row, dict):
                continue
            name = row.get("name") or ""
            new_name, country = resolve(slug, name)
            if new_name != name or (country and row.get("country") != country):
                changed += 1
            row["name"] = new_name
            if country:
                row["country"] = country
    if write:
        path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return changed


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()

    db = sqlite3.connect(DB, timeout=60)
    ensure_schema(db)
    rows = db.execute("SELECT id, slug, name, country FROM outlets").fetchall()
    db_changed = 0
    for oid, slug, name, old_country in rows:
        new_name, country = resolve(slug, name)
        if new_name == name and (country or None) == (old_country or None):
            continue
        db_changed += 1
        if not args.write:
            print(f"{slug}: {name!r} -> {new_name!r} country={country!r}")
            continue
        db.execute(
            "UPDATE outlets SET name = ?, country = ? WHERE id = ?",
            (new_name, country, oid),
        )
    if args.write:
        db.commit()
    db.close()

    outlets_n = apply_json(OUTLETS, args.write)
    catalog_n = apply_json(CATALOG, args.write)
    print(
        f"db={db_changed} outlets.json={outlets_n} catalog={catalog_n} write={args.write}",
        flush=True,
    )


if __name__ == "__main__":
    main()
