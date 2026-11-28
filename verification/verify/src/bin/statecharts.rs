// SPDX-License-Identifier: AGPL-3.0-only
//! statecharts: writes statecharts/<lifecycle>.scxml for every lifecycle of the core.
//! Run it from the database-design folder after a change to core/src/lifecycles.rs, then commit
//! the files. `verify` fails when a fresh generation differs from the committed bytes.
#![forbid(unsafe_code)]

use masjiduna_core::lifecycles::Lifecycle;
use masjiduna_verify::{file_name, generate, STATECHARTS};
use std::path::Path;

fn main() {
    if !Path::new(STATECHARTS).is_dir() {
        eprintln!("run statecharts from the database-design folder: `{STATECHARTS}/` was not found");
        std::process::exit(2);
    }
    for lc in Lifecycle::all() {
        let path = Path::new(STATECHARTS).join(file_name(lc));
        match generate(lc).and_then(|text| std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))) {
            Ok(()) => println!("wrote {}", path.display()),
            Err(e) => {
                eprintln!("statecharts: {e}");
                std::process::exit(1);
            }
        }
    }
}
