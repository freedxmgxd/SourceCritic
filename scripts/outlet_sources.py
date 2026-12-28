"""Outlet-specific review index readers, filters, and HTML fallbacks for pickup."""

from __future__ import annotations

import html as html_lib
import json
import re
import urllib.parse

from outlet_adapters import (
    _strip_tags,
    easy_allies_collect_index,
    easy_allies_score,
    parse_easy_allies_review,
)
from review_scope import article_section, keyword_list

# Outlets whose own pages define the rating scale, overriding outlets.json scale_max.
SCALE_OVERRIDES = {
    "easy-allies": 10.0,
    "shacknews": 10.0,
    "metro-gamecentral": 5.0,
    "hobby-consolas": 100.0,
    "playstation-lifestyle": 10.0,
    "fextralife": 10.0,
    "tom-s-guide": 5.0,
}

HTML_FALLBACK_OUTLETS = {"easy-allies", "hobby-consolas", "fextralife"}

METRO_SKIP_TITLE = re.compile(r"round[\s-]?up|reader['’]?s\s+feature", re.I)
METRO_HARDWARE_TITLE = re.compile(
    r"\b(?:evercade|gaming\s+handheld|retro\s+(?:gaming\s+)?handheld|controller|headset|headphones|earbuds|gaming\s+keyboard|gaming\s+mouse|gaming\s+chair|gaming\s+monitor|steam\s+deck|rog\s+ally|legion\s+go)\b",
    re.I,
)
SHACKNEWS_MOVIE_TOPICS = {"movie-review", "movie", "movies", "tv", "tv-review", "television"}
SHACKNEWS_HARDWARE = re.compile(
    r"\b(?:controller|headset|headphones|earbuds|keyboard|gaming\s+mouse|gaming\s+monitor|gaming\s+chair|microphone|webcam|accessory|accessories|turtle\s+beach|razer|steelseries|logitech|corsair)\b",
    re.I,
)
GENERIC_NON_GAME = re.compile(
    r"\b(?:controller|headset|headphones|earbuds|keyboard|gaming\s+mouse|gaming\s+chair|movie\s+review|tv\s+review)\b",
    re.I,
)


def meta_content(html: str, key: str) -> str | None:
    escaped = re.escape(key)
    match = re.search(
        rf'<meta[^>]+(?:property|name)=["\']{escaped}["\'][^>]+content=["\']([^"\']+)["\']',
        html or "",
        flags=re.I,
    ) or re.search(
        rf'<meta[^>]+content=["\']([^"\']+)["\'][^>]+(?:property|name)=["\']{escaped}["\']',
        html or "",
        flags=re.I,
    )
    return html_lib.unescape(match.group(1)).strip() if match else None


def page_heading(html: str) -> str:
    h1 = re.search(r"<h1[^>]*>(.*?)</h1>", html or "", flags=re.I | re.S)
    if h1:
        text = _strip_tags(h1.group(1))
        if text:
            return text
    og = meta_content(html, "og:title")
    if og:
        return og
    title = re.search(r"<title[^>]*>(.*?)</title>", html or "", flags=re.I | re.S)
    return _strip_tags(title.group(1)) if title else ""


def https_url(url: str) -> str:
    if url.startswith("http://"):
        return "https://" + url[len("http://"):]
    return url


def outlet_scale(outlet: dict) -> float:
    slug = outlet.get("slug") or ""
    if slug in SCALE_OVERRIDES:
        return SCALE_OVERRIDES[slug]
    return float(outlet.get("scale_max") or 100)


def _decode(body) -> str:
    if isinstance(body, (bytes, bytearray)):
        from collect import decode_response

        return decode_response(bytes(body))
    return str(body)


def _hrefs(html: str, base: str) -> list[str]:
    out: list[str] = []
    for href in re.findall(r'href=["\']([^"\']+)["\']', html or "", flags=re.I):
        out.append(urllib.parse.urljoin(base, html_lib.unescape(href)))
    return out


def review_index_items(outlet: dict, fetch_fn, *, days: int = 14) -> list[dict]:
    """Read candidate review links from an outlet's HTML review index."""
    slug = outlet.get("slug") or ""
    index_url = outlet.get("review_index") or ""
    if not index_url:
        return []

    if slug == "easy-allies":
        # Easy Allies pages carry no dates; read the newest index page.
        links = easy_allies_collect_index(fetch_fn, index_url=index_url, max_pages=1)
        return [{"title": "", "link": link, "published": None} for link in links]

    html = _decode(fetch_fn(index_url))
    links: list[str] = []
    seen: set[str] = set()

    if slug == "shacknews":
        found: list[tuple[int, str]] = []
        for href in _hrefs(html, index_url):
            parsed = urllib.parse.urlparse(href)
            host = (parsed.hostname or "").lower().removeprefix("www.")
            if host != "shacknews.com":
                continue
            match = re.match(r"^/article/(\d+)/([a-z0-9-]+-review-score)/?$", parsed.path, flags=re.I)
            if not match:
                continue
            canonical = f"https://www.shacknews.com/article/{match.group(1)}/{match.group(2).lower()}"
            if canonical not in seen:
                seen.add(canonical)
                found.append((int(match.group(1)), canonical))
        found.sort(key=lambda pair: pair[0], reverse=True)
        # Drop older featured reviews pinned at the top of the topic page.
        if found:
            newest = found[0][0]
            links = [url for art_id, url in found if newest - art_id <= 2000]
        return [{"title": "", "link": link, "published": None} for link in links]

    if slug == "playstation-lifestyle":
        found = []
        for href in _hrefs(html, index_url):
            parsed = urllib.parse.urlparse(href)
            host = (parsed.hostname or "").lower().removeprefix("www.")
            if host != "playstationlifestyle.net":
                continue
            match = re.match(r"^/review/(\d+)-([a-z0-9-]+)/?$", parsed.path, flags=re.I)
            if not match:
                continue
            canonical = f"https://www.playstationlifestyle.net/review/{match.group(1)}-{match.group(2).lower()}"
            if canonical not in seen:
                seen.add(canonical)
                found.append((int(match.group(1)), canonical))
        found.sort(key=lambda pair: pair[0], reverse=True)
        return [{"title": "", "link": url, "published": None} for _, url in found]

    if slug == "tom-s-guide":
        pages = [html]
        if days > 30:
            try:
                pages.append(_decode(fetch_fn(index_url.rstrip("/") + "/page/2")))
            except Exception:  # noqa: BLE001
                pass
        for page_html in pages:
            for href in _hrefs(page_html, index_url):
                parsed = urllib.parse.urlparse(href)
                host = (parsed.hostname or "").lower().removeprefix("www.")
                if host != "tomsguide.com":
                    continue
                path = parsed.path.rstrip("/")
                if not path.lower().startswith("/gaming/") or not path.lower().endswith("-review"):
                    continue
                canonical = f"https://www.tomsguide.com{path}"
                if canonical not in seen:
                    seen.add(canonical)
                    links.append(canonical)
        return [{"title": "", "link": link, "published": None} for link in links]

    return []


def candidate_rejection(slug: str, link: str, title: str) -> str | None:
    """Return a rejection reason for a feed/index item before fetching it."""
    path = urllib.parse.urlparse(link).path.lower()
    title = title or ""
    if slug == "hobby-consolas":
        if "/analisis-" in path or re.match(r"^\s*an[aá]lisis\b", title, flags=re.I):
            return None
        return "not-review"
    if slug == "fextralife":
        if "review" not in path:
            return "not-review"
        return None
    if slug == "metro-gamecentral":
        if METRO_SKIP_TITLE.search(title) or "round-up" in path or "readers-feature" in path:
            return "not-review"
        if METRO_HARDWARE_TITLE.search(title):
            return "not-game"
    if slug == "playstation-lifestyle":
        if GENERIC_NON_GAME.search(path.replace("-", " ")):
            return "not-game"
    if not re.search(r"review", link, re.I) and not re.search(r"review", title, re.I):
        return "not-review"
    return None


def hobby_consolas_score(html: str) -> tuple[float, float] | None:
    match = re.search(
        r'<p[^>]*class=["\'][^"\']*\bc-review-module__text-score\b[^"\']*["\'][^>]*>.*?<span[^>]*>\s*(\d+(?:[.,]\d+)?)\s*</span>',
        html or "",
        flags=re.I | re.S,
    )
    if not match:
        return None
    raw = float(match.group(1).replace(",", "."))
    if raw < 0 or raw > 100:
        return None
    return raw, 100.0


def fextralife_score(html: str) -> tuple[float, float] | None:
    match = re.search(
        r'<span[^>]*class=["\'][^"\']*\bfx-rating__container--rating\b[^"\']*["\'][^>]*>\s*(\d+(?:\.\d+)?)\s*</span>',
        html or "",
        flags=re.I,
    )
    if not match:
        return None
    raw = float(match.group(1))
    if raw < 0 or raw > 10:
        return None
    return raw, 10.0


def html_fallback_score(slug: str, html: str) -> tuple[float, float] | None:
    if slug == "easy-allies":
        return easy_allies_score(html)
    if slug == "hobby-consolas":
        return hobby_consolas_score(html)
    if slug == "fextralife":
        return fextralife_score(html)
    return None


def hobby_consolas_title(heading: str) -> str:
    """Extract <game> from 'Análisis de <game>: ...' or 'Análisis de <game>, ...'."""
    text = re.sub(r"\s+", " ", html_lib.unescape(heading or "")).strip()
    text = re.split(r"\s+\|\s+", text)[0]
    text = re.sub(r"^An[aá]lisis(?:\s+de)?\s*:?\s*", "", text, flags=re.I)
    # Comma separates the game from the tagline, even when the game has a colon subtitle.
    if "," in text:
        before_comma = text.split(",", 1)[0].strip()
        # If a colon already introduced a lowercase tagline before the comma, cut there.
        colon = re.search(r":\s+[a-záéíóúñ]", before_comma)
        text = before_comma[: colon.start()].strip() if colon else before_comma
    elif ":" in text:
        colon = re.search(r":\s+[a-záéíóúñ]", text)
        if colon:
            text = text[: colon.start()].strip()
        else:
            text = text.rsplit(":", 1)[0].strip()
    text = re.sub(r"\s*\([^)]*\)\s*$", "", text).strip()
    text = re.sub(
        r"\s+para\s+(?:Nintendo\s+Switch(?:\s+2)?|PS5|PS4|PlayStation\s+[45]|Xbox(?:\s+Series\s+[XS|]+)?|PC)(?:\s+y\s+.*)?$",
        "",
        text,
        flags=re.I,
    ).strip()
    return text.strip(" :-–—")


def toms_guide_keywords(html: str) -> list[str]:
    """Keywords from JSON-LD or the page's dfp_config block."""
    keywords: list[str] = []
    for match in re.finditer(
        r'<script[^>]+type=["\']application/ld\+json["\'][^>]*>(.*?)</script>',
        html or "",
        flags=re.I | re.S,
    ):
        try:
            payload = json.loads(match.group(1).strip())
        except json.JSONDecodeError:
            continue
        stack = [payload]
        while stack:
            cur = stack.pop()
            if isinstance(cur, dict):
                if "keywords" in cur:
                    keywords.extend(keyword_list(cur.get("keywords")))
                stack.extend(cur.values())
            elif isinstance(cur, list):
                stack.extend(cur)
    dfp = re.search(r'dfp_config\s*=\s*\{.*?"keywords"\s*:\s*"([^"]*)"', html or "", flags=re.S)
    if dfp:
        keywords.extend(keyword_list(dfp.group(1)))
    return list(dict.fromkeys(keywords))


def toms_guide_slug_title(url: str) -> str:
    path = urllib.parse.urlparse(url).path.rstrip("/")
    seg = path.rsplit("/", 1)[-1]
    seg = re.sub(r"-review$", "", seg, flags=re.I)
    return seg.replace("-", " ").strip()


def toms_guide_title(title: str, url: str, keywords: list[str]) -> str:
    from game_identity import fold_series_tokens, match_key

    slug_title = toms_guide_slug_title(url)
    if not slug_title:
        return title
    slug_key = fold_series_tokens(match_key(slug_title))
    title_key = fold_series_tokens(match_key(title))
    if title_key == slug_key:
        return title
    # Prefer a keyword that names the same game as the URL slug.
    for kw in keywords:
        if "_" in kw:
            continue
        if fold_series_tokens(match_key(kw)) == slug_key:
            return kw
    return slug_title


def shacknews_non_game(html: str, url: str, title: str) -> bool:
    topics = {
        t.lower()
        for t in re.findall(
            r'href=["\'](?:https?://(?:www\.)?shacknews\.com)?/topic/([^/"\']+)/?["\']',
            html or "",
            flags=re.I,
        )
    }
    if topics & SHACKNEWS_MOVIE_TOPICS:
        return True
    path_words = urllib.parse.urlparse(url).path.replace("-", " ")
    if SHACKNEWS_HARDWARE.search(path_words) or SHACKNEWS_HARDWARE.search(title or ""):
        return True
    return False


def page_rejection(slug: str, html: str, url: str, title: str) -> str | None:
    if slug == "shacknews" and shacknews_non_game(html, url, title):
        return "not-game"
    if slug == "tom-s-guide":
        kws = {k.lower() for k in toms_guide_keywords(html)}
        if "channel_gaming_software" not in kws:
            return "not-game"
    if slug == "metro-gamecentral":
        heading = page_heading(html)
        if METRO_SKIP_TITLE.search(heading):
            return "not-review"
        if METRO_HARDWARE_TITLE.search(heading):
            return "not-game"
    if slug == "playstation-lifestyle" and GENERIC_NON_GAME.search(title or ""):
        return "not-game"
    return None


def fallback_review_from_html(
    html: str, url: str, outlet: dict, *, feed_title: str | None = None
) -> dict | None:
    slug = outlet.get("slug") or ""
    if slug == "easy-allies":
        return parse_easy_allies_review(html, url)
    if slug not in ("hobby-consolas", "fextralife"):
        return None
    pair = html_fallback_score(slug, html)
    if pair is None:
        return None
    raw, best = pair
    heading = page_heading(html) or (feed_title or "")
    if slug == "hobby-consolas":
        title = hobby_consolas_title(heading) or hobby_consolas_title(feed_title or "")
        author = meta_content(html, "author") or meta_content(html, "article:author")
    else:
        from discover_recent import reviewed_title

        title = reviewed_title({}, html, url, site_names=(outlet.get("name") or "",))
        title = html_lib.unescape(title)
        if (not title or title == url) and feed_title:
            title = re.sub(r"\s+review\b.*$", "", feed_title, flags=re.I).strip()
        author = meta_content(html, "article:author") or meta_content(html, "author")
    if not title:
        return None
    date_val = meta_content(html, "article:published_time")
    desc = meta_content(html, "og:description") or meta_content(html, "description") or ""
    from collect import excerpt_of
    from platform_keys import attributed_platforms

    excerpt = excerpt_of(desc)
    canonical = https_url(url.split("#", 1)[0])
    return {
        "title": title,
        "score": round(max(0.0, min(100.0, raw / best * 100.0)), 2),
        "raw_score": raw,
        "scale_max": best,
        "excerpt": excerpt,
        "author": author,
        "date": date_val,
        "url": canonical,
        "outlet_slug": outlet.get("slug"),
        "outlet_name": outlet.get("name"),
        "platforms": attributed_platforms(canonical, excerpt, html),
        "dlc_context": {"headline": heading, "extra": [], "keywords": []},
        "section": article_section(html),
    }


__all__ = [
    "HTML_FALLBACK_OUTLETS",
    "candidate_rejection",
    "fallback_review_from_html",
    "hobby_consolas_title",
    "html_fallback_score",
    "https_url",
    "meta_content",
    "outlet_scale",
    "page_heading",
    "page_rejection",
    "review_index_items",
    "toms_guide_keywords",
    "toms_guide_slug_title",
    "toms_guide_title",
]
