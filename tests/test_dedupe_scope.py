import sqlite3
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))

import dedupe_reviews as dedupe  # noqa: E402


LONG_TEXT = (
    "Rockstar has delivered a sprawling open world with characters worth caring about "
    "and a city that feels alive in every corner of its map."
)


def make_db() -> sqlite3.Connection:
    con = sqlite3.connect(":memory:")
    con.row_factory = sqlite3.Row
    con.executescript(
        """
        CREATE TABLE outlets (id INTEGER PRIMARY KEY, slug TEXT UNIQUE, name TEXT);
        CREATE TABLE games (id INTEGER PRIMARY KEY, slug TEXT UNIQUE);
        CREATE TABLE reviews (
            id INTEGER PRIMARY KEY,
            outlet_id INTEGER NOT NULL REFERENCES outlets(id),
            game_id INTEGER NOT NULL REFERENCES games(id),
            raw_score REAL,
            scale_max REAL,
            raw_score_norm REAL NOT NULL,
            z_score REAL NOT NULL DEFAULT 0,
            excerpt TEXT,
            review_url TEXT,
            reviewed_on TEXT,
            platforms TEXT,
            reviewer TEXT
        );
        """
    )
    return con


def add_outlet(con, oid, slug, name=None):
    con.execute("INSERT INTO outlets (id, slug, name) VALUES (?, ?, ?)", (oid, slug, name or slug))


def add_game(con, gid, slug):
    con.execute("INSERT INTO games (id, slug) VALUES (?, ?)", (gid, slug))


def add_review(con, rid, oid, gid, score, url, excerpt=None, reviewer=None):
    con.execute(
        """INSERT INTO reviews (id, outlet_id, game_id, raw_score, scale_max, raw_score_norm,
                                excerpt, review_url, reviewer)
           VALUES (?, ?, ?, ?, 100, ?, ?, ?, ?)""",
        (rid, oid, gid, score, score, excerpt, url, reviewer),
    )


def review_urls(con, game_slug):
    return sorted(
        (row[0], row[1])
        for row in con.execute(
            """SELECT o.slug, r.review_url FROM reviews r
               JOIN outlets o ON o.id = r.outlet_id
               JOIN games g ON g.id = r.game_id
               WHERE g.slug = ? ORDER BY o.slug, r.review_url""",
            (game_slug,),
        )
    )


class UrlNormalizationTests(unittest.TestCase):
    def test_ign_dated_legacy_url_collapses_with_current_url(self):
        # Issue #16: IGN republished the Dragon Age: Origins - Awakening review.
        dated = dedupe.dedupe_key(
            "ign",
            "https://ign.com/articles/2010/03/17/dragon-age-origins-awakening-review",
            85,
            None,
        )
        current = dedupe.dedupe_key(
            "ign",
            "https://www.ign.com/articles/dragon-age-origins-awakening-review",
            85,
            None,
        )
        self.assertEqual(dated, current)

    def test_ign_different_articles_stay_separate(self):
        # BioShock Infinite has a PC review and a console review; different slugs.
        pc = dedupe.dedupe_key("ign", "https://ign.com/articles/2013/03/22/bioshock-infinite-pc-review", 95, None)
        console = dedupe.dedupe_key(
            "ign", "https://www.ign.com/articles/bioshock-infinite-xbox-360ps3-review", 94, None
        )
        self.assertNotEqual(pc, console)

    def test_gamer_no_article_id_pair_collapses(self):
        a = dedupe.dedupe_key(
            "gamer-no",
            "https://www.gamer.no/artikler/rockstar-har-gjort-det-igjen/521326",
            90,
            None,
        )
        b = dedupe.dedupe_key(
            "gamer-no",
            "https://gamer.no/artikler/embargo-18-november-1200-rockstar-har-gjort-det-igjen/521326",
            90,
            None,
        )
        self.assertEqual(a, b)

    def test_acegamez_live_and_wayback_collapse(self):
        live = dedupe.dedupe_key(
            "acegamez",
            "http://acegamez.co.uk:80/reviews_x360/Grand_Theft_Auto_IV_X360.htm",
            80,
            None,
        )
        wayback = dedupe.dedupe_key(
            "acegamez",
            "https://web.archive.org/web/20090628221912/http://acegamez.co.uk:80/reviews_x360/Grand_Theft_Auto_IV_X360.htm",
            80,
            None,
        )
        self.assertEqual(live, wayback)

    def test_eurogamer_regional_hosts_stay_separate(self):
        net = dedupe.canonical_outlet_for_url("eurogamer", "https://eurogamer.net/articles/x-review")
        de = dedupe.canonical_outlet_for_url("eurogamer", "https://eurogamer.de/x-test")
        es = dedupe.canonical_outlet_for_url("eurogamer", "https://eurogamer.es/articles/x-analisis")
        self.assertEqual(net, "eurogamer")
        self.assertNotEqual(de, net)
        self.assertNotEqual(es, net)
        self.assertNotEqual(de, es)

    def test_outlet_aliases_map_to_one_slug(self):
        self.assertEqual(dedupe.canonicalize_outlet_slug("uagna-it"), "uagna")
        self.assertEqual(dedupe.canonicalize_outlet_slug("the-outerhaven-productions"), "the-outerhaven")
        self.assertEqual(dedupe.canonicalize_outlet_slug("eurogamer-pt"), "eurogamer-portugal")

    def test_self_check_still_passes(self):
        dedupe.self_check()


class ContentKeyTests(unittest.TestCase):
    def test_score_alone_never_matches(self):
        self.assertIsNone(dedupe.content_key("outlet", "short", 90))
        self.assertIsNone(dedupe.content_key("outlet", None, 90))

    def test_long_identical_excerpt_matches(self):
        a = dedupe.content_key("the-outerhaven", LONG_TEXT, 100)
        b = dedupe.content_key("the-outerhaven-productions", LONG_TEXT + "  ", 100)
        self.assertIsNotNone(a)
        self.assertEqual(a, b)

    def test_different_score_does_not_match(self):
        self.assertNotEqual(
            dedupe.content_key("outlet", LONG_TEXT, 80),
            dedupe.content_key("outlet", LONG_TEXT, 90),
        )


class DedupeDatabaseTests(unittest.TestCase):
    def test_same_outlet_same_url_keeps_one_row(self):
        con = make_db()
        add_outlet(con, 1, "gamepro")
        add_outlet(con, 2, "gamepro-germany")
        add_game(con, 10, "grand-theft-auto-vi")
        url = "https://gamepro.de/artikel/gta-6-test,3463144.html"
        add_review(con, 1, 1, 10, 90, url)
        add_review(con, 2, 2, 10, 90, url)
        dedupe.dedupe_database(con)
        self.assertEqual(review_urls(con, "grand-theft-auto-vi"), [("gamepro-germany", url)])

    def test_gamer_no_pair_collapses_in_database(self):
        con = make_db()
        add_outlet(con, 1, "gamer-no")
        add_game(con, 10, "grand-theft-auto-vi")
        add_review(con, 1, 1, 10, 90, "https://www.gamer.no/artikler/rockstar-har-gjort-det-igjen/521326")
        add_review(
            con,
            2,
            1,
            10,
            90,
            "https://gamer.no/artikler/embargo-18-november-1200-rockstar-har-gjort-det-igjen/521326",
        )
        dedupe.dedupe_database(con)
        self.assertEqual(len(review_urls(con, "grand-theft-auto-vi")), 1)

    def test_regional_eurogamer_rows_are_not_merged(self):
        con = make_db()
        add_outlet(con, 1, "eurogamer")
        add_outlet(con, 2, "eurogamer-spain")
        add_game(con, 10, "super-mario-galaxy-2")
        add_review(con, 1, 1, 10, 90, "https://eurogamer.net/articles/super-mario-galaxy-2-review")
        add_review(con, 2, 2, 10, 90, "https://eurogamer.es/articles/super-mario-galaxy-2-analisis")
        dedupe.dedupe_database(con)
        self.assertEqual(len(review_urls(con, "super-mario-galaxy-2")), 2)

    def test_two_urls_same_outlet_same_score_different_text_stay_separate(self):
        con = make_db()
        add_outlet(con, 1, "the-outerhaven")
        add_game(con, 10, "path-of-exile-2")
        add_review(con, 1, 1, 10, 100, "https://www.theouterhaven.net/a-review/", excerpt="First article text.")
        add_review(con, 2, 1, 10, 100, "https://www.theouterhaven.net/b-review/", excerpt="Second article text.")
        dedupe.dedupe_database(con)
        self.assertEqual(len(review_urls(con, "path-of-exile-2")), 2)

    def test_same_long_excerpt_same_outlet_collapses(self):
        con = make_db()
        add_outlet(con, 1, "the-outerhaven")
        add_outlet(con, 2, "the-outerhaven-productions")
        add_game(con, 10, "path-of-exile-2")
        add_review(con, 1, 1, 10, 100, "https://www.theouterhaven.net/path-of-exile-2-early-review/", excerpt=LONG_TEXT)
        add_review(con, 2, 2, 10, 100, "https://theouterhaven.net/2024/12/path-of-exile-2-early-access-review", excerpt=LONG_TEXT)
        dedupe.dedupe_database(con)
        rows = review_urls(con, "path-of-exile-2")
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0][0], "the-outerhaven")

    def test_shared_boilerplate_excerpt_does_not_collapse_across_games(self):
        con = make_db()
        add_outlet(con, 1, "gamesradar")
        add_game(con, 10, "game-a")
        add_game(con, 11, "game-b")
        footer = "The latest Review, reviews, breaking news, comment, reviews and features from the experts at GamesRadar+"
        add_review(con, 1, 1, 10, 80, "https://www.gamesradar.com/a/review/", excerpt=footer)
        add_review(con, 2, 1, 10, 80, "https://www.gamesradar.com/a/review2/", excerpt=footer)
        add_review(con, 3, 1, 11, 80, "https://www.gamesradar.com/b/review/", excerpt=footer)
        dedupe.dedupe_database(con)
        # Within game-a the two rows have different URLs and only boilerplate text in common.
        self.assertEqual(len(review_urls(con, "game-a")), 2)
        self.assertEqual(len(review_urls(con, "game-b")), 1)

    def test_running_dedupe_twice_changes_nothing(self):
        con = make_db()
        add_outlet(con, 1, "gamer-no")
        add_outlet(con, 2, "acegamez")
        add_game(con, 10, "grand-theft-auto-iv")
        add_review(con, 1, 1, 10, 90, "https://www.gamer.no/artikler/x/521326")
        add_review(con, 2, 1, 10, 90, "https://gamer.no/artikler/y/521326")
        add_review(con, 3, 2, 10, 80, "http://acegamez.co.uk:80/reviews_x360/GTA_IV.htm")
        add_review(con, 4, 2, 10, 80, "https://web.archive.org/web/2009/http://acegamez.co.uk:80/reviews_x360/GTA_IV.htm")
        dedupe.dedupe_database(con)
        first = review_urls(con, "grand-theft-auto-iv")
        removed_again = dedupe.dedupe_database(con)
        self.assertEqual(removed_again, 0)
        self.assertEqual(review_urls(con, "grand-theft-auto-iv"), first)
        self.assertEqual(len(first), 2)


if __name__ == "__main__":
    unittest.main()
