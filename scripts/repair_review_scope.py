#!/usr/bin/env python3
"""Mark stored reviews that are not game reviews as not verifiable (issue #9).

Walks the stored reviews per outlet and applies review_scope.non_game_reason() to
each review URL. Matching rows get verifiable = 0. Nothing is deleted, so the
decision can be reversed. Run the score recompute afterwards (opening the
database with the Rust side recomputes scores).

    python3 scripts/repair_review_scope.py               # dry run, all outlets
    python3 scripts/repair_review_scope.py --outlets gamesradar --write
"""

from __future__ import annotations

import argparse
import sqlite3
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from review_scope import NON_GAME_RULES, non_game_reason  # noqa: E402

DB = ROOT / "sourcecritic.db"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--db", default=str(DB))
    parser.add_argument("--outlets", default="", help="Comma-separated outlet slugs (default: every rule)")
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()

    outlets = [s for s in args.outlets.split(",") if s] or sorted(NON_GAME_RULES)
    con = sqlite3.connect(args.db)
    con.row_factory = sqlite3.Row
    counts: Counter[str] = Counter()
    for outlet in outlets:
        rows = con.execute(
            """SELECT r.id, r.review_url, r.verifiable, r.content_ok, g.slug AS game_slug
               FROM reviews r
               JOIN outlets o ON o.id = r.outlet_id
               JOIN games g ON g.id = r.game_id
               WHERE o.slug = ? AND r.review_url IS NOT NULL""",
            (outlet,),
        ).fetchall()
        for row in rows:
            if non_game_reason(outlet, row["review_url"]) is None:
                continue
            if row["verifiable"] == 0 and row["content_ok"] == 0:
                counts[f"{outlet}: already not verifiable"] += 1
                continue
            print(f"  not-game {outlet} {row['game_slug']} {row['review_url']}")
            counts[f"{outlet}: marked not verifiable"] += 1
            if args.write:
                # content_ok = 0 too: validate_review_content re-derives verifiable
                # from content_ok, so verifiable alone would be reverted on the next run.
                con.execute(
                    "UPDATE reviews SET verifiable = 0, content_ok = 0 WHERE id = ?",
                    (row["id"],),
                )
    if args.write:
        con.commit()
    for key, value in sorted(counts.items()):
        print(f"{key}: {value}")
    print("write" if args.write else "dry run (pass --write to apply)")
    con.close()


if __name__ == "__main__":
    main()
