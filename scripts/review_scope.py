"""Scope checks that stop a review from being attached to the wrong catalog game.

- DLC / expansion reviews must not count on the base game's page (issue #8).
- Non-game sections of a shared feed (movies, TV) are not game reviews (issue #9).

Both checks are conservative: they only reject when a clear signal is present,
so exact-title matches and reviews without markers keep their current behavior.
"""

from __future__ import annotations

import re
import unicodedata
from urllib.parse import urlparse

# Words that mark a review as DLC / expansion / add-on content.
# "Complete Edition" and other edition words are deliberately NOT markers.
DLC_MARKER = re.compile(
    r"(?<![a-z])("
    r"dlc|downloadable\s+content|expansions?|add[\s-]?ons?|content\s+packs?|season\s+pass"
    r"|erweiterung|espansione|expansi[oó]n|extensi[oó]n"
    r")(?![a-z])",
    re.I,
)


def _fold(text: str | None) -> str:
    """Strip accents so "Yōtei" and "Yotei" compare equal."""
    decomposed = unicodedata.normalize("NFKD", text or "")
    return "".join(ch for ch in decomposed if not unicodedata.combining(ch))


def _words(text: str | None) -> str:
    """Lowercase words only: punctuation and separators become single spaces."""
    return re.sub(r"\s+", " ", re.sub(r"[^a-z0-9]+", " ", _fold(text).lower())).strip()


REVIEW_LABELS = {"review", "reviews", "mini"}
# French outlets put "TEST" in front of the headline ("TEST Ghost of Yotei : ...").
LEADING_LABELS = {"test"}


def _title_words(text: str | None) -> str:
    """Like _words, but without the review/mini labels that outlets add to headlines."""
    kept = [w for w in _words(text).split() if w not in REVIEW_LABELS]
    return " ".join(kept)


def _headline_variants(text: str | None) -> list[str]:
    """The headline as words, plus the same headline without a leading outlet label.

    "TEST Ghost of Yotei" (Gameblog) is also tried as "Ghost of Yotei". Only the review
    headline gets this; a catalog title such as "Test Drive Unlimited" is never trimmed.
    """
    full = _title_words(text)
    variants = [full]
    words = full.split()
    if words and words[0] in LEADING_LABELS:
        variants.append(" ".join(words[1:]))
    return variants


def is_dlc_marked(text: str | None) -> bool:
    return bool(DLC_MARKER.search(text or ""))


def url_text(url: str | None) -> str:
    """The URL path as words, so `ghost-of-yotei-dlc-review` contains ` dlc `."""
    if not url:
        return ""
    path = urlparse(url).path
    return path.replace("-", " ").replace("_", " ").replace("/", " ")


def keyword_list(value) -> list[str]:
    """JSON-LD keywords may be a list or one comma-separated string."""
    if isinstance(value, str):
        return [part.strip() for part in value.split(",") if part.strip()]
    if isinstance(value, list):
        return [str(part).strip() for part in value if str(part).strip()]
    return []


def blocks_base_game(
    game_title: str,
    review_title: str | None,
    url: str | None,
    *,
    headline: str | None = None,
    extra_signals: list[str] | None = None,
    keywords: list[str] | None = None,
) -> bool:
    """True when a review names a longer title (a DLC or expansion) than game_title.

    Only applies when the review title starts with the base title and a DLC
    marker appears in the URL, the page headline, an extra signal (such as the
    JSON-LD @id), the review title, or the keywords. Keywords alone count only
    when the review title is longer than the base title, because outlets tag
    base-game reviews with "DLC" too.
    """
    if is_dlc_marked(game_title):
        return False  # the catalog page itself is a DLC/expansion
    base = _title_words(game_title)
    if not base:
        return False
    matched = None
    for reviewed in _headline_variants(review_title):
        if reviewed and reviewed != base and reviewed.startswith(base + " "):
            matched = reviewed
            break
    if matched is None:
        return False
    strong = (
        is_dlc_marked(url_text(url))
        or is_dlc_marked(headline)
        or is_dlc_marked(review_title)
        or any(is_dlc_marked(text) for text in (extra_signals or []))
    )
    weak = any(is_dlc_marked(word) for word in (keywords or []))
    return strong or weak


def blocks_with_context(game_title: str, review_title: str | None, url: str | None, context: dict | None) -> bool:
    """blocks_base_game with the page signals the parser stored in `dlc_context`."""
    context = context or {}
    return blocks_base_game(
        game_title,
        review_title,
        url,
        headline=context.get("headline"),
        extra_signals=context.get("extra"),
        keywords=context.get("keywords"),
    )


def blocks_match(game: dict, review: dict) -> bool:
    """Apply blocks_with_context to a catalog game and a parsed review dict."""
    return blocks_with_context(
        game.get("title") or "", review.get("title"), review.get("url"), review.get("dlc_context")
    )


# Per-outlet rules for non-game sections. Only outlets listed here are filtered:
# "/entertainment/" alone is not enough, because some outlets (Washington Post,
# Creative Bloq) use it for game reviews.
NON_GAME_PATH = re.compile(r"/entertainment/[^/]*?-(?:movies?|shows?|tv)(?:/|$)", re.I)
NON_GAME_SECTION = re.compile(r"\b(movies?|shows?|tv)\b", re.I)
NON_GAME_RULES: dict[str, dict] = {
    "gamesradar": {"path": NON_GAME_PATH, "section": NON_GAME_SECTION, "needs": "/entertainment/"},
    "pc-gamer": {"path": re.compile(r"^/(?:hardware|movies-tv)(?:/|$)", re.I)},
    "tom-s-guide": {"path": re.compile(r"^/gaming/(?:gaming-peripherals|handheld-gaming)(?:/|$)", re.I)},
    "shacknews": {
        "path": re.compile(
            r"/article/\d+/[^/]*(?:-movie-review-score|-(?:controller|headset|headphones|earbuds|keyboard|mouse|monitor|chair|microphone|webcam|dock|adapter)-review-score)$",
            re.I,
        )
    },
    "metro-gamecentral": {
        "path": re.compile(
            r"(?:evercade|handheld|controller|headset|headphones|keyboard|gaming-mouse|gaming-chair|monitor|steam-deck-oled|rog-ally|legion-go|switch-2-pro-controller)[^/]*-review",
            re.I,
        )
    },
}


def article_section(html: str | None) -> str | None:
    """The article:section meta value, e.g. "Sci-Fi Movies"."""
    if not html:
        return None
    match = re.search(
        r'<meta[^>]+(?:property|name)=["\']article:section["\'][^>]+content=["\']([^"\']+)["\']',
        html,
        re.I,
    ) or re.search(
        r'<meta[^>]+content=["\']([^"\']+)["\'][^>]+(?:property|name)=["\']article:section["\']',
        html,
        re.I,
    )
    return match.group(1).strip() if match else None


def non_game_reason(outlet_slug: str | None, url: str | None, section: str | None = None) -> str | None:
    """'not-game' when the outlet's URL path or article section is a movie/TV section."""
    rule = NON_GAME_RULES.get(outlet_slug or "")
    if not rule or not url:
        return None
    path = urlparse(url).path.lower()
    needs = rule.get("needs")
    if needs and needs not in path:
        return None
    if rule["path"].search(path):
        return "not-game"
    sec_rule = rule.get("section")
    if section and sec_rule and sec_rule.search(section):
        return "not-game"
    return None
