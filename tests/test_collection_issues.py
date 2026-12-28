"""Tests for collection issues #23, #25, #35, #36-#42."""

from __future__ import annotations

import json
import sqlite3
import sys
import tempfile
import unittest
from datetime import date
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import dlc_discovery  # noqa: E402
import outlet_sources as src  # noqa: E402
import pickup_outlet_reviews as pickup  # noqa: E402
import validate_review_content as vrc  # noqa: E402
from collect import KNOWN_FEEDS  # noqa: E402
from discover_recent import mentions, same_game, slug_hit  # noqa: E402
from game_identity import find_canonical_game  # noqa: E402
from review_scope import non_game_reason  # noqa: E402
from series_guard import wrong_series_entry  # noqa: E402

SCHEMA = """
CREATE TABLE outlets (id INTEGER PRIMARY KEY, slug TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
    review_count INTEGER NOT NULL, mu REAL NOT NULL, sigma REAL NOT NULL,
    mu_prime REAL NOT NULL, sigma_prime REAL NOT NULL, country TEXT);
CREATE TABLE games (id INTEGER PRIMARY KEY, slug TEXT NOT NULL UNIQUE, title TEXT NOT NULL,
    cover_path TEXT, release_year INTEGER, platforms TEXT, agg_score REAL, simple_mean REAL,
    review_count INTEGER NOT NULL, synopsis TEXT, platform_years TEXT, released_on TEXT,
    hypes INTEGER NOT NULL DEFAULT 0, platform_releases TEXT, release_approx TEXT,
    platform_release_approx TEXT, parent_slug TEXT);
CREATE TABLE reviews (id INTEGER PRIMARY KEY, outlet_id INTEGER NOT NULL, game_id INTEGER NOT NULL,
    raw_score REAL, scale_max REAL, raw_score_norm REAL NOT NULL, z_score REAL NOT NULL,
    excerpt TEXT, review_url TEXT, reviewed_on TEXT, platforms TEXT, reviewer TEXT,
    archive_url TEXT, verifiable INTEGER NOT NULL DEFAULT 0, content_ok INTEGER NOT NULL DEFAULT 1);
"""

GAMES = [
    {"id": 1, "slug": "dawn-of-war-iv", "title": "Warhammer 40,000: Dawn of War IV", "aliases": []},
    {"id": 2, "slug": "grand-theft-auto-vi", "title": "Grand Theft Auto VI", "aliases": []},
    {"id": 3, "slug": "final-fantasy-viii", "title": "Final Fantasy VIII", "aliases": []},
]


def ld(node: dict, extra: str = "", title: str = "") -> str:
    return f'<html><head><title>{title}</title><script type="application/ld+json">{json.dumps(node)}</script></head><body>{extra}</body></html>'


class NumeralMatchingTests(unittest.TestCase):
    def test_dawn_of_war_4_matches_iv(self):
        for title in ("Dawn of War 4", "Warhammer 40,000: Dawn of War 4"):
            hit = pickup.match_game(title, "https://example.com/x", GAMES, {}, {})
            self.assertEqual(hit["slug"], "dawn-of-war-iv")
            self.assertTrue(same_game(title, GAMES[0], {}))
            self.assertFalse(wrong_series_entry(title, "", GAMES[0]["title"]))

    def test_gta_6_matches_vi(self):
        for title in ("Grand Theft Auto 6", "GTA 6", "GTA VI"):
            hit = pickup.match_game(title, "https://example.com/x", GAMES, {}, {})
            self.assertEqual(hit["slug"], "grand-theft-auto-vi")
            self.assertTrue(mentions(title, GAMES[1]["title"]))
        self.assertTrue(slug_hit("https://www.tomsguide.com/gaming/gta-6-review", GAMES[1]))

    def test_different_series_entries_do_not_match(self):
        self.assertIsNone(find_canonical_game(GAMES, title="Final Fantasy VII"))
        self.assertIsNone(find_canonical_game(GAMES, title="Final Fantasy 7"))
        self.assertFalse(same_game("Final Fantasy VII", GAMES[2], {}))
        self.assertTrue(wrong_series_entry("Final Fantasy VII", "", "Final Fantasy VIII"))

    def test_validation_accepts_gta_abbreviation(self):
        self.assertTrue(vrc.about_game("Grand Theft Auto VI", {"titles": ["GTA 6 Review"], "reviewed": []}))
        self.assertFalse(vrc.about_game("Grand Theft Auto VI", {"titles": ["GTA 5 Review"], "reviewed": []}))


class OutletSourceTests(unittest.TestCase):
    def test_pc_gamer_feed_and_hardware_filter(self):
        self.assertEqual(KNOWN_FEEDS["pc-gamer"]["feed"], "https://www.pcgamer.com/feeds/articletype/review/")
        self.assertEqual(non_game_reason("pc-gamer", "https://www.pcgamer.com/hardware/gaming-mice/x-review/"), "not-game")
        self.assertEqual(non_game_reason("pc-gamer", "https://www.pcgamer.com/movies-tv/x-review/"), "not-game")
        self.assertIsNone(non_game_reason("pc-gamer", "https://www.pcgamer.com/games/rpg/queens-domain-review/"))

    def test_new_outlets_are_listed(self):
        slugs = {o["slug"] for o in pickup.outlet_entries(None)}
        for slug in ("easy-allies", "shacknews", "metro-gamecentral", "hobby-consolas",
                     "playstation-lifestyle", "fextralife", "tom-s-guide"):
            self.assertIn(slug, slugs)

    def test_easy_allies(self):
        html = (
            "<title>Easy Allies</title><h1>Review: <!-- -->Grand Theft Auto VI</h1><p>"
            "<strong>Written by Michael Huber</strong><br/><strong>Reviewed on PlayStation 5 Pro</strong><br/>"
            "<strong>Available on PlayStation 5 and Xbox Series X|S</strong><br/><br/>"
            "Grand Theft Auto VI is upon us. It is great.<br/><strong>Final Score: 10 / 10</strong></p>"
        )
        url = "https://easyallies.com/review/grand-theft-auto-vi"
        parsed = pickup.review_from_html(html, url, url, {"slug": "easy-allies", "name": "Easy Allies", "scale_max": 5})
        self.assertEqual(parsed["title"], "Grand Theft Auto VI")
        self.assertEqual((parsed["raw_score"], parsed["scale_max"], parsed["score"]), (10.0, 10.0, 100.0))
        self.assertEqual(parsed["author"], "Michael Huber")
        self.assertEqual(parsed["platforms"], ["ps5"])
        self.assertIsNone(parsed["date"])
        self.assertTrue(vrc.about_game("Grand Theft Auto VI", vrc.page_signals(html)))
        self.assertEqual(vrc.extract_page_score(html, "easy-allies"), 100.0)

    def test_shacknews(self):
        index = (
            '<a href="/article/151258/gta6-strategy-guide">g</a>'
            '<a href="http://www.shacknews.com/article/146142/hades-2-review-score">old</a>'
            '<a href="/article/151752/pokemon-pokopia-review-score">new</a>'
        )
        outlet = {"slug": "shacknews", "name": "Shacknews", "review_index": "https://www.shacknews.com/topic/review/", "scale_max": 10}
        items = src.review_index_items(outlet, lambda _u: index.encode())
        self.assertEqual([i["link"] for i in items], ["https://www.shacknews.com/article/151752/pokemon-pokopia-review-score"])
        node = {"@type": "Review", "itemReviewed": {"name": "Pokémon Pokopia"},
                "reviewRating": {"ratingValue": 8, "bestRating": 10},
                "url": "http://www.shacknews.com/article/151752/pokemon-pokopia-review-score",
                "datePublished": "2026-12-18", "author": {"name": "Donovan Erskine"}}
        url = "http://www.shacknews.com/article/151752/pokemon-pokopia-review-score"
        parsed = pickup.review_from_html(ld(node), url, url, outlet)
        self.assertEqual(parsed["score"], 80.0)
        self.assertTrue(parsed["url"].startswith("https://"))
        movie = ld(node, '<a href="/topic/movie-review/">Movie</a>')
        self.assertEqual(pickup.review_from_html(movie, url, url, outlet)["reject_reason"], "not-game")
        self.assertEqual(non_game_reason("shacknews", "https://www.shacknews.com/article/151670/turtle-beach-stealth-ultra-2-wireless-controller-review-score"), "not-game")

    def test_metro(self):
        self.assertEqual(src.candidate_rejection("metro-gamecentral", "https://metro.co.uk/a", "Best new mobile games – round-up"), "not-review")
        self.assertEqual(src.candidate_rejection("metro-gamecentral", "https://metro.co.uk/a", "Reader's Feature: my review"), "not-review")
        self.assertEqual(src.candidate_rejection("metro-gamecentral", "https://metro.co.uk/a", "Evercade Nexus review – a retro gaming handheld"), "not-game")
        node = {"@type": "Game", "name": "GTA 6", "review": {"@type": "Review", "reviewRating": {"ratingValue": 4.5, "bestRating": 5},
                "datePublished": "2026-11-27", "author": {"name": "David Jenkins"}}}
        url = "https://metro.co.uk/2026/11/27/gta-6-review-better-late-never-29819175/"
        parsed = pickup.review_from_html(ld(node, title="GTA 6 review – better late than never | Metro News"), url, url,
                                         {"slug": "metro-gamecentral", "name": "Metro GameCentral", "scale_max": 10})
        self.assertEqual(parsed["score"], 90.0)
        self.assertEqual(parsed["title"], "GTA 6")

    def test_hobby_consolas(self):
        url = "https://www.hobbyconsolas.com/videojuegos/analisis-queen-s-domain-x.html"
        self.assertIsNone(src.candidate_rejection("hobby-consolas", url, "Análisis de Queen's Domain: algo"))
        html = (
            '<meta property="article:published_time" content="2026-12-24T08:00:00+01:00">'
            '<meta name="author" content="David Rodríguez">'
            "<h1>Análisis de Queen's Domain: el último gran juego</h1>"
            '<p class="c-review-module__text-score"> Nota <span>92</span></p>'
        )
        outlet = {"slug": "hobby-consolas", "name": "Hobby Consolas", "scale_max": 10}
        parsed = pickup.review_from_html(html, url, url, outlet)
        self.assertEqual(parsed["title"], "Queen's Domain")
        self.assertEqual(parsed["score"], 92.0)
        self.assertEqual(parsed["author"], "David Rodríguez")
        self.assertEqual(src.hobby_consolas_title("Análisis de Hela: Of Mice & Magic, una preciosa sorpresa"), "Hela: Of Mice & Magic")
        self.assertIsNone(pickup.review_from_html("<h1>Análisis de Pulse, el auricular</h1>", url, url, outlet))

    def test_playstation_lifestyle(self):
        index = '<a href="/review/939293-grand-theft-auto-6-review-ps5">a</a><a href="/review/940368-rayman-review">b</a><a href="/news/1-x">c</a>'
        outlet = {"slug": "playstation-lifestyle", "review_index": "https://www.playstationlifestyle.net/review"}
        items = src.review_index_items(outlet, lambda _u: index.encode())
        self.assertEqual([i["link"] for i in items], [
            "https://www.playstationlifestyle.net/review/940368-rayman-review",
            "https://www.playstationlifestyle.net/review/939293-grand-theft-auto-6-review-ps5",
        ])

    def test_fextralife(self):
        url = "https://fextralife.com/gta-6-review-triumphant-return-to-vice-city/"
        html = (
            "<style>.fx-rating__container--rating{color:red}</style>"
            '<meta property="article:published_time" content="2026-12-01T08:36:42Z">'
            '<meta property="article:author" content="Luis Cano">'
            "<title>GTA 6 Review: Triumphant Return to Vice City</title>"
            '<span class="fx-rating__container--rating">9.1</span>'
        )
        outlet = {"slug": "fextralife", "name": "Fextralife", "scale_max": 100}
        parsed = pickup.review_from_html(html, url, url, outlet)
        self.assertEqual(parsed["title"], "GTA 6")
        self.assertEqual((parsed["raw_score"], parsed["scale_max"], parsed["score"]), (9.1, 10.0, 91.0))
        self.assertEqual(parsed["author"], "Luis Cano")
        self.assertEqual(src.candidate_rejection("fextralife", "https://fextralife.com/stellar-blade-switch-2-performance/", "x"), "not-review")
        self.assertIsNone(pickup.review_from_html("<style>.fx-rating__container--rating{}</style><title>Chair Review</title>", url, url, outlet))

    def test_toms_guide(self):
        url = "https://www.tomsguide.com/gaming/gta-6-review"
        node = {"@type": "Review", "reviewRating": {"ratingValue": "5", "bestRating": "5"}, "datePublished": "2026-11-24"}
        dfp = '<script>var dfp_config = {"keywords": "type_review,channel_gaming_software,GTA 6,grand theft auto vi"};</script>'
        outlet = {"slug": "tom-s-guide", "name": "Tom's Guide", "scale_max": 100}
        parsed = pickup.review_from_html(ld(node, dfp, "GTA 6 is a generational masterpiece — wow | Tom's Guide"), url, url, outlet)
        self.assertEqual(parsed["score"], 100.0)
        self.assertEqual(pickup.match_game(parsed["title"], url, GAMES, {}, {})["slug"], "grand-theft-auto-vi")
        hw = '<script>var dfp_config = {"keywords": "type_review,channel_gaming_hardware,Acer"};</script>'
        self.assertEqual(pickup.review_from_html(ld(node, hw, "Acer review"), url, url, outlet)["reject_reason"], "not-game")
        self.assertEqual(non_game_reason("tom-s-guide", "https://www.tomsguide.com/gaming/gaming-peripherals/sony-inzone-h9-ii-review"), "not-game")

    def test_index_respects_days_window(self):
        con = sqlite3.connect(":memory:")
        con.executescript(SCHEMA)
        con.execute("INSERT INTO games (slug, title, review_count) VALUES ('grand-theft-auto-vi', 'Grand Theft Auto VI', 0)")
        idx = "https://www.playstationlifestyle.net/review"
        url = "https://www.playstationlifestyle.net/review/939293-grand-theft-auto-6-review-ps5"
        node = {"@type": "Review", "itemReviewed": {"name": "Grand Theft Auto 6"},
                "reviewRating": {"ratingValue": 9, "bestRating": 10}, "datePublished": "2026-11-18"}
        pages = {idx: f'<a href="{url}">x</a>'.encode(), url: ld(node).encode()}
        outlet = {"slug": "playstation-lifestyle", "name": "PlayStation LifeStyle", "review_index": idx, "scale_max": 10}
        with mock.patch.object(pickup, "fetch", lambda u: pages[u]):
            found, added, reasons = pickup.pickup_outlet(
                con, outlet, days=14, today=date(2026, 12, 27), games=pickup.load_match_games(con),
                versions={}, index={}, new_games=set())
            self.assertEqual((found, added, reasons["old"]), (0, 0, 1))
            found, added, _ = pickup.pickup_outlet(
                con, outlet, days=45, today=date(2026, 12, 27), games=pickup.load_match_games(con),
                versions={}, index={}, new_games=set())
            self.assertEqual((found, added), (1, 1))
        con.close()


class DlcDiscoveryTests(unittest.TestCase):
    def test_creates_and_reuses_dlc_page(self):
        con = sqlite3.connect(":memory:")
        con.executescript(SCHEMA)
        con.execute("INSERT INTO games (slug, title, review_count) VALUES ('hollow-knight-silksong', 'Hollow Knight: Silksong', 0)")
        games = [{"id": 1, "slug": "hollow-knight-silksong", "title": "Hollow Knight: Silksong", "aliases": [], "igdb_id": 115289}]
        url = "https://www.nintendolife.com/reviews/nintendo-switch-2/hollow-knight-silksong-sea-of-sorrow"
        ctx = {"headline": "Review: Hollow Knight: Silksong - Sea Of Sorrow (Switch 2) - DLC Worth Plundering", "extra": [], "keywords": ["DLC"]}
        rows = [{"id": 999, "name": "Hollow Knight: Silksong - Sea of Sorrow", "slug": "hollow-knight-silksong-sea-of-sorrow",
                 "game_type": {"id": 2, "type": "expansion"}, "parent_game": {"id": 115289, "name": "Hollow Knight: Silksong"}}]
        self.assertEqual(dlc_discovery.select_igdb_dlc(rows, "Hollow Knight: Silksong - Sea Of Sorrow", games[0])["id"], 999)
        meta = {"igdb_id": 999, "igdb_slug": "hollow-knight-silksong-sea-of-sorrow", "title": rows[0]["name"],
                "platforms": ["switch-2"], "released_on": "2026-12-10", "released_on_original": True,
                "parent_igdb_id": 115289, "parent_title": "Hollow Knight: Silksong"}
        with tempfile.TemporaryDirectory() as tmp:
            catalog = Path(tmp) / "catalog.json"
            catalog.write_text(json.dumps({"games": {"hollow-knight-silksong": {"slug": "hollow-knight-silksong", "title": "Hollow Knight: Silksong", "igdb_id": 115289}}}))
            game, created = dlc_discovery.resolve_dlc_game(
                con, "Hollow Knight: Silksong - Sea Of Sorrow", url, games, ctx,
                catalog_path=catalog, outlet="nintendo-life", lookup=lambda *_: meta)
            self.assertTrue(created)
            self.assertEqual(game["slug"], "hollow-knight-silksong-sea-of-sorrow")
            parent = con.execute("SELECT parent_slug FROM games WHERE slug=?", (game["slug"],)).fetchone()[0]
            self.assertEqual(parent, "hollow-knight-silksong")
            again, created2 = dlc_discovery.resolve_dlc_game(
                con, "Hollow Knight Silksong Sea of Sorrow", url, games, ctx,
                catalog_path=catalog, outlet="hobby-consolas", lookup=lambda *_: None)
            self.assertFalse(created2)
            self.assertEqual(again["slug"], game["slug"])
            hit = pickup.match_game("Hollow Knight: Silksong - Sea Of Sorrow", url, games, {}, {}, dlc_context=ctx)
            self.assertEqual(hit["slug"], game["slug"])
        con.close()


class ValidationSignalTests(unittest.TestCase):
    def test_svg_titles_and_curly_apostrophes(self):
        html = (
            '<meta property="og:title" content="Baldur’s Gate 3 review">'
            "<svg><title>Arrow</title></svg>"
        )
        signals = vrc.page_signals(html)
        self.assertNotIn("Arrow", signals["titles"])
        self.assertTrue(vrc.about_game("Baldur's Gate 3", signals))

    def test_optional_v_numeral(self):
        title = "Metal Gear Solid V: Ground Zeroes"
        self.assertTrue(vrc.about_game(title, {"titles": ["Metal Gear Solid: Ground Zeroes review"]}))
        self.assertFalse(vrc.about_game(title, {"titles": ["Metal Gear Solid 4: Ground Zeroes review"]}))

    def test_igdb_update_type_counts_as_dlc(self):
        self.assertTrue(dlc_discovery.is_dlc_igdb_row({"game_type": {"id": 14, "type": "Update"}}))
        self.assertFalse(dlc_discovery.is_dlc_igdb_row({"game_type": {"id": 0, "type": "Main Game"}}))

    def test_dlc_tagline_is_trimmed(self):
        self.assertEqual(
            dlc_discovery.clean_dlc_title("Hollow Knight: Silksong - Sea Of Sorrow - DLC Worth Plundering"),
            "Hollow Knight: Silksong - Sea Of Sorrow",
        )


if __name__ == "__main__":
    unittest.main()
