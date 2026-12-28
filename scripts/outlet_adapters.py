#!/usr/bin/env python3
"""
Direct outlet-site review adapters.

Fetch scores from the publication's own pages (JSON-LD / schema.org Rating)
so the catalog is not solely dependent on Metacritic/OpenCritic aggregators.
"""

from __future__ import annotations

import json
import re
import time
import urllib.parse
import urllib.request
from html import unescape
from pathlib import Path
from typing import Any
from urllib.parse import urljoin

UA = {
    "User-Agent": (
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
        "(KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36"
    ),
    "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
    "Accept-Language": "en-US,en;q=0.9",
}

# Host → catalog outlet slug / display name.
OUTLET_BY_HOST: dict[str, tuple[str, str]] = {
    "ign.com": ("ign", "IGN"),
    "www.ign.com": ("ign", "IGN"),
    "pcgamer.com": ("pc-gamer", "PC Gamer"),
    "www.pcgamer.com": ("pc-gamer", "PC Gamer"),
    "eurogamer.net": ("eurogamer", "Eurogamer"),
    "www.eurogamer.net": ("eurogamer", "Eurogamer"),
    "gamesradar.com": ("gamesradar", "GamesRadar+"),
    "www.gamesradar.com": ("gamesradar", "GamesRadar+"),
    "gamespot.com": ("gamespot", "GameSpot"),
    "www.gamespot.com": ("gamespot", "GameSpot"),
    "easyallies.com": ("easy-allies", "Easy Allies"),
    "www.easyallies.com": ("easy-allies", "Easy Allies"),
}

ADAPTERS: dict[str, dict[str, Any]] = {
    "ign": {
        "name": "IGN",
        "homepage": "https://www.ign.com/",
        "hosts": ("ign.com",),
        "search": "https://www.ign.com/search?q={q}",
        "link_must": ("/articles/",),
        "link_review": ("review",),
    },
    "pc-gamer": {
        "name": "PC Gamer",
        "homepage": "https://www.pcgamer.com/",
        "hosts": ("pcgamer.com",),
        "search": "https://www.pcgamer.com/search/?searchTerm={q}",
        "link_must": (),
        "link_review": ("review",),
        "guess": "https://www.pcgamer.com/{slug}-review/",
    },
    "eurogamer": {
        "name": "Eurogamer",
        "homepage": "https://www.eurogamer.net/",
        "hosts": ("eurogamer.net",),
        "search": "https://www.eurogamer.net/search?q={q}",
        "link_must": (),
        "link_review": ("review",),
        "guess": "https://www.eurogamer.net/{slug}-review",
    },
    "gamesradar": {
        "name": "GamesRadar+",
        "homepage": "https://www.gamesradar.com/",
        "hosts": ("gamesradar.com",),
        "search": "https://www.gamesradar.com/search/?searchTerm={q}",
        "link_must": (),
        "link_review": ("review",),
    },
    # GameSpot often 403s anonymous clients; keep adapter for known URLs.
    "gamespot": {
        "name": "GameSpot",
        "homepage": "https://www.gamespot.com/",
        "hosts": ("gamespot.com",),
        "search": None,
        "link_must": ("/reviews/",),
        "link_review": ("review",),
    },
    "easy-allies": {
        "name": "Easy Allies",
        "homepage": "https://easyallies.com/",
        "hosts": ("easyallies.com",),
        "search": None,
        "review_index": "https://easyallies.com/reviews?orderBy=date",
        "link_must": ("/review/",),
        "link_review": ("/review/",),
    },
    # Live avault.com was sold. Reviews come from Wayback / Old PC Gaming via repair_avault.py.
    "adrenaline-vault": {
        "name": "Adrenaline Vault",
        "homepage": "https://web.archive.org/web/20070607165449/http://www.avault.com:80/",
        "hosts": ("avault.com",),
        "search": None,
        "link_must": ("review_temp.asp",),
        "link_review": ("review",),
        "archive_only": True,
    },
}


def slugify(name: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-") or "item"


def http_text(url: str, timeout: int = 40) -> tuple[str, str]:
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=timeout) as response:
        return response.geturl(), response.read().decode("utf-8", "ignore")


def host_of(url: str) -> str:
    try:
        return urllib.parse.urlparse(url).netloc.lower()
    except Exception:
        return ""


def outlet_for_url(url: str) -> tuple[str, str] | None:
    host = host_of(url)
    # Live domain is dead; Wayback embeds avault.com in the snapshot path.
    if "avault.com" in url and (
        "web.archive.org" in host
        or host == "archive.org"
        or host == "avault.com"
        or host.endswith(".avault.com")
    ):
        return ("adrenaline-vault", "Adrenaline Vault")
    if host in OUTLET_BY_HOST:
        return OUTLET_BY_HOST[host]
    # Regional IGN locales are separate outlets; platform mirrors stay on ign.
    try:
        from adapters import ign_outlet_for_host
    except ImportError:
        from scripts.adapters import ign_outlet_for_host  # type: ignore
    ign = ign_outlet_for_host(host)
    if ign:
        return ign
    if host.endswith(".eurogamer.net") or "eurogamer." in host:
        return ("eurogamer", "Eurogamer")
    return None


def _walk_json(obj: Any):
    stack = [obj]
    while stack:
        cur = stack.pop()
        if isinstance(cur, dict):
            yield cur
            stack.extend(cur.values())
        elif isinstance(cur, list):
            stack.extend(cur)


def ratings_from_html(html: str) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for match in re.finditer(
        r'<script[^>]*type="application/ld\+json"[^>]*>(.*?)</script>',
        html,
        re.S | re.I,
    ):
        raw = unescape(match.group(1).strip())
        try:
            data = json.loads(raw)
        except Exception:
            continue
        for node in _walk_json(data):
            if "ratingValue" not in node:
                continue
            out.append(
                {
                    "type": node.get("@type"),
                    "ratingValue": node.get("ratingValue"),
                    "bestRating": node.get("bestRating"),
                    "worstRating": node.get("worstRating"),
                }
            )
    return out


# Default bestRating when JSON-LD omits it (per outlet convention).
DEFAULT_BEST: dict[str, float] = {
    "ign": 10.0,
    "pc-gamer": 100.0,
    "eurogamer": 5.0,
    "gamesradar": 5.0,
    "gamespot": 10.0,
    "easy-allies": 10.0,
    "shacknews": 10.0,
    "metro-gamecentral": 5.0,
    "hobby-consolas": 100.0,
    "playstation-lifestyle": 10.0,
    "fextralife": 10.0,
    "tom-s-guide": 5.0,
}
DEFAULT_WORST: dict[str, float] = {
    "eurogamer": 1.0,  # Eurogamer historically uses 1–5
}


def normalize_score(
    value: Any,
    best: Any = None,
    worst: Any = None,
    *,
    outlet_slug: str | None = None,
) -> float | None:
    try:
        score = float(value)
    except (TypeError, ValueError):
        return None
    try:
        best_f = float(best) if best is not None else None
    except (TypeError, ValueError):
        best_f = None
    try:
        worst_f = float(worst) if worst is not None else None
    except (TypeError, ValueError):
        worst_f = None
    if best_f is None and outlet_slug in DEFAULT_BEST:
        best_f = DEFAULT_BEST[outlet_slug]
    if worst_f is None and outlet_slug in DEFAULT_WORST:
        worst_f = DEFAULT_WORST[outlet_slug]
    if worst_f is None:
        worst_f = 0.0
    if best_f is None:
        # Generic heuristic: classic 0–10 critic scale vs already 0–100.
        if score <= 10:
            best_f = 10.0
        else:
            best_f = 100.0
    if best_f <= worst_f:
        return None
    # Missing / placeholder 0 with no explicit scale → treat as unscored.
    if score == 0 and best is None and worst is None and outlet_slug not in DEFAULT_BEST:
        return None
    norm = (score - worst_f) / (best_f - worst_f) * 100.0
    return max(0.0, min(100.0, norm))


def excerpt_from_html(html: str) -> str | None:
    for pat in [
        r'property="og:description" content="([^"]+)"',
        r'name="description" content="([^"]+)"',
    ]:
        match = re.search(pat, html, re.I)
        if match:
            text = unescape(match.group(1)).strip()
            if text:
                return text[:600]
    return None


def _strip_tags(fragment: str) -> str:
    cleaned = re.sub(r"<!--.*?-->", "", fragment or "", flags=re.S)
    cleaned = re.sub(r"<[^>]+>", " ", cleaned)
    return re.sub(r"\s+", " ", unescape(cleaned)).strip()


def easy_allies_index_links(html: str, base_url: str = "https://easyallies.com/reviews?orderBy=date") -> list[str]:
    """Extract canonical /review/<slug> links from an Easy Allies index page in order."""
    links: list[str] = []
    seen: set[str] = set()
    for href in re.findall(r'href=["\']([^"\']+)["\']', html or "", flags=re.I):
        abs_url = urljoin(base_url, unescape(href))
        parsed = urllib.parse.urlparse(abs_url)
        host = (parsed.hostname or "").lower().removeprefix("www.")
        if host != "easyallies.com":
            continue
        match = re.match(r"^/review/([a-z0-9][a-z0-9-]*)/?$", parsed.path, flags=re.I)
        if not match:
            continue
        canonical = f"https://easyallies.com/review/{match.group(1).lower()}"
        if canonical not in seen:
            seen.add(canonical)
            links.append(canonical)
    return links


def easy_allies_collect_index(
    fetch_fn,
    *,
    index_url: str = "https://easyallies.com/reviews?orderBy=date",
    max_pages: int = 1,
) -> list[str]:
    """Walk Easy Allies review index pages newest first."""
    links: list[str] = []
    seen: set[str] = set()
    sep = "&" if "?" in index_url else "?"
    for page in range(1, max_pages + 1):
        page_url = index_url if page == 1 else f"{index_url}{sep}page={page}"
        try:
            body = fetch_fn(page_url)
        except Exception:
            if page == 1:
                raise
            break
        html = body.decode("utf-8", "replace") if isinstance(body, (bytes, bytearray)) else str(body)
        page_links = easy_allies_index_links(html, page_url)
        fresh = [u for u in page_links if u not in seen]
        if not fresh:
            break
        for u in fresh:
            seen.add(u)
            links.append(u)
    return links


def easy_allies_score(html: str) -> tuple[float, float] | None:
    """Parse 'Final Score: X / 10' from an Easy Allies review page."""
    text = _strip_tags(html)
    text = re.sub(
        r"\b(\d+)\s+(\d)/(\d)(?=\s+out\s+of)",
        lambda m: str(int(m.group(1)) + int(m.group(2)) / int(m.group(3))),
        text,
        flags=re.I,
    )
    text = re.sub(r"(\d)\s*½", r"\1.5", text)
    match = (
        re.search(r"Final\s+Score\s*:\s*(\d+(?:\.\d+)?)\s*/\s*(\d+(?:\.\d+)?)", text, flags=re.I)
        or re.search(r"\bScore\s*:\s*(\d+(?:\.\d+)?)\s*/\s*(10)\b", text, flags=re.I)
        or re.search(r"\b(\d+(?:\.\d+)?)\s+out\s+of\s+(5|10)\s+stars?\b", text, flags=re.I)
    )
    if not match:
        return None
    raw = float(match.group(1))
    best = float(match.group(2))
    if best <= 0 or raw < 0 or raw > best:
        return None
    return raw, best


def parse_easy_allies_review(html: str, url: str) -> dict[str, Any] | None:
    """Parse an Easy Allies text review page (issue #36)."""
    score_pair = easy_allies_score(html)
    if score_pair is None:
        return None
    raw, best = score_pair
    h1 = re.search(r"<h1[^>]*>(.*?)</h1>", html, flags=re.I | re.S)
    if not h1:
        return None
    heading = _strip_tags(h1.group(1))
    title = re.sub(r"^Review\s*:\s*", "", heading, flags=re.I).strip()
    title = re.sub(r"\s*\((?:PS[345]|Xbox[^)]*|PC|Switch[^)]*|Wii U|3DS)\)\s*$", "", title, flags=re.I).strip()
    if not title:
        return None

    # Body after h1, split on <br> and block boundaries.
    body = html[h1.end():]
    lines_html = re.sub(r"<br\s*/?>|</p>|</div>|</li>", "\n", body, flags=re.I)
    lines_html = re.sub(r"<script\b.*?</script>|<style\b.*?</style>", "", lines_html, flags=re.I | re.S)
    lines = [_strip_tags(line) for line in lines_html.split("\n")]
    lines = [line for line in lines if line]

    author = None
    reviewed_on_plat = None
    available_on_plat = None
    excerpt_para = ""
    meta_prefixes = (
        "written by", "video edited by", "edited by", "reviewed on", "available on", "narrated by",
        "produced by", "review copy", "review code", "copy provided", "code provided", "provided by",
    )
    seen_meta = False
    for line in lines:
        low = line.lower()
        if low.startswith("written by"):
            author = re.sub(r"^written\s+by\s*:?\s*", "", line, flags=re.I).strip() or None
            seen_meta = True
            continue
        if low.startswith("reviewed on"):
            reviewed_on_plat = re.sub(r"^reviewed\s+on\s*:?\s*", "", line, flags=re.I).strip() or None
            seen_meta = True
            continue
        if low.startswith("available on"):
            available_on_plat = re.sub(r"^available\s+on\s*:?\s*", "", line, flags=re.I).strip() or None
            seen_meta = True
            continue
        if low.startswith(meta_prefixes):
            seen_meta = True
            continue
        if low.startswith(("final score", "score:")):
            break
        if (seen_meta or len(line) > 60) and not excerpt_para:
            excerpt_para = line
            break

    from platform_keys import mentioned_platforms

    platforms = mentioned_platforms(reviewed_on_plat or "") or mentioned_platforms(available_on_plat or "")

    # Date only when explicitly present on the page.
    date_val = None
    date_match = re.search(
        r'<meta[^>]+(?:property|name)=["\'](?:article:published_time|datePublished|date)["\'][^>]+content=["\']([^"\']+)["\']',
        html,
        flags=re.I,
    ) or re.search(r'<time[^>]+datetime=["\']([^"\']+)["\']', html, flags=re.I)
    if date_match:
        date_val = date_match.group(1).strip()

    parsed_url = urllib.parse.urlparse(url)
    path_match = re.match(r"^/review/([a-z0-9][a-z0-9-]*)/?$", parsed_url.path, flags=re.I)
    canonical = f"https://easyallies.com/review/{path_match.group(1).lower()}" if path_match else url.split("#", 1)[0]

    parts = re.split(r"(?<=[.!?])\s+", excerpt_para)
    excerpt = " ".join(parts[:2]).strip()[:400]

    return {
        "title": title,
        "score": round(max(0.0, min(100.0, raw / best * 100.0)), 2),
        "raw_score": raw,
        "scale_max": best,
        "excerpt": excerpt,
        "author": author,
        "date": date_val,
        "url": canonical,
        "outlet_slug": "easy-allies",
        "outlet_name": "Easy Allies",
        "platforms": platforms,
        "dlc_context": {"headline": heading, "extra": [], "keywords": []},
        "section": None,
    }


def fetch_review_url(url: str) -> dict | None:
    """Fetch an outlet review URL and return a normalized review dict."""
    info = outlet_for_url(url)
    if not info:
        return None
    slug, name = info
    try:
        final, html = http_text(url)
    except Exception:
        return None
    if slug == "easy-allies":
        parsed = parse_easy_allies_review(html, final)
        if not parsed:
            return None
        return {
            "publication": name,
            "slug": slug,
            "score": float(parsed["score"]),
            "raw_score": parsed["raw_score"],
            "scale_max": parsed["scale_max"],
            "source": "outlet",
            "url": parsed["url"],
            "excerpt": parsed["excerpt"],
            "platforms": parsed["platforms"],
        }
    ratings = ratings_from_html(html)
    if not ratings:
        return None
    # Prefer explicit Rating nodes; else first with ratingValue.
    # Prefer a Rating node that declares bestRating (avoids ambiguous bare numbers).
    rating = next(
        (
            r
            for r in ratings
            if str(r.get("type")).lower() == "rating" and r.get("bestRating") is not None
        ),
        None,
    )
    if rating is None:
        rating = next(
            (r for r in ratings if str(r.get("type")).lower() == "rating"),
            ratings[0],
        )
    raw_value = rating.get("ratingValue")
    best_value = rating.get("bestRating")
    score = normalize_score(
        raw_value,
        best_value,
        rating.get("worstRating"),
        outlet_slug=slug,
    )
    if score is None:
        return None
    row: dict[str, Any] = {
        "publication": name,
        "slug": slug,
        "score": float(score),
        "source": "outlet",
        "url": final,
    }
    try:
        row["raw_score"] = float(raw_value)
    except (TypeError, ValueError):
        pass
    try:
        if best_value is not None:
            row["scale_max"] = float(best_value)
        elif slug in DEFAULT_BEST:
            row["scale_max"] = DEFAULT_BEST[slug]
    except (TypeError, ValueError):
        pass
    excerpt = excerpt_from_html(html)
    if excerpt:
        row["excerpt"] = excerpt
    from platform_keys import attributed_platforms

    row["platforms"] = attributed_platforms(final, excerpt or "", html)
    return row


def _title_tokens(title: str) -> set[str]:
    stop = {"the", "a", "an", "of", "and", "review", "pc", "edition"}
    words = re.findall(r"[a-z0-9]+", title.lower())
    return {w for w in words if w not in stop and len(w) > 1}


def _score_link(title: str, href: str) -> float:
    tokens = _title_tokens(title)
    path = urllib.parse.urlparse(href).path.lower()
    if "review" not in path:
        return -1.0
    if not tokens:
        return 0.0
    # Whole path words only: "strike" must not match "superstrike".
    words = set(re.findall(r"[a-z0-9]+", path))
    return len(tokens & words) / len(tokens)


def _url_names_other_game(title: str, href: str) -> bool:
    """The review URL's slug names another entry of the series (issue #15)."""
    from series_guard import different_series_entry

    segments = [part for part in urllib.parse.urlparse(href).path.lower().split("/") if part]
    if not segments:
        return False
    name = re.sub(r"(^|-)(review|reviews|19\d\d|20\d\d)(?=-|$)", " ", segments[-1])
    return different_series_entry(name.replace("-", " "), title)


def _guess_landed(slug: str, final: str) -> bool:
    """Outlets redirect unknown guesses to a similar article; keep only real slug hits."""
    path = urllib.parse.urlparse(final).path.lower()
    return bool(re.search(rf"(^|/){re.escape(slug)}-review(/|$|-)", path))


_EASY_ALLIES_INDEX: dict[str, str] | None = None


def _easy_allies_key(value: str) -> str:
    from game_identity import fold_series_tokens, match_key

    return fold_series_tokens(match_key(value)).replace(" ", "")


def easy_allies_lookup(title: str) -> str | None:
    """Find a game's Easy Allies review by reading the review index once per run."""
    global _EASY_ALLIES_INDEX
    if _EASY_ALLIES_INDEX is None:
        _EASY_ALLIES_INDEX = {}
        try:
            from collect import fetch

            for link in easy_allies_collect_index(fetch, max_pages=25):
                name = link.rstrip("/").rsplit("/", 1)[-1].replace("-", " ")
                _EASY_ALLIES_INDEX.setdefault(_easy_allies_key(name), link)
        except Exception:
            pass
    return _EASY_ALLIES_INDEX.get(_easy_allies_key(title))


def search_review_url(adapter_id: str, title: str) -> str | None:
    cfg = ADAPTERS.get(adapter_id)
    if not cfg:
        return None
    if adapter_id == "easy-allies":
        return easy_allies_lookup(title)
    slug = slugify(title)
    # Direct guess first (fast path for PC Gamer / Eurogamer).
    guess_tmpl = cfg.get("guess")
    if guess_tmpl:
        guess = guess_tmpl.format(slug=slug)
        try:
            final, html = http_text(guess)
            if (
                _guess_landed(slug, final)
                and not _url_names_other_game(title, final)
                and ratings_from_html(html)
            ):
                return final
        except Exception:
            pass

    search_tmpl = cfg.get("search")
    if not search_tmpl:
        return None
    url = search_tmpl.format(q=urllib.parse.quote(title))
    try:
        final, html = http_text(url)
    except Exception:
        return None

    hosts = cfg.get("hosts") or ()
    must = cfg.get("link_must") or ()
    candidates: list[tuple[float, str]] = []
    for href in re.findall(r'href="([^"]+)"', html):
        abs_url = urljoin(final, href)
        host = host_of(abs_url)
        if hosts and not any(host == h or host.endswith("." + h) for h in hosts):
            continue
        path = urllib.parse.urlparse(abs_url).path.lower()
        if must and not any(m in path for m in must):
            continue
        if "review" not in path:
            continue
        # Skip section indexes.
        if path.rstrip("/").endswith("reviews") or path.rstrip("/").endswith("review"):
            if path.count("/") <= 2:
                continue
        score = _score_link(title, abs_url)
        # 0.4 let "Grand Theft Auto: San Andreas" take the Vice City review (3 of 5 words).
        if score >= 0.75 and not _url_names_other_game(title, abs_url):
            candidates.append((score, abs_url.split("?")[0]))

    if not candidates:
        return None
    candidates.sort(key=lambda x: x[0], reverse=True)
    # De-dupe
    seen: set[str] = set()
    for _score, href in candidates:
        if href in seen:
            continue
        seen.add(href)
        return href
    return None


def existing_outlet_url(reviews: list[dict], adapter_id: str) -> str | None:
    """Prefer canonical English host URLs over regional mirrors."""
    cfg = ADAPTERS.get(adapter_id) or {}
    hosts = cfg.get("hosts") or ()
    preferred_host = None
    homepage = cfg.get("homepage") or ""
    if homepage:
        preferred_host = host_of(homepage)

    candidates: list[tuple[int, str]] = []
    for review in reviews:
        url = (review.get("url") or "").strip()
        if not url.startswith("http"):
            continue
        host = host_of(url)
        info = outlet_for_url(url)
        matched = (info and info[0] == adapter_id) or (
            hosts and any(host == h or host.endswith("." + h) for h in hosts)
        )
        if adapter_id == "adrenaline-vault" and "avault.com" in url and "web.archive.org" in host:
            matched = True
        if not matched:
            continue
        rank = 0
        if preferred_host and host == preferred_host:
            rank = 2
        elif hosts and host in hosts:
            rank = 1
        candidates.append((rank, url))
    if not candidates:
        return None
    candidates.sort(key=lambda x: x[0], reverse=True)
    return candidates[0][1]


def _avault_snapshots() -> dict[str, dict]:
    path = Path(__file__).resolve().parents[1] / "data" / "avault_snapshots.json"
    if not path.exists():
        return {}
    payload = json.loads(path.read_text(encoding="utf-8"))
    return payload.get("reviews") or {}


def avault_snapshot_entry(title: str, existing_reviews: list[dict] | None = None) -> dict | None:
    """Resolve AVault snapshot row (URL + outlet-scraped score when present)."""
    reviews = _avault_snapshots()
    existing = existing_outlet_url(existing_reviews or [], "adrenaline-vault")
    needle = slugify(title)
    for slug, entry in reviews.items():
        if not entry.get("keep"):
            continue
        if slug == needle or slugify(entry.get("game_title") or "") == needle:
            return entry
    if existing and "web.archive.org" in existing:
        for entry in reviews.values():
            if entry.get("url") == existing:
                return entry
        return {"url": existing, "keep": True}
    return None


def avault_snapshot_url(title: str, existing_reviews: list[dict] | None = None) -> str | None:
    """Resolve Adrenaline Vault from data/avault_snapshots.json, never live avault.com."""
    entry = avault_snapshot_entry(title, existing_reviews)
    if not entry:
        return existing_outlet_url(existing_reviews or [], "adrenaline-vault")
    url = entry.get("url") or ""
    if "web.archive.org" in url:
        return url
    existing = existing_outlet_url(existing_reviews or [], "adrenaline-vault")
    return existing if existing and "web.archive.org" in (existing or "") else None


def scrape_outlet_for_game(
    adapter_id: str,
    title: str,
    existing_reviews: list[dict] | None = None,
) -> dict | None:
    """Find + scrape one outlet review for a game title."""
    reviews = existing_reviews or []
    if adapter_id == "adrenaline-vault":
        entry = avault_snapshot_entry(title, reviews)
        url = (entry or {}).get("url") if entry else None
        if not url or "web.archive.org" not in url:
            url = avault_snapshot_url(title, reviews)
        if not url:
            return None
        # Prefer scores scraped from the archive HTML (repair_avault --rescrape).
        if entry and entry.get("raw_score") is not None:
            return {
                "publication": "Adrenaline Vault",
                "slug": "adrenaline-vault",
                "score": float(entry.get("score_norm") or entry.get("score")),
                "raw_score": float(entry["raw_score"]),
                "scale_max": float(entry.get("scale_max") or 5.0),
                "source": "outlet",
                "excerpt": entry.get("excerpt"),
                "url": url,
            }
        for review in reviews:
            if review.get("slug") == "adrenaline-vault" and review.get("score") is not None:
                return {
                    "publication": "Adrenaline Vault",
                    "slug": "adrenaline-vault",
                    "score": float(review["score"]),
                    "raw_score": review.get("raw_score"),
                    "scale_max": review.get("scale_max") or 5.0,
                    "source": review.get("source") or "outlet",
                    "excerpt": review.get("excerpt"),
                    "url": url,
                }
        return None
    url = existing_outlet_url(reviews, adapter_id)
    if not url:
        url = search_review_url(adapter_id, title)
        time.sleep(0.15)
    if not url:
        return None
    row = fetch_review_url(url)
    time.sleep(0.1)
    return row


def scrape_configured_outlets(
    title: str,
    existing_reviews: list[dict] | None = None,
    adapters: list[str] | None = None,
) -> list[dict]:
    ids = adapters or ["ign", "pc-gamer", "eurogamer", "gamesradar"]
    out: list[dict] = []
    for adapter_id in ids:
        try:
            row = scrape_outlet_for_game(adapter_id, title, existing_reviews)
        except Exception:
            row = None
        if row:
            out.append(row)
    return out


def catalog_outlet_bootstrap() -> list[dict]:
    """Candidates to upsert into catalog_outlets.json for configured adapters."""
    rows = []
    for adapter_id, cfg in ADAPTERS.items():
        rows.append(
            {
                "slug": adapter_id,
                "name": cfg["name"],
                "homepage": cfg.get("homepage"),
                "scrape_adapter": f"custom:{adapter_id}",
                "discovered_via": "outlet-adapters",
                "scale": "0-100",
            }
        )
    return rows
