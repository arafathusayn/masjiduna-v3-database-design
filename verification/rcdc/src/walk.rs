// SPDX-License-Identifier: AGPL-3.0-only
//! A row in a state other than the initial one cannot be inserted directly: the lifecycle's
//! start trigger refuses it. `insert_row` inserts it the way an application must: in the initial
//! state, then along a shortest path of moves of the lifecycle to the wanted state.
//!
//! The columns that a CHECK ties to the status (`coupled`) keep their template values until the
//! last move, which sets the status and those columns to the test row's values together. So a
//! CHECK under test judges exactly the test row, at the last statement.
use crate::fixtures;
use masjiduna_sqlite::lifecycle::{self, LoadedLifecycle};
use rusqlite::Connection;

pub type Row = Vec<(String, String)>;

pub enum Fail {
    /// The engine refused the statement that carries the test row.
    Engine(rusqlite::Error),
    /// The harness could not set the test up.
    Harness(String),
}

impl Fail {
    pub fn text(&self) -> String {
        match self {
            Fail::Engine(e) => e.to_string(),
            Fail::Harness(s) => s.clone(),
        }
    }
}

fn get<'a>(row: &'a Row, col: &str) -> Option<&'a str> {
    row.iter().find(|(c, _)| c == col).map(|(_, v)| v.as_str())
}

fn set(row: &mut Row, col: &str, val: &str) {
    match row.iter_mut().find(|(c, _)| c == col) {
        Some(x) => x.1 = val.to_string(),
        None => row.push((col.to_string(), val.to_string())),
    }
}

pub fn insert_sql(table: &str, row: &Row) -> String {
    let names: Vec<&str> = row.iter().map(|(c, _)| c.as_str()).collect();
    let vals: Vec<&str> = row.iter().map(|(_, v)| v.as_str()).collect();
    format!("INSERT INTO {table} ({}) VALUES ({})", names.join(", "), vals.join(", "))
}

fn unquote(v: &str) -> Option<&str> {
    v.strip_prefix('\'').and_then(|x| x.strip_suffix('\''))
}

pub fn lifecycle_of(conn: &Connection, table: &str) -> Result<Option<LoadedLifecycle>, String> {
    Ok(lifecycle::load(conn)?.into_iter().find(|l| l.table == table))
}

/// Inserts `row` into `table`. When the row's status is a known state that is not the initial
/// one, the row is inserted in the initial state and moved there.
pub fn insert_row(conn: &Connection, table: &str, row: &Row) -> Result<(), Fail> {
    let lc = lifecycle_of(conn, table).map_err(Fail::Harness)?;
    insert_with(conn, lc.as_ref(), table, row)
}

/// `insert_row` with the table's lifecycle already loaded.
pub fn insert_with(conn: &Connection, lc: Option<&LoadedLifecycle>, table: &str, row: &Row) -> Result<(), Fail> {
    let Some(lc) = lc else {
        return conn.execute_batch(&insert_sql(table, row)).map_err(Fail::Engine);
    };
    let target = get(row, &lc.column).and_then(unquote).and_then(|v| lc.states.iter().position(|s| s == v));
    let target = match target {
        Some(t) if t != lc.machine.initial => t,
        _ => return conn.execute_batch(&insert_sql(table, row)).map_err(Fail::Engine),
    };
    let path = lifecycle::path(&lc.machine, target)
        .ok_or_else(|| Fail::Harness(format!("{table}: state {} cannot be reached from the initial state", lc.states[target])))?;
    let template = fixtures::template(table).ok_or_else(|| Fail::Harness(format!("no template row for {table}")))?;
    let template = fixtures::pairs(&fixtures::expand(template), ";").map_err(Fail::Harness)?;
    let coupled = fixtures::coupled(table);
    let mut base = row.clone();
    set(&mut base, &lc.column, &format!("'{}'", lc.states[lc.machine.initial]));
    for c in coupled {
        let v = get(&template, c).unwrap_or("NULL").to_string();
        set(&mut base, c, &v);
    }
    conn.execute_batch(&insert_sql(table, &base)).map_err(Fail::Engine)?;
    let rowid: i64 = conn.query_row("SELECT last_insert_rowid()", [], |r| r.get(0)).map_err(|e| Fail::Harness(e.to_string()))?;
    for (k, s) in path.iter().enumerate().skip(1) {
        let mut sets = vec![format!("{} = '{}'", lc.column, lc.states[*s])];
        let last = k == path.len() - 1;
        if last {
            for c in coupled {
                if let Some(v) = get(row, c) {
                    if Some(v) != get(&base, c) {
                        sets.push(format!("{c} = {v}"));
                    }
                }
            }
        } else {
            for (c, v) in fixtures::state_columns(&lc.code, &lc.states[*s]) {
                sets.push(format!("{c} = {}", fixtures::expand(v)));
            }
        }
        let sql = format!("UPDATE {table} SET {} WHERE rowid = {rowid}", sets.join(", "));
        match conn.execute_batch(&sql) {
            Ok(()) => {}
            Err(e) if last => return Err(Fail::Engine(e)),
            Err(e) => return Err(Fail::Harness(format!("walking to {}: `{sql}` was refused: {e}", lc.states[target]))),
        }
    }
    Ok(())
}
