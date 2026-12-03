#!/usr/bin/env python3
"""Rebuild Adrenaline Vault review URLs without Metacritic.

avault.com was sold and no longer hosts the reviews. Source of truth:

  1. Old PC Gaming's AVault index (curated Wayback links for PC reviews)
  2. archive.org Wayback availability for console paths and anything missing
  3. --rescrape: pull Overall star score + excerpt from Wayback HTML
     (via Google Translate website proxy; direct archive.org is often blocked)

Writes data/avault_snapshots.json, then updates seed_reviews.json and the
live SQLite DB. Drops wrong attachments (e.g. Half-Life 2 Deathmatch sharing
the single-player HL2 page). Never stores a live avault.com URL.
"""

from __future__ import annotations

import argparse
import json
import re
import sqlite3
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor, as_completed
from html import unescape
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data"
DB = ROOT / "sourcecritic.db"
SEED = DATA / "seed_reviews.json"
SNAPSHOTS = DATA / "avault_snapshots.json"
OUTLET_SLUG = "adrenaline-vault"
OLDPC_INDEX = "https://oldpcgaming.net/the-adrenaline-vault-archive/"
UA = (
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
)
WAYBACK_TS = "20070601"
STAR_SCALE = 5.0
EXCERPT_MAX = 280
FETCH_PAUSE_S = 5.0
MAX_PAGES = 8


def http_text(url: str, timeout: int = 40) -> str:
    request = urllib.request.Request(
        url,
        headers={"User-Agent": UA, "Accept": "text/html,application/json"},
    )
    with urllib.request.urlopen(request, timeout=timeout) as response:
        return response.read().decode("utf-8", "replace")


def normalize_archive_url(url: str, *, prefer_id: bool = True) -> str:
    """Clean Wayback AVault URLs (:80 noise; optional id_ raw snapshot)."""
    cleaned = url.replace("://www.avault.com:80/", "://www.avault.com/")
    cleaned = cleaned.replace("://avault.com:80/", "://avault.com/")
    if prefer_id:
        cleaned = re.sub(
            r"(https?://web\.archive\.org/web/\d+)(id_)?/",
            r"\1id_/",
            cleaned,
            count=1,
        )
    else:
        cleaned = re.sub(
            r"(https?://web\.archive\.org/web/\d+)id_/",
            r"\1/",
            cleaned,
            count=1,
        )
    return cleaned


def archive_id_url(url: str) -> str:
    return normalize_archive_url(url, prefer_id=True)


def page_url(base: str, page: int) -> str:
    """Set or replace page=N on an AVault review_temp URL."""
    parsed = urllib.parse.urlparse(base)
    # Query may sit after the embedded origin in a Wayback path.
    if "game=" in (parsed.path or "") and not parsed.query:
        # e.g. .../review_temp.asp?game=hl2 embedded; urllib may split wrong.
        if "?" in base:
            head, q = base.split("?", 1)
            params = urllib.parse.parse_qs(q, keep_blank_values=True)
            params["page"] = [str(page)]
            return head + "?" + urllib.parse.urlencode(
                {k: v[0] for k, v in params.items()}, doseq=False
            )
    query = urllib.parse.parse_qs(parsed.query, keep_blank_values=True)
    query["page"] = [str(page)]
    flat = {k: v[0] for k, v in query.items()}
    return urllib.parse.urlunparse(parsed._replace(query=urllib.parse.urlencode(flat)))


def fetch_via_translate(url: str, *, retries: int = 5) -> str:
    """Fetch Wayback HTML through Google Translate website proxy."""
    candidates = []
    for prefer_id in (True, False):
        target = normalize_archive_url(url, prefer_id=prefer_id)
        if target not in candidates:
            candidates.append(target)
    last_err: Exception | None = None
    for target in candidates:
        proxy = (
            "https://translate.google.com/website?sl=auto&tl=en&u="
            + urllib.parse.quote(target, safe="")
        )
        for attempt in range(retries):
            try:
                request = urllib.request.Request(
                    proxy,
                    headers={
                        "User-Agent": UA,
                        "Accept": "text/html,application/xhtml+xml",
                        "Accept-Language": "en-US,en;q=0.9",
                    },
                )
                with urllib.request.urlopen(request, timeout=90) as response:
                    return response.read().decode("latin-1", "replace")
            except urllib.error.HTTPError as err:
                last_err = err
                if err.code in (429, 503, 502):
                    time.sleep(12 * (attempt + 1))
                    continue
                if err.code == 404:
                    break  # try next URL variant
                raise
            except (urllib.error.URLError, TimeoutError, OSError) as err:
                last_err = err
                time.sleep(6 * (attempt + 1))
    raise RuntimeError(f"fetch failed for {url}: {last_err}")


def _stars_from_blob(blob: str) -> float | None:
    stars = re.search(r"(\d+(?:\.\d+)?)\s*Stars?", blob, flags=re.I)
    if stars:
        return float(stars.group(1))
    stars = re.search(r"stars?(\d+(?:\.\d+)?)", blob, flags=re.I)
    if stars:
        return float(stars.group(1))
    return None


def parse_overall(html: str) -> tuple[float | None, str | None]:
    """Return (stars, overall-blurb) from the AVault score table."""
    match = re.search(
        r"Overall:</b>\s*<img([^>]+)>(.*?)(?:</p>|</td>|Graphics:|SEAL of)",
        html,
        flags=re.I | re.S,
    )
    if not match:
        match = re.search(
            r"Overall:</B>\s*<img([^>]+)>(.*?)(?:</p>|</td>|Graphics:|SEAL of)",
            html,
            flags=re.I | re.S,
        )
    if match:
        attrs, after = match.group(1), match.group(2)
        stars = None
        for attr in re.findall(r'(?:title|alt|src)="([^"]*)"', attrs, flags=re.I):
            stars = _stars_from_blob(attr)
            if stars is not None:
                break
        blurb = re.sub(r"<[^>]+>", " ", after)
        blurb = unescape(blurb)
        blurb = re.sub(r"\s+", " ", blurb).strip()
        if len(blurb) < 40:
            blurb = None
        else:
            blurb = blurb[:EXCERPT_MAX]
        return stars, blurb
    # Fallback: star filename near Overall without capturing blurb.
    block = re.search(
        r"Overall:.*?(?:stars?\d|star\d)[^\"']*",
        html,
        flags=re.I | re.S,
    )
    if block:
        return _stars_from_blob(block.group(0)), None
    return None, None


def parse_excerpt(html: str) -> str | None:
    """First substantial review paragraph (skip chrome / ads / ASP source)."""
    skip = re.compile(
        r"freefind|adrenaline vault web site|newworld|phpads|"
        r"click here|advertisement|all rights reserved|webmaster@|"
        r"<%|%>|endpage|cint\(page\)",
        re.I,
    )
    for raw in re.findall(r"<p\b[^>]*>(.*?)</p>", html, flags=re.I | re.S):
        text = re.sub(r"<[^>]+>", " ", raw)
        text = unescape(text)
        text = re.sub(r"\s+", " ", text).strip()
        if len(text) < 80 or skip.search(text):
            continue
        if text.lower().startswith("by ") and len(text) < 120:
            continue
        return text[:EXCERPT_MAX]
    for raw in re.findall(r"<font\b[^>]*>(.*?)</font>", html, flags=re.I | re.S):
        text = re.sub(r"<[^>]+>", " ", raw)
        text = unescape(text)
        text = re.sub(r"\s+", " ", text).strip()
        if len(text) < 100 or skip.search(text):
            continue
        return text[:EXCERPT_MAX]
    return None


def print_review_candidates(review_url: str) -> list[str]:
    """Build Wayback print_review.asp candidates from a review_temp snapshot URL."""
    code = game_code(review_url)
    if not code:
        return []
    match = re.search(r"(https?://web\.archive\.org/web/\d+(?:id_)?/)", review_url)
    prefix = match.group(1) if match else "https://web.archive.org/web/20070601/"
    # Prefer same timestamp; availability lookup fills gaps below.
    paths = [
        f"http://www.avault.com/reviews/print_review.asp?game={code}",
        f"http://www.avault.com/consoles/reviews/print_review.asp?game={code}",
    ]
    out = [prefix + path for path in paths]
    for path in paths:
        found = wayback_snapshot(path)
        if found and found not in out:
            out.append(found)
    return out


def _apply_parsed(result: dict, stars: float, blurb: str | None, body: str | None, page_label) -> None:
    result["raw_score"] = stars
    result["score_norm"] = round(stars / STAR_SCALE * 100.0, 1)
    result["score_page"] = page_label
    result["excerpt"] = blurb or body


def scrape_avault_review(url: str) -> dict:
    """Walk page=1..N until Overall stars appear; fall back to print_review."""
    result: dict = {
        "raw_score": None,
        "scale_max": STAR_SCALE,
        "score_norm": None,
        "excerpt": None,
        "pages_fetched": 0,
        "score_page": None,
        "error": None,
    }
    if not url or "web.archive.org" not in url:
        result["error"] = "not an archive URL"
        return result
    base = normalize_archive_url(url, prefer_id=False)
    # Strip existing page= so page_url can set it cleanly.
    if "page=" in base:
        base = re.sub(r"([&?])page=\d+", r"\1", base)
        base = base.replace("?&", "?").rstrip("&").rstrip("?")
    body_excerpt: str | None = None
    consecutive_misses = 0
    try:
        for page in range(1, MAX_PAGES + 1):
            target = page_url(base, page) if "game=" in base else base
            if page > 1 and "game=" not in base:
                break
            time.sleep(FETCH_PAUSE_S if page > 1 or result["pages_fetched"] else 1.0)
            try:
                html = fetch_via_translate(target)
            except RuntimeError as err:
                # Some timestamps only archived a subset of pages.
                if "404" in str(err):
                    consecutive_misses += 1
                    if consecutive_misses >= 2:
                        break
                    continue
                raise
            consecutive_misses = 0
            result["pages_fetched"] = page
            # Soft-fail Wayback interstitial (title only, no review body).
            title_m = re.search(r"<title>([^<]+)</title>", html, flags=re.I)
            title = (title_m.group(1) if title_m else "").strip().lower()
            if title in {"wayback machine", "internet archive"} and "overall" not in html.lower():
                consecutive_misses += 1
                continue
            if body_excerpt is None:
                body_excerpt = parse_excerpt(html)
            stars, overall_blurb = parse_overall(html)
            if stars is not None:
                if stars < 0 or stars > STAR_SCALE:
                    result["error"] = f"out-of-range stars {stars}"
                    return result
                _apply_parsed(result, stars, overall_blurb, body_excerpt, page)
                return result
            if len(html) < 2000 and "review" not in html.lower():
                consecutive_misses += 1
                continue
            if page > 1 and "next.gif" not in html.lower() and f"page={page + 1}" not in html:
                break

        # Fallback: single-page print_review.asp (often archived even when page=N isn't).
        for print_url in print_review_candidates(url):
            time.sleep(FETCH_PAUSE_S)
            try:
                html = fetch_via_translate(print_url)
            except RuntimeError:
                continue
            result["pages_fetched"] = (result["pages_fetched"] or 0) + 1
            if body_excerpt is None:
                body_excerpt = parse_excerpt(html)
            stars, overall_blurb = parse_overall(html)
            if stars is not None and 0 <= stars <= STAR_SCALE:
                _apply_parsed(result, stars, overall_blurb, body_excerpt, "print")
                result["print_url"] = print_url
                # Prefer print_review as the openable URL: review_temp often
                # archives unexecuted ASP (<% if page = 1 %>) which is unreadable.
                result["preferred_url"] = normalize_archive_url(print_url, prefer_id=False)
                return result

        if result["raw_score"] is None:
            result["error"] = "no Overall stars found"
        if result["raw_score"] is not None and not result["excerpt"]:
            result["excerpt"] = body_excerpt
    except Exception as err:  # noqa: BLE001 — surface per-review failure
        result["error"] = f"{type(err).__name__}: {err}"
    return result


def https_archive(url: str) -> str:
    if url.startswith("http://web.archive.org/"):
        return "https://" + url[len("http://") :]
    return url


def game_code(url: str | None) -> str | None:
    if not url or "game=" not in url:
        return None
    return urllib.parse.unquote(url.split("game=")[-1].split("&")[0].split("#")[0]).lower()


def load_oldpc_index(html: str | None = None) -> dict[str, dict]:
    if html is None:
        html = http_text(OLDPC_INDEX)
    out: dict[str, dict] = {}
    for href, inner in re.findall(
        r'<a[^>]+href="([^"]+)"[^>]*>(.*?)</a>', html, flags=re.I | re.S
    ):
        if "review_temp.asp" not in href:
            continue
        href = unescape(href).replace("&amp;", "&")
        title = re.sub(r"<[^>]+>", "", inner)
        title = re.sub(r"\s+", " ", title).strip()
        code = game_code(href)
        if not code:
            continue
        out[code] = {
            "title": title,
            "url": https_archive(href),
            "source": "oldpcgaming-index",
        }
    return out


def wayback_snapshot(origin: str) -> str | None:
    """Closest 2007-era snapshot for a dead avault.com article URL."""
    parsed = urllib.parse.urlparse(origin)
    host = (parsed.hostname or "").lower().removeprefix("www.")
    if host != "avault.com":
        # Peel archive URL back to the embedded origin when refreshing.
        match = re.search(r"https?://(?:www\.)?avault\.com[^\s\"']*", origin)
        if not match:
            return None
        origin = match.group(0)
        parsed = urllib.parse.urlparse(origin)
        host = "avault.com"
    bare = (parsed.path or "") + (("?" + parsed.query) if parsed.query else "")
    candidates = [
        f"http://www.avault.com{bare}",
        f"http://avault.com{bare}",
        f"https://www.avault.com{bare}",
        f"https://avault.com{bare}",
    ]
    for candidate in candidates:
        api = (
            "https://archive.org/wayback/available?timestamp="
            + WAYBACK_TS
            + "&url="
            + urllib.parse.quote(candidate, safe="")
        )
        try:
            data = json.loads(http_text(api, timeout=20))
        except (urllib.error.URLError, TimeoutError, OSError, json.JSONDecodeError):
            continue
        snap = (data.get("archived_snapshots") or {}).get("closest") or {}
        found = snap.get("url") or ""
        timestamp = str(snap.get("timestamp") or "")
        if not snap.get("available") or str(snap.get("status")) != "200":
            continue
        if not timestamp or int(timestamp[:4]) > 2012:
            continue
        return https_archive(found)
    return None


def origin_from_archive(url: str) -> str | None:
    match = re.search(r"(https?://(?:www\.)?avault\.com[^\s\"']*)", url)
    return match.group(1) if match else None


def build_entries(
    rows: list[tuple],
    pc_index: dict[str, dict],
    *,
    refresh_wayback: bool,
) -> dict[str, dict]:
    entries: dict[str, dict] = {}
    for slug, title, url, score, scale, excerpt in rows:
        code = game_code(url)
        entry = {
            "game_slug": slug,
            "game_title": title,
            "code": code,
            "score": score,
            "scale_max": scale,
            "excerpt": (excerpt or "")[:280] or None,
            "url": url,
            "verified_title": None,
            "source": None,
            "keep": True,
            "notes": [],
        }
        if slug == "half-life-2-deathmatch":
            entry["keep"] = False
            entry["notes"].append(
                "Same Half-Life 2 single-player page (game=hl2); not a Deathmatch review."
            )
            entries[slug] = entry
            continue

        if code and code in pc_index:
            entry["verified_title"] = pc_index[code]["title"]
            entry["notes"].append("Matched Old PC Gaming PC index by game code.")

        # Index timestamps are sometimes reused across many games. Prefer a
        # Wayback availability hit (status 200) for the openable URL.
        origin = origin_from_archive(url or "") or url
        if url and "web.archive.org" in url and not refresh_wayback:
            entry["url"] = https_archive(url)
            entry["source"] = "wayback-availability"
            entry["notes"].append("Kept existing Wayback snapshot.")
        else:
            archived = wayback_snapshot(origin) if origin else None
            if archived:
                entry["url"] = archived
                entry["source"] = "wayback-availability"
                entry["notes"].append("Resolved via Wayback availability API.")
            elif code and code in pc_index:
                # Fallback: curated index URL when availability is down.
                entry["url"] = pc_index[code]["url"]
                entry["source"] = "oldpcgaming-index"
                entry["notes"].append("Fell back to Old PC Gaming index URL.")
            else:
                entry["keep"] = False
                entry["notes"].append("No openable archive snapshot found.")
        entries[slug] = entry
    return entries


def apply_db(entries: dict[str, dict], *, with_scores: bool = False) -> tuple[int, int]:
    con = sqlite3.connect(DB)
    outlet_id = con.execute(
        "SELECT id FROM outlets WHERE slug=?", (OUTLET_SLUG,)
    ).fetchone()
    if not outlet_id:
        raise SystemExit(f"missing outlet {OUTLET_SLUG}")
    outlet_id = outlet_id[0]
    updated = 0
    deleted = 0
    for slug, entry in entries.items():
        game = con.execute("SELECT id FROM games WHERE slug=?", (slug,)).fetchone()
        if not game:
            continue
        game_id = game[0]
        if not entry["keep"]:
            cur = con.execute(
                "DELETE FROM reviews WHERE outlet_id=? AND game_id=?",
                (outlet_id, game_id),
            )
            deleted += cur.rowcount
            continue
        if with_scores and entry.get("raw_score") is not None:
            cur = con.execute(
                """
                UPDATE reviews
                SET review_url=?,
                    raw_score=?,
                    scale_max=?,
                    raw_score_norm=?,
                    excerpt=?
                WHERE outlet_id=? AND game_id=?
                """,
                (
                    entry["url"],
                    float(entry["raw_score"]),
                    STAR_SCALE,
                    float(entry["score_norm"]),
                    entry.get("excerpt"),
                    outlet_id,
                    game_id,
                ),
            )
        else:
            cur = con.execute(
                "UPDATE reviews SET review_url=? WHERE outlet_id=? AND game_id=?",
                (entry["url"], outlet_id, game_id),
            )
        updated += cur.rowcount
    con.commit()
    return updated, deleted


def _rewrite_seed_game_block(text: str, game_slug: str, mutator) -> tuple[str, bool]:
    """Find the game object for slug, mutate it, splice JSON back."""
    key = f'"{game_slug}"'
    idx = text.find(key)
    if idx == -1:
        return text, False
    brace = text.find("{", text.find(":", idx))
    if brace == -1:
        return text, False
    obj, end = json.JSONDecoder().raw_decode(text, brace)
    if not mutator(obj):
        return text, False
    dumped = json.dumps(obj, indent=2, ensure_ascii=False)
    lines = dumped.splitlines()
    nested = lines[0] + "\n" + "\n".join("  " + line for line in lines[1:])
    return text[:brace] + nested + text[end:], True


def apply_seed_surgical(
    entries: dict[str, dict], old_urls: dict[str, str], *, with_scores: bool = False
) -> tuple[int, int]:
    """Replace AVault URLs (and optionally scores) without rewriting the whole seed."""
    text = SEED.read_text(encoding="utf-8")
    replaced = 0
    for slug, entry in entries.items():
        if not entry["keep"]:
            continue
        old = old_urls.get(slug)
        new = entry["url"]
        if old and new and old != new and old in text:
            text = text.replace(old, new)
            replaced += 1

    removed = 0
    drop = entries.get("half-life-2-deathmatch")
    if drop and not drop["keep"]:

        def drop_avault(obj: dict) -> bool:
            reviews = obj.get("reviews") or []
            new_reviews = [r for r in reviews if r.get("slug") != OUTLET_SLUG]
            if len(new_reviews) == len(reviews):
                return False
            nonlocal removed
            removed = len(reviews) - len(new_reviews)
            obj["reviews"] = new_reviews
            return True

        text, _ = _rewrite_seed_game_block(text, "half-life-2-deathmatch", drop_avault)

    scored = 0
    if with_scores:
        for slug, entry in entries.items():
            if not entry["keep"] or entry.get("raw_score") is None:
                continue

            def patch(obj: dict, e=entry) -> bool:
                reviews = obj.get("reviews") or []
                for review in reviews:
                    if review.get("slug") != OUTLET_SLUG:
                        continue
                    review["score"] = float(e["score_norm"])
                    review["raw_score"] = float(e["raw_score"])
                    review["scale_max"] = STAR_SCALE
                    review["source"] = "outlet"
                    if e.get("excerpt"):
                        review["excerpt"] = e["excerpt"]
                    if e.get("url"):
                        review["url"] = e["url"]
                    return True
                return False

            text, ok = _rewrite_seed_game_block(text, slug, patch)
            if ok:
                scored += 1

    SEED.write_text(text, encoding="utf-8")
    return (replaced + scored) if with_scores else replaced, removed


def update_catalog_homepage() -> None:
    home = (
        "https://web.archive.org/web/20070607165449/http://www.avault.com:80/"
    )
    for path in (DATA / "outlets.json", DATA / "catalog_outlets.json"):
        if not path.exists():
            continue
        payload = json.loads(path.read_text(encoding="utf-8"))
        if path.name == "outlets.json":
            for outlet in payload.get("outlets", []):
                if outlet.get("slug") == OUTLET_SLUG:
                    outlet["homepage"] = home
                    outlet["domain"] = "avault.com"
                    outlet["scale_max"] = STAR_SCALE
        else:
            entry = (payload.get("outlets") or {}).get(OUTLET_SLUG)
            if entry:
                entry["homepage"] = home
                entry["scrape_adapter"] = "custom:adrenaline-vault"
                entry["status"] = "archive"
                entry["review_index_urls"] = [OLDPC_INDEX]
                entry["scale"] = "0-5"
        path.write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def load_snapshot_entries() -> dict[str, dict]:
    if not SNAPSHOTS.exists():
        raise SystemExit(f"missing {SNAPSHOTS}; run without --rescrape first")
    payload = json.loads(SNAPSHOTS.read_text(encoding="utf-8"))
    return payload.get("reviews") or {}


def write_snapshots(entries: dict[str, dict]) -> None:
    SNAPSHOTS.write_text(
        json.dumps(
            {
                "outlet": OUTLET_SLUG,
                "index": OLDPC_INDEX,
                "reviews": entries,
            },
            indent=2,
            ensure_ascii=False,
        )
        + "\n",
        encoding="utf-8",
    )


def rescrape_entries(entries: dict[str, dict], *, only: set[str] | None = None) -> dict[str, dict]:
    """Fetch score + excerpt for each keep entry; mutate entries in place."""
    targets = [
        (slug, entry)
        for slug, entry in sorted(entries.items())
        if entry.get("keep") and entry.get("url") and (only is None or slug in only)
    ]
    print(f"rescraping {len(targets)} reviews via Translate→Wayback", flush=True)
    ok = 0
    for i, (slug, entry) in enumerate(targets, 1):
        print(f"  [{i}/{len(targets)}] {slug} ...", flush=True)
        scraped = scrape_avault_review(entry["url"])
        entry["scrape"] = scraped
        if scraped.get("raw_score") is not None:
            entry["raw_score"] = scraped["raw_score"]
            entry["scale_max"] = STAR_SCALE
            entry["score"] = scraped["score_norm"]
            entry["score_norm"] = scraped["score_norm"]
            if scraped.get("excerpt"):
                entry["excerpt"] = scraped["excerpt"]
            if scraped.get("preferred_url"):
                entry["url"] = scraped["preferred_url"]
            entry["content_source"] = "outlet"
            entry["notes"] = list(entry.get("notes") or [])
            note = (
                f"Scraped Overall {scraped['raw_score']}/{STAR_SCALE:g} "
                f"from archive page {scraped.get('score_page')}."
            )
            if note not in entry["notes"]:
                entry["notes"].append(note)
            ok += 1
            print(
                f"    -> {scraped['raw_score']}/{STAR_SCALE:g} "
                f"(norm {scraped['score_norm']}) pages={scraped['pages_fetched']}",
                flush=True,
            )
        else:
            print(f"    -> FAIL {scraped.get('error')}", flush=True)
        # Be kind to the proxy between games.
        time.sleep(FETCH_PAUSE_S)
    print(f"rescrape ok={ok} fail={len(targets) - ok}", flush=True)
    return entries


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--refresh-wayback",
        action="store_true",
        help="Re-query Wayback availability for non-index URLs",
    )
    parser.add_argument(
        "--index-html",
        type=Path,
        help="Use a saved Old PC Gaming index HTML instead of fetching",
    )
    parser.add_argument(
        "--rescrape",
        action="store_true",
        help="Extract Overall stars + excerpt from Wayback HTML (Translate proxy)",
    )
    parser.add_argument(
        "--only",
        nargs="*",
        help="With --rescrape, limit to these game slugs",
    )
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    if args.rescrape and not args.refresh_wayback and SNAPSHOTS.exists() and not args.index_html:
        entries = load_snapshot_entries()
        # Refresh URLs from DB when present so we don't scrape stale paths.
        con = sqlite3.connect(DB)
        rows = con.execute(
            """
            SELECT g.slug, r.review_url
            FROM reviews r
            JOIN games g ON g.id = r.game_id
            JOIN outlets o ON o.id = r.outlet_id
            WHERE o.slug = ?
            """,
            (OUTLET_SLUG,),
        ).fetchall()
        for slug, url in rows:
            if slug in entries and url:
                entries[slug]["url"] = https_archive(url)
        only = set(args.only) if args.only else None
        rescrape_entries(entries, only=only)
        write_snapshots(entries)
        if args.dry_run:
            return
        old_urls = {slug: entry.get("url") for slug, entry in entries.items()}
        replaced, removed = apply_seed_surgical(entries, old_urls, with_scores=True)
        print(f"seed patched={replaced} removed={removed}", flush=True)
        updated, deleted = apply_db(entries, with_scores=True)
        print(f"db updated={updated} deleted={deleted}", flush=True)
        update_catalog_homepage()
        print("catalog scale/homepage updated", flush=True)
        return

    if args.index_html:
        pc_index = load_oldpc_index(args.index_html.read_text(encoding="utf-8", errors="replace"))
    else:
        print(f"fetching {OLDPC_INDEX}", flush=True)
        pc_index = load_oldpc_index()
    print(f"oldpc index codes: {len(pc_index)}", flush=True)

    con = sqlite3.connect(DB)
    rows = con.execute(
        """
        SELECT g.slug, g.title, r.review_url, r.raw_score, r.scale_max, r.excerpt
        FROM reviews r
        JOIN games g ON g.id = r.game_id
        JOIN outlets o ON o.id = r.outlet_id
        WHERE o.slug = ?
        ORDER BY g.slug
        """,
        (OUTLET_SLUG,),
    ).fetchall()
    print(f"db reviews: {len(rows)}", flush=True)

    entries = build_entries(rows, pc_index, refresh_wayback=args.refresh_wayback)
    # Fill console/missing that still need a live availability lookup when requested,
    # or when they somehow still point at bare avault.com.
    pending = [
        (slug, entry)
        for slug, entry in entries.items()
        if entry["keep"]
        and entry["url"]
        and "web.archive.org" not in entry["url"]
    ]
    if pending:
        print(f"resolving {len(pending)} bare URLs via Wayback", flush=True)
        with ThreadPoolExecutor(max_workers=6) as pool:
            futures = {
                pool.submit(wayback_snapshot, entry["url"]): slug
                for slug, entry in pending
            }
            for future in as_completed(futures):
                slug = futures[future]
                found = future.result()
                if found:
                    entries[slug]["url"] = found
                    entries[slug]["source"] = "wayback-availability"
                else:
                    entries[slug]["keep"] = False
                    entries[slug]["notes"].append("Wayback lookup failed.")

    if args.rescrape:
        only = set(args.only) if args.only else None
        rescrape_entries(entries, only=only)

    write_snapshots(entries)
    keep = sum(1 for entry in entries.values() if entry["keep"])
    print(f"wrote {SNAPSHOTS} keep={keep} drop={len(entries) - keep}", flush=True)
    for slug, entry in entries.items():
        mark = "KEEP" if entry["keep"] else "DROP"
        score = entry.get("raw_score")
        score_bit = f" {score}/{STAR_SCALE:g}" if score is not None else ""
        print(f"  {mark} {slug} [{entry.get('source')}]{score_bit} {entry['url']}", flush=True)

    if args.dry_run:
        return

    old_urls = {slug: url for slug, _title, url, *_rest in rows if url}
    replaced, removed = apply_seed_surgical(
        entries, old_urls, with_scores=bool(args.rescrape)
    )
    print(f"seed replaced={replaced} removed={removed}", flush=True)
    updated, deleted = apply_db(entries, with_scores=bool(args.rescrape))
    print(f"db updated={updated} deleted={deleted}", flush=True)
    update_catalog_homepage()
    print("catalog homepage/adapter updated", flush=True)


if __name__ == "__main__":
    main()
