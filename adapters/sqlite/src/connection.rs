// SPDX-License-Identifier: AGPL-3.0-only
//! The only place that opens a SQLite connection. The migrate binary, the migration flow and
//! the `rcdc` runner all open through here, so every connection gets the same settings.
//!
//! `recursive_triggers = ON` matters for correctness, not speed. Without it, `INSERT OR
//! REPLACE` and `UPDATE OR REPLACE` delete a conflicting row without firing its BEFORE DELETE
//! trigger, so a row that a trigger calls permanent could be overwritten. With it, the delete
//! that REPLACE does fires the trigger, and the statement is refused.
//!
//! A program that opens the file in another way does not get these settings. It can also drop
//! a trigger. No SQLite schema stops a person who has the file and another tool.
use rusqlite::Connection;
use std::path::Path;
use std::time::Duration;

/// Opens a database file with the settings of the design.
pub fn open_file(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| e.to_string())?;
    configure(&conn, true)?;
    Ok(conn)
}

/// Opens an empty in-memory database with the settings of the design (no WAL in memory).
pub fn open_memory() -> Result<Connection, String> {
    let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
    configure(&conn, false)?;
    Ok(conn)
}

/// An in-memory database for the gate's dry run. Foreign keys are off there because the
/// scratch copy holds the schema and no rows.
pub fn open_scratch() -> Result<Connection, String> {
    let conn = open_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = OFF;").map_err(|e| e.to_string())?;
    Ok(conn)
}

fn pragma_int(conn: &Connection, name: &str) -> Result<i64, String> {
    conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get(0)).map_err(|e| e.to_string())
}

fn configure(conn: &Connection, file: bool) -> Result<(), String> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA recursive_triggers = ON; PRAGMA synchronous = FULL;")
        .map_err(|e| e.to_string())?;
    if file {
        let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(format!("journal_mode is {mode}, not wal"));
        }
    }
    conn.busy_timeout(Duration::from_millis(5000)).map_err(|e| e.to_string())?;
    if pragma_int(conn, "foreign_keys")? != 1 {
        return Err("foreign keys could not be switched on".to_string());
    }
    if pragma_int(conn, "recursive_triggers")? != 1 {
        return Err("recursive triggers could not be switched on".to_string());
    }
    // synchronous FULL is 2.
    if pragma_int(conn, "synchronous")? != 2 {
        return Err("synchronous could not be set to FULL".to_string());
    }
    Ok(())
}

/// True when this connection has the settings of the design. The migration flow refuses to
/// run on a connection that was not opened here.
pub fn is_configured(conn: &Connection) -> Result<bool, String> {
    Ok(pragma_int(conn, "foreign_keys")? == 1 && pragma_int(conn, "recursive_triggers")? == 1)
}
