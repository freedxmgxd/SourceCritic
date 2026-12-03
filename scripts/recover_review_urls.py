#!/usr/bin/env python3
"""Recover article / archive URLs so only verifiable reviews count.

For each scored review that is missing an article-level link (empty URL or
homepage/hub), try the outlet sitemap, then Wayback. Existing non-hub URLs are
probed with HEAD/GET; dead ones move to archive_url when a snapshot exists.

Writes data/verifiability_report.json with recovered / archived / excluded.
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
import time
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
from urllib.error import HTTPError, URLError
from urllib.parse import quote, urlparse
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from backfill_outlet_urls import (  # noqa: E402
    is_homepage,
    learn_sites,
    path_tokens,
    reviewish,
    site_urls,
    slug_extra,
    tokens,
)
from repair_review_urls import (  # noqa: E402
    DEAD_HOSTS,
    UA,
    snapshot_map,
    wayback_cdx,
    wayback_snapshot,
)

DB = ROOT / "sourcecritic.db"
REPORT = ROOT / "data" / "verifiability_report.json"
SITEMAP_CACHE_DIR = ROOT / "data" / "cache" / "sitemaps"


def ensure_schema(db: sqlite3.Connection) -> None:
    cols = {row[1] for row in db.execute("PRAGMA table_info(reviews)")}
    if "archive_url" not in cols:
        db.execute("ALTER TABLE reviews ADD COLUMN archive_url TEXT")
    if "verifiable" not in cols:
        db.execute(
            "ALTER TABLE reviews ADD COLUMN verifiable INTEGER NOT NULL DEFAULT 0"
        )
    if "content_ok" not in cols:
        db.execute(
            "ALTER TABLE reviews ADD COLUMN content_ok INTEGER NOT NULL DEFAULT 1"
        )
    outlet_cols = {row[1] for row in db.execute("PRAGMA table_info(outlets)")}
    if "country" not in outlet_cols:
        db.execute("ALTER TABLE outlets ADD COLUMN country TEXT")
    db.commit()


def is_archive(url: str | None) -> bool:
    if not url:
        return False
    lower = url.lower()
    return "web.archive.org/web/" in lower or "archive.org/web/" in lower


def archive_original(url: str) -> str | None:
    for marker in ("web.archive.org/web/", "archive.org/web/"):
        if marker not in url:
            continue
        rest = url.split(marker, 1)[1]
        for scheme in ("http://", "https://"):
            idx = rest.find(scheme)
            if idx >= 0:
                return rest[idx:]
    return None


def is_hub(url: str | None) -> bool:
    """Mirror the Rust hub detector for common homepage / section cases."""
    if not url or is_homepage(url):
        return True
    if is_archive(url):
        original = archive_original(url)
        return is_hub(original) if original else True
    parsed = urlparse(url)
    # Query-string article portals (index.php?articleid=...) are not hubs.
    query = (parsed.query or "").lower()
    if any(
        key in query
        for key in (
            "articleid=",
            "id_article=",
            "fid=",
            "game_id=",
            "cid=",
            "id=",
            "p=",
            "post_type=",
        )
    ):
        return False
    path = (parsed.path or "").rstrip("/")
    parts = [p for p in path.lower().split("/") if p]
    if not parts:
        return True
    sections = {
        "reviews",
        "review",
        "games",
        "game",
        "news",
        "articles",
        "article",
        "features",
        "feature",
        "analisis",
        "analises",
        "recenzje",
        "recenzja",
        "criticas",
        "critica",
        "tests",
        "test",
        "pc",
        "ps4",
        "ps5",
        "xbox",
        "switch",
        "platform",
        "platforms",
        "category",
        "categories",
        "tag",
        "tags",
        "author",
        "authors",
        "blog",
        "blogs",
        "video",
        "videos",
        "en",
        "es",
        "fr",
        "de",
        "it",
        "pt",
        "pl",
        "ru",
        "br",
        "uk",
        "us",
    }
    last = parts[-1]
    # ".../super-mario-galaxy-2/index.html" is an article, not a hub.
    if last in {"index.html", "index.htm", "index.php", "default.aspx"} and len(parts) >= 2:
        parent = parts[-2]
        if parent not in sections and parent not in {
            "home",
            "404",
            "review-guidelines",
            "casino-sites",
        }:
            return False
    if last in {
        "index.html",
        "index.htm",
        "index.php",
        "default.aspx",
        "home",
        "404",
        "review-guidelines",
        "casino-sites",
        "actualite.html",
    }:
        return True
    return all(part in sections for part in parts)


def openable_original(url: str | None) -> bool:
    if not url:
        return False
    trimmed = url.strip()
    if not trimmed.startswith(("http://", "https://")):
        return False
    if is_archive(trimmed) or "savethechildren.org" in trimmed:
        return False
    host = (urlparse(trimmed).hostname or "").lower().removeprefix("www.")
    # Soft-404 / sold domains: never treat the live URL as the article source.
    if host in DEAD_HOSTS:
        return False
    return not is_hub(trimmed)


def openable_archive(url: str | None) -> bool:
    if not url or not is_archive(url):
        return False
    original = archive_original(url)
    return bool(original) and not is_hub(original)


def head_ok(url: str) -> bool:
    request = Request(url, method="HEAD", headers={"User-Agent": UA, "Accept": "*/*"})
    try:
        with urlopen(request, timeout=12) as response:
            return 200 <= response.status < 400
    except HTTPError as err:
        if err.code in {405, 501}:
            return get_ok(url)
        return False
    except (URLError, TimeoutError, OSError):
        return get_ok(url)


def get_ok(url: str) -> bool:
    request = Request(url, headers={"User-Agent": UA, "Accept": "text/html,*/*"})
    try:
        with urlopen(request, timeout=15) as response:
            return 200 <= response.status < 400
    except (HTTPError, URLError, TimeoutError, OSError):
        return False


def wayback_any(url: str) -> str | None:
    """Broader Wayback lookup than the AVault-dated helper."""
    if not url:
        return None
    host = (urlparse(url).hostname or "").lower().removeprefix("www.")
    if host in DEAD_HOSTS:
        found = wayback_snapshot(url)
        if found:
            return found
    candidates = [url]
    if host:
        bare = urlparse(url)._replace(netloc=host)
        candidates.append(bare.geturl())
        candidates.append(bare._replace(netloc="www." + host).geturl())
    seen: set[str] = set()
    for candidate in candidates:
        if candidate in seen:
            continue
        seen.add(candidate)
        api = (
            "https://archive.org/wayback/available?url="
            + quote(candidate, safe="")
        )
        request = Request(api, headers={"User-Agent": UA, "Accept": "application/json"})
        try:
            with urlopen(request, timeout=20) as response:
                data = json.loads(response.read().decode())
        except (HTTPError, URLError, TimeoutError, OSError, json.JSONDecodeError):
            continue
        snap = (data.get("archived_snapshots") or {}).get("closest") or {}
        found = snap.get("url") or ""
        if not snap.get("available") or str(snap.get("status")) != "200":
            continue
        if not openable_archive(found):
            # Still accept if original path looks article-like enough.
            original = archive_original(found)
            if not original or is_homepage(original):
                continue
        return found.replace("http://web.archive.org/", "https://web.archive.org/", 1)
    return wayback_cdx(url)


def scored_rows(db: sqlite3.Connection) -> list[sqlite3.Row]:
    db.row_factory = sqlite3.Row
    return list(
        db.execute(
            """
            SELECT r.id, r.review_url, r.archive_url, r.verifiable, r.content_ok,
                   o.slug AS outlet_slug, g.slug AS game_slug, g.title
            FROM reviews r
            JOIN outlets o ON o.id = r.outlet_id
            JOIN games g ON g.id = r.game_id
            WHERE r.raw_score_norm IS NOT NULL
            """
        )
    )


def bump(stats: dict[str, dict[str, int]], slug: str, key: str) -> None:
    row = stats.setdefault(slug, {"recovered": 0, "archived": 0, "excluded": 0})
    row[key] += 1


def load_sitemap_pages(slug: str, homepage: str) -> list[str]:
    SITEMAP_CACHE_DIR.mkdir(parents=True, exist_ok=True)
    cache_path = SITEMAP_CACHE_DIR / f"{slug}.json"
    if cache_path.exists():
        try:
            cached = json.loads(cache_path.read_text(encoding="utf-8"))
            if isinstance(cached, list):
                return cached
        except (OSError, json.JSONDecodeError):
            pass
    pages: list[str] = []
    try:
        # Keep individual fetches short so one bad robots.txt cannot hang the run.
        import socket as _socket

        previous = _socket.getdefaulttimeout()
        _socket.setdefaulttimeout(15)
        try:
            _used, pages = site_urls(homepage)
        finally:
            _socket.setdefaulttimeout(previous)
    except (ValueError, OSError, HTTPError, URLError, TimeoutError) as err:
        print(f"  sitemap error {slug}: {err}", flush=True)
        pages = []
    cache_path.write_text(json.dumps(pages) + "\n", encoding="utf-8")
    return pages


def build_page_index(pages: list[str], section: str | None) -> dict[str, list[str]]:
    """token -> candidate article URLs that contain that token."""
    index: dict[str, list[str]] = defaultdict(list)
    for url in pages:
        if not reviewish(url, section):
            continue
        cleaned = url.split("?")[0]
        for token in path_tokens(cleaned):
            index[token].append(cleaned)
    return index


def match_indexed(title: str, index: dict[str, list[str]]) -> str | None:
    needed = tokens(title)
    if not needed or any(token not in index for token in needed):
        return None
    # Start from the rarest title token.
    needed_sorted = sorted(needed, key=lambda token: len(index[token]))
    candidates = set(index[needed_sorted[0]])
    for token in needed_sorted[1:]:
        candidates &= set(index[token])
        if not candidates:
            return None
    ranked: list[tuple[int, str]] = []
    for url in candidates:
        extra = slug_extra(title, url)
        if extra is None or extra:
            continue
        ranked.append((len(urlparse(url).path), url))
    if not ranked:
        return None
    ranked.sort()
    return ranked[0][1]


def content_allows(row: sqlite3.Row) -> bool:
    try:
        return int(row["content_ok"] or 0) != 0
    except (KeyError, IndexError, TypeError):
        return True


def recover_one(
    row: sqlite3.Row,
    index: dict[str, list[str]],
) -> tuple[str | None, str | None, int, int, str]:
    """Return review_url, archive_url, verifiable, id, kind."""
    rid = row["id"]
    title = row["title"] or ""
    old_url = (row["review_url"] or "").strip() or None
    archive = (row["archive_url"] or "").strip() or None
    ok = content_allows(row)
    found = match_indexed(title, index) if index else None
    if found and head_ok(found):
        return found, archive, int(ok), rid, "recovered"
    # Only ask Wayback when we already have a non-hub article candidate.
    if old_url and not is_archive(old_url) and not is_hub(old_url):
        snap = wayback_any(old_url)
        if snap and openable_archive(snap):
            return old_url, snap, int(ok), rid, "archived"
    return old_url, archive, 0, rid, "excluded"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    parser.add_argument(
        "--live-check-all",
        action="store_true",
        help="HEAD/GET every existing article URL (slow). Default only probes recovered candidates and known-dead hosts.",
    )
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument(
        "--outlets",
        default="",
        help="Comma-separated outlet slugs (preferred)",
    )
    parser.add_argument(
        "--slugs",
        default="",
        help="Alias for --outlets (outlet slugs)",
    )
    parser.add_argument("--workers", type=int, default=16)
    args = parser.parse_args()

    # Warm AVault map once.
    snapshot_map()

    db = sqlite3.connect(DB, timeout=120)
    ensure_schema(db)

    # Promote Wayback-only review_url into archive_url.
    db.execute(
        """
        UPDATE reviews
        SET archive_url = review_url
        WHERE (archive_url IS NULL OR trim(archive_url) = '')
          AND review_url IS NOT NULL
          AND (review_url LIKE '%web.archive.org/web/%'
               OR review_url LIKE '%archive.org/web/%')
        """
    )
    db.commit()

    # Baseline stamp: openable URL ∧ content_ok (never revive a content mismatch).
    stamped = 0
    for rid, review_url, archive_url, content_ok in db.execute(
        "SELECT id, review_url, archive_url, content_ok FROM reviews"
    ):
        flag = int(
            (content_ok != 0)
            and (
                openable_original(review_url)
                or openable_archive(archive_url or review_url)
            )
        )
        db.execute("UPDATE reviews SET verifiable = ? WHERE id = ?", (flag, rid))
        stamped += 1
        if stamped % 10000 == 0:
            db.commit()
            print(f"stamped {stamped}", flush=True)
    db.commit()
    print(f"structure stamp done ({stamped} rows)", flush=True)

    wanted = {
        part.strip()
        for part in f"{args.outlets},{args.slugs}".split(",")
        if part.strip()
    }
    sites = learn_sites(db)
    sitemap_cache: dict[str, list[str]] = {}

    rows = scored_rows(db)
    if wanted:
        rows = [row for row in rows if row["outlet_slug"] in wanted]
    if args.limit:
        rows = rows[: args.limit]

    outlet_stats: dict[str, dict[str, int]] = {}
    totals = {"recovered": 0, "archived": 0, "excluded": 0}
    updates: list[tuple[str | None, str | None, int, int]] = []

    unverifiable = [
        row
        for row in rows
        if not openable_original(row["review_url"])
        and not openable_archive(row["archive_url"] or row["review_url"])
    ]
    print(
        f"scored={len(rows)} unverifiable={len(unverifiable)} outlets_with_site={len(sites)}",
        flush=True,
    )

    # Group missing by outlet for sitemap reuse.
    by_outlet: dict[str, list[sqlite3.Row]] = {}
    for row in unverifiable:
        by_outlet.setdefault(row["outlet_slug"], []).append(row)

    for slug, pending in sorted(by_outlet.items(), key=lambda item: -len(item[1])):
        site = sites.get(slug)
        pages: list[str] = []
        if site:
            if slug not in sitemap_cache:
                print(
                    f"sitemap {slug} missing={len(pending)} homepage={site['homepage']}",
                    flush=True,
                )
                pages = load_sitemap_pages(slug, site["homepage"])
                sitemap_cache[slug] = pages
                print(f"  pages={len(pages)}", flush=True)
            else:
                pages = sitemap_cache[slug]
        section = (site or {}).get("section")
        index = build_page_index(pages, section) if pages else {}
        print(
            f"  match {slug}: pending={len(pending)} indexed_tokens={len(index)}",
            flush=True,
        )
        with ThreadPoolExecutor(max_workers=max(1, min(args.workers, 8))) as pool:
            futures = [pool.submit(recover_one, row, index) for row in pending]
            for future in as_completed(futures):
                review_url, new_archive, flag, rid, kind = future.result()
                if kind == "recovered":
                    totals["recovered"] += 1
                    bump(outlet_stats, slug, "recovered")
                elif kind == "archived":
                    totals["archived"] += 1
                    bump(outlet_stats, slug, "archived")
                else:
                    totals["excluded"] += 1
                    bump(outlet_stats, slug, "excluded")
                updates.append((review_url, new_archive, flag, rid))
                if not args.write and kind in {"recovered", "archived"}:
                    print(
                        f"  {slug}: -> {review_url or ''} archive={new_archive or ''}",
                        flush=True,
                    )
        if args.write and updates:
            db.executemany(
                "UPDATE reviews SET review_url=?, archive_url=?, verifiable=? WHERE id=?",
                updates[-len(pending) :],
            )
            db.commit()
            print(
                f"  wrote {slug}: recovered={outlet_stats.get(slug, {}).get('recovered', 0)} "
                f"archived={outlet_stats.get(slug, {}).get('archived', 0)} "
                f"excluded={outlet_stats.get(slug, {}).get('excluded', 0)}",
                flush=True,
            )

    # Stamp structure-based verifiability for already-openable article URLs.
    # Optionally live-check every URL, or only known-dead hosts.
    pending_ids = {u[3] for u in updates}
    remaining = [row for row in rows if row["id"] not in pending_ids]

    def probe(row: sqlite3.Row, force_live: bool) -> tuple[str | None, str | None, int, int, str]:
        review_url = (row["review_url"] or "").strip() or None
        archive = (row["archive_url"] or "").strip() or None
        ok = content_allows(row)
        if is_archive(review_url) and not archive:
            archive = review_url
        if openable_archive(archive) and not openable_original(review_url):
            return review_url, archive, int(ok), row["id"], ""
        if review_url and openable_original(review_url):
            host = (urlparse(review_url).hostname or "").lower().removeprefix("www.")
            need_live = force_live or host in DEAD_HOSTS
            if not need_live:
                return review_url, archive, int(ok), row["id"], ""
            alive = False if host in DEAD_HOSTS else head_ok(review_url)
            if alive:
                return review_url, archive, int(ok), row["id"], ""
            snap = wayback_any(review_url)
            if snap and openable_archive(snap):
                return review_url, snap, int(ok), row["id"], "archived"
            return review_url, archive, 0, row["id"], "excluded"
        if openable_archive(archive):
            return review_url, archive, int(ok), row["id"], ""
        return review_url, archive, 0, row["id"], "excluded"

    deadish = [
        row
        for row in remaining
        if (urlparse(row["review_url"] or "").hostname or "")
        .lower()
        .removeprefix("www.")
        in DEAD_HOSTS
    ]
    to_probe = remaining if args.live_check_all else deadish
    print(
        f"probing {len(to_probe)} existing URLs (live_check_all={args.live_check_all})",
        flush=True,
    )
    with ThreadPoolExecutor(max_workers=max(1, args.workers)) as pool:
        futures = {
            pool.submit(probe, row, args.live_check_all): row for row in to_probe
        }
        batch: list[tuple[str | None, str | None, int, int]] = []
        done = 0
        for future in as_completed(futures):
            done += 1
            review_url, archive, flag, rid, kind = future.result()
            row = futures[future]
            if kind == "excluded":
                totals["excluded"] += 1
                bump(outlet_stats, row["outlet_slug"], "excluded")
            elif kind == "archived":
                totals["archived"] += 1
                bump(outlet_stats, row["outlet_slug"], "archived")
            batch.append((review_url, archive, flag, rid))
            if done % 200 == 0:
                print(f"  probed {done}/{len(to_probe)}", flush=True)
                if args.write and batch:
                    db.executemany(
                        "UPDATE reviews SET review_url=?, archive_url=?, verifiable=? WHERE id=?",
                        batch,
                    )
                    db.commit()
                    batch.clear()
        updates.extend(batch)

    probed_ids = {u[3] for u in updates}
    for row in remaining:
        if row["id"] in probed_ids:
            continue
        review_url = row["review_url"]
        archive = row["archive_url"]
        if is_archive(review_url) and not archive:
            archive = review_url
        flag = int(
            content_allows(row)
            and (
                openable_original(review_url)
                or openable_archive(archive or review_url)
            )
        )
        updates.append((review_url, archive, flag, row["id"]))

    if args.write and updates:
        db.executemany(
            "UPDATE reviews SET review_url=?, archive_url=?, verifiable=? WHERE id=?",
            updates,
        )
        db.commit()

    report = {
        "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "totals": totals,
        "outlets": {
            slug: stats
            for slug, stats in sorted(
                outlet_stats.items(),
                key=lambda item: (
                    -item[1]["excluded"],
                    -item[1]["recovered"] - item[1]["archived"],
                    item[0],
                ),
            )
        },
    }
    REPORT.parent.mkdir(parents=True, exist_ok=True)
    REPORT.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(
        f"totals recovered={totals['recovered']} archived={totals['archived']} excluded={totals['excluded']}",
        flush=True,
    )
    print(f"wrote {REPORT}", flush=True)
    db.close()


if __name__ == "__main__":
    main()
