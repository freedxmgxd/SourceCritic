import json
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))

import game_identity as gi  # noqa: E402


OLD_SLUG = "pok-mon-pokopia-expansion-pass-part-1-bubbly-basin"
OLD_TITLE = "Pokémon Pokopia Expansion Pass - Part 1: Bubbly Basin"
KEPT_SLUG = "pokemon-pokopia-bubbly-basin"
BASE_SLUG = "pokemon-pokopia"


def make_db() -> sqlite3.Connection:
    con = sqlite3.connect(":memory:")
    con.executescript(
        """
        CREATE TABLE games (
            id INTEGER PRIMARY KEY, slug TEXT UNIQUE, title TEXT, cover_path TEXT,
            synopsis TEXT, platforms TEXT, release_year INTEGER, released_on TEXT,
            review_count INTEGER DEFAULT 0
        );
        CREATE TABLE outlets (id INTEGER PRIMARY KEY, slug TEXT UNIQUE);
        CREATE TABLE reviews (
            id INTEGER PRIMARY KEY, outlet_id INTEGER, game_id INTEGER, review_url TEXT
        );
        """
    )
    return con


def add_game(con, gid, slug, title, released_on=None):
    con.execute(
        "INSERT INTO games (id, slug, title, released_on) VALUES (?, ?, ?, ?)",
        (gid, slug, title, released_on),
    )


def add_review(con, rid, outlet_id, game_id, url):
    con.execute(
        "INSERT INTO reviews (id, outlet_id, game_id, review_url) VALUES (?, ?, ?, ?)",
        (rid, outlet_id, game_id, url),
    )


def game_slugs(con):
    return {row[0] for row in con.execute("SELECT slug FROM games")}


def review_count(con, slug):
    return con.execute(
        """SELECT COUNT(*) FROM reviews r JOIN games g ON g.id = r.game_id WHERE g.slug = ?""",
        (slug,),
    ).fetchone()[0]


def catalog_payload():
    return {
        "version": 1,
        "games": {
            BASE_SLUG: {
                "slug": BASE_SLUG,
                "title": "Pokémon Pokopia",
                "aliases": ["Pokemon Pokopia"],
                "status": "active",
                "igdb_id": 366893,
            },
            KEPT_SLUG: {
                "slug": KEPT_SLUG,
                "title": "Pokemon Pokopia: Bubbly Basin",
                "aliases": [],
                "status": "active",
                "igdb_id": 405436,
            },
            OLD_SLUG: {
                "slug": OLD_SLUG,
                "title": OLD_TITLE,
                "aliases": [],
                "status": "active",
            },
            "pokemon-pokopia-expansion-pass-part-2-other": {
                "slug": "pokemon-pokopia-expansion-pass-part-2-other",
                "title": "Pokémon Pokopia Expansion Pass - Part 2: Other Island",
                "aliases": [],
                "status": "active",
            },
        },
    }


class DlcIdentityKeyTests(unittest.TestCase):
    def test_expansion_pass_and_plain_dlc_title_share_a_key(self):
        self.assertEqual(gi.dlc_identity_key(OLD_TITLE), gi.dlc_identity_key("Pokemon Pokopia: Bubbly Basin"))

    def test_base_game_key_differs_from_dlc_key(self):
        self.assertNotEqual(gi.dlc_identity_key("Pokémon Pokopia"), gi.dlc_identity_key(OLD_TITLE))

    def test_other_part_stays_distinct(self):
        self.assertNotEqual(
            gi.dlc_identity_key("Pokémon Pokopia Expansion Pass - Part 2: Other Island"),
            gi.dlc_identity_key(OLD_TITLE),
        )


class DlcDuplicateGroupTests(unittest.TestCase):
    def games(self, *titles):
        return [{"id": i, "slug": f"g{i}", "title": t} for i, t in enumerate(titles, start=1)]

    def test_bubbly_basin_pair_forms_one_group(self):
        groups = gi.dlc_duplicate_groups(
            self.games(OLD_TITLE, "Pokemon Pokopia: Bubbly Basin", "Pokémon Pokopia")
        )
        self.assertEqual(len(groups), 1)
        self.assertEqual(len(next(iter(groups.values()))), 2)

    def test_base_game_is_not_grouped_with_expansion_pass_page(self):
        groups = gi.dlc_duplicate_groups(self.games("Pokémon Pokopia", "Pokémon Pokopia Expansion Pass"))
        self.assertEqual(groups, {})

    def test_bare_title_with_separator_alone_is_not_grouped(self):
        groups = gi.dlc_duplicate_groups(self.games("Game: Story", "Game Story"))
        self.assertEqual(groups, {})

    def test_group_needs_an_expansion_marker(self):
        groups = gi.dlc_duplicate_groups(self.games("Elden Ring: Shadow of the Erdtree", "Elden Ring - Shadow of the Erdtree"))
        self.assertEqual(groups, {})


class MergeDlcDuplicatesTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.catalog_path = Path(self.tmp.name) / "catalog_games.json"
        self.catalog_path.write_text(json.dumps(catalog_payload(), ensure_ascii=False), encoding="utf-8")
        self.patch = mock.patch.object(gi, "CATALOG_PATH", self.catalog_path)
        self.patch.start()
        self.con = make_db()
        add_game(self.con, 259, BASE_SLUG, "Pokémon Pokopia", "2026-03-05")
        add_game(self.con, 694, KEPT_SLUG, "Pokemon Pokopia: Bubbly Basin", "2026-08-05")
        add_game(self.con, 113, OLD_SLUG, OLD_TITLE)
        add_game(self.con, 900, "pokemon-pokopia-expansion-pass-part-2-other", "Pokémon Pokopia Expansion Pass - Part 2: Other Island")
        add_review(self.con, 1, 1, 694, "https://example.com/a")
        add_review(self.con, 2, 1, 113, "https://example.com/a")
        add_review(self.con, 3, 1, 113, "https://example.com/b")
        add_review(self.con, 4, 2, 259, "https://example.com/base")

    def tearDown(self):
        self.patch.stop()
        self.con.close()
        self.tmp.cleanup()

    def test_bubbly_basin_rows_merge_into_the_kept_page(self):
        merges = gi.merge_dlc_duplicates(self.con)
        self.assertEqual(merges, [(OLD_SLUG, KEPT_SLUG)])
        self.assertNotIn(OLD_SLUG, game_slugs(self.con))
        self.assertIn(KEPT_SLUG, game_slugs(self.con))

    def test_shared_review_url_is_counted_once(self):
        gi.merge_dlc_duplicates(self.con)
        self.assertEqual(review_count(self.con, KEPT_SLUG), 2)

    def test_base_game_is_not_merged(self):
        gi.merge_dlc_duplicates(self.con)
        self.assertIn(BASE_SLUG, game_slugs(self.con))
        self.assertEqual(review_count(self.con, BASE_SLUG), 1)

    def test_other_expansion_part_is_not_merged(self):
        gi.merge_dlc_duplicates(self.con)
        self.assertIn("pokemon-pokopia-expansion-pass-part-2-other", game_slugs(self.con))

    def test_catalog_marks_old_slug_merged_and_keeps_old_title_as_alias(self):
        gi.merge_dlc_duplicates(self.con)
        catalog = json.loads(self.catalog_path.read_text(encoding="utf-8"))["games"]
        self.assertEqual(catalog[OLD_SLUG]["status"], "merged_into")
        self.assertEqual(catalog[OLD_SLUG]["merged_into"], KEPT_SLUG)
        self.assertIn(OLD_TITLE, catalog[KEPT_SLUG]["aliases"])
        self.assertEqual(catalog[KEPT_SLUG]["status"], "active")
        self.assertEqual(catalog[BASE_SLUG]["status"], "active")

    def test_daily_lookup_resolves_old_title_to_kept_page(self):
        gi.merge_dlc_duplicates(self.con)
        games = gi.list_db_games(self.con)
        hit = gi.find_canonical_game(games, title=OLD_TITLE)
        self.assertIsNotNone(hit)
        self.assertEqual(hit["slug"], KEPT_SLUG)

    def test_merged_slug_is_listed_as_a_redirect(self):
        gi.merge_dlc_duplicates(self.con)
        self.assertIn((OLD_SLUG, KEPT_SLUG), gi.catalog_redirects(self.catalog_path))

    def test_second_run_changes_nothing(self):
        gi.merge_dlc_duplicates(self.con)
        self.assertEqual(gi.merge_dlc_duplicates(self.con), [])


if __name__ == "__main__":
    unittest.main()
