"""Run with: python3 -m unittest discover -s tests -p 'test_*.py'"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import review_scope as scope  # noqa: E402
from discover_recent import reviewed_title  # noqa: E402
from validate_review_content import dlc_scope_mismatch  # noqa: E402

NL_URL = "https://www.nintendolife.com/reviews/nintendo-switch-2/hollow-knight-silksong-sea-of-sorrow"
NL_HEAD = "Hollow Knight: Silksong - Sea of Sorrow Review (Switch 2) | Nintendo Life"
NL_KEYWORDS = [
    "Hollow Knight: Silksong - Sea of Sorrow",
    "Nintendo Switch 2",
    "Nintendo",
    "Mini Review",
    "Reviews",
    "DLC",
]
IGN_URL = "https://ign.com/articles/ghost-of-yotei-dlc-review-echoes-of-sekigahara-and-most-wanted"
IGN_HEAD = "Ghost of Yotei: Echoes of Sekigahara and Most Wanted Review"


class ReviewedTitleTests(unittest.TestCase):
    def test_nintendo_life_keeps_subtitle_after_dash(self):
        # Only the id is present, so the title comes from the <title> tag.
        node = {"@type": "Review", "itemReviewed": {"@id": "https://x/games/hollow-knight-silksong-sea-of-sorrow#videogame"}}
        html = f"<title>{NL_HEAD}</title>"
        self.assertEqual(
            reviewed_title(node, html, NL_URL, site_names=("Nintendo Life",)),
            "Hollow Knight: Silksong - Sea of Sorrow",
        )

    def test_site_suffix_and_review_word_are_removed(self):
        self.assertEqual(reviewed_title({}, "<title>Fallout 4 review (PC) | Rock Paper Shotgun</title>", "u"), "Fallout 4")

    def test_leading_review_label_is_removed(self):
        self.assertEqual(reviewed_title({}, "<title>Review: Starfield | IGN</title>", "u", site_names=("IGN",)), "Starfield")

    def test_outlet_name_after_dash_is_removed(self):
        self.assertEqual(reviewed_title({}, "<title>Starfield - IGN</title>", "u", site_names=("IGN",)), "Starfield")

    def test_item_name_without_review_word_is_used_as_is(self):
        node = {"itemReviewed": {"name": "Ghost of Yotei"}}
        self.assertEqual(reviewed_title(node, "", "u"), "Ghost of Yotei")


class DlcScopeTests(unittest.TestCase):
    def test_silksong_dlc_review_does_not_count_on_base_game(self):
        title = reviewed_title({}, f"<title>{NL_HEAD}</title>", NL_URL, site_names=("Nintendo Life",))
        context = {"headline": NL_HEAD, "extra": [], "keywords": NL_KEYWORDS}
        self.assertTrue(scope.blocks_with_context("Hollow Knight: Silksong", title, NL_URL, context))

    def test_ghost_of_yotei_dlc_review_does_not_count_on_base_game(self):
        context = {"headline": IGN_HEAD, "extra": [], "keywords": []}
        self.assertTrue(
            scope.blocks_with_context("Ghost of Yotei", "Ghost of Yotei: Complete Edition", IGN_URL, context)
        )

    def test_base_game_review_is_not_blocked(self):
        context = {"headline": "Ghost of Yotei Review", "extra": [], "keywords": ["DLC"]}
        self.assertFalse(
            scope.blocks_with_context(
                "Ghost of Yotei", "Ghost of Yotei", "https://example.com/reviews/ghost-of-yotei", context
            )
        )

    def test_complete_edition_review_is_not_treated_as_dlc(self):
        context = {"headline": "Ghost of Yotei Complete Edition Review", "extra": [], "keywords": []}
        self.assertFalse(
            scope.blocks_with_context(
                "Ghost of Yotei",
                "Ghost of Yotei: Complete Edition",
                "https://example.com/reviews/ghost-of-yotei-complete-edition",
                context,
            )
        )

    def test_dlc_with_its_own_catalog_page_still_matches_that_page(self):
        dlc = "Pokemon Pokopia Expansion Pass - Part 1: Bubbly Basin"
        self.assertFalse(scope.blocks_with_context(dlc, dlc, "https://example.com/expansion-pass-review", {}))

    def test_title_containing_dlc_word_is_not_blocked_on_its_own_page(self):
        self.assertFalse(
            scope.blocks_with_context("Elden Ring DLC Guide Game", "Elden Ring DLC Guide Game", "https://x/dlc-review", {})
        )

    def test_keywords_alone_do_not_block_an_exact_title(self):
        context = {"headline": "", "extra": [], "keywords": ["DLC"]}
        self.assertFalse(scope.blocks_with_context("Hollow Knight: Silksong", "Hollow Knight: Silksong", NL_URL, context))

    def test_validation_flags_dlc_page_for_base_game(self):
        signals = {"titles": [NL_HEAD], "reviewed": [], "keywords": NL_KEYWORDS}
        self.assertTrue(dlc_scope_mismatch("Hollow Knight: Silksong", NL_URL, signals))

    def test_validation_keeps_base_game_page(self):
        signals = {"titles": ["Hollow Knight: Silksong Review | Nintendo Life"], "reviewed": [], "keywords": ["Reviews"]}
        self.assertFalse(
            dlc_scope_mismatch("Hollow Knight: Silksong", "https://www.nintendolife.com/reviews/hollow-knight-silksong", signals)
        )


class NonGameTests(unittest.TestCase):
    def test_gamesradar_movie_and_show_reviews_are_rejected(self):
        for url in [
            "https://gamesradar.com/entertainment/sci-fi-movies/masters-of-the-universe-review",
            "https://www.gamesradar.com/entertainment/animation-movies/super-mario-galaxy-movie-review/",
            "https://www.gamesradar.com/entertainment/animation-shows/splinter-cell-deathwatch-review/",
            "https://www.gamesradar.com/entertainment/horror-shows/crystal-lake-review/",
        ]:
            with self.subTest(url=url):
                self.assertEqual(scope.non_game_reason("gamesradar", url), "not-game")

    def test_gamesradar_game_review_is_accepted(self):
        url = "https://www.gamesradar.com/games/metroid/metroid-prime-4-beyond-review/"
        self.assertIsNone(scope.non_game_reason("gamesradar", url))

    def test_movie_article_section_rejects_under_entertainment(self):
        self.assertEqual(
            scope.non_game_reason("gamesradar", "https://www.gamesradar.com/entertainment/x-review/", "Sci-Fi Movies"),
            "not-game",
        )

    def test_filter_is_outlet_specific(self):
        url = "https://www.washingtonpost.com/entertainment/video-games/some-review/"
        self.assertIsNone(scope.non_game_reason("washington-post", url))
        self.assertIsNone(scope.non_game_reason("gamesradar", "https://www.gamesradar.com/entertainment/video-games/x-review/"))

    def test_article_section_meta_is_read(self):
        html = '<meta property="article:section" content="Sci-Fi Movies">'
        self.assertEqual(scope.article_section(html), "Sci-Fi Movies")
        self.assertIsNone(scope.article_section("<html></html>"))


class DlcHeadlineVariantTests(unittest.TestCase):
    """Issue #8 follow-up: accents and the French "TEST" label broke the base-title prefix check."""

    def test_accented_base_title_still_matches_the_prefix(self):
        self.assertTrue(
            scope.blocks_base_game(
                "Ghost of Yotei",
                "Ghost of Yōtei: Echi di Sekigahara, la recensione del DLC narrativo",
                None,
            )
        )

    def test_leading_test_label_is_dropped_before_the_prefix_check(self):
        self.assertTrue(
            scope.blocks_base_game(
                "Ghost of Yotei",
                "TEST Ghost of Yotei : avec Échos de Sekigahara, un DLC maîtrisé",
                None,
            )
        )

    def test_base_game_headline_with_accent_or_label_is_not_blocked(self):
        self.assertFalse(scope.blocks_base_game("Pokémon Pokopia", "Pokémon Pokopia", None))
        self.assertFalse(scope.blocks_base_game("Ghost of Yotei", "TEST Ghost of Yotei", None))
        self.assertFalse(
            scope.blocks_base_game("Hollow Knight: Silksong", "Hollow Knight: Silksong, la recensione", None)
        )

    def test_test_word_mid_title_is_not_a_label(self):
        self.assertEqual(scope._title_words("Test Drive Unlimited"), "test drive unlimited")


if __name__ == "__main__":
    unittest.main()
