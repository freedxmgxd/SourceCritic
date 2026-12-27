//! Static site export for GitHub Pages (sourcecritic.com).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::api::pages;
use crate::db::Database;
use crate::SITE_URL;

fn site_host() -> &'static str {
    SITE_URL
        .strip_prefix("https://")
        .or_else(|| SITE_URL.strip_prefix("http://"))
        .unwrap_or(SITE_URL)
}

#[derive(Debug)]
pub enum ExportError {
    Io(io::Error),
    Db(String),
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::Io(error) => write!(f, "{error}"),
            ExportError::Db(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ExportError {}

impl From<io::Error> for ExportError {
    fn from(error: io::Error) -> Self {
        ExportError::Io(error)
    }
}

/// Write a full static site under `out_dir` (HTML + covers + GitHub Pages files).
pub fn export_static_site(db: &Database, out_dir: &Path) -> Result<ExportStats, ExportError> {
    let dupes = db.duplicate_review_pairs().map_err(|error| ExportError::Db(error.to_string()))?;
    if !dupes.is_empty() {
        let sample = dupes.iter().take(20).cloned().collect::<Vec<_>>().join("; ");
        return Err(ExportError::Db(format!(
            "{} duplicate (outlet, URL) pairs ({sample})",
            dupes.len()
        )));
    }
    if out_dir.exists() {
        eprintln!("removing {}", out_dir.display());
        fs::remove_dir_all(out_dir)?;
    }
    fs::create_dir_all(out_dir)?;
    eprintln!("rendering pages");

    let files = pages::render_all_pages(db).map_err(ExportError::Db)?;
    eprintln!("auditing {} pages", files.len());
    pages::audit_pages(&files).map_err(ExportError::Db)?;
    eprintln!("auditing content mismatches");
    pages::audit_content_mismatches(db).map_err(ExportError::Db)?;
    eprintln!("verifiability report");
    pages::print_verifiability_report(db).map_err(ExportError::Db)?;
    eprintln!("writing {} pages", files.len());
    let mut html_pages = 0usize;
    let mut redirects: Vec<(String, String)> = Vec::new();
    for (rel, html) in &files {
        if rel.starts_with("best/") {
            if let Some(target) = pages::refresh_target(html) {
                redirects.push((static_url(rel), target));
            }
        }
        let path = out_dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, html)?;
        html_pages += 1;
    }
    if !redirects.is_empty() {
        let mut body = String::from("# Legacy /best/{platform}/{year}/ URLs\n");
        for (from, to) in &redirects {
            body.push_str(&format!("{from} {to} 301\n"));
        }
        fs::write(out_dir.join("_redirects"), body)?;
    }

    let covers_src = PathBuf::from("static/covers");
    let covers_dst = out_dir.join("covers");
    let mut cover_files = 0usize;
    if covers_src.is_dir() {
        cover_files = copy_dir_recursive(&covers_src, &covers_dst)?;
    }
    for name in [
        "favicon.ico",
        "favicon.svg",
        "favicon-48.png",
        "icon-192.png",
        "apple-touch-icon.png",
        "og-default.png",
        "site.webmanifest",
    ] {
        let src = PathBuf::from("static").join(name);
        if src.is_file() {
            fs::copy(&src, out_dir.join(name))?;
        }
    }
    let user_reviews_js = out_dir.join(pages::USER_REVIEWS_JS_PATH);
    if let Some(parent) = user_reviews_js.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&user_reviews_js, pages::USER_REVIEWS_JS)?;
    let account_js = out_dir.join(pages::ACCOUNT_JS_PATH);
    if let Some(parent) = account_js.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&account_js, pages::ACCOUNT_JS)?;
    if let Ok(mut games) = db.list_games() {
        games.retain(|game| pages::withhold_page(game).is_none());
        fs::write(out_dir.join("games-index.json"), pages::games_index_json(&games))?;
    }
    fs::write(
        out_dir.join("feed.xml"),
        pages::build_rss_feed(db).map_err(ExportError::Db)?,
    )?;
    let og_dir = out_dir.join("og");
    let status = std::process::Command::new("python3")
        .args([
            "scripts/og_cards.py",
            &og_dir.to_string_lossy(),
            "sourcecritic.db",
        ])
        .status()?;
    if !status.success() {
        return Err(ExportError::Db("og card generation failed".into()));
    }

    // GitHub Pages: custom domain + disable Jekyll (keeps folders like covers intact).
    fs::write(out_dir.join("CNAME"), format!("{}\n", site_host()))?;
    fs::write(out_dir.join(".nojekyll"), "")?;

    fs::write(
        out_dir.join("robots.txt"),
        format!(
            "User-agent: *\nAllow: /\nSitemap: {SITE_URL}/sitemap.xml\nSitemap: {SITE_URL}/sitemap-images.xml\n"
        ),
    )?;

    // AdSense authorized sellers (same pub as freedxm.com).
    fs::write(
        out_dir.join("ads.txt"),
        "google.com, pub-5490722539415533, DIRECT, f08c47fec0942fa0\n",
    )?;

    let today = chrono_date();
    let stamps = load_stamps(Path::new("data/lastmod.json"));
    let mut next = BTreeMap::new();
    for (path, html) in &files {
        if pages::refresh_target(html).is_some() {
            continue;
        }
        if pages::has_robots_noindex(html) {
            continue;
        }
        let Some(loc) = page_loc(path) else {
            continue;
        };
        let hash = content_hash(html);
        let lastmod = resolve_lastmod(stamps.get(&loc), &hash, &today);
        next.insert(loc, Stamp { hash, lastmod });
    }
    if let Some(parent) = Path::new("data/lastmod.json").parent() {
        fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(&next).map_err(|error| ExportError::Db(error.to_string()))?;
    fs::write("data/lastmod.json", format!("{body}\n"))?;
    let sitemap = build_sitemap(&next);
    fs::write(out_dir.join("sitemap.xml"), &sitemap)?;
    let images = build_image_sitemap(&files, &next);
    fs::write(out_dir.join("sitemap-images.xml"), images)?;

    Ok(ExportStats {
        html_pages,
        cover_files,
        out_dir: out_dir.to_path_buf(),
    })
}

#[derive(Debug)]
pub struct ExportStats {
    pub html_pages: usize,
    pub cover_files: usize,
    pub out_dir: PathBuf,
}

fn chrono_date() -> String {
    // Build day, UTC. Avoid a time crate for a static export stamp.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86_400;
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

fn static_url(rel: &str) -> String {
    if let Some(dir) = rel.strip_suffix("/index.html") {
        format!("/{dir}/")
    } else if rel == "index.html" {
        "/".to_string()
    } else {
        format!("/{rel}")
    }
}

fn page_loc(path: &str) -> Option<String> {
    if path == "404.html" || path.contains("redirect") {
        return None;
    }
    if path == "index.html" {
        return Some(format!("{SITE_URL}/"));
    }
    path.strip_suffix("/index.html")
        .map(|dir| format!("{SITE_URL}/{dir}/"))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Stamp {
    hash: String,
    lastmod: String,
}

fn load_stamps(path: &Path) -> BTreeMap<String, Stamp> {
    let Ok(bytes) = fs::read(path) else {
        return BTreeMap::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

const CONTENT_HASH_PREFIX: &str = "main:";

fn extract_main_content(html: &str) -> String {
    let region = match html.find("<main") {
        Some(start) => match html[start..].find('>') {
            Some(open_end) => {
                let body_start = start + open_end + 1;
                match html[body_start..].find("</main>") {
                    Some(close_rel) => &html[body_start..body_start + close_rel],
                    None => html,
                }
            }
            None => html,
        },
        None => html,
    };
    let mut out = String::with_capacity(region.len());
    let mut rest = region;
    while let Some(script_start) = rest.find("<script") {
        out.push_str(&rest[..script_start]);
        let after_open = &rest[script_start..];
        match after_open.find("</script>") {
            Some(close_rel) => rest = &after_open[close_rel + "</script>".len()..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn content_hash(html: &str) -> String {
    fn fnv(bytes: &[u8], offset: u64) -> u64 {
        let mut hash = offset;
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
    let content = extract_main_content(html);
    let bytes = content.as_bytes();
    format!(
        "{CONTENT_HASH_PREFIX}{:016x}{:016x}",
        fnv(bytes, 0xcbf2_9ce4_8422_2325),
        fnv(bytes, 0x8422_2325_cbf2_9ce4)
    )
}

fn resolve_lastmod(previous: Option<&Stamp>, hash: &str, today: &str) -> String {
    match previous {
        Some(stamp) if stamp.hash == hash => stamp.lastmod.clone(),
        // Legacy full-HTML hashes (without the `main:` prefix) were stamped with the
        // deploy date on every build, so their dates are not content dates. Migrate
        // them to "unknown" (empty) rather than freezing the deploy date (issue #18).
        Some(stamp) if !stamp.hash.starts_with(CONTENT_HASH_PREFIX) => String::new(),
        _ => today.to_string(),
    }
}

fn build_sitemap(stamps: &BTreeMap<String, Stamp>) -> String {
    let mut urls: Vec<String> = stamps
        .iter()
        .map(|(loc, stamp)| {
            let lastmod = stamp.lastmod.trim();
            let lastmod_tag = if lastmod.is_empty() {
                String::new()
            } else {
                format!("<lastmod>{lastmod}</lastmod>")
            };
            format!(
                "  <url><loc>{loc}</loc>{lastmod_tag}<changefreq>weekly</changefreq></url>"
            )
        })
        .collect();
    urls.sort();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n\
         {}\n\
         </urlset>\n",
        urls.join("\n")
    )
}

fn build_image_sitemap(files: &[(String, String)], stamps: &BTreeMap<String, Stamp>) -> String {
    let mut urls = Vec::new();
    for (path, html) in files {
        if pages::refresh_target(html).is_some() {
            continue;
        }
        if pages::has_robots_noindex(html) {
            continue;
        }
        let Some(loc) = page_loc(path) else { continue };
        let Some(stamp) = stamps.get(&loc) else {
            continue;
        };
        let Some(src) = html.split("property=\"og:image\" content=\"").nth(1) else {
            continue;
        };
        let Some(image) = src.split('"').next() else { continue };
        if image.is_empty() || image.ends_with("/og-default.png") {
            continue;
        }
        let lastmod = stamp.lastmod.trim();
        let lastmod_tag = if lastmod.is_empty() {
            String::new()
        } else {
            format!("<lastmod>{lastmod}</lastmod>")
        };
        urls.push(format!(
            "  <url><loc>{loc}</loc>{lastmod_tag}\
             <image:image><image:loc>{image}</image:loc></image:image></url>"
        ));
    }
    urls.sort();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" \
         xmlns:image=\"http://www.google.com/schemas/sitemap-image/1.1\">\n\
         {}\n\
         </urlset>\n",
        urls.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unchanged_hash_keeps_its_date() {
        let mut previous = BTreeMap::new();
        previous.insert(
            format!("{SITE_URL}/game/hades/"),
            Stamp {
                hash: content_hash("<p>same</p>"),
                lastmod: "2020-01-02".into(),
            },
        );
        let hash = content_hash("<p>same</p>");
        let kept = match previous.get(&format!("{SITE_URL}/game/hades/")) {
            Some(stamp) if stamp.hash == hash => stamp.lastmod.clone(),
            _ => "2026-11-26".into(),
        };
        assert_eq!(kept, "2020-01-02");
        let changed = content_hash("<p>edited</p>");
        let bumped = match previous.get(&format!("{SITE_URL}/game/hades/")) {
            Some(stamp) if stamp.hash == changed => stamp.lastmod.clone(),
            _ => "2026-11-26".into(),
        };
        assert_eq!(bumped, "2026-11-26");
        assert_ne!(content_hash("<p>same</p>"), content_hash("<p>edited</p>"));
    }

    #[test]
    fn chrome_and_script_edits_do_not_bump_lastmod() {
        let before = "<html><head><style>body{color:black}</style></head>\
            <body><header><nav>v1</nav></header>\
            <main><h1>Hades</h1><p>Score 93</p><script>console.log('v1')</script></main>\
            <footer>v1</footer></body></html>";
        let chrome_changed = "<html><head><style>body{color:white}</style></head>\
            <body><header><nav>v2 + account</nav></header>\
            <main><h1>Hades</h1><p>Score 93</p><script>console.log('v2')</script></main>\
            <footer>v2</footer></body></html>";
        let content_changed = "<html><head><style>body{color:white}</style></head>\
            <body><header><nav>v2 + account</nav></header>\
            <main><h1>Hades</h1><p>Score 94</p><script>console.log('v2')</script></main>\
            <footer>v2</footer></body></html>";

        let prev = Stamp {
            hash: content_hash(before),
            lastmod: "2026-12-17".into(),
        };
        assert_eq!(content_hash(before), content_hash(chrome_changed));
        assert_eq!(
            resolve_lastmod(Some(&prev), &content_hash(chrome_changed), "2026-12-24"),
            "2026-12-17"
        );
        assert_ne!(content_hash(before), content_hash(content_changed));
        assert_eq!(
            resolve_lastmod(Some(&prev), &content_hash(content_changed), "2026-12-24"),
            "2026-12-24"
        );
    }

    #[test]
    fn legacy_hash_migration_marks_deploy_dates_unknown() {
        let legacy = Stamp {
            hash: "c1db8672cb73a69a2a33e38c77aae6fb".into(),
            lastmod: "2026-12-24".into(),
        };
        let new_hash = content_hash("<main><h1>Hades</h1></main>");
        assert!(new_hash.starts_with(CONTENT_HASH_PREFIX));
        // A legacy date is the deploy date, not a content date: it must not be frozen.
        assert_eq!(resolve_lastmod(Some(&legacy), &new_hash, "2026-12-24"), "");
        assert_eq!(
            resolve_lastmod(None, &new_hash, "2026-12-24"),
            "2026-12-24"
        );
    }

    fn stamp(lastmod: &str) -> Stamp {
        Stamp {
            hash: "hash".into(),
            lastmod: lastmod.into(),
        }
    }

    fn page(path: &str, image: &str, noindex: bool) -> (String, String) {
        let robots = if noindex {
            "<meta name=\"robots\" content=\"noindex\">"
        } else {
            ""
        };
        (
            path.to_string(),
            format!("<html><head>{robots}<meta property=\"og:image\" content=\"{image}\"></head></html>"),
        )
    }

    #[test]
    fn image_sitemap_keeps_indexable_pages_and_omits_empty_lastmod() {
        let scored = format!("{SITE_URL}/game/hades/");
        let draft = format!("{SITE_URL}/game/unscored/");
        let hub = format!("{SITE_URL}/best/");
        let about = format!("{SITE_URL}/about/");
        let blank = format!("{SITE_URL}/game/celeste/");
        let missing = format!("{SITE_URL}/game/orphan/");
        let redirect = format!("{SITE_URL}/game/baldur-s-gate-3/");

        let files = vec![
            page(
                "game/hades/index.html",
                &format!("{SITE_URL}/og/hades.jpg"),
                false,
            ),
            page(
                "game/unscored/index.html",
                &format!("{SITE_URL}/og/unscored.jpg"),
                true,
            ),
            (
                "releases/2024-w11/index.html".into(),
                format!(
                    "<html><head><meta name=\"robots\" content=\"noindex,follow\">\
                     <meta property=\"og:image\" content=\"{SITE_URL}/og/releases.jpg\"></head></html>"
                ),
            ),
            page(
                "best/index.html",
                &format!("{SITE_URL}/og/best.jpg"),
                false,
            ),
            page(
                "about/index.html",
                &format!("{SITE_URL}/og-default.png"),
                false,
            ),
            page(
                "game/celeste/index.html",
                &format!("{SITE_URL}/og/celeste.jpg"),
                false,
            ),
            page(
                "game/orphan/index.html",
                &format!("{SITE_URL}/og/orphan.jpg"),
                false,
            ),
            (
                "game/baldur-s-gate-3/index.html".into(),
                format!(
                    "<html><head><meta name=\"robots\" content=\"noindex\">\
                     <meta http-equiv=\"refresh\" content=\"0; url=/game/baldurs-gate-3/\">\
                     <meta property=\"og:image\" content=\"{SITE_URL}/og/baldurs-gate-3.jpg\"></head></html>"
                ),
            ),
        ];

        let mut stamps = BTreeMap::new();
        stamps.insert(scored.clone(), stamp("2026-12-09"));
        stamps.insert(hub.clone(), stamp("2026-12-08"));
        stamps.insert(about.clone(), stamp("2026-12-07"));
        stamps.insert(blank.clone(), stamp("   "));
        stamps.insert(redirect.clone(), stamp("2026-12-01"));
        // Draft is intentionally absent from the indexable stamp map, matching sitemap.xml.
        let _ = missing;

        let xml = build_image_sitemap(&files, &stamps);
        assert!(xml.contains(&format!(
            "<loc>{scored}</loc><lastmod>2026-12-09</lastmod><image:image><image:loc>{SITE_URL}/og/hades.jpg</image:loc>"
        )));
        assert!(xml.contains(&format!(
            "<loc>{hub}</loc><lastmod>2026-12-08</lastmod><image:image><image:loc>{SITE_URL}/og/best.jpg</image:loc>"
        )));
        assert!(xml.contains(&format!(
            "<loc>{blank}</loc><image:image><image:loc>{SITE_URL}/og/celeste.jpg</image:loc>"
        )));
        assert!(!xml.contains(&draft));
        assert!(!xml.contains("unscored.jpg"));
        assert!(!xml.contains(&about));
        assert!(!xml.contains("og-default.png"));
        assert!(!xml.contains(&missing));
        assert!(!xml.contains("orphan.jpg"));
        assert!(!xml.contains(&redirect));
        assert!(!xml.contains("baldurs-gate-3.jpg"));
        assert!(!xml.contains("/releases/2024-w11/"));
        assert!(!xml.contains("<lastmod></lastmod>"));
        assert!(!xml.contains("<lastmod>   </lastmod>"));
        assert_eq!(xml.matches("<url>").count(), 3);
        assert_eq!(xml.matches("<lastmod>").count(), 2);
        assert!(pages::has_robots_noindex(
            "<meta name=\"robots\" content=\"noindex,follow\">"
        ));
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<usize> {
    fs::create_dir_all(dst)?;
    let mut count = 0usize;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            count += copy_dir_recursive(&entry.path(), &to)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), &to)?;
            count += 1;
        }
    }
    Ok(count)
}
