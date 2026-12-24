#!/usr/bin/env python3
"""One-time repair: a released_on later than the game's earliest platform date (issue #10).

Path of Exile 2 is the example: platform_releases has pc/ps5/xbox at 2024-12-06, but
IGDB moved first_release_date to the 1.0 launch on 2026-12-11. The stored released_on
and release_year move back to the earliest day-precision platform date. Each repaired
slug is printed. Nothing else changes.

    python3 scripts/repair_release_dates.py              # dry run
    python3 scripts/repair_release_dates.py --write
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from datetime import date  # noqa: E402

from release_guard import repaired_release_day  # noqa: E402

DB = ROOT / "sourcecritic.db"
CATALOG = ROOT / "data" / "catalog_games.json"
TODAY = date.today().isoformat()


def repair_database(con: sqlite3.Connection, write: bool) -> dict[str, str]:
    repaired: dict[str, str] = {}
    rows = con.execute("SELECT slug, released_on, platform_releases FROM games").fetchall()
    for slug, released_on, platform_releases in rows:
        new_day = repaired_release_day(released_on, platform_releases, TODAY)
        if not new_day:
            continue
        repaired[slug] = f"{released_on} -> {new_day}"
        if write:
            con.execute(
                "UPDATE games SET released_on = ?, release_year = ? WHERE slug = ?",
                (new_day, int(new_day[:4]), slug),
            )
    return repaired


def repair_catalog(con: sqlite3.Connection, write: bool) -> dict[str, str]:
    if not CATALOG.exists():
        return {}
    catalog = json.loads(CATALOG.read_text(encoding="utf-8"))
    games = catalog.get("games", catalog)
    releases = {
        slug: platform_releases
        for slug, platform_releases in con.execute("SELECT slug, platform_releases FROM games")
    }
    repaired: dict[str, str] = {}
    for slug, entry in games.items():
        if not isinstance(entry, dict):
            continue
        new_day = repaired_release_day(entry.get("released_on"), releases.get(slug), TODAY)
        if not new_day:
            continue
        repaired[slug] = f"{entry.get('released_on')} -> {new_day}"
        if write:
            entry["released_on"] = new_day
            entry["release_year"] = int(new_day[:4])
    if write and repaired:
        CATALOG.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    return repaired


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--db", default=str(DB))
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()

    con = sqlite3.connect(args.db)
    db_fixed = repair_database(con, args.write)
    catalog_fixed = repair_catalog(con, args.write)
    if args.write:
        con.commit()
    con.close()

    for slug, change in sorted(db_fixed.items()):
        print(f"db      {slug}: {change}")
    for slug, change in sorted(catalog_fixed.items()):
        print(f"catalog {slug}: {change}")
    print(f"db repaired={len(db_fixed)} catalog repaired={len(catalog_fixed)} "
          f"{'write' if args.write else 'dry run (pass --write to apply)'}")


if __name__ == "__main__":
    main()
