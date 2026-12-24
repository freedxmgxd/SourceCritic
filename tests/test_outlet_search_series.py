"""Scrape-side guards for outlet review search (issue #15).

A PC Gamer search for "The Witcher IV" must not accept the 2007 "The Witcher"
review, a guessed URL must land on the requested slug, and search links are
matched by whole words only ("strike" must not match "superstrike").
"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))

from outlet_adapters import (  # noqa: E402
    _guess_landed,
    _score_link,
    _url_names_other_game,
)


class SeriesSearchTests(unittest.TestCase):
    def test_url_naming_other_entry_is_rejected(self):
        url = "https://www.pcgamer.com/games/the-witcher/the-witcher-review-2007/"
        self.assertTrue(_url_names_other_game("The Witcher IV", url))

    def test_original_title_url_is_kept(self):
        url = "https://www.pcgamer.com/games/the-witcher/the-witcher-review-2007/"
        self.assertFalse(_url_names_other_game("The Witcher", url))

    def test_sequel_review_is_kept_for_sequel(self):
        url = "https://www.pcgamer.com/hades-ii-review/"
        self.assertFalse(_url_names_other_game("Hades II", url))

    def test_whole_word_matching_rejects_substring_hits(self):
        # "superstrike" contains "strike" as a substring but not as a word.
        score = _score_link("Strike", "https://example.com/reviews/superstrike-review")
        self.assertLess(score, 0.75)

    def test_whole_word_matching_accepts_real_hits(self):
        score = _score_link("Sekiro", "https://example.com/reviews/sekiro-review")
        self.assertGreaterEqual(score, 0.75)

    def test_guess_must_land_on_requested_slug(self):
        self.assertTrue(_guess_landed("sekiro", "https://www.pcgamer.com/sekiro-review/"))
        # PC Gamer redirects unknown guesses to a similar article.
        self.assertFalse(
            _guess_landed("sekiro", "https://www.pcgamer.com/some-other-game-review/")
        )


if __name__ == "__main__":
    unittest.main()
