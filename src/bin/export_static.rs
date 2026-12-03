use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use sourcecritic::db::Database;
use sourcecritic::site;

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let out = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("dist"));
    let db_path = env::var("SOURCECRITIC_DB").unwrap_or_else(|_| "sourcecritic.db".to_string());

    // Daily CI sets SOURCECRITIC_PICKUP=1 so outlet feeds and the IGDB window refresh
    // before export. Ordinary builds keep the committed DB and only run discovery.
    if env::var("SOURCECRITIC_PICKUP").ok().as_deref() == Some("1") {
        let pickup = std::process::Command::new("python3")
            .args(["scripts/pickup_outlet_reviews.py", "--db", &db_path])
            .status();
        match pickup {
            Ok(status) if status.success() => {}
            Ok(status) => {
                eprintln!("pickup failed ({status})");
                return ExitCode::FAILURE;
            }
            Err(error) => {
                eprintln!("pickup failed: {error}");
                return ExitCode::FAILURE;
            }
        }
    }

    if env::var("SOURCECRITIC_SKIP_DISCOVERY").ok().as_deref() != Some("1") {
        let discovery = std::process::Command::new("python3")
            .args(["scripts/discover_recent.py", "--db", &db_path])
            .status();
        match discovery {
            Ok(status) if status.success() => {}
            Ok(status) => {
                eprintln!("discovery failed ({status})");
                return ExitCode::FAILURE;
            }
            Err(error) => {
                eprintln!("discovery failed: {error}");
                return ExitCode::FAILURE;
            }
        }
    }

    let db = match Database::open(&db_path) {
        Ok(db) => db,
        Err(error) => {
            eprintln!("failed to open {db_path}: {error}");
            return ExitCode::FAILURE;
        }
    };

    match site::export_static_site(&db, &out) {
        Ok(stats) => {
            eprintln!(
                "exported {} HTML pages and {} covers → {}",
                stats.html_pages,
                stats.cover_files,
                stats.out_dir.display()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("export failed: {error}");
            ExitCode::FAILURE
        }
    }
}
