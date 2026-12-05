// SPDX-License-Identifier: AGPL-3.0-only
//! rcdc: RC/DC coverage of every decision in the Masjiduna schema, on a real SQLite engine.
//!
//! Usage: rcdc <migrations-dir> <later-features.sql> <statecharts-dir> [report.md]
//!
//! The database is built by the migrator: every file of the migrations folder, then the example
//! file as the next version. Then foreign keys are switched off for the decision harness.
//!
//! This binary is ordinary safe Rust. Verus does not check it. It does input and output only:
//! it reads SQL, runs statements, and prints. Every coverage verdict comes from the verified
//! `judge` in the `masjiduna_core` crate, and every model prediction from a verified function.
#![forbid(unsafe_code)]

mod alarms;
mod capacity;
mod cells;
mod decisions;
mod diagrams;
mod fixtures;
mod lifecycle_check;
mod models;
mod replace;
mod scenarios;
mod scxml;
mod walk;

use decisions::{run_decision, tri_char, DecisionReport};
use masjiduna_core::coverage::Verdict;
use masjiduna_core::tri::Tri;
use rusqlite::Connection;
use masjiduna_sqlite::run::{load_dir, migrate_files, new_file, MigrationFile};
use masjiduna_sqlite::sqltext::{self, DKind, RawDecision};
use std::path::Path;
use std::fmt::Write as _;

/// The exact rusqlite version. The workspace pins it with `=`, so this is the one linked.
pub const RUSQLITE_VERSION: &str = "0.43.0";

/// The proposal of `jamaat-alarms.md`, next to the example file. It is not part of the launch
/// schema; it is applied after the example file as the version after it.
pub const REMINDERS: &str = "jamaat_reminders.sql";

/// The files of the migrations folder, plus the example file and the reminders proposal next
/// to it, each as the next version.
pub fn files(dir: &str, later: Option<&str>) -> Result<Vec<MigrationFile>, String> {
    let mut files = load_dir(Path::new(dir)).map_err(|e| e.0)?;
    if let Some(l) = later {
        let text = std::fs::read_to_string(l).map_err(|e| format!("{l}: {e}"))?;
        files.push(new_file(files.len() as u64 + 1, "later_features", &text));
        let r = Path::new(l).with_file_name(REMINDERS);
        let text = std::fs::read_to_string(&r).map_err(|e| format!("{}: {e}", r.display()))?;
        files.push(new_file(files.len() as u64 + 1, "jamaat_reminders", &text));
    }
    Ok(files)
}

/// A database built by the migrator and provisioned as the cell of region bd, with the test
/// actors of `fixtures::BASE`, and foreign keys switched off afterwards.
pub fn build(dir: &str, later: Option<&str>) -> Result<Connection, String> {
    let conn = build_unprovisioned(dir, later)?;
    conn.execute_batch("PRAGMA foreign_keys = ON;").map_err(|e| e.to_string())?;
    masjiduna_sqlite::run::provision(&conn, "bd", 1000).map_err(|e| e.0)?;
    for s in fixtures::BASE {
        conn.execute_batch(&fixtures::expand(s)).map_err(|e| format!("base rows: {e}"))?;
    }
    conn.execute_batch("PRAGMA foreign_keys = OFF;").map_err(|e| e.to_string())?;
    Ok(conn)
}

/// The same database before the cell is provisioned. The tables of
/// `fixtures::UNPROVISIONED` are tested on it, because their one row is the provisioning.
pub fn build_unprovisioned(dir: &str, later: Option<&str>) -> Result<Connection, String> {
    let mut conn = masjiduna_sqlite::connection::open_memory()?;
    migrate_files(&mut conn, &files(dir, later)?).map_err(|e| e.0)?;
    conn.execute_batch("PRAGMA foreign_keys = OFF;").map_err(|e| e.to_string())?;
    Ok(conn)
}

struct Catalog {
    decisions: Vec<RawDecision>,
    tables: usize,
    indexes: usize,
    triggers: usize,
    unconditional_triggers: Vec<(String, String, String)>,
}

fn catalog(conn: &Connection) -> Result<Catalog, String> {
    let mut stmt = conn
        .prepare("SELECT type, name, tbl_name, sql FROM sqlite_schema WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' ORDER BY rowid")
        .map_err(|e| e.to_string())?;
    let rows: Vec<(String, String, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let mut c = Catalog { decisions: Vec::new(), tables: 0, indexes: 0, triggers: 0, unconditional_triggers: Vec::new() };
    for (ty, name, table, sql) in rows {
        match ty.as_str() {
            "table" => {
                c.tables += 1;
                c.decisions.extend(sqltext::checks_of_table(&name, &sql)?);
            }
            "index" => {
                c.indexes += 1;
                c.decisions.extend(sqltext::where_of_index(&table, &name, &sql)?);
            }
            "trigger" => {
                c.triggers += 1;
                match sqltext::when_of_trigger(&table, &name, &sql)? {
                    Some(d) => c.decisions.push(d),
                    None => c.unconditional_triggers.push((name, table, sql)),
                }
            }
            other => return Err(format!("unexpected schema object type {other}")),
        }
    }
    Ok(c)
}

fn verdict_text(v: &Verdict) -> String {
    match v {
        Verdict::Covered(p, q) => format!("rows {} and {}", p + 1, q + 1),
        Verdict::Infeasible => "impossible (proven)".to_string(),
        Verdict::Uncovered => "MISSING".to_string(),
    }
}

fn kind_text(k: &DKind) -> &'static str {
    match k {
        DKind::Check => "CHECK",
        DKind::IndexWhere => "index WHERE",
        DKind::TriggerWhen => "trigger WHEN",
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|x| x.as_str()) == Some("--diagrams") {
        // rcdc --diagrams <migrations-dir> <README.md> [--write]: the README's generated
        // diagrams, from the manifests of the current folder and the built schema.
        let (Some(dir), Some(readme)) = (args.get(2), args.get(3)) else {
            eprintln!("usage: rcdc --diagrams <migrations-dir> <README.md> [--write]");
            std::process::exit(2);
        };
        let write = args.get(4).map(|x| x.as_str()) == Some("--write");
        let result = build(dir, None).and_then(|c| diagrams::generated(Path::new("."), &c)).and_then(|t| diagrams::check_readme(Path::new(readme), &t, write));
        match result {
            Ok(true) => println!("the README's diagrams equal a fresh generation"),
            Ok(false) if write => println!("the README's diagrams were written"),
            Ok(false) => {
                eprintln!("the README's diagrams differ from a fresh generation: run rcdc --diagrams {dir} {readme} --write");
                std::process::exit(1);
            }
            Err(x) => {
                eprintln!("rcdc --diagrams could not run: {x}");
                std::process::exit(2);
            }
        }
        return;
    }
    if args.get(1).map(|x| x.as_str()) == Some("--capacity") {
        let n = |i: usize| args.get(i).and_then(|x| x.parse::<u32>().ok());
        let (Some(dir), Some(db), Some(m), Some(s), Some(f)) = (args.get(2), args.get(3), n(4), n(5), n(6)) else {
            eprintln!("usage: rcdc --capacity <migrations-dir> <new-db-file> <mosques> <slots-per-mosque> <follows>");
            std::process::exit(2);
        };
        if let Err(x) = capacity::run(dir, db, m, s, f) {
            eprintln!("rcdc --capacity could not run: {x}");
            std::process::exit(2);
        }
        return;
    }
    if args.len() < 4 {
        eprintln!("usage: rcdc <migrations-dir> <later-features.sql> <statecharts-dir> [report.md]");
        std::process::exit(2);
    }
    match run(&args[1], &args[2], &args[3], args.get(4).map(|s| s.as_str())) {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(e) => {
            eprintln!("rcdc could not run: {e}");
            std::process::exit(2);
        }
    }
}

fn run(schema: &str, later: &str, charts: &str, report_path: Option<&str>) -> Result<bool, String> {
    let conn = build(schema, Some(later))?;
    let bare = build_unprovisioned(schema, Some(later))?;
    let on = |table: &str| if fixtures::UNPROVISIONED.contains(&table) { &bare } else { &conn };
    let version: String = conn.query_row("SELECT sqlite_version()", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    let cat = catalog(&conn)?;

    let reports: Vec<DecisionReport> = cat.decisions.iter().map(|d| run_decision(on(&d.table), d)).collect();
    let trigger_results: Vec<(String, Result<(), String>)> = cat
        .unconditional_triggers
        .iter()
        .flat_map(|t| models::unconditional_triggers(on(&t.1), std::slice::from_ref(t)))
        .collect();
    let mut model_results = models::run_all(schema, later)?;
    model_results.extend(alarms::run(schema, later)?);
    let replace = replace::run(&conn, &bare, schema)?;
    let fixed = replace::fixed_columns(&conn)?;
    let conformance = lifecycle_check::conformance(&conn)?;
    let equality = lifecycle_check::equality(&build(schema, None)?, Path::new(charts))?;
    let mut type_problems = lifecycle_check::type_rules(&conn)?;
    type_problems.extend(cells::region_type_rules(&conn)?);
    let published = cells::published_personal(&conn)?;

    let mut out = String::new();
    let failed_decisions: Vec<&DecisionReport> = reports.iter().filter(|r| !r.failures.is_empty()).collect();
    let count = |k: DKind| reports.iter().filter(|r| r.kind == k).count();
    let conds: usize = reports.iter().map(|r| r.conds.len()).sum();
    let rows: usize = reports.iter().map(|r| r.rows).sum();
    let tally = |f: &dyn Fn(&decisions::CondReport) -> &Verdict, want: u8| -> usize {
        reports
            .iter()
            .flat_map(|r| r.conds.iter())
            .filter(|c| match (f(c), want) {
                (Verdict::Covered(_, _), 0) | (Verdict::Infeasible, 1) | (Verdict::Uncovered, 2) => true,
                _ => false,
            })
            .count()
    };
    let nulls = reports.iter().flat_map(|r| r.conds.iter()).filter(|c| c.seen_null).count();
    let failed_triggers = trigger_results.iter().filter(|t| t.1.is_err()).count();
    let failed_models = model_results.iter().filter(|m| m.result.is_err()).count();
    let failed_replace = replace.tables.iter().filter(|t| t.1.is_err()).count() + usize::from(replace.contrast.is_err());
    let failed_fixed = fixed.iter().filter(|t| t.1.is_err()).count();
    let failed_lifecycles = conformance.iter().filter(|c| c.result.is_err()).count() + equality.iter().filter(|q| q.1.is_err()).count();
    let pass = failed_decisions.is_empty() && failed_triggers == 0 && failed_models == 0 && failed_replace == 0 && failed_fixed == 0 && failed_lifecycles == 0 && type_problems.is_empty();

    let _ = writeln!(out, "# RC/DC and model comparison results\n");
    let _ = writeln!(out, "This file is written by the `rcdc` program. Do not edit it by hand.\n");
    let _ = writeln!(out, "- Engine: SQLite {version}, the build bundled with the `rusqlite` crate {RUSQLITE_VERSION}. The application uses the same crate with its bundled build. The migrator and `rcdc` are one Cargo workspace with one `Cargo.lock`, so they link the same build.");
    let _ = writeln!(out, "- The database was built by the migrator from the migrations folder, then the example file as the next version.");
    let _ = writeln!(out, "- Schema objects read from `sqlite_schema`: {} tables, {} indexes, {} triggers.", cat.tables, cat.indexes, cat.triggers);
    let _ = writeln!(out, "- Decisions: {} ({} CHECK, {} partial-index WHERE, {} trigger WHEN).", reports.len(), count(DKind::Check), count(DKind::IndexWhere), count(DKind::TriggerWhen));
    let _ = writeln!(out, "- Conditions: {conds}. Test rows run on the engine: {rows}.");
    let _ = writeln!(out, "- Result: **{}**\n", if pass { "PASS" } else { "FAIL" });
    let _ = writeln!(out, "| Requirement | Covered by two rows | Impossible, proven | Missing |");
    let _ = writeln!(out, "|---|---|---|---|");
    let _ = writeln!(out, "| Condition changes the outcome (MC/DC) | {} | {} | {} |", tally(&|c| &c.affect, 0), tally(&|c| &c.affect, 1), tally(&|c| &c.affect, 2));
    let _ = writeln!(out, "| Condition varies, outcome stays 1 (RC/DC) | {} | {} | {} |", tally(&|c| &c.keep1, 0), tally(&|c| &c.keep1, 1), tally(&|c| &c.keep1, 2));
    let _ = writeln!(out, "| Condition varies, outcome stays 0 (RC/DC) | {} | {} | {} |", tally(&|c| &c.keep0, 0), tally(&|c| &c.keep0, 1), tally(&|c| &c.keep0, 2));
    let _ = writeln!(out, "\nConditions that were also seen with the value NULL: {nulls} of {conds}.\n");

    let _ = writeln!(out, "## Failures\n");
    if pass {
        let _ = writeln!(out, "None.\n");
    }
    for r in &failed_decisions {
        for f in &r.failures {
            let _ = writeln!(out, "- `{}` on `{}`: {f}", r.name, r.table);
        }
    }
    for (name, result) in &trigger_results {
        if let Err(e) = result {
            let _ = writeln!(out, "- trigger `{name}`: {e}");
        }
    }
    for m in &model_results {
        if let Err(e) = &m.result {
            let _ = writeln!(out, "- model `{}`: {e}", m.name);
        }
    }
    for (t, r) in &replace.tables {
        if let Err(e) = r {
            let _ = writeln!(out, "- REPLACE over a kept row of `{t}`: {e}");
        }
    }
    if let Err(e) = &replace.contrast {
        let _ = writeln!(out, "- REPLACE contrast case: {e}");
    }
    for (t, r) in &fixed {
        if let Err(e) = r {
            let _ = writeln!(out, "- fixed columns of `{t}`: {e}");
        }
    }
    for c in &conformance {
        if let Err(e) = &c.result {
            let _ = writeln!(out, "- lifecycle `{}` on the engine: {e}", c.code);
        }
    }
    for (code, r) in &equality {
        if let Err(e) = r {
            let _ = writeln!(out, "- lifecycle `{code}`, equality: {e}");
        }
    }
    for p in &type_problems {
        let _ = writeln!(out, "- type rule: {p}");
    }

    let _ = writeln!(out, "\n## Model comparison with the engine\n");
    let _ = writeln!(out, "Each line runs statements on SQLite and compares every result with the prediction of a function that Verus verified.\n");
    let _ = writeln!(out, "| Model | Schema objects | Statements compared | Result |");
    let _ = writeln!(out, "|---|---|---|---|");
    for m in &model_results {
        let (n, res) = match &m.result {
            Ok(n) => (n.to_string(), "agree".to_string()),
            Err(e) => ("-".to_string(), format!("FAIL: {e}")),
        };
        let _ = writeln!(out, "| {} | {} | {n} | {res} |", m.name, m.objects);
    }

    let _ = writeln!(out, "\n## Lifecycles\n");
    let _ = writeln!(out, "For each lifecycle, every (from, to) pair of states was attempted on a fresh row that accepted moves had walked to `from`, and an insert was attempted in every state. The verdict is the verified `conforms_exec` and `insert_conforms_exec`. Path coverage is not claimed: a machine with a loop has infinitely many paths.\n");
    let _ = writeln!(out, "| Lifecycle | States | Transitions | Pairs attempted | Inserts attempted | Result |");
    let _ = writeln!(out, "|---|---|---|---|---|---|");
    for c in &conformance {
        let (p, i, res) = match &c.result {
            Ok((p, i)) => (p.to_string(), i.to_string(), "conforms".to_string()),
            Err(e) => ("-".to_string(), "-".to_string(), format!("FAIL: {e}")),
        };
        let _ = writeln!(out, "| `{}` | {} | {} | {p} | {i} | {res} |", c.code, c.states, c.moves);
    }
    let _ = writeln!(out, "\nEquality of each launch lifecycle across the committed SCXML file, the core's enum and machine, the database rows, the column's status CHECK and its DEFAULT (database built from the migrations only):\n");
    let _ = writeln!(out, "| Lifecycle | Result |");
    let _ = writeln!(out, "|---|---|");
    for (code, r) in &equality {
        let res = match r {
            Ok(()) => "equal in all six places".to_string(),
            Err(e) => format!("FAIL: {e}"),
        };
        let _ = writeln!(out, "| `{code}` | {res} |");
    }
    let _ = writeln!(out, "\nType rules (STRICT tables, ANY columns, status columns, 0/1 columns, JSON columns, foreign key types, INTEGER keys of local and home-only tables, law-owned values): {}.", if type_problems.is_empty() { "no problem found".to_string() } else { format!("{} problems", type_problems.len()) });
    let _ = writeln!(out, "\n## What is published about a person\n");
    let _ = writeln!(out, "The columns the dictionary marks as published that hold personal or sensitive data: {}. Their legal class is `public`, our working assignment (under s. 29 of the Act the Government classifies, and its schedule has not been read). Whether each needs the person's consent is an open decision.\n", published.len());
    let _ = writeln!(out, "| Table | Column | Category | Subject |\n|---|---|---|---|");
    for (t, c, cat, subj) in &published {
        let _ = writeln!(out, "| `{t}` | `{c}` | {cat} | {subj} |");
    }

    let _ = writeln!(out, "\n## REPLACE over kept rows\n");
    let _ = writeln!(out, "Every connection is opened by the adapter with `recursive_triggers = ON`. For each of the {} tables with a refusing BEFORE DELETE trigger, `INSERT OR REPLACE` of an existing key and `UPDATE OR REPLACE` onto another row's unique values were both run.\n", replace.tables.len());
    let _ = writeln!(out, "| Table | Result |");
    let _ = writeln!(out, "|---|---|");
    for (t, r) in &replace.tables {
        let res = match r {
            Ok(()) => "both statements were refused".to_string(),
            Err(e) => format!("FAIL: {e}"),
        };
        let _ = writeln!(out, "| `{t}` | {res} |");
    }
    match &replace.contrast {
        Ok(s) => {
            let _ = writeln!(out, "\nContrast, expected to succeed: {s}. This is why the setting is part of the one connection opener.");
        }
        Err(e) => {
            let _ = writeln!(out, "\nContrast: FAIL: {e}");
        }
    }
    let _ = writeln!(
        out,
        "\nThese {} tables refuse an UPDATE but allow a DELETE (retention), so a REPLACE there is a DELETE plus an INSERT, both allowed: {}.",
        replace.deletable.len(),
        replace.deletable.iter().map(|t| format!("`{t}`")).collect::<Vec<_>>().join(", ")
    );

    let _ = writeln!(out, "\n## Fixed columns\n");
    let _ = writeln!(out, "For each table with a `BEFORE UPDATE OF` trigger without WHEN, `UPDATE t SET c = c` was run for every column: refused exactly for the listed columns (or for all, when another trigger refuses every UPDATE).\n");
    let _ = writeln!(out, "| Table | Columns tried | Result |");
    let _ = writeln!(out, "|---|---|---|");
    for (t, r) in &fixed {
        let (n, res) = match r {
            Ok(n) => (n.to_string(), "as listed".to_string()),
            Err(e) => ("-".to_string(), format!("FAIL: {e}")),
        };
        let _ = writeln!(out, "| `{t}` | {n} | {res} |");
    }

    let _ = writeln!(out, "\n## Triggers without a condition\n");
    let _ = writeln!(out, "These {} triggers have no WHEN, so they hold no decision. Each was fired once with a real statement.\n", trigger_results.len());
    let _ = writeln!(out, "| Trigger | Result |");
    let _ = writeln!(out, "|---|---|");
    for (name, result) in &trigger_results {
        let res = match result {
            Ok(()) => "the statement was refused".to_string(),
            Err(e) => format!("FAIL: {e}"),
        };
        let _ = writeln!(out, "| `{name}` | {res} |");
    }

    let _ = writeln!(out, "\n## Every decision\n");
    let _ = writeln!(out, "T, F and N are the values TRUE, FALSE and NULL that a condition took in the test rows.\n");
    let _ = writeln!(out, "| Table | Decision | Kind | Rows | Condition | Seen | Changes outcome | Keeps 1 | Keeps 0 |");
    let _ = writeln!(out, "|---|---|---|---|---|---|---|---|---|");
    for r in &reports {
        if r.conds.is_empty() {
            let _ = writeln!(out, "| {} | `{}` | {} | {} | (not evaluated) | | | | |", r.table, r.name, kind_text(&r.kind), r.rows);
        }
        for c in &r.conds {
            let mut seen = String::new();
            for (flag, t) in [(c.seen_true, Tri::True), (c.seen_false, Tri::False), (c.seen_null, Tri::Null)] {
                if flag {
                    seen.push(tri_char(t));
                }
            }
            let _ = writeln!(
                out,
                "| {} | `{}` | {} | {} | `{}` | {seen} | {} | {} | {} |",
                r.table,
                r.name,
                kind_text(&r.kind),
                r.rows,
                c.text.replace('|', "\\|"),
                verdict_text(&c.affect),
                verdict_text(&c.keep1),
                verdict_text(&c.keep0)
            );
        }
    }

    if let Some(p) = report_path {
        std::fs::write(p, &out).map_err(|e| format!("{p}: {e}"))?;
    }
    // The terminal gets the summary and the failures, not the full table.
    let head: String = out.split("\n## Model comparison").next().unwrap_or("").to_string();
    println!("{head}");
    println!("models: {} compared, {} failed; unconditional triggers: {} fired, {} failed; REPLACE: {} tables, {} failed; fixed columns: {} tables, {} failed; lifecycles: {} on the engine, {} compared, {} failed; type rules: {} problems", model_results.len(), failed_models, trigger_results.len(), failed_triggers, replace.tables.len(), failed_replace, fixed.len(), failed_fixed, conformance.len(), equality.len(), failed_lifecycles, type_problems.len());
    Ok(pass)
}
