"""Run with: python3 -m unittest discover -s tests -p 'test_*.py'"""

from __future__ import annotations

import json
import sqlite3
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import release_guard as guard  # noqa: E402
from discover_recent import release_columns  # noqa: E402

PORT_RELEASES = {"pc": "2024-12-06", "mac": "2026-12-11"}


def make_db(slug: str, released_on: str, releases: dict) -> sqlite3.Connection:
    con = sqlite3.connect(":memory:")
    con.execute(
        """CREATE TABLE games (
               id INTEGER PRIMARY KEY, slug TEXT UNIQUE, title TEXT, platforms TEXT,
               released_on TEXT, release_year INTEGER, platform_releases TEXT,
               release_approx TEXT, platform_release_approx TEXT
           )"""
    )
    con.execute(
        "INSERT INTO games (slug, title, platforms, released_on, release_year, platform_releases) VALUES (?, ?, ?, ?, ?, ?)",
        (slug, slug, json.dumps(["pc", "mac"]), released_on, int(released_on[:4]), json.dumps(releases)),
    )
    return con


class KeepsStoredReleaseTests(unittest.TestCase):
    def test_later_1_0_date_does_not_replace_stored_early_access_day(self):
        self.assertTrue(guard.keeps_stored_release("2024-12-06", "2026-12-11", {"2024-12-06", "2026-12-11"}))

    def test_stored_day_that_is_not_a_known_release_can_be_replaced(self):
        self.assertFalse(guard.keeps_stored_release("2026-12-30", "2027-01-08", {"2024-12-06"}))

    def test_earlier_incoming_date_is_not_blocked_by_this_rule(self):
        # An earlier verified original day may still correct a wrong port date.
        self.assertFalse(guard.keeps_stored_release("2026-12-11", "2024-12-06", {"2026-12-11"}))

    def test_repair_moves_later_platform_date_to_earliest(self):
        self.assertEqual(
            guard.repaired_release_day("2026-12-11", PORT_RELEASES, "2026-12-23"), "2024-12-06"
        )

    def test_repair_skips_upcoming_and_non_platform_dates(self):
        self.assertIsNone(guard.repaired_release_day("2027-01-08", {"pc": "2026-11-13"}, "2026-12-23"))
        self.assertIsNone(guard.repaired_release_day("2025-09-25", {"pc": "2024-05-06"}, "2026-12-23"))


class ReleaseColumnsTests(unittest.TestCase):
    def test_issue_example_keeps_2024_when_igdb_moves_to_2026(self):
        con = make_db("path-of-exile-2", "2024-12-06", PORT_RELEASES)
        game = {
            "platforms": ["pc", "mac"],
            "released_on": "2026-12-11",
            "released_on_original": True,
            "platform_releases": {"mac": "2026-12-11"},
        }
        _platforms, released, year, _releases = release_columns(con, "path-of-exile-2", game)
        self.assertEqual(released, "2024-12-06")
        self.assertEqual(year, 2024)

    def test_verified_original_day_still_corrects_a_later_port_day(self):
        con = make_db("some-game", "2026-12-11", {"mac": "2026-12-11"})
        game = {
            "platforms": ["pc"],
            "released_on": "2024-12-06",
            "released_on_original": True,
            "platform_releases": {"pc": "2024-12-06"},
        }
        _platforms, released, year, _releases = release_columns(con, "some-game", game)
        self.assertEqual(released, "2024-12-06")
        self.assertEqual(year, 2024)


if __name__ == "__main__":
    unittest.main()
