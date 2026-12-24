"""Run with: python3 -m unittest discover -s tests -p 'test_*.py'"""

from __future__ import annotations

import sqlite3
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from collect import decode_response  # noqa: E402
from discover_recent import repair_replacement_quotes  # noqa: E402

FFFD = "\ufffd"


class DecodeResponseTests(unittest.TestCase):
    def test_windows_1252_curly_quotes_are_kept(self):
        body = b"<html><body>intense \x93one man game\x94, simple</body></html>"
        text = decode_response(body)
        self.assertIn("\u201cone man game\u201d", text)
        self.assertNotIn(FFFD, text)

    def test_declared_charset_is_used_when_utf8_fails(self):
        body = '<meta charset="iso-8859-1"><p>caf\xe9</p>'.encode("latin-1")
        self.assertIn("café", decode_response(body))

    def test_valid_utf8_is_unchanged(self):
        self.assertEqual(decode_response("Stardew “Valley”".encode("utf-8")), "Stardew “Valley”")


def make_db() -> sqlite3.Connection:
    con = sqlite3.connect(":memory:")
    con.executescript(
        """
        CREATE TABLE outlets (id INTEGER PRIMARY KEY, slug TEXT);
        CREATE TABLE reviews (id INTEGER PRIMARY KEY, outlet_id INTEGER, excerpt TEXT);
        INSERT INTO outlets (id, slug) VALUES (1, 'everyeye-it'), (2, 'ign');
        """
    )
    return con


class ReplacementQuoteRepairTests(unittest.TestCase):
    def test_quoted_phrase_becomes_curly_quotes(self):
        con = make_db()
        con.execute(
            "INSERT INTO reviews (id, outlet_id, excerpt) VALUES (1, 1, ?)",
            (f"Harvest Moon, Stardew Valley is a really intense {FFFD}one man game{FFFD}, simple.",),
        )
        fixed, left = repair_replacement_quotes(con, "everyeye-it")
        excerpt = con.execute("SELECT excerpt FROM reviews WHERE id = 1").fetchone()[0]
        self.assertEqual(fixed, 1)
        self.assertEqual(left, [])
        self.assertIn("\u201cone man game\u201d", excerpt)
        self.assertNotIn(FFFD, excerpt)

    def test_other_replacement_characters_are_left_and_logged(self):
        con = make_db()
        con.execute("INSERT INTO reviews (id, outlet_id, excerpt) VALUES (1, 1, ?)", (f"Price {FFFD}5 stars",))
        fixed, left = repair_replacement_quotes(con, "everyeye-it")
        self.assertEqual(fixed, 0)
        self.assertEqual(left, [1])
        self.assertEqual(con.execute("SELECT excerpt FROM reviews WHERE id = 1").fetchone()[0], f"Price {FFFD}5 stars")

    def test_other_outlets_are_not_touched(self):
        con = make_db()
        con.execute(
            "INSERT INTO reviews (id, outlet_id, excerpt) VALUES (1, 2, ?)",
            (f"x {FFFD}y{FFFD} z",),
        )
        fixed, left = repair_replacement_quotes(con, "everyeye-it")
        self.assertEqual((fixed, left), (0, []))
        self.assertEqual(con.execute("SELECT excerpt FROM reviews WHERE id = 1").fetchone()[0], f"x {FFFD}y{FFFD} z")

    def test_second_run_changes_nothing(self):
        con = make_db()
        con.execute(
            "INSERT INTO reviews (id, outlet_id, excerpt) VALUES (1, 1, ?)",
            (f"a {FFFD}quoted words{FFFD} b",),
        )
        repair_replacement_quotes(con, "everyeye-it")
        fixed, _ = repair_replacement_quotes(con, "everyeye-it")
        self.assertEqual(fixed, 0)


if __name__ == "__main__":
    unittest.main()
