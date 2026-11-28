// SPDX-License-Identifier: AGPL-3.0-only
//! The lifecycles, tested on the engine and compared across every place that states them.
//!
//! 1. Conformance, for every lifecycle in the database (the launch ones and any that a later
//!    migration adds): every (from, to) pair, n times n for n states, is attempted on a fresh
//!    row walked to `from` by accepted moves; an insert is attempted in every state. The verified
//!    `conforms_exec` and `insert_conforms_exec` give the verdict. Every state is entered by a
//!    run of accepted moves, and every transition is taken, because every pair is.
//! 2. Equality, for the launch lifecycles: the committed SCXML file (read by `scxml.rs`, which
//!    shares no code with the generator), the core's enum and machine, the database rows, the
//!    members of the column's status CHECK, and the column's DEFAULT.
use crate::fixtures;
use crate::scxml;
use crate::walk::{insert_row, insert_sql};
use masjiduna_core::lifecycle::{conforms_exec, insert_conforms_exec, is_final_exec, reachable_exec, well_formed_exec, InsertObs, Obs};
use masjiduna_core::lifecycles::Lifecycle;
use masjiduna_sqlite::lifecycle::{self, LoadedLifecycle};
use masjiduna_sqlite::schema::closed_set;
use masjiduna_sqlite::sqltext;
use rusqlite::Connection;
use std::path::Path;

pub struct Conformance {
    pub code: String,
    pub states: usize,
    pub moves: usize,
    pub result: Result<(usize, usize), String>,
}

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

fn message(conn: &Connection, trigger: &str) -> Result<String, String> {
    let sql: String = conn.query_row("SELECT sql FROM sqlite_schema WHERE type = 'trigger' AND name = ?1", [trigger], |r| r.get(0)).map_err(|x| format!("trigger {trigger}: {x}"))?;
    let toks = sqltext::lex(&sql)?;
    let raise = toks.iter().position(|t| sqltext::is_word(t, "RAISE")).ok_or("no RAISE")?;
    toks[raise..].iter().find(|t| t.k == sqltext::K::Str).map(|t| t.text.trim_matches('\'').to_string()).ok_or_else(|| "no message".to_string())
}

/// A valid row of the table in `state`, with the columns that state needs.
fn row_in(lc: &LoadedLifecycle, state: usize) -> Result<Vec<(String, String)>, String> {
    let t = fixtures::template(&lc.table).ok_or_else(|| format!("no template row for {}", lc.table))?;
    let mut row = fixtures::pairs(&fixtures::expand(t), ";")?;
    let mut put = |c: &str, v: String| match row.iter_mut().find(|(x, _)| x == c) {
        Some(x) => x.1 = v,
        None => row.push((c.to_string(), v)),
    };
    put(&lc.column, format!("'{}'", lc.states[state]));
    for (c, v) in fixtures::state_columns(&lc.code, &lc.states[state]) {
        put(c, fixtures::expand(v));
    }
    Ok(row)
}

fn setup(conn: &Connection, table: &str, row: &[(String, String)]) -> Result<(), String> {
    for s in fixtures::setup(table) {
        let mut one = fixtures::expand(s);
        for (c, v) in row {
            one = one.replace(&format!("{{{c}}}"), v);
        }
        conn.execute_batch(&one).map_err(|x| format!("setup: {x}"))?;
    }
    Ok(())
}

fn one_lifecycle(conn: &Connection, lc: &LoadedLifecycle) -> Result<(usize, usize), String> {
    let m = &lc.machine;
    if !well_formed_exec(m) {
        return Err("the machine is not well formed".to_string());
    }
    for s in 0..m.states {
        if lc.finals[s] != is_final_exec(m, s) {
            return Err(format!("state {}: is_final is {}, but the moves say {}", lc.states[s], lc.finals[s], is_final_exec(m, s)));
        }
    }
    final_stays_final(conn, lc)?;
    let reach = reachable_exec(m);
    if let Some(s) = reach.iter().position(|r| !r) {
        return Err(format!("state {} cannot be reached from the initial state", lc.states[s]));
    }
    let start_msg = message(conn, &format!("{}_{}_start", lc.table, lc.column))?;
    let move_msg = message(conn, &format!("{}_{}_move", lc.table, lc.column))?;
    let mut obs: Vec<Obs> = Vec::new();
    for from in 0..m.states {
        for to in 0..m.states {
            conn.execute_batch("SAVEPOINT pair").map_err(e)?;
            let r = (|| -> Result<bool, String> {
                let row = row_in(lc, from)?;
                setup(conn, &lc.table, &row)?;
                insert_row(conn, &lc.table, &row).map_err(|f| format!("could not put a fresh row in state {}: {}", lc.states[from], f.text()))?;
                let mut sets = vec![format!("{} = '{}'", lc.column, lc.states[to])];
                for (c, v) in fixtures::state_columns(&lc.code, &lc.states[to]) {
                    sets.push(format!("{c} = {}", fixtures::expand(v)));
                }
                let sql = format!("UPDATE {} SET {} WHERE rowid = last_insert_rowid()", lc.table, sets.join(", "));
                match conn.execute_batch(&sql) {
                    Ok(()) => Ok(true),
                    Err(x) if x.to_string() == move_msg => Ok(false),
                    Err(x) => Err(format!("`{sql}` from {} failed for another reason: {x}", lc.states[from])),
                }
            })();
            conn.execute_batch("ROLLBACK TO pair; RELEASE pair").map_err(e)?;
            obs.push(Obs { from, to, accepted: r? });
        }
    }
    let mut ins: Vec<InsertObs> = Vec::new();
    for s in 0..m.states {
        conn.execute_batch("SAVEPOINT ins").map_err(e)?;
        let r = (|| -> Result<bool, String> {
            let row = row_in(lc, s)?;
            setup(conn, &lc.table, &row)?;
            match conn.execute_batch(&insert_sql(&lc.table, &row)) {
                Ok(()) => Ok(true),
                Err(x) if x.to_string() == start_msg => Ok(false),
                Err(x) => Err(format!("insert in state {} failed for another reason: {x}", lc.states[s])),
            }
        })();
        conn.execute_batch("ROLLBACK TO ins; RELEASE ins").map_err(e)?;
        ins.push(InsertObs { state: s, accepted: r? });
    }
    if !conforms_exec(m, &obs) {
        let bad: Vec<String> = obs
            .iter()
            .filter(|o| o.accepted != (o.from == o.to || m.moves.iter().any(|mv| mv.from == o.from && mv.to == o.to)))
            .map(|o| format!("{} -> {}: engine {}", lc.states[o.from], lc.states[o.to], if o.accepted { "accepted" } else { "refused" }))
            .collect();
        return Err(format!("the engine does not conform to the machine: {}", bad.join("; ")));
    }
    if !insert_conforms_exec(m, &ins) {
        return Err("inserts do not conform: only the initial state may be inserted".to_string());
    }
    Ok((obs.len(), ins.len()))
}

pub fn conformance(conn: &Connection) -> Result<Vec<Conformance>, String> {
    let all = lifecycle::load(conn)?;
    Ok(all
        .iter()
        .map(|lc| Conformance { code: lc.code.clone(), states: lc.states.len(), moves: lc.machine.moves.len(), result: one_lifecycle(conn, lc) })
        .collect())
}

/// A new move out of each state, inserted into the lifecycle table: refused exactly when the
/// state is flagged final. The insert is rolled back either way.
fn final_stays_final(conn: &Connection, lc: &LoadedLifecycle) -> Result<(), String> {
    const MESSAGE: &str = "no move leaves a final state";
    for (s, from) in lc.states.iter().enumerate() {
        let to = if s == lc.machine.initial { (s + 1) % lc.states.len() } else { lc.machine.initial };
        conn.execute_batch("SAVEPOINT final_probe").map_err(e)?;
        let r = conn.execute(
            "INSERT INTO platform_lifecycle_transition (lifecycle, from_state, event, to_state) VALUES (?1, ?2, 'probe_new_move', ?3)",
            rusqlite::params![lc.code, from, lc.states[to]],
        );
        conn.execute_batch("ROLLBACK TO final_probe; RELEASE final_probe").map_err(e)?;
        match (lc.finals[s], r) {
            (true, Err(x)) if x.to_string().contains(MESSAGE) => {}
            (true, other) => return Err(format!("a new move out of final state {from} was not refused: {other:?}")),
            (false, Ok(_)) => {}
            (false, Err(x)) => return Err(format!("a new move out of state {from} was refused: {x}")),
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Equality across the six places.
// ---------------------------------------------------------------------------------------

type Moves = Vec<(String, String, String)>;

fn sorted(mut v: Moves) -> Moves {
    v.sort();
    v
}

fn check_members(conn: &Connection, table: &str, column: &str) -> Result<(Vec<String>, Option<String>), String> {
    let sql: String = conn.query_row("SELECT sql FROM sqlite_schema WHERE type = 'table' AND name = ?1", [table], |r| r.get(0)).map_err(e)?;
    let name = format!("{table}_{column}_closed");
    let d = sqltext::checks_of_table(table, &sql)?.into_iter().find(|d| d.name == name).ok_or_else(|| format!("no CHECK named {name}"))?;
    let (operand, members) = closed_set(&d.expr)?.ok_or_else(|| format!("{name} is not a closed set"))?;
    if operand != column {
        return Err(format!("{name} constrains {operand}, not {column}"));
    }
    let members = members.iter().map(|m| m.trim_matches('\'').to_string()).collect();
    let dflt: Option<String> = conn
        .query_row("SELECT dflt_value FROM pragma_table_info(?1) WHERE name = ?2", [table, column], |r| r.get(0))
        .map_err(e)?;
    Ok((members, dflt))
}

fn equal_one(conn: &Connection, lc: Lifecycle, db: &[LoadedLifecycle], dir: &Path) -> Result<(), String> {
    let code = lc.code();
    let m = lc.machine();
    if !well_formed_exec(&m) {
        return Err("the core machine is not well formed".to_string());
    }
    let core_states: Vec<String> = (0..m.states).map(|i| lc.state_code(i).map(str::to_string).ok_or("state without code")).collect::<Result<_, _>>()?;
    let core_moves: Moves = m
        .moves
        .iter()
        .map(|mv| Ok((core_states[mv.from].clone(), lc.event_code(mv.event).ok_or("event without code")?.to_string(), core_states[mv.to].clone())))
        .collect::<Result<_, String>>()?;
    let core_initial = core_states[m.initial].clone();
    let core_finals: Vec<String> = (0..m.states).filter(|s| is_final_exec(&m, *s)).map(|s| core_states[s].clone()).collect();
    for (i, s) in core_states.iter().enumerate() {
        if lc.parse_state(s) != Some(i) {
            return Err(format!("the enum does not parse its own code {s}"));
        }
    }
    // The database rows.
    let d = db.iter().find(|x| x.code == code).ok_or_else(|| format!("no platform_lifecycle row {code}"))?;
    if d.table != lc.table() || d.column != lc.column() {
        return Err(format!("the database says {}.{}, the core {}.{}", d.table, d.column, lc.table(), lc.column()));
    }
    if d.states != core_states {
        return Err(format!("states: database {:?}, core {:?}", d.states, core_states));
    }
    if d.states[d.machine.initial] != core_initial {
        return Err(format!("initial state: database {}, core {core_initial}", d.states[d.machine.initial]));
    }
    let db_moves: Moves = d.machine.moves.iter().map(|mv| (d.states[mv.from].clone(), d.events[mv.event].clone(), d.states[mv.to].clone())).collect();
    if sorted(db_moves.clone()) != sorted(core_moves.clone()) {
        return Err(format!("moves: database {db_moves:?}, core {core_moves:?}"));
    }
    // The CHECK and the DEFAULT.
    let (members, dflt) = check_members(conn, lc.table(), lc.column())?;
    let mut a = members.clone();
    a.sort();
    let mut b = core_states.clone();
    b.sort();
    if a != b {
        return Err(format!("the CHECK lists {members:?}, the core {core_states:?}"));
    }
    if dflt.as_deref() != Some(format!("'{core_initial}'").as_str()) {
        return Err(format!("the column DEFAULT is {dflt:?}, the initial state is {core_initial}"));
    }
    // The committed SCXML file.
    let path = dir.join(format!("{code}.scxml"));
    let text = std::fs::read_to_string(&path).map_err(|x| format!("{}: {x}", path.display()))?;
    let chart = scxml::read(&text).map_err(|x| format!("{}: {x}", path.display()))?;
    if chart.states != core_states {
        return Err(format!("SCXML states {:?}, core {core_states:?}", chart.states));
    }
    if chart.initial != core_initial {
        return Err(format!("SCXML initial {}, core {core_initial}", chart.initial));
    }
    if sorted(chart.transitions.clone()) != sorted(core_moves) {
        return Err(format!("SCXML transitions {:?} differ from the core", chart.transitions));
    }
    if chart.finals != core_finals {
        return Err(format!("SCXML final states {:?}, core {core_finals:?}", chart.finals));
    }
    Ok(())
}

/// For the database built from the migrations only: each launch lifecycle is equal in all six
/// places, and the database holds no lifecycle that the core does not know.
pub fn equality(conn: &Connection, dir: &Path) -> Result<Vec<(String, Result<(), String>)>, String> {
    let db = lifecycle::load(conn)?;
    let core = Lifecycle::all();
    let mut out: Vec<(String, Result<(), String>)> = core.iter().map(|lc| (lc.code().to_string(), equal_one(conn, *lc, &db, dir))).collect();
    for d in &db {
        if !core.iter().any(|c| c.code() == d.code) {
            out.push((d.code.clone(), Err("the database has this lifecycle and the core does not".to_string())));
        }
    }
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .map_err(|x| format!("{}: {x}", dir.display()))?
        .filter_map(|f| f.ok().map(|f| f.file_name().to_string_lossy().to_string()))
        .collect();
    files.sort();
    for f in files {
        let Some(code) = f.strip_suffix(".scxml") else {
            out.push((f.clone(), Err("a file in statecharts/ that is not .scxml".to_string())));
            continue;
        };
        if !core.iter().any(|c| c.code() == code) {
            out.push((f.clone(), Err("an SCXML file for a lifecycle that the core does not know".to_string())));
        }
    }
    Ok(out)
}

/// The type rules of the schema that a runner can read (plan 7.3): no ANY column without a type
/// trigger, every `status` or `state` column governed by a lifecycle, every 0/1 column with an
/// `IN (0, 1)` CHECK, every JSON column with `json_valid`.
pub fn type_rules(conn: &Connection) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    let db = lifecycle::load(conn)?;
    let mut stmt = conn.prepare("SELECT name, sql FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name").map_err(e)?;
    let tables: Vec<(String, String)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut tstmt = conn.prepare("SELECT tbl_name, sql FROM sqlite_schema WHERE type = 'trigger'").map_err(e)?;
    let triggers: Vec<(String, String)> = tstmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for (t, sql) in &tables {
        if sql.contains("VIRTUAL TABLE") {
            continue;
        }
        let strict: i64 = conn.query_row("SELECT strict FROM pragma_table_list WHERE name = ?1 AND schema = 'main'", [t], |r| r.get(0)).map_err(e)?;
        if strict != 1 {
            problems.push(format!("{t} is not STRICT"));
        }
        let checks = sqltext::checks_of_table(t, sql)?;
        let mut cstmt = conn.prepare("SELECT name, type FROM pragma_table_info(?1)").map_err(e)?;
        let cols: Vec<(String, String)> = cstmt.query_map([t], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        for (c, ty) in &cols {
            if ty.eq_ignore_ascii_case("ANY") {
                let typed = triggers.iter().any(|(tt, ts)| tt == t && ts.contains(&format!("typeof(NEW.{c})")));
                if !typed {
                    problems.push(format!("{t}.{c} is ANY and no trigger fixes its type"));
                }
            }
            // The lifecycle tables define states; they do not hold the state of a row.
            let defines = t.starts_with("platform_lifecycle");
            if (c == "status" || c == "state") && !defines && !db.iter().any(|l| &l.table == t && &l.column == c) {
                problems.push(format!("{t}.{c} is not governed by a lifecycle"));
            }
            let mentions = |needle: &str| checks.iter().any(|d| d.expr.contains(needle));
            let is_flag = c.starts_with("is_") || c.ends_with("_is_estimate") || c == "enabled" || c == "benefited_by_jamaat" || c == "all_actions" || c == "account_required";
            if is_flag && ty.eq_ignore_ascii_case("INTEGER") && !mentions(&format!("{c} IN (0, 1)")) {
                problems.push(format!("{t}.{c} is a 0/1 column without an IN (0, 1) CHECK"));
            }
            let is_json = c == "payload" || c == "parameters" || c.starts_with("routes_") || c == "requested_schema";
            if is_json && !mentions(&format!("json_valid({c})")) {
                problems.push(format!("{t}.{c} holds JSON without a json_valid CHECK"));
            }
        }
        problems.extend(foreign_key_rules(conn, t)?);
    }
    Ok(problems)
}

/// Every foreign key is ON DELETE RESTRICT, and its columns are a prefix (in any order) of the
/// primary key or of an index without a WHERE, so the RESTRICT check never scans the table.
fn foreign_key_rules(conn: &Connection, t: &str) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    let mut st = conn.prepare("SELECT id, seq, \"from\", on_delete FROM pragma_foreign_key_list(?1) ORDER BY id, seq").map_err(e)?;
    let rows: Vec<(i64, i64, String, String)> =
        st.query_map([t], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut keys: Vec<(i64, Vec<String>, String)> = Vec::new();
    for (id, _, col, on_delete) in rows {
        match keys.iter_mut().find(|k| k.0 == id) {
            Some(k) => k.1.push(col),
            None => keys.push((id, vec![col], on_delete)),
        }
    }
    let mut prefixes: Vec<Vec<String>> = Vec::new();
    let mut st = conn.prepare("SELECT name FROM pragma_table_info(?1) WHERE pk > 0 ORDER BY pk").map_err(e)?;
    prefixes.push(st.query_map([t], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?);
    let mut st = conn.prepare("SELECT name FROM pragma_index_list(?1) WHERE partial = 0").map_err(e)?;
    let indexes: Vec<String> = st.query_map([t], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for ix in indexes {
        let mut st = conn.prepare("SELECT name FROM pragma_index_info(?1) ORDER BY seqno").map_err(e)?;
        let cols: Vec<Option<String>> = st.query_map([&ix], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        prefixes.push(cols.into_iter().map(|c| c.unwrap_or_default()).collect());
    }
    for (_, cols, on_delete) in keys {
        if on_delete != "RESTRICT" {
            problems.push(format!("{t} ({}): the foreign key is ON DELETE {on_delete}, not RESTRICT", cols.join(", ")));
        }
        let mut want = cols.clone();
        want.sort();
        let covered = prefixes.iter().any(|p| {
            if p.len() < want.len() {
                return false;
            }
            let mut head = p[..want.len()].to_vec();
            head.sort();
            head == want
        });
        if !covered {
            problems.push(format!("{t} ({}): no index or primary key starts with the foreign key's columns", cols.join(", ")));
        }
    }
    Ok(problems)
}

