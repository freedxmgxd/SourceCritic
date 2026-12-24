"""Run with: python3 -m unittest discover -s tests -p 'test_*.py'"""

from __future__ import annotations

import sys
import unittest
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from series_guard import different_series_entry, review_year, wrong_series_entry  # noqa: E402

TODAY = date(2026, 12, 24)
WITCHER_2007 = "https://www.pcgamer.com/games/the-witcher/the-witcher-review-2007/"


class SeriesGuardTests(unittest.TestCase):
    def test_original_review_does_not_attach_to_numbered_sequel(self) -> None:
        self.assertTrue(different_series_entry("The Witcher", "The Witcher IV"))
        self.assertTrue(different_series_entry("Mafia II", "Mafia"))
        self.assertTrue(different_series_entry("FIFA 23", "FIFA 24"))
        self.assertTrue(
            wrong_series_entry(
                "The Witcher", WITCHER_2007, "The Witcher IV", release_approx="2028", today=TODAY
            )
        )

    def test_same_entry_with_other_spellings_still_matches(self) -> None:
        self.assertFalse(different_series_entry("The Witcher 3: Wild Hunt", "The Witcher III: Wild Hunt"))
        self.assertFalse(different_series_entry("The Last of Us Part 2", "The Last of Us Part II"))
        self.assertFalse(
            different_series_entry("The Witcher 3: Wild Hunt - Remastered", "The Witcher 3: Wild Hunt")
        )
        self.assertFalse(different_series_entry("Reigns: The Witcher", "Gwent: The Witcher Card Game"))
        self.assertFalse(different_series_entry("Hades", "Hades"))

    def test_old_review_year_rejects_only_unreleased_games(self) -> None:
        self.assertEqual(review_year(WITCHER_2007), 2007)
        self.assertTrue(
            wrong_series_entry("Witcher", WITCHER_2007, "Witcher", release_approx="2028", today=TODAY)
        )
        # Early access / re-release: a released game keeps its older reviews.
        self.assertFalse(
            wrong_series_entry(
                "Path of Exile 2",
                "https://example.com/2024/12/path-of-exile-2-review",
                "Path of Exile 2",
                released_on="2026-04-01",
                today=TODAY,
            )
        )
        # A year in the title is not the review date.
        self.assertFalse(
            wrong_series_entry(
                "Cyberpunk 2077",
                "https://example.com/cyberpunk-2077-review",
                "Cyberpunk 2077",
                release_approx="2077",
                today=TODAY,
            )
        )
        self.assertFalse(
            wrong_series_entry(
                "Upcoming Game",
                "https://example.com/2026/12/upcoming-game-review",
                "Upcoming Game",
                released_on="2027-03-01",
                today=TODAY,
            )
        )


if __name__ == "__main__":
    unittest.main()
