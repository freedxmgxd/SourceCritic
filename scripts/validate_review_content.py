#!/usr/bin/env python3
"""Validate that counted review links are about the right game with the right score.

Fetches each scored, structurally-verifiable review URL (cached, rate-limited,
retries). Marks content_ok=0 when:
  - the page is clearly about a different work, or
  - an extracted page score (0–100) differs from our raw_score_norm by >5.

Reviews with no extractable score stay counted and are logged as score_unchecked.

Writes:
  data/review_content_mismatches.csv
  data/review_content_mismatches.json
  data/review_content_unchecked.csv
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import re
import sqlite3
import sys
import time
import unicodedata
from concurrent.futures import ThreadPoolExecutor, wait as concurrent_wait
from html import unescape
from pathlib import Path
from threading import Lock
from urllib.error import HTTPError, URLError
from urllib.parse import urlparse
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from outlet_adapters import normalize_score  # noqa: E402
from recover_review_urls import (  # noqa: E402
    ensure_schema,
    openable_archive,
    openable_original,
)
from review_scope import blocks_with_context, keyword_list, non_game_reason  # noqa: E402

DB = ROOT / "sourcecritic.db"
CACHE = ROOT / "data" / "http_cache"
MISMATCH_CSV = ROOT / "data" / "review_content_mismatches.csv"
MISMATCH_JSON = ROOT / "data" / "review_content_mismatches.json"
UNCHECKED_CSV = ROOT / "data" / "review_content_unchecked.csv"
TOTALS_CSV = ROOT / "data" / "review_content_mismatch_totals.csv"

UA = (
    "Mozilla/5.0 (compatible; SourceCriticBot/1.0; +https://sourcecritic.com/about/)"
)
MIN_INTERVAL = 0.2
RETRIES = 2
FETCH_TIMEOUT = 10
SCORE_TOLERANCE = 5.0

_host_locks: dict[str, Lock] = {}
_host_last: dict[str, float] = {}
_meta_lock = Lock()

STOP = {
    "the",
    "a",
    "an",
    "of",
    "and",
    "for",
    "to",
    "on",
    "in",
    "at",
    "by",
    "or",
    "with",
    "from",
    "review",
    "reviews",
    "game",
    "games",
    "pc",
    "ps4",
    "ps5",
    "xbox",
    "switch",
    "edition",
    "remastered",
    "remaster",
    "remake",
    "hd",
    "definitive",
    "complete",
    "goty",
}

TV_MARKERS = (
    " season ",
    " episode ",
    " ep ",
    " tv series ",
    " television ",
    " arrow season ",
    " the punisher ",
    " marvels the punisher ",
    " telltale series episode ",
    " telltale seres episode ",  # known IGN typo in slug
    " children of arkham ",
    " the judas goat ",
)


def ensure_content_ok(db: sqlite3.Connection) -> None:
    ensure_schema(db)
    cols = {row[1] for row in db.execute("PRAGMA table_info(reviews)")}
    if "content_ok" not in cols:
        db.execute(
            "ALTER TABLE reviews ADD COLUMN content_ok INTEGER NOT NULL DEFAULT 1"
        )
        db.commit()


def norm_text(value: str) -> str:
    text = unicodedata.normalize("NFD", value or "")
    text = "".join(ch for ch in text if unicodedata.category(ch) != "Mn")
    text = text.replace("'", "").replace("’", "").replace("‘", "").lower()
    text = re.sub(r"[^a-z0-9]+", " ", text)
    return re.sub(r"\s+", " ", text).strip()


# Catalog titles use "(1998)" / "(2026)" only to disambiguate; pages almost
# never repeat that year, so it must not be required for a game match.
YEAR_DISAMBIG = re.compile(r"\((?:19|20)\d{2}\)")


def title_for_match(value: str) -> str:
    """Strip parenthetical years used as catalog separators, not title words."""
    return YEAR_DISAMBIG.sub(" ", value or "").strip()


ROMAN_TO_INT = {
    "i": "1",
    "ii": "2",
    "iii": "3",
    "iv": "4",
    "v": "5",
    "vi": "6",
    "vii": "7",
    "viii": "8",
    "ix": "9",
    "x": "10",
    "xi": "11",
    "xii": "12",
    "xiii": "13",
    "xiv": "14",
    "xv": "15",
    "xvi": "16",
    "xvii": "17",
    "xviii": "18",
    "xix": "19",
    "xx": "20",
}


def fold_number_token(word: str) -> str:
    """Map roman numerals onto arabic so 'III' matches '3'."""
    return ROMAN_TO_INT.get(word, word)


_GTA_COMPACT = re.compile(r"^gta(ii|iii|iv|v|vi|vii|viii|ix|x|\d+)$")


def tokens(value: str) -> list[str]:
    words = norm_text(value).split()
    out = []
    for w in words:
        if w in STOP:
            continue
        if w == "gta":
            out.extend(("grand", "theft", "auto"))
            continue
        compact = _GTA_COMPACT.match(w)
        if compact:
            out.extend(("grand", "theft", "auto", fold_number_token(compact.group(1))))
            continue
        if w in ("v", "x"):
            out.append(fold_number_token(w))
            continue
        if not (len(w) > 1 or w.isdigit()):
            continue
        out.append(fold_number_token(w))
    return out


def cache_path(url: str) -> Path:
    digest = hashlib.sha256(url.encode()).hexdigest()
    return CACHE / digest[:2] / digest


def fetch_html(url: str) -> str | None:
    """Cached GET with per-host rate limiting and retries."""
    path = cache_path(url)
    if path.exists():
        try:
            return path.read_bytes().decode("utf-8", "replace")
        except OSError:
            pass
    host = (urlparse(url).hostname or "").lower()
    with _meta_lock:
        lock = _host_locks.setdefault(host, Lock())
    for attempt in range(RETRIES):
        with lock:
            elapsed = time.time() - _host_last.get(host, 0.0)
            if elapsed < MIN_INTERVAL:
                time.sleep(MIN_INTERVAL - elapsed)
            _host_last[host] = time.time()
        request = Request(
            url,
            headers={"User-Agent": UA, "Accept": "text/html,application/xhtml+xml"},
        )
        try:
            with urlopen(request, timeout=FETCH_TIMEOUT) as response:
                body = response.read()
        except HTTPError as err:
            if err.code in {404, 410}:
                return None
            time.sleep(0.5 * (attempt + 1))
            continue
        except (URLError, TimeoutError, OSError):
            time.sleep(0.5 * (attempt + 1))
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(body)
        return body.decode("utf-8", "replace")
    return None


def walk_json(obj, limit: int = 400):
    stack = [obj]
    seen = 0
    while stack and seen < limit:
        cur = stack.pop()
        if isinstance(cur, dict):
            yield cur
            seen += 1
            stack.extend(cur.values())
        elif isinstance(cur, list):
            stack.extend(cur[:50])


def iter_ld_json_blocks(html: str):
    """Yield raw JSON-LD payloads without pathological non-greedy scans."""
    lower = html.lower()
    start = 0
    while True:
        idx = lower.find("application/ld+json", start)
        if idx < 0:
            break
        tag_end = html.find(">", idx)
        if tag_end < 0:
            break
        close = lower.find("</script>", tag_end)
        if close < 0:
            break
        raw = html[tag_end + 1 : close].strip()
        start = close + 9
        if raw:
            yield unescape(raw)


def page_signals(html: str) -> dict:
    titles: list[str] = []
    reviewed: list[str] = []
    # Inline SVG icons carry their own <title> ("Arrow", "Share via x"), which
    # is page chrome and trips the TV/franchise checks.
    html = re.sub(r"<svg\b.*?</svg>", " ", html, flags=re.I | re.S)
    for pat in (
        r'property="og:title" content="([^"]+)"',
        r'name="twitter:title" content="([^"]+)"',
        r"<title[^>]*>([^<]{1,300})</title>",
        r"<h1[^>]*>((?:[^<]|<!--.*?-->){1,300})</h1>",
    ):
        for match in re.finditer(pat, html, re.I):
            text = re.sub(r"<[^>]+>", " ", unescape(match.group(1)))
            text = re.sub(r"\s+", " ", text).strip()
            if text:
                titles.append(text)
    keywords: list[str] = []
    blocks = 0
    for raw in iter_ld_json_blocks(html):
        blocks += 1
        if blocks > 12:
            break
        if len(raw) > 200_000:
            continue
        try:
            data = json.loads(raw)
        except Exception:
            continue
        for node in walk_json(data):
            for key in ("headline", "name", "alternativeHeadline"):
                value = node.get(key)
                if isinstance(value, str) and value.strip():
                    titles.append(value.strip()[:300])
            item = node.get("itemReviewed")
            if isinstance(item, dict):
                name = item.get("name")
                if isinstance(name, str) and name.strip():
                    reviewed.append(name.strip()[:300])
            elif isinstance(item, str) and item.strip():
                reviewed.append(item.strip()[:300])
            if "Review" in str(node.get("@type") or ""):
                keywords.extend(keyword_list(node.get("keywords"))[:40])
    return {"titles": titles, "reviewed": reviewed, "keywords": keywords}


def dlc_scope_mismatch(game_title: str, url: str, signals: dict) -> bool:
    """True when the page reviews a DLC/expansion that the counted game title only prefixes."""
    titles = signals.get("titles") or []
    headline = (titles[0] if titles else "").split(" | ")[0]
    reviewed = signals.get("reviewed") or []
    subject = (reviewed[0] if reviewed else headline).split(" | ")[0]
    if not subject:
        return False
    context = {
        "headline": titles[0] if titles else "",
        "extra": [],
        "keywords": signals.get("keywords") or [],
    }
    return blocks_with_context(game_title, subject, url, context)


def ratings_from_html(html: str) -> list[dict]:
    out: list[dict] = []
    for raw in iter_ld_json_blocks(html):
        try:
            data = json.loads(raw)
        except Exception:
            continue
        for node in walk_json(data):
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


def extract_page_score(html: str, outlet_slug: str) -> float | None:
    ratings = ratings_from_html(html)
    if not ratings:
        from outlet_sources import html_fallback_score

        pair = html_fallback_score(outlet_slug, html)
        if pair is None:
            return None
        raw, best = pair
        return max(0.0, min(100.0, raw / best * 100.0))
    rating = next(
        (
            r
            for r in ratings
            if str(r.get("type") or "").lower() == "rating"
            and r.get("bestRating") is not None
        ),
        None,
    )
    if rating is None:
        rating = next(
            (r for r in ratings if str(r.get("type") or "").lower() == "rating"),
            ratings[0],
        )
    return normalize_score(
        rating.get("ratingValue"),
        rating.get("bestRating"),
        rating.get("worstRating"),
        outlet_slug=outlet_slug,
    )


def looks_like_tv(haystack: str) -> bool:
    padded = f" {haystack} "
    return any(marker in padded for marker in TV_MARKERS)


# Glue / brand prefixes often omitted on pages
# ("Zelda…" vs "Legend of Zelda…", "Civilization 2" vs "Sid Meier's…").
OPTIONAL_TITLE_TOKENS = {
    "legend",
    "sid",
    "meiers",
    "tom",
    "clancys",
    "disney",
    "marvel",
    "marvels",
}


def title_token_sets(game_title: str) -> list[set[str]]:
    """Required token sets to try, dropping optional brand glue / subtitles."""
    cleaned = title_for_match(game_title)
    needed = set(tokens(cleaned))
    if not needed:
        return []
    variants = [needed]
    # "V"/"X" is sometimes dropped on pages ("Metal Gear Solid: Ground Zeroes",
    # "Sonic Shadow Generations"); accept that only when the page names no other entry.
    if any(w in ("v", "x") for w in norm_text(cleaned).split()):
        without = needed - {"5", "10"}
        if len(without) >= 2 and without != needed:
            variants.append(without)
    trimmed = needed - OPTIONAL_TITLE_TOKENS
    if trimmed and trimmed != needed and len(trimmed) >= 2:
        variants.append(trimmed)
    # Pages often omit the subtitle ("Halo" vs "Halo: Combat Evolved",
    # "Gran Turismo 3" vs "Gran Turismo 3: A-Spec"). Only drop it when the
    # head alone is still distinctive (has a number or ≥3 tokens).
    if ":" in cleaned:
        head = set(tokens(cleaned.split(":", 1)[0]))
        head -= OPTIONAL_TITLE_TOKENS
        if head and head not in variants:
            if any(t.isdigit() for t in head) or len(head) >= 3:
                variants.append(head)
    return variants


def tokens_cover(needed: set[str], haystack: set[str]) -> bool:
    return bool(needed) and needed.issubset(haystack)


def _guard_optional_numeral(game_title: str, variants: list[set[str]], headline: str) -> list[set[str]]:
    """Drop the V/X-less variant when the headline names a different numbered entry."""
    words = norm_text(title_for_match(game_title)).split()
    if not any(w in ("v", "x") for w in words):
        return variants
    own = {t for t in variants[0] if t.isdigit()}
    seen = {t for t in tokens(headline) if t.isdigit() and len(t) <= 2}
    if seen - own:
        return [v for v in variants if own <= v]
    return variants


def about_game(game_title: str, signals: dict) -> bool:
    variants = title_token_sets(game_title)
    if not variants:
        return True
    match_title = title_for_match(game_title)
    parts = list(signals.get("reviewed") or []) + list(signals.get("titles") or [])
    if not parts:
        return True  # no title signal → don't exclude on game match alone
    variants = _guard_optional_numeral(game_title, variants, " ".join(parts[:3]))
    all_blob = norm_text(" ".join(parts))
    all_tokens = set(tokens(" ".join(parts)))
    # Prefer itemReviewed when present for positive game match.
    primary = signals.get("reviewed") or parts
    primary_tokens = set(tokens(" ".join(primary)))
    # TV/episode pages: use every title signal so a bare itemReviewed name
    # like "Due Process" cannot hide Arrow/Punisher/Batman context.
    if looks_like_tv(all_blob) and not looks_like_tv(norm_text(match_title)):
        extra = all_tokens - variants[0] - STOP
        franchise = {
            "arrow",
            "punisher",
            "marvel",
            "marvels",
            "batman",
            "telltale",
            "goat",
            "arkham",
            "season",
            "episode",
            "seres",
        }
        if extra & franchise:
            return False
        return any(tokens_cover(needed, all_tokens) for needed in variants)
    for part in primary:
        part_tokens = set(tokens(part))
        if any(tokens_cover(needed, part_tokens) for needed in variants):
            return True
    if any(tokens_cover(needed, primary_tokens) for needed in variants):
        return True
    return any(tokens_cover(needed, all_tokens) for needed in variants)


def validate_row(row: sqlite3.Row) -> dict:
    rid = row["id"]
    url = (row["review_url"] or "").strip()
    archive = (row["archive_url"] or "").strip()
    fetch_url = url if openable_original(url) else archive
    game = row["title"] or ""
    outlet = row["outlet_slug"] or ""
    our = float(row["raw_score_norm"])
    result = {
        "review_id": rid,
        "game_slug": row["game_slug"],
        "game_title": game,
        "outlet_slug": outlet,
        "url": fetch_url or url,
        "our_score": round(our, 2),
        "page_score": "",
        "reason": "",
        "page_title": "",
    }
    if not fetch_url:
        result["reason"] = "no_url"
        return result
    if non_game_reason(outlet, url):
        # Movie / TV page on a shared outlet feed (issue #9): not a game review.
        result["reason"] = "not_game"
        return result
    html = fetch_html(fetch_url)
    if not html:
        result["reason"] = "fetch_failed"
        return result
    # Huge pages (liveblogs / tag dumps) can make JSON-LD regexes pathological.
    if len(html) > 1_500_000:
        html = html[:1_500_000]
    signals = page_signals(html)
    if signals["titles"]:
        result["page_title"] = signals["titles"][0][:200]
    if outlet == "tom-s-guide":
        from outlet_sources import toms_guide_keywords, toms_guide_slug_title

        kws = toms_guide_keywords(html)
        if any(k.lower() in ("channel_gaming_accessories", "channel_gaming_hardware") for k in kws):
            result["reason"] = "not_game"
            return result
        signals["titles"].extend(k for k in kws if "_" not in k)
        slug_title = toms_guide_slug_title(url or fetch_url)
        if slug_title:
            signals["titles"].append(slug_title)
    if outlet == "hobby-consolas":
        from outlet_sources import hobby_consolas_title, page_heading
        from pickup_outlet_reviews import prefer_headline_name
        from review_scope import is_dlc_marked

        heading = page_heading(html)
        if signals["reviewed"] and (is_dlc_marked(heading) or is_dlc_marked((url or "").replace("-", " "))):
            signals["reviewed"] = [prefer_headline_name(signals["reviewed"][0], hobby_consolas_title(heading))]
    if not about_game(game, signals):
        result["reason"] = "game_mismatch"
        return result
    is_dlc_page = "parent_slug" in row.keys() and bool(row["parent_slug"])
    if not is_dlc_page and dlc_scope_mismatch(game, url or fetch_url, signals):
        result["reason"] = "dlc_mismatch"
        return result
    page_score = extract_page_score(html, outlet)
    if page_score is None:
        result["reason"] = "score_unchecked"
        return result
    result["page_score"] = round(page_score, 2)
    if abs(page_score - our) > SCORE_TOLERANCE:
        result["reason"] = "score_mismatch"
        return result
    result["reason"] = "ok"
    return result


def scored_candidates(db: sqlite3.Connection) -> list[sqlite3.Row]:
    db.row_factory = sqlite3.Row
    game_cols = {r[1] for r in db.execute("PRAGMA table_info(games)")}
    parent_col = "g.parent_slug" if "parent_slug" in game_cols else "NULL AS parent_slug"
    rows = db.execute(
        f"""
        SELECT r.id, r.review_url, r.archive_url, r.raw_score_norm, r.content_ok,
               o.slug AS outlet_slug, g.slug AS game_slug, g.title, {parent_col}
        FROM reviews r
        JOIN outlets o ON o.id = r.outlet_id
        JOIN games g ON g.id = r.game_id
        WHERE r.raw_score_norm IS NOT NULL
          AND o.slug NOT IN ('metacritic-users', 'opencritic-recommend', 'kotaku')
        """
    ).fetchall()
    out = []
    for row in rows:
        if openable_original(row["review_url"]) or openable_archive(
            row["archive_url"] or row["review_url"]
        ):
            out.append(row)
    return out


def write_reports(mismatches: list[dict], unchecked: list[dict]) -> None:
    fields = [
        "review_id",
        "game_slug",
        "game_title",
        "outlet_slug",
        "url",
        "our_score",
        "page_score",
        "reason",
        "page_title",
    ]
    with MISMATCH_CSV.open("w", encoding="utf-8", newline="") as fh:
        writer = csv.DictWriter(fh, fieldnames=fields)
        writer.writeheader()
        for row in mismatches:
            writer.writerow({k: row.get(k, "") for k in fields})
    with UNCHECKED_CSV.open("w", encoding="utf-8", newline="") as fh:
        writer = csv.DictWriter(fh, fieldnames=fields)
        writer.writeheader()
        for row in unchecked:
            writer.writerow({k: row.get(k, "") for k in fields})
    by_outlet: dict[str, int] = {}
    for row in mismatches:
        by_outlet[row["outlet_slug"]] = by_outlet.get(row["outlet_slug"], 0) + 1
    payload = {
        "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "tolerance": SCORE_TOLERANCE,
        "mismatch_count": len(mismatches),
        "unchecked_count": len(unchecked),
        "totals_per_outlet": dict(sorted(by_outlet.items(), key=lambda kv: (-kv[1], kv[0]))),
        "mismatches": mismatches,
    }
    MISMATCH_JSON.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    with TOTALS_CSV.open("w", encoding="utf-8", newline="") as fh:
        writer = csv.writer(fh)
        writer.writerow(["outlet_slug", "excluded"])
        for slug, n in payload["totals_per_outlet"].items():
            writer.writerow([slug, n])
        writer.writerow(["TOTAL", len(mismatches)])


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--workers", type=int, default=12)
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument(
        "--outlets",
        default="",
        help="Comma-separated outlet slugs (preferred subset; same HTML/score shape)",
    )
    parser.add_argument("--slugs", default="", help="Comma-separated game slugs")
    parser.add_argument("--ids", default="", help="Comma-separated review ids")
    args = parser.parse_args()

    db = sqlite3.connect(DB, timeout=120)
    ensure_content_ok(db)
    rows = scored_candidates(db)
    wanted_outlets = {p.strip() for p in args.outlets.split(",") if p.strip()}
    wanted_slugs = {p.strip() for p in args.slugs.split(",") if p.strip()}
    wanted_ids = {int(p) for p in args.ids.split(",") if p.strip()}
    if wanted_outlets:
        rows = [r for r in rows if r["outlet_slug"] in wanted_outlets]
    if wanted_slugs:
        rows = [r for r in rows if r["game_slug"] in wanted_slugs]
    if wanted_ids:
        rows = [r for r in rows if r["id"] in wanted_ids]
    if args.limit:
        rows = rows[: args.limit]
    print(f"validating {len(rows)} review URLs", flush=True)

    results: list[dict] = []
    done = 0
    with ThreadPoolExecutor(max_workers=max(1, args.workers)) as pool:
        futures = {pool.submit(validate_row, row): row for row in rows}
        pending = set(futures)
        while pending:
            finished, pending = concurrent_wait(pending, timeout=20)
            if not finished:
                # One or more workers are stuck; cancel a stalled batch later.
                print(f"  waiting… done={done}/{len(rows)} in_flight={len(pending)}", flush=True)
                continue
            for future in finished:
                row = futures[future]
                try:
                    results.append(future.result(timeout=0))
                except Exception as err:
                    results.append(
                        {
                            "review_id": row["id"],
                            "game_slug": row["game_slug"],
                            "game_title": row["title"],
                            "outlet_slug": row["outlet_slug"],
                            "url": row["review_url"] or row["archive_url"] or "",
                            "our_score": round(float(row["raw_score_norm"]), 2),
                            "page_score": "",
                            "reason": "parse_timeout",
                            "page_title": str(err)[:120],
                        }
                    )
                done += 1
                if done % 100 == 0 or done == len(rows):
                    print(f"  checked {done}/{len(rows)}", flush=True)

    mismatches = [
        r
        for r in results
        if r["reason"] in {"game_mismatch", "score_mismatch", "dlc_mismatch", "not_game"}
    ]
    unchecked = [r for r in results if r["reason"] == "score_unchecked"]
    ok_ids = {r["review_id"] for r in results if r["reason"] == "ok"}
    unchecked_ids = {r["review_id"] for r in unchecked}
    # score_unchecked still counts; only clear mismatches / score clashes.
    counted_ids = ok_ids | unchecked_ids
    bad_ids = {r["review_id"] for r in mismatches}
    # A failed fetch says nothing new, so the prior mismatch row stays.
    rechecked_ids = counted_ids | bad_ids

    # Merge with prior mismatch report when running a subset, so build check
    # keeps previously found exclusions.
    subset = bool(wanted_outlets or wanted_slugs or wanted_ids or args.limit)
    prior: list[dict] = []
    if subset and MISMATCH_JSON.exists():
        try:
            prior = json.loads(MISMATCH_JSON.read_text(encoding="utf-8")).get(
                "mismatches"
            ) or []
        except (OSError, json.JSONDecodeError):
            prior = []
    current_games = {
        int(rid): gslug
        for rid, gslug in db.execute(
            "SELECT r.id, g.slug FROM reviews r JOIN games g ON g.id = r.game_id"
        )
    }
    # A review moved to another game page (e.g. its own DLC page) invalidates the old report row.
    by_id = {
        int(row["review_id"]): row
        for row in prior
        if current_games.get(int(row["review_id"]), row.get("game_slug")) == row.get("game_slug")
    }
    for row in mismatches:
        by_id[int(row["review_id"])] = row
    # Drop prior rows this run re-checked and no longer treats as a mismatch
    # (ok or score_unchecked both clear an old game_mismatch).
    for rid in rechecked_ids - bad_ids:
        by_id.pop(rid, None)
    merged = sorted(by_id.values(), key=lambda r: (r.get("outlet_slug") or "", r.get("game_slug") or ""))

    prior_unchecked: list[dict] = []
    if subset and UNCHECKED_CSV.exists():
        with UNCHECKED_CSV.open(encoding="utf-8") as fh:
            prior_unchecked = list(csv.DictReader(fh))
    unchecked_by_id = {int(r["review_id"]): r for r in prior_unchecked if r.get("review_id")}
    for row in unchecked:
        unchecked_by_id[int(row["review_id"])] = row
    for rid in ok_ids | bad_ids:
        unchecked_by_id.pop(rid, None)
    merged_unchecked = sorted(
        unchecked_by_id.values(),
        key=lambda r: (r.get("outlet_slug") or "", r.get("game_slug") or ""),
    )

    write_reports(merged, merged_unchecked)

    if args.write:
        # Counted rows: extracted-score ok, or no extractable score.
        for rid in counted_ids:
            db.execute("UPDATE reviews SET content_ok = 1 WHERE id = ?", (rid,))
        for rid in bad_ids:
            db.execute("UPDATE reviews SET content_ok = 0 WHERE id = ?", (rid,))
        # Also apply full merged mismatch set so subset runs stay durable.
        # Prefer id, but also match by game+outlet+url — report ids go stale
        # after reimports and would otherwise leave counted mismatches in the DB.
        for row in merged:
            rid = int(row["review_id"])
            db.execute("UPDATE reviews SET content_ok = 0 WHERE id = ?", (rid,))
            game = row.get("game_slug") or ""
            outlet = row.get("outlet_slug") or ""
            url = (row.get("url") or "").strip()
            if game and outlet and url:
                db.execute(
                    """UPDATE reviews SET content_ok = 0
                       WHERE id IN (
                         SELECT r.id FROM reviews r
                         JOIN games g ON g.id = r.game_id
                         JOIN outlets o ON o.id = r.outlet_id
                         WHERE g.slug = ? AND o.slug = ?
                           AND (
                             r.review_url = ?
                             OR r.archive_url = ?
                             OR REPLACE(COALESCE(r.review_url, ''), 'http://', 'https://')
                                = REPLACE(?, 'http://', 'https://')
                           )
                       )""",
                    (game, outlet, url, url, url),
                )
        # Stamp verifiable from URL shape ∧ content_ok.
        for rid, url, arch, content_ok in db.execute(
            "SELECT id, review_url, archive_url, content_ok FROM reviews"
        ):
            flag = int(
                (content_ok != 0)
                and (
                    openable_original(url)
                    or openable_archive(arch or url)
                )
            )
            db.execute("UPDATE reviews SET verifiable = ? WHERE id = ?", (flag, rid))
        db.commit()

    by_outlet: dict[str, int] = {}
    for row in merged:
        by_outlet[row["outlet_slug"]] = by_outlet.get(row["outlet_slug"], 0) + 1
    print(
        f"mismatches={len(merged)} unchecked={len(merged_unchecked)} "
        f"ok={len(ok_ids)} write={args.write}",
        flush=True,
    )
    for slug, n in sorted(by_outlet.items(), key=lambda kv: (-kv[1], kv[0]))[:20]:
        print(f"  {slug}: {n}", flush=True)
    print(f"wrote {MISMATCH_CSV}", flush=True)
    db.close()


if __name__ == "__main__":
    main()
