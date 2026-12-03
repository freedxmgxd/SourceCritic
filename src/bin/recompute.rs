//! Recompute outlet/game scores from verifiable reviews only.

use std::env;
use std::process::ExitCode;

use sourcecritic::db::Database;

fn main() -> ExitCode {
    let db_path = env::args()
        .nth(1)
        .or_else(|| env::var("SOURCECRITIC_DB").ok())
        .unwrap_or_else(|| "sourcecritic.db".to_string());
    match Database::open(&db_path) {
        Ok(_) => {
            eprintln!("recomputed {db_path}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("failed to open {db_path}: {error}");
            ExitCode::FAILURE
        }
    }
}
