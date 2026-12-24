"""Series-entry guards for outlet pickup (issue #15).

An outlet review of "The Witcher" (2007) must not attach to "The Witcher IV":
IGDB title search returns the most popular series entry, and the base title
is a prefix of every sequel. Reject a candidate game when it is a different
numbered entry of the same series, or when it is unreleased and the review's
year is more than a year before its expected release year.
"""

from __future__ import annotations

import re
import urllib.parse
from datetime import date

from game_identity import collapse_words

ROMAN = {
    "ii": 2, "iii": 3, "iv": 4, "v": 5, "vi": 6, "vii": 7, "viii": 8, "ix": 9, "x": 10,
    "xi": 11, "xii": 12, "xiii": 13, "xiv": 14, "xv": 15, "xvi": 16, "xvii": 17,
    "xviii": 18, "xix": 19, "xx": 20,
}
YEAR = re.compile(r"(?<![0-9])(19[89][0-9]|20[0-9]{2})(?![0-9])")


def _split(title: str) -> tuple[list[str], set[int]]:
    """Title words without entry numbers, and the entry numbers (1-99, II-XX)."""
    words: list[str] = []
    numbers: set[int] = set()
    for word in collapse_words(title).split():
        if word.isdigit() and 0 < int(word) < 100:
            numbers.add(int(word))
        elif word in ROMAN:
            numbers.add(ROMAN[word])
        else:
            words.append(word)
    return words, numbers


def different_series_entry(review_title: str, game_title: str) -> bool:
    """True when both titles name the same series but a different numbered entry."""
    review_words, review_numbers = _split(review_title)
    game_words, game_numbers = _split(game_title)
    if review_numbers == game_numbers or not review_words or not game_words:
        return False
    shorter, longer = sorted((review_words, game_words), key=len)
    return longer[: len(shorter)] == shorter


def review_year(url: str, title: str = "", *, ignore: set[int] | None = None) -> int | None:
    """Year named in the review title or the URL path (e.g. `...-review-2007/`)."""
    for text in (title, urllib.parse.urlparse(url or "").path):
        found = {int(year) for year in YEAR.findall(text or "")} - (ignore or set())
        if found:
            return min(found)
    return None


def predates_unreleased(
    url: str,
    review_title: str,
    game_title: str,
    released_on: str | None,
    release_approx: str | None,
    today: date,
) -> bool:
    """True when an unreleased game's review is dated over a year before its expected year.

    Released games are skipped: early access and re-release dates make older reviews legit.
    """
    if released_on and released_on[:10] <= today.isoformat():
        return False
    match = YEAR.search(str(released_on or release_approx or ""))
    if not match:
        return False
    ignore = {int(year) for year in YEAR.findall(game_title or "")}
    reviewed = review_year(url, review_title, ignore=ignore)
    return reviewed is not None and reviewed < int(match.group(1)) - 1


def wrong_series_entry(
    review_title: str,
    url: str,
    game_title: str,
    *,
    released_on: str | None = None,
    release_approx: str | None = None,
    today: date | None = None,
) -> bool:
    return different_series_entry(review_title, game_title) or predates_unreleased(
        url, review_title, game_title, released_on, release_approx, today or date.today()
    )
