//! Re-tag reviews.platforms with the outlet-page rules.
//!
//! A URL path segment that is a platform wins. Otherwise a stored attribution
//! is canonicalized and kept. An empty row falls back to the excerpt and URL.
//! Nothing is copied from the game's catalog platforms.

use rusqlite::{Connection, params};
use sourcecritic::platforms::{attributed_platforms, known_platform_key, path_platform_keys};

fn stored_keys(raw: Option<String>) -> Vec<String> {
    let Some(raw) = raw.filter(|value| !value.trim().is_empty() && value.trim() != "[]") else {
        return Vec::new();
    };
    let parsed = serde_json::from_str::<Vec<String>>(&raw).unwrap_or_else(|_| {
        raw.split(',')
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .collect()
    });
    let mut keys: Vec<String> = parsed
        .into_iter()
        .filter_map(|value| known_platform_key(&value))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

fn main() {
    let root = std::env::args().nth(1).unwrap_or_else(|| ".".to_string());
    let db_path = format!("{root}/sourcecritic.db");
    let conn = Connection::open(&db_path).expect("open db");
    let mut read = conn
        .prepare("SELECT id, excerpt, review_url, platforms FROM reviews")
        .expect("select");
    let rows = read
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .expect("rows")
        .collect::<Result<Vec<_>, _>>()
        .expect("collect");
    drop(read);
    let tx = conn.unchecked_transaction().expect("transaction");
    let mut tagged = 0usize;
    for (id, excerpt, url, existing) in rows {
        let url = url.unwrap_or_default();
        let excerpt = excerpt.unwrap_or_default();
        let path = path_platform_keys(&url);
        let keys = if !path.is_empty() {
            path
        } else {
            let stored = stored_keys(existing.clone());
            if !stored.is_empty() {
                stored
            } else {
                attributed_platforms(&url, &excerpt)
            }
        };
        let json = serde_json::to_string(&keys).expect("json");
        let previous = existing.unwrap_or_default();
        if previous == json {
            continue;
        }
        tx.execute(
            "UPDATE reviews SET platforms = ?1 WHERE id = ?2",
            params![json, id],
        )
        .expect("update");
        tagged += 1;
    }
    tx.commit().expect("commit");
    println!("tagged {tagged} reviews in {db_path}");
}
