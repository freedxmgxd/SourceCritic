"""Run with: python3 -m unittest discover -s tests -p 'test_*.py'"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from discover_recent import decode_synopsis  # noqa: E402


class SynopsisEntityTests(unittest.TestCase):
    def test_quotes_are_decoded(self):
        self.assertEqual(
            decode_synopsis('christened the &quot;Best RPG Creation&quot;'),
            'christened the "Best RPG Creation"',
        )

    def test_double_encoded_quote_is_decoded_until_stable(self):
        self.assertEqual(decode_synopsis("&amp;quot;Jet Set Radio&amp;quot;"), '"Jet Set Radio"')

    def test_ampersand_becomes_plain_ampersand(self):
        self.assertEqual(decode_synopsis("Tom &amp; Jerry"), "Tom & Jerry")

    def test_plain_text_is_unchanged(self):
        self.assertEqual(decode_synopsis("Fish & chips < 5"), "Fish & chips < 5")


if __name__ == "__main__":
    unittest.main()
