// SPDX-License-Identifier: AGPL-3.0-only
//! `INSERT OR REPLACE` and `UPDATE OR REPLACE` against rows that a trigger keeps.
//!
//! REPLACE resolves a key conflict by deleting the old row. SQLite fires the BEFORE DELETE
//! trigger of that delete only when `recursive_triggers` is ON, which the adapter's connection
//! opener sets. For every table with a BEFORE DELETE trigger that refuses, this test:
//! 1. inserts a valid row, then runs `INSERT OR REPLACE` of the same key: it must be refused;
//! 2. inserts a second row whose unique columns differ, then runs `UPDATE OR REPLACE` that
//!    gives it the first row's unique values: it must be refused.
//! The contrast case runs once: on a connection with the setting OFF, the same `INSERT OR
//! REPLACE` over a ledger row succeeds. It is expected to succeed, and the report says so.
use crate::fixtures;
use masjiduna_sqlite::sqltext;
use rusqlite::Connection;

pub struct ReplaceReport {
    pub tables: Vec<(String, Result<(), String>)>,
    /// The protected tables that have no BEFORE DELETE trigger: rows there may be deleted
    /// (retention), so a REPLACE equals a DELETE plus an INSERT, both allowed.
    pub deletable: Vec<String>,
    pub contrast: Result<String, String>,
}

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

type Row = Vec<(String, String)>;

fn template_row(table: &str) -> Result<Row, String> {
    let t = fixtures::template(table).ok_or_else(|| format!("no template row for {table}"))?;
    fixtures::pairs(&fixtures::expand(t), ";")
}

fn insert(conn: &Connection, table: &str, row: &Row, or: &str) -> Result<(), rusqlite::Error> {
    let names: Vec<&str> = row.iter().map(|(c, _)| c.as_str()).collect();
    let vals: Vec<&str> = row.iter().map(|(_, v)| v.as_str()).collect();
    conn.execute_batch(&format!("INSERT {or} INTO {table} ({}) VALUES ({})", names.join(", "), vals.join(", ")))
}

/// The RAISE messages of every trigger of `table`.
fn messages(conn: &Connection, table: &str) -> Result<Vec<String>, String> {
    let mut stmt = conn.prepare("SELECT sql FROM sqlite_schema WHERE type = 'trigger' AND tbl_name = ?1").map_err(e)?;
    let sqls: Vec<String> = stmt.query_map([table], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut out = Vec::new();
    for sql in sqls {
        let toks = sqltext::lex(&sql)?;
        if let Some(i) = toks.iter().position(|t| sqltext::is_word(t, "RAISE")) {
            if let Some(t) = toks[i..].iter().find(|t| t.k == sqltext::K::Str) {
                out.push(t.text.trim_matches('\'').to_string());
            }
        }
    }
    Ok(out)
}

/// The column lists of the primary key and of every unique index of `table`.
fn unique_keys(conn: &Connection, table: &str) -> Result<Vec<Vec<String>>, String> {
    let mut keys: Vec<Vec<String>> = Vec::new();
    let mut stmt = conn.prepare("SELECT name FROM pragma_table_info(?1) WHERE pk > 0 ORDER BY pk").map_err(e)?;
    let pk: Vec<String> = stmt.query_map([table], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    if !pk.is_empty() {
        keys.push(pk);
    }
    let mut stmt = conn.prepare("SELECT name FROM pragma_index_list(?1) WHERE \"unique\" = 1").map_err(e)?;
    let idx: Vec<String> = stmt.query_map([table], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for i in idx {
        let mut s = conn.prepare("SELECT name FROM pragma_index_info(?1)").map_err(e)?;
        let cols: Vec<Option<String>> = s.query_map([&i], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let cols: Vec<String> = cols.into_iter().flatten().collect();
        if !cols.is_empty() && !keys.contains(&cols) {
            keys.push(cols);
        }
    }
    Ok(keys)
}

/// Another literal of the same kind: an integer plus 100, a blob with its byte 14 changed (an
/// identifier stays a UUIDv7), or a string with its last character changed (a digit to the next
/// digit, a letter to another letter).
fn other(v: &str) -> Result<String, String> {
    if let Ok(n) = v.parse::<i64>() {
        return Ok((n + 100).to_string());
    }
    if let Some(hex) = v.strip_prefix("X'").and_then(|x| x.strip_suffix('\'')) {
        if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("cannot vary the value {v}"));
        }
        let byte = u8::from_str_radix(&hex[28..30], 16).map_err(|x| x.to_string())?;
        return Ok(format!("X'{}{:02x}{}'", &hex[..28], byte.wrapping_add(0x10), &hex[30..]));
    }
    let inner = v.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')).ok_or_else(|| format!("cannot vary the value {v}"))?;
    let mut chars: Vec<char> = inner.chars().collect();
    let last = chars.pop().ok_or("cannot vary an empty string")?;
    let next = match last {
        '0'..='8' => char::from(last as u8 + 1),
        '9' => '0',
        'a'..='y' => char::from(last as u8 + 1),
        'z' => 'y',
        'A'..='Y' => char::from(last as u8 + 1),
        'Z' => 'Y',
        _ => return Err(format!("cannot vary the value {v}")),
    };
    chars.push(next);
    Ok(format!("'{}'", chars.into_iter().collect::<String>()))
}

fn refused(r: Result<(), rusqlite::Error>, msgs: &[String], stmt: &str) -> Result<(), String> {
    match r {
        Ok(()) => Err(format!("the engine ran `{stmt}` over a kept row")),
        Err(x) if msgs.iter().any(|m| *m == x.to_string()) => Ok(()),
        Err(x) => Err(format!("`{stmt}` was refused for another reason: {x}")),
    }
}

fn one_table(conn: &Connection, table: &str) -> Result<(), String> {
    let msgs = messages(conn, table)?;
    let first = template_row(table)?;
    let keys = unique_keys(conn, table)?;
    if keys.is_empty() {
        return Err("the table has no unique key".to_string());
    }
    conn.execute_batch("SAVEPOINT replace_case").map_err(e)?;
    let result = (|| -> Result<(), String> {
        for s in fixtures::setup(table) {
            let mut one = fixtures::expand(s);
            for (c, v) in &first {
                one = one.replace(&format!("{{{c}}}"), v);
            }
            conn.execute_batch(&one).map_err(|x| format!("setup: {x}"))?;
        }
        insert(conn, table, &first, "").map_err(|x| format!("could not insert the first row: {x}"))?;
        // A key column that the template leaves out was assigned by the engine: read it back.
        let mut first = first;
        for k in &keys {
            for c in k {
                if !first.iter().any(|(x, _)| x == c) {
                    let v: i64 = conn.query_row("SELECT last_insert_rowid()", [], |r| r.get(0)).map_err(e)?;
                    first.push((c.clone(), v.to_string()));
                }
            }
        }
        // 1. INSERT OR REPLACE of the same row.
        refused(insert(conn, table, &first, "OR REPLACE"), &msgs, &format!("INSERT OR REPLACE INTO {table} ..."))?;
        // 2. A second valid row that differs on every unique key: for each key, one of its
        //    columns is varied. Every choice is tried until the engine accepts the row.
        let choices: Vec<&Vec<String>> = keys.iter().collect();
        let total: usize = choices.iter().map(|k| k.len()).product();
        let mut second: Option<Row> = None;
        let mut last_err = String::new();
        for n in 0..total.min(256) {
            let mut pick = n;
            let mut varied: Vec<&String> = Vec::new();
            for k in &choices {
                varied.push(&k[pick % k.len()]);
                pick /= k.len();
            }
            let mut row = first.clone();
            let mut ok = true;
            for (c, v) in row.iter_mut() {
                if varied.iter().any(|x| *x == c) {
                    if v == "NULL" {
                        ok = false;
                    } else {
                        *v = other(v)?;
                    }
                }
            }
            if !ok {
                continue;
            }
            conn.execute_batch("SAVEPOINT second_row").map_err(e)?;
            match insert(conn, table, &row, "") {
                Ok(()) => {
                    conn.execute_batch("RELEASE second_row").map_err(e)?;
                    second = Some(row);
                    break;
                }
                Err(x) => {
                    last_err = x.to_string();
                    conn.execute_batch("ROLLBACK TO second_row; RELEASE second_row").map_err(e)?;
                }
            }
        }
        if second.is_none() && fixtures::ONE_ROW.contains(&table) {
            // A one-row table: there is no other row to replace onto. The engine must say so with
            // the table's one-row CHECK, and with nothing else.
            let want = format!("CHECK constraint failed: {table}_one_row");
            return if last_err == want { Ok(()) } else { Err(format!("a second row was refused for another reason: {last_err}")) };
        }
        let second = second.ok_or_else(|| format!("no valid second row could be inserted: {last_err}"))?;
        let all: Vec<&String> = keys.iter().flatten().collect();
        let differs = |r: &Row| -> Vec<String> {
            r.iter().filter(|(c, v)| all.contains(&c) && v != "NULL").map(|(c, v)| format!("{c} = {v}")).collect()
        };
        let sets = differs(&first);
        let wheres = differs(&second);
        let stmt = format!("UPDATE OR REPLACE {table} SET {} WHERE {}", sets.join(", "), wheres.join(" AND "));
        refused(conn.execute_batch(&stmt), &msgs, &stmt)
    })();
    conn.execute_batch("ROLLBACK TO replace_case; RELEASE replace_case").map_err(e)?;
    result
}

pub fn run(conn: &Connection, bare: &Connection, schema: &str) -> Result<ReplaceReport, String> {
    let with_delete: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT DISTINCT tbl_name FROM sqlite_schema WHERE type = 'trigger' AND sql LIKE '%BEFORE DELETE%' AND sql LIKE '%RAISE%' ORDER BY tbl_name")
            .map_err(e)?;
        let v: Vec<String> = stmt.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        v
    };
    let deletable: Vec<String> = {
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT tbl_name FROM sqlite_schema WHERE type = 'trigger' AND sql LIKE '%BEFORE UPDATE%' AND sql LIKE '%RAISE%' \
                 AND tbl_name NOT IN (SELECT tbl_name FROM sqlite_schema WHERE type = 'trigger' AND sql LIKE '%BEFORE DELETE%') ORDER BY tbl_name",
            )
            .map_err(e)?;
        let v: Vec<String> = stmt.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        v
    };
    let on = |t: &str| if fixtures::UNPROVISIONED.contains(&t) { bare } else { conn };
    let tables = with_delete.iter().map(|t| (t.clone(), one_table(on(t), t))).collect();
    Ok(ReplaceReport { tables, deletable, contrast: contrast(schema) })
}

/// The same statement with `recursive_triggers` OFF, on a database built by the migrator.
fn contrast(schema: &str) -> Result<String, String> {
    let conn = crate::build(schema, None)?;
    conn.execute_batch("PRAGMA recursive_triggers = OFF;").map_err(e)?;
    let before: String = conn.query_row("SELECT name FROM platform_schema_migration WHERE version = 1", [], |r| r.get(0)).map_err(e)?;
    let stmt = format!(
        "INSERT OR REPLACE INTO platform_schema_migration (version, name, checksum, applied_at) VALUES (1, 'tampered', '{}', 5)",
        "a".repeat(64)
    );
    conn.execute_batch(&stmt).map_err(|x| format!("with the setting off the statement was refused ({x}); the contrast no longer holds"))?;
    let after: String = conn.query_row("SELECT name FROM platform_schema_migration WHERE version = 1", [], |r| r.get(0)).map_err(e)?;
    if after != "tampered" {
        return Err("with the setting off the statement ran but the row did not change".to_string());
    }
    Ok(format!("with recursive_triggers OFF, INSERT OR REPLACE changed ledger version 1 from `{before}` to `{after}`"))
}

/// Fixed columns. For every table with a `BEFORE UPDATE OF <columns>` trigger that has no WHEN:
/// `UPDATE t SET c = c` must be refused for each listed column, and must succeed for every other
/// column (unless a trigger refuses every UPDATE of the table).
pub fn fixed_columns(conn: &Connection) -> Result<Vec<(String, Result<usize, String>)>, String> {
    let mut stmt = conn
        .prepare("SELECT tbl_name, sql FROM sqlite_schema WHERE type = 'trigger' AND sql LIKE '%BEFORE UPDATE%' ORDER BY tbl_name, name")
        .map_err(e)?;
    let rows: Vec<(String, String)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut tables: Vec<(String, Vec<String>, bool)> = Vec::new();
    for (t, sql) in rows {
        let toks = sqltext::lex(&sql)?;
        let on = toks.iter().position(|x| sqltext::is_word(x, "ON")).ok_or("trigger without ON")?;
        let has_when = toks.iter().any(|x| sqltext::is_word(x, "WHEN"));
        let of = toks[..on].windows(2).position(|w| sqltext::is_word(&w[0], "UPDATE") && sqltext::is_word(&w[1], "OF"));
        let entry = match tables.iter().position(|x| x.0 == t) {
            Some(i) => i,
            None => {
                tables.push((t.clone(), Vec::new(), false));
                tables.len() - 1
            }
        };
        match (of, has_when) {
            (Some(i), false) => {
                for x in &toks[i + 2..on] {
                    if x.k != sqltext::K::Punct {
                        tables[entry].1.push(x.text.clone());
                    }
                }
            }
            (None, false) => tables[entry].2 = true,
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (t, fixed, all_refused) in tables {
        if fixed.is_empty() {
            continue;
        }
        out.push((t.clone(), fixed_one(conn, &t, &fixed, all_refused)));
    }
    Ok(out)
}

fn fixed_one(conn: &Connection, table: &str, fixed: &[String], all_refused: bool) -> Result<usize, String> {
    let row = template_row(table)?;
    let mut stmt = conn.prepare("SELECT name FROM pragma_table_info(?1)").map_err(e)?;
    let cols: Vec<String> = stmt.query_map([table], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for f in fixed {
        if !cols.contains(f) {
            return Err(format!("the trigger names a column `{f}` that the table does not have"));
        }
    }
    conn.execute_batch("SAVEPOINT fixed_case").map_err(e)?;
    let result = (|| -> Result<usize, String> {
        for s in fixtures::setup(table) {
            let mut one = fixtures::expand(s);
            for (c, v) in &row {
                one = one.replace(&format!("{{{c}}}"), v);
            }
            conn.execute_batch(&one).map_err(|x| format!("setup: {x}"))?;
        }
        insert(conn, table, &row, "").map_err(|x| format!("could not insert the row: {x}"))?;
        let mut n = 0;
        for c in &cols {
            let stmt = format!("UPDATE {table} SET {c} = {c}");
            let r = conn.execute_batch(&stmt);
            let must_refuse = fixed.contains(c) || all_refused;
            match (r, must_refuse) {
                (Ok(()), true) => return Err(format!("`{stmt}` ran, but {c} is fixed")),
                (Err(x), false) => return Err(format!("`{stmt}` was refused, but {c} may change: {x}")),
                _ => n += 1,
            }
        }
        Ok(n)
    })();
    conn.execute_batch("ROLLBACK TO fixed_case; RELEASE fixed_case").map_err(e)?;
    result
}
