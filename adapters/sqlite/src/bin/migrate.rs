// SPDX-License-Identifier: AGPL-3.0-only
//! migrate <database-file> <migrations-dir> --region <code>   applies the pending migrations,
//!                                                           then provisions the cell once
//! migrate --check <migrations-dir>                          runs every migration on a fresh
//!                                                           in-memory database
//!
//! A cell must say its region: the region rules of the schema refuse every mosque and every
//! home-only row in a database with no platform_cell row. The region of a provisioned file can
//! never change.
//!
//! Exit code 0 only when every pending migration was admitted and applied.
#![forbid(unsafe_code)]

use masjiduna_ports::Clock;
use masjiduna_sqlite::connection::{open_file, open_memory};
use masjiduna_sqlite::run::{migrate, provision, SystemClock};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.as_slice() {
        [_, flag, dir] if flag == "--check" => open_memory().and_then(|mut c| migrate(&mut c, Path::new(dir)).map_err(|e| e.to_string())),
        [_, db, dir, flag, region] if !db.starts_with("--") && flag == "--region" => open_file(Path::new(db)).and_then(|mut c| {
            let applied = migrate(&mut c, Path::new(dir)).map_err(|e| e.to_string())?;
            provision(&c, region, SystemClock.now_ms()).map_err(|e| e.to_string())?;
            Ok(applied)
        }),
        _ => {
            eprintln!("usage: migrate <database-file> <migrations-dir> --region <code>\n       migrate --check <migrations-dir>");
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
