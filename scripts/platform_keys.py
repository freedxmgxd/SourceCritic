"""One platform map for outlet adapters, pickup, and IGDB names.

`data/platform_keys.json` is the alias table. Rust (`src/platforms.rs`) reads the
same file. A review's platforms come from the outlet page, in this order:

1. A URL path segment that is itself a platform (`/reviews/nintendo-switch-2/`, `/n64/`).
2. schema.org `gamePlatform` on the article.
3. An explicit platform label on the page.
4. The generic excerpt + URL phrase scan, only when the page named nothing.

An unknown platform is an empty list. Callers must not copy the game's catalog
platforms onto the review.
"""

from __future__ import annotations

import json
import re
from functools import lru_cache
from html import unescape
from pathlib import Path
from urllib.parse import urlparse

ROOT = Path(__file__).resolve().parents[1]
MAP_PATH = ROOT / "data" / "platform_keys.json"


def normalize_platform_text(raw: str) -> str:
    text = (raw or "").lower().replace("|", " ").replace("/", " ")
    text = re.sub(r"[^a-z0-9]+", " ", text)
    return " ".join(text.split())


def _slug_key(raw: str) -> str:
    chars = []
    for ch in (raw or "").strip().lower():
        chars.append(ch if ch.isascii() and ch.isalnum() else "-")
    return "".join(chars).strip("-")


@lru_cache(maxsize=1)
def _table() -> tuple[dict[str, str], dict[str, str], list[tuple[str, str]]]:
    payload = json.loads(MAP_PATH.read_text(encoding="utf-8"))
    exact: dict[str, str] = {}
    labels: dict[str, str] = {}
    phrases: list[tuple[str, str]] = []
    for row in payload.get("platforms") or []:
        key = str(row.get("key") or "").strip()
        if not key:
            continue
        labels[key] = str(row.get("label") or key)
        for alias in row.get("aliases") or []:
            norm = normalize_platform_text(str(alias))
            if not norm or norm in exact:
                continue
            exact[norm] = key
            phrases.append((norm, key))
    phrases.sort(key=lambda item: len(item[0]), reverse=True)
    return exact, labels, phrases


def known_platform_key(raw: str) -> str | None:
    norm = normalize_platform_text(raw)
    if not norm:
        return None
    return _table()[0].get(norm)


def platform_key(raw: str) -> str:
    known = known_platform_key(raw)
    if known:
        return known
    return _slug_key(raw)


def platform_label(key: str) -> str:
    known = _table()[1].get(key)
    if known:
        return known
    parts = []
    for part in (key or "").split("-"):
        if not part:
            continue
        if part.lower() == "playstation":
            parts.append("PlayStation")
            continue
        has_digit = any(ch.isdigit() for ch in part)
        has_letter = any(ch.isalpha() for ch in part)
        if has_digit and has_letter:
            parts.append(part.upper())
        else:
            parts.append(part[:1].upper() + part[1:])
    return " ".join(parts) or (key or "")


def canon_platforms(names: list[str]) -> list[str]:
    out: list[str] = []
    seen: set[str] = set()
    for name in names:
        if not isinstance(name, str):
            continue
        key = platform_key(name)
        if key and key not in seen:
            seen.add(key)
            out.append(key)
    return out


def _has_phrase(hay: str, needle: str) -> bool:
    if not needle:
        return False
    start = 0
    while True:
        index = hay.find(needle, start)
        if index < 0:
            return False
        before_ok = index == 0 or hay[index - 1] == " "
        after = index + len(needle)
        after_ok = after == len(hay) or hay[after] == " "
        if before_ok and after_ok:
            return True
        start = index + 1


def _unique(keys: list[str]) -> list[str]:
    out: list[str] = []
    seen: set[str] = set()
    for key in keys:
        if key in seen:
            continue
        seen.add(key)
        out.append(key)
    out.sort()
    return out


def _suppress(keys: list[str]) -> list[str]:
    """Phrase scans only. "Switch 2" contains "Switch"; an explicit pair of labels does not."""
    dropped: set[str] = set()
    have = set(keys)
    if have & {"ps5", "ps4", "ps3", "ps2", "vita", "psp"}:
        dropped.add("ps1")
    if "switch-2" in have:
        dropped.add("switch")
    if have & {"xbox-series", "xbox-one", "xbox-360"}:
        dropped.add("xbox")
    if "wii-u" in have:
        dropped.add("wii")
    return _unique(key for key in keys if key not in dropped)


def mentioned_platforms(text: str) -> list[str]:
    hay = normalize_platform_text(text)
    if not hay:
        return []
    keys: list[str] = []
    seen: set[str] = set()
    for phrase, key in _table()[2]:
        if key in seen:
            continue
        if _has_phrase(hay, phrase):
            seen.add(key)
            keys.append(key)
    return _suppress(keys)


def path_platform_keys(url: str) -> list[str]:
    if not url:
        return []
    path = urlparse(url).path
    keys: list[str] = []
    seen: set[str] = set()
    for segment in path.split("/"):
        key = known_platform_key(segment)
        if key and key not in seen:
            seen.add(key)
            keys.append(key)
    return _unique(keys)


def _walk_json(obj):
    stack = [obj]
    while stack:
        cur = stack.pop()
        if isinstance(cur, dict):
            yield cur
            stack.extend(cur.values())
        elif isinstance(cur, list):
            stack.extend(cur)


def _names_from_game_platform(value) -> list[str]:
    names: list[str] = []
    if isinstance(value, str):
        names.append(value)
    elif isinstance(value, list):
        for item in value:
            if isinstance(item, str):
                names.append(item)
            elif isinstance(item, dict):
                name = item.get("name") or item.get("platform")
                if isinstance(name, str):
                    names.append(name)
    elif isinstance(value, dict):
        name = value.get("name")
        if isinstance(name, str):
            names.append(name)
    return names


def jsonld_platform_names(html: str) -> list[str]:
    if not html:
        return []
    names: list[str] = []
    for match in re.finditer(
        r'<script[^>]+type=["\']application/ld\+json["\'][^>]*>(.*?)</script>',
        html,
        flags=re.I | re.S,
    ):
        raw = unescape(match.group(1).strip())
        try:
            payload = json.loads(raw)
        except json.JSONDecodeError:
            continue
        for node in _walk_json(payload):
            if "gamePlatform" in node:
                names.extend(_names_from_game_platform(node.get("gamePlatform")))
    return names


def label_platform_names(html: str) -> list[str]:
    if not html:
        return []
    names: list[str] = []
    for match in re.finditer(
        r'itemprop=["\']gamePlatform["\'][^>]*>\s*([^<]+)',
        html,
        flags=re.I,
    ):
        names.append(unescape(match.group(1)).strip())
    for match in re.finditer(
        r'(?:Reviewed on|Platform)\s*:\s*([^<\n]{2,80})',
        html,
        flags=re.I,
    ):
        names.append(unescape(match.group(1)).strip())
    return names


def _keys_from_names(names: list[str]) -> list[str]:
    keys: list[str] = []
    seen: set[str] = set()
    for name in names:
        parts = re.split(r"\s*(?:,|&|/|\||\band\b)\s*", name)
        candidates = parts if len(parts) > 1 else [name]
        for part in candidates:
            key = known_platform_key(part)
            if key and key not in seen:
                seen.add(key)
                keys.append(key)
    return _unique(keys)


def attributed_platforms(url: str, excerpt: str = "", html: str | None = None) -> list[str]:
    """Platforms this outlet page actually names. Empty means overall score only."""
    path = path_platform_keys(url)
    if path:
        return path
    if html:
        structured = _keys_from_names(jsonld_platform_names(html))
        if structured:
            return structured
        labeled = _keys_from_names(label_platform_names(html))
        if labeled:
            return labeled
    return mentioned_platforms(f"{excerpt or ''} {url or ''}")


def _self_check() -> None:
    assert platform_key("PC (Microsoft Windows)") == "pc"
    assert platform_key("pc-microsoft-windows") == "pc"
    assert platform_key("Xbox Series X|S") == "xbox-series"
    assert platform_key("xbox-series-x-s") == "xbox-series"
    assert platform_key("Nintendo 64") == "n64"
    assert platform_key("nintendo-64") == "n64"
    assert platform_key("n64") == "n64"
    assert platform_key("PlayStation 5") == "ps5"
    assert platform_key("Nintendo Switch") == "switch"
    assert canon_platforms(["PlayStation 5", "PC", "Nintendo Switch"]) == ["ps5", "pc", "switch"]
    assert mentioned_platforms("This Switch 2 port of Resident Evil 4 holds up.") == ["switch-2"]
    assert mentioned_platforms("The PS5 version is the one to play.") == ["ps5"]
    assert mentioned_platforms("https://example.com/reviews/playstation-5/hades") == ["ps5"]
    assert mentioned_platforms("A landmark remake.") == []
    assert path_platform_keys(
        "https://www.nintendolife.com/reviews/n64/legend_of_zelda_ocarina_of_time"
    ) == ["n64"]
    assert path_platform_keys(
        "https://www.nintendolife.com/reviews/nintendo-switch-2/thief-the-dark-project-remastered"
    ) == ["switch-2"]
    assert attributed_platforms(
        "https://www.pcgamer.com/games/thief-review/",
        "A faithful remaster.",
    ) == []
    assert attributed_platforms(
        "https://www.eurogamer.net/thief-review",
        "",
        html='<script type="application/ld+json">{"@type":"Review","gamePlatform":"PC (Microsoft Windows)"}</script>',
    ) == ["pc"]
    assert _keys_from_names(["Nintendo Switch 2", "Nintendo Switch", "PC"]) == [
        "pc",
        "switch",
        "switch-2",
    ]
    assert attributed_platforms(
        "https://www.nintendolife.com/reviews/nintendo-switch-2/thief",
        "Also on PC.",
    ) == ["switch-2"]
    print("platform_keys self-check ok")


if __name__ == "__main__":
    _self_check()
