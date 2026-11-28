//! migrate <database-file> <migrations-dir>   applies the pending migrations
//! migrate --check <migrations-dir>           runs every migration on a fresh in-memory database
//!
//! Exit code 0 only when every pending migration was admitted and applied.
#![forbid(unsafe_code)]

use masjiduna_sqlite::run::migrate;
use masjiduna_sqlite::connection::{open_file, open_memory};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.as_slice() {
        [_, flag, dir] if flag == "--check" => open_memory().and_then(|mut c| migrate(&mut c, Path::new(dir)).map_err(|e| e.to_string())),
        [_, db, dir] if !db.starts_with("--") => open_file(Path::new(db)).and_then(|mut c| migrate(&mut c, Path::new(dir)).map_err(|e| e.to_string())),
        _ => {
            eprintln!("usage: migrate <database-file> <migrations-dir>\n       migrate --check <migrations-dir>");
            std::process::exit(2);
        }
    };
    match result {
        Ok(applied) if applied.is_empty() => println!("nothing to apply"),
        Ok(applied) => println!("applied: {}", applied.iter().map(|v| format!("{v:04}")).collect::<Vec<_>>().join(", ")),
        Err(e) => {
            eprintln!("refused: {e}");
            std::process::exit(1);
        }
    }
}
