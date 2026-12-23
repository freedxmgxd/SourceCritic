"""Run with: python3 -m unittest discover -s tests -p 'test_*.py'"""

from __future__ import annotations

import gzip
import io
import sqlite3
import sys
import unittest
from contextlib import redirect_stdout
from datetime import date
from pathlib import Path
from unittest import mock
from urllib.error import HTTPError, URLError

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import pickup_outlet_reviews as pickup  # noqa: E402

FIXTURES = Path(__file__).resolve().parent / "fixtures"
THIEF_URL = (
    "https://www.gamespot.com/reviews/"
    "thief-the-dark-project-remastered-faithfully-restores-one-of-the-stealth-genres-progenitors/"
)
THIEF_SNAPSHOT = "https://web.archive.org/web/20261209195517/" + THIEF_URL
THIEF_RAW = "https://web.archive.org/web/20261209195517id_/" + THIEF_URL
GAMESPOT_FEED = "https://www.gamespot.com/feeds/reviews/"
GAMESPOT = {
    "slug": "gamespot",
    "name": "GameSpot",
    "domain": "gamespot.com",
    "feed": GAMESPOT_FEED,
    "scale_max": 10.0,
}
IGN = {
    "slug": "ign",
    "name": "IGN",
    "domain": "ign.com",
    "feed": "https://feeds.ign.com/ign/games-all",
    "scale_max": 10.0,
}
NO_REVIEW_PAGE = "<html><head><title>Some Game Review - GameSpot</title></head><body>No JSON-LD</body></html>"
CHALLENGE_PAGE = "<html><head><title>Just a moment...</title></head><body></body></html>"

SCHEMA = """
CREATE TABLE outlets (id INTEGER PRIMARY KEY, slug TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
    review_count INTEGER NOT NULL, mu REAL NOT NULL, sigma REAL NOT NULL,
    mu_prime REAL NOT NULL, sigma_prime REAL NOT NULL, country TEXT);
CREATE TABLE games (id INTEGER PRIMARY KEY, slug TEXT NOT NULL UNIQUE, title TEXT NOT NULL,
    cover_path TEXT, release_year INTEGER, platforms TEXT, agg_score REAL, simple_mean REAL,
    review_count INTEGER NOT NULL, synopsis TEXT, platform_years TEXT, released_on TEXT,
    hypes INTEGER NOT NULL DEFAULT 0, platform_releases TEXT, release_approx TEXT,
    platform_release_approx TEXT);
CREATE TABLE reviews (id INTEGER PRIMARY KEY, outlet_id INTEGER NOT NULL, game_id INTEGER NOT NULL,
    raw_score REAL, scale_max REAL, raw_score_norm REAL NOT NULL, z_score REAL NOT NULL,
    excerpt TEXT, review_url TEXT, reviewed_on TEXT, platforms TEXT, reviewer TEXT,
    archive_url TEXT, verifiable INTEGER NOT NULL DEFAULT 0, content_ok INTEGER NOT NULL DEFAULT 1);
"""


def http_error(url: str, code: int) -> HTTPError:
    return HTTPError(url, code, "Forbidden", {}, io.BytesIO(b"<title>Just a moment...</title>"))


def fake_fetch(pages: dict[str, bytes | Exception]):
    calls: list[str] = []

    def _fetch(url: str) -> bytes:
        calls.append(url)
        if url not in pages:
            raise AssertionError(f"unexpected fetch {url}")
        value = pages[url]
        if isinstance(value, Exception):
            raise value
        return value

    return _fetch, calls


def thief_page() -> bytes:
    return (FIXTURES / "gamespot_thief_wayback.html").read_bytes()


class OfflineTestCase(unittest.TestCase):
    def setUp(self) -> None:
        super().setUp()
        patches = [
            mock.patch.object(pickup, "WAYBACK_RETRY_DELAYS", (0.0,)),
            mock.patch.object(
                pickup, "wayback_redirect_fetch", side_effect=URLError(ConnectionRefusedError(111, "refused"))
            ),
        ]
        for patch in patches:
            patch.start()
            self.addCleanup(patch.stop)


class ReviewFromArticleTests(OfflineTestCase):
    def test_gamespot_403_falls_back_to_wayback_snapshot(self) -> None:
        fetch, calls = fake_fetch({THIEF_URL: http_error(THIEF_URL, 403), THIEF_RAW: thief_page()})
        with mock.patch.object(pickup, "fetch", fetch), mock.patch.object(
            pickup, "wayback_any", return_value=THIEF_SNAPSHOT
        ) as wayback:
            review = pickup.review_from_article(THIEF_URL, THIEF_URL, GAMESPOT)
        wayback.assert_called_once_with(THIEF_URL)
        self.assertEqual(calls, [THIEF_URL, THIEF_RAW])
        self.assertIsNotNone(review)
        self.assertEqual(review["score"], 80.0)
        self.assertEqual(review["raw_score"], 8.0)
        self.assertEqual(review["scale_max"], 10.0)
        self.assertEqual(review["url"], THIEF_URL)
        self.assertEqual(review["archive_url"], THIEF_SNAPSHOT)
        self.assertEqual(review["title"], "Thief: The Dark Project Remastered")

    def test_gzipped_snapshot_is_decompressed(self) -> None:
        fetch, _ = fake_fetch({THIEF_URL: http_error(THIEF_URL, 403), THIEF_RAW: gzip.compress(thief_page())})
        with mock.patch.object(pickup, "fetch", fetch), mock.patch.object(
            pickup, "wayback_any", return_value=THIEF_SNAPSHOT
        ):
            review = pickup.review_from_article(THIEF_URL, THIEF_URL, GAMESPOT)
        self.assertEqual(review["score"], 80.0)
        self.assertEqual(review["archive_url"], THIEF_SNAPSHOT)

    def test_lookup_apis_down_uses_wayback_redirect(self) -> None:
        fetch, calls = fake_fetch({THIEF_URL: http_error(THIEF_URL, 403)})
        with mock.patch.object(pickup, "fetch", fetch), mock.patch.object(
            pickup, "wayback_any", return_value=None
        ), mock.patch.object(
            pickup, "wayback_redirect_fetch", return_value=(THIEF_RAW, gzip.compress(thief_page()))
        ) as redirect:
            review = pickup.review_from_article(THIEF_URL, THIEF_URL, GAMESPOT)
        redirect.assert_called_once_with(THIEF_URL)
        self.assertEqual(calls, [THIEF_URL])
        self.assertEqual(review["score"], 80.0)
        self.assertEqual(review["url"], THIEF_URL)
        self.assertEqual(review["archive_url"], THIEF_SNAPSHOT)

    def test_redirect_to_other_page_is_not_a_snapshot(self) -> None:
        other = "https://web.archive.org/web/20261209195517id_/https://www.gamespot.com/reviews/"
        fetch, _ = fake_fetch({THIEF_URL: http_error(THIEF_URL, 403)})
        with mock.patch.object(pickup, "fetch", fetch), mock.patch.object(
            pickup, "wayback_any", return_value=None
        ), mock.patch.object(pickup, "wayback_redirect_fetch", return_value=(other, b"<html></html>")):
            with self.assertRaises(pickup.ArticleFetchError) as ctx:
                pickup.review_from_article(THIEF_URL, THIEF_URL, GAMESPOT)
        self.assertIn("no-snapshot", ctx.exception.detail)

    def test_wayback_is_retried_after_transient_failure(self) -> None:
        fetch, _ = fake_fetch({THIEF_URL: http_error(THIEF_URL, 403), THIEF_RAW: thief_page()})
        with mock.patch.object(pickup, "WAYBACK_RETRY_DELAYS", (0.0, 0.0)), mock.patch.object(
            pickup, "fetch", fetch
        ), mock.patch.object(pickup, "wayback_any", side_effect=[None, THIEF_SNAPSHOT]):
            review = pickup.review_from_article(THIEF_URL, THIEF_URL, GAMESPOT)
        self.assertEqual(review["archive_url"], THIEF_SNAPSHOT)

    def test_gamespot_challenge_page_falls_back(self) -> None:
        fetch, _ = fake_fetch({THIEF_URL: CHALLENGE_PAGE.encode(), THIEF_RAW: thief_page()})
        with mock.patch.object(pickup, "fetch", fetch), mock.patch.object(
            pickup, "wayback_any", return_value=THIEF_SNAPSHOT
        ):
            review = pickup.review_from_article(THIEF_URL, THIEF_URL, GAMESPOT)
        self.assertEqual(review["archive_url"], THIEF_SNAPSHOT)
        self.assertEqual(review["score"], 80.0)

    def test_gamespot_without_snapshot_raises_fetch_error(self) -> None:
        fetch, _ = fake_fetch({THIEF_URL: http_error(THIEF_URL, 403)})
        with mock.patch.object(pickup, "fetch", fetch), mock.patch.object(
            pickup, "wayback_any", return_value=None
        ):
            with self.assertRaises(pickup.ArticleFetchError) as ctx:
                pickup.review_from_article(THIEF_URL, THIEF_URL, GAMESPOT)
        self.assertIn("http-403", ctx.exception.detail)
        self.assertIn("no-snapshot", ctx.exception.detail)

    def test_gamespot_404_does_not_use_wayback(self) -> None:
        fetch, _ = fake_fetch({THIEF_URL: http_error(THIEF_URL, 404)})
        with mock.patch.object(pickup, "fetch", fetch), mock.patch.object(pickup, "wayback_any") as wayback:
            with self.assertRaises(pickup.ArticleFetchError):
                pickup.review_from_article(THIEF_URL, THIEF_URL, GAMESPOT)
        wayback.assert_not_called()

    def test_other_outlet_fetch_failure_never_uses_wayback(self) -> None:
        url = "https://www.ign.com/articles/some-game-review"
        fetch, calls = fake_fetch({url: http_error(url, 403)})
        with mock.patch.object(pickup, "fetch", fetch), mock.patch.object(pickup, "wayback_any") as wayback:
            with self.assertRaises(pickup.ArticleFetchError) as ctx:
                pickup.review_from_article(url, url, IGN)
        wayback.assert_not_called()
        self.assertEqual(calls, [url])
        self.assertEqual(ctx.exception.detail, "http-403")

    def test_other_outlet_keeps_short_item_name(self) -> None:
        review = pickup.review_from_html(thief_page().decode(), THIEF_URL, THIEF_URL, IGN)
        self.assertEqual(review["title"], "Thief")
        self.assertNotIn("archive_url", review)

    def test_downloaded_page_without_review_returns_none(self) -> None:
        fetch, _ = fake_fetch({THIEF_URL: NO_REVIEW_PAGE.encode()})
        with mock.patch.object(pickup, "fetch", fetch), mock.patch.object(pickup, "wayback_any") as wayback:
            self.assertIsNone(pickup.review_from_article(THIEF_URL, THIEF_URL, GAMESPOT))
        wayback.assert_not_called()


class HeadlineNameTests(unittest.TestCase):
    def test_prefers_longer_headline_name(self) -> None:
        self.assertEqual(
            pickup.prefer_headline_name("Thief", "Thief: The Dark Project Remastered"),
            "Thief: The Dark Project Remastered",
        )

    def test_keeps_item_name_when_headline_is_another_game(self) -> None:
        self.assertEqual(pickup.prefer_headline_name("Petit Planet", "Petit Planet"), "Petit Planet")
        self.assertEqual(pickup.prefer_headline_name("Thief", "Smile Thief"), "Thief")

    def test_headline_needs_review_keyword(self) -> None:
        html = "<title>Petit Planet Has A Universe Of Potential - GameSpot</title>"
        self.assertIsNone(pickup.headline_game_name(html))

    def test_wayback_raw_url(self) -> None:
        self.assertEqual(pickup.wayback_raw_url(THIEF_SNAPSHOT), THIEF_RAW)
        self.assertEqual(pickup.wayback_raw_url(THIEF_RAW), THIEF_RAW)


class PickupOutletTests(OfflineTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.con = sqlite3.connect(":memory:")
        self.con.executescript(SCHEMA)
        for slug, title in (
            ("thief-remastered", "Thief: The Dark Project Remastered"),
            ("thief-the-dark-project", "Thief: The Dark Project"),
            ("smile-thief", "Smile Thief"),
        ):
            self.con.execute(
                "INSERT INTO games (slug, title, review_count) VALUES (?, ?, 0)", (slug, title)
            )
        self.con.commit()
        self.games = [
            {"slug": slug, "title": title, "aliases": []}
            for slug, title in self.con.execute("SELECT slug, title FROM games")
        ]

    def tearDown(self) -> None:
        self.con.close()

    def run_pickup(self, outlet: dict, pages: dict, snapshot: str | None):
        fetch, _ = fake_fetch(pages)
        out = io.StringIO()
        with mock.patch.object(pickup, "fetch", fetch), mock.patch.object(
            pickup, "wayback_any", return_value=snapshot
        ), mock.patch.object(pickup, "metadata_for_title", return_value=None), redirect_stdout(out):
            found, added, reasons = pickup.pickup_outlet(
                self.con,
                outlet,
                days=14,
                today=date(2026, 12, 17),
                games=self.games,
                versions={},
                index={},
                new_games=set(),
            )
        return found, added, reasons, out.getvalue()

    def feed(self) -> bytes:
        return (FIXTURES / "gamespot_feed.xml").read_bytes()

    def test_gamespot_403_adds_review_from_snapshot(self) -> None:
        found, added, reasons, _ = self.run_pickup(
            GAMESPOT,
            {GAMESPOT_FEED: self.feed(), THIEF_URL: http_error(THIEF_URL, 403), THIEF_RAW: thief_page()},
            THIEF_SNAPSHOT,
        )
        self.assertEqual((found, added), (1, 1), reasons)
        row = self.con.execute(
            """SELECT g.slug, r.raw_score_norm, r.raw_score, r.scale_max, r.review_url, r.archive_url
               FROM reviews r JOIN games g ON g.id = r.game_id"""
        ).fetchall()
        self.assertEqual(
            [tuple(item) for item in row],
            [("thief-remastered", 80.0, 8.0, 10.0, THIEF_URL, THIEF_SNAPSHOT)],
        )

    def test_fetch_failure_without_snapshot_counts_fetch_failed(self) -> None:
        found, added, reasons, out = self.run_pickup(
            GAMESPOT, {GAMESPOT_FEED: self.feed(), THIEF_URL: http_error(THIEF_URL, 403)}, None
        )
        self.assertEqual((found, added), (1, 0))
        self.assertEqual(reasons["fetch-failed"], 1)
        self.assertEqual(reasons["no-jsonld"], 0)
        self.assertIn("http-403", out)

    def test_downloaded_page_without_review_counts_no_jsonld(self) -> None:
        found, added, reasons, _ = self.run_pickup(
            GAMESPOT, {GAMESPOT_FEED: self.feed(), THIEF_URL: NO_REVIEW_PAGE.encode()}, THIEF_SNAPSHOT
        )
        self.assertEqual((found, added), (1, 0))
        self.assertEqual(reasons["no-jsonld"], 1)
        self.assertEqual(reasons["fetch-failed"], 0)

    def test_other_outlet_fetch_failure_adds_nothing(self) -> None:
        feed_url = IGN["feed"]
        feed = self.feed()
        found, added, reasons, _ = self.run_pickup(
            IGN, {feed_url: feed, THIEF_URL: http_error(THIEF_URL, 403)}, THIEF_SNAPSHOT
        )
        self.assertEqual((found, added), (1, 0))
        self.assertEqual(reasons["fetch-failed"], 1)
        self.assertEqual(self.con.execute("SELECT count(*) FROM reviews").fetchone()[0], 0)


if __name__ == "__main__":
    unittest.main()
