//! One platform map, shared with `scripts/platform_keys.py` via `data/platform_keys.json`.
//!
//! A review counts on a port only when the outlet page names that port. An empty
//! list counts toward the game's overall score and nowhere else.

use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Deserialize)]
struct PlatformMap {
    platforms: Vec<PlatformRow>,
}

#[derive(Deserialize)]
struct PlatformRow {
    key: String,
    label: String,
    aliases: Vec<String>,
}

struct Tables {
    exact: std::collections::HashMap<String, String>,
    labels: std::collections::HashMap<String, String>,
    phrases: Vec<(String, String)>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let raw = include_str!("../data/platform_keys.json");
    let map: PlatformMap = serde_json::from_str(raw).expect("platform_keys.json");
    let mut exact = std::collections::HashMap::new();
    let mut labels = std::collections::HashMap::new();
    let mut phrases = Vec::new();
    for row in map.platforms {
        labels.insert(row.key.clone(), row.label);
        for alias in row.aliases {
            let norm = normalize_platform_text(&alias);
            if norm.is_empty() || exact.contains_key(&norm) {
                continue;
            }
            exact.insert(norm.clone(), row.key.clone());
            phrases.push((norm, row.key.clone()));
        }
    }
    phrases.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    Tables {
        exact,
        labels,
        phrases,
    }
});

pub fn normalize_platform_text(raw: &str) -> String {
    let mut out = String::new();
    let mut spaced = false;
    for ch in raw.chars() {
        let ch = if ch == '|' || ch == '/' { ' ' } else { ch };
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            spaced = false;
        } else if !spaced && !out.is_empty() {
            out.push(' ');
            spaced = true;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

pub fn known_platform_key(raw: &str) -> Option<String> {
    let norm = normalize_platform_text(raw);
    if norm.is_empty() {
        return None;
    }
    TABLES.exact.get(&norm).cloned()
}

pub fn platform_key(raw: &str) -> String {
    if let Some(key) = known_platform_key(raw) {
        return key;
    }
    raw.trim()
        .to_lowercase()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

pub fn platform_label(key: &str) -> String {
    if let Some(label) = TABLES.labels.get(key) {
        return label.clone();
    }
    key.split('-')
        .filter(|part| !part.is_empty())
        .map(|part| {
            if part.eq_ignore_ascii_case("playstation") {
                return "PlayStation".to_string();
            }
            // Digit+letter tokens (64dd, 3ds) read as acronyms in the UI.
            let has_digit = part.chars().any(|ch| ch.is_ascii_digit());
            let has_letter = part.chars().any(|ch| ch.is_ascii_alphabetic());
            if has_digit && has_letter {
                return part.to_ascii_uppercase();
            }
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn has_phrase(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(rel) = hay[start..].find(needle) {
        let index = start + rel;
        let before_ok = index == 0 || hay.as_bytes()[index - 1] == b' ';
        let after = index + needle.len();
        let after_ok = after == hay.len() || hay.as_bytes().get(after) == Some(&b' ');
        if before_ok && after_ok {
            return true;
        }
        start = index + 1;
        if start >= hay.len() {
            break;
        }
    }
    false
}

fn unique_sorted(mut keys: Vec<String>) -> Vec<String> {
    keys.sort();
    keys.dedup();
    keys
}

/// Phrase scans only. "Switch 2" contains "Switch"; two explicit labels do not.
fn suppress(mut keys: Vec<String>) -> Vec<String> {
    let has = |key: &str, keys: &[String]| keys.iter().any(|item| item == key);
    if has("ps5", &keys)
        || has("ps4", &keys)
        || has("ps3", &keys)
        || has("ps2", &keys)
        || has("vita", &keys)
        || has("psp", &keys)
    {
        keys.retain(|key| key != "ps1");
    }
    if has("switch-2", &keys) {
        keys.retain(|key| key != "switch");
    }
    if has("xbox-series", &keys) || has("xbox-one", &keys) || has("xbox-360", &keys) {
        keys.retain(|key| key != "xbox");
    }
    if has("wii-u", &keys) {
        keys.retain(|key| key != "wii");
    }
    unique_sorted(keys)
}

/// Platforms named in free text. Longer aliases win; a bare "PlayStation" does
/// not survive next to PlayStation 2, 3, 4, or 5.
pub fn mentioned_platforms(text: &str) -> Vec<String> {
    let hay = normalize_platform_text(text);
    if hay.is_empty() {
        return Vec::new();
    }
    let mut keys = Vec::new();
    for (phrase, key) in &TABLES.phrases {
        if keys.iter().any(|existing| existing == key) {
            continue;
        }
        if has_phrase(&hay, phrase) {
            keys.push(key.clone());
        }
    }
    suppress(keys)
}

/// Path segments that are a platform by themselves (`/reviews/n64/`, `/ps5/`).
pub fn path_platform_keys(url: &str) -> Vec<String> {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let path = without_query
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('/').map(|(_, path)| path))
        .unwrap_or(without_query);
    let mut keys = Vec::new();
    for segment in path.split('/') {
        if segment.is_empty() {
            continue;
        }
        if let Some(key) = known_platform_key(segment) {
            if !keys.iter().any(|existing| existing == &key) {
                keys.push(key);
            }
        }
    }
    unique_sorted(keys)
}

/// URL path first, then the excerpt + URL phrase scan. Empty means the review
/// counts only in the overall score.
pub fn attributed_platforms(url: &str, excerpt: &str) -> Vec<String> {
    let path = path_platform_keys(url);
    if !path.is_empty() {
        return path;
    }
    let mut text = excerpt.to_string();
    if !url.is_empty() {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(url);
    }
    mentioned_platforms(&text)
}

#[cfg(test)]
mod tests {
    use super::{
        attributed_platforms, mentioned_platforms, path_platform_keys, platform_key,
        platform_label,
    };

    #[test]
    fn igdb_names_share_one_key() {
        assert_eq!(platform_key("PC (Microsoft Windows)"), "pc");
        assert_eq!(platform_key("pc-microsoft-windows"), "pc");
        assert_eq!(platform_key("Xbox Series X|S"), "xbox-series");
        assert_eq!(platform_key("xbox-series-x-s"), "xbox-series");
        assert_eq!(platform_key("Nintendo 64"), "n64");
        assert_eq!(platform_key("nintendo-64"), "n64");
        assert_eq!(platform_key("n64"), "n64");
        assert_eq!(platform_label("n64"), "Nintendo 64");
        assert_eq!(platform_label("pc"), "PC");
        assert_eq!(platform_label("xbox-series"), "Xbox Series X/S");
        assert_eq!(platform_label("64dd"), "64DD");
        assert_eq!(platform_key("Nintendo 64DD"), "64dd");
    }

    #[test]
    fn outlet_paths_name_the_port() {
        assert_eq!(
            path_platform_keys(
                "https://www.nintendolife.com/reviews/n64/legend_of_zelda_ocarina_of_time"
            ),
            vec!["n64".to_string()]
        );
        assert_eq!(
            path_platform_keys(
                "https://www.nintendolife.com/reviews/nintendo-switch-2/thief-the-dark-project-remastered"
            ),
            vec!["switch-2".to_string()]
        );
        assert_eq!(
            path_platform_keys("https://www.pushsquare.com/reviews/ps5/elden-ring"),
            vec!["ps5".to_string()]
        );
        assert!(
            attributed_platforms("https://www.pcgamer.com/games/thief-review/", "A faithful remaster.")
                .is_empty()
        );
    }

    #[test]
    fn a_named_port_does_not_keep_the_shorter_platform() {
        assert_eq!(
            mentioned_platforms("This Switch 2 port of Resident Evil 4 holds up."),
            vec!["switch-2".to_string()]
        );
        assert_eq!(
            mentioned_platforms("The PS5 version is the one to play."),
            vec!["ps5".to_string()]
        );
        assert_eq!(
            mentioned_platforms("https://example.com/reviews/playstation-5/hades"),
            vec!["ps5".to_string()]
        );
        assert!(mentioned_platforms("A landmark remake.").is_empty());
    }
}
