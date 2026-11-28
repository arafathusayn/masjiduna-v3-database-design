// SPDX-License-Identifier: AGPL-3.0-only
//! The erasure of one actor in one cell, derived from the data dictionary, in the order that
//! `masjiduna_core::erasure` proves: revoke, delete, mark, release. Every step can be run again;
//! a stop after any step is finished by running `erase_actor` again from the start.
//!
//! What it acts on comes from the current dictionary rows, not from a list in this file:
//! - each actor column has a role: `owner` (the row is the person's own), `agent` (the person
//!   acted on a row that is someone else's or the mosque's) or `reference` (an id that may be an
//!   actor's, with no foreign key, such as `platform_audit_log.resource_id`);
//! - a row is the subject's own when an owner column holds the subject, or when a `part_of`
//!   foreign key leads to a row that is the subject's own. No other foreign key is followed;
//! - revoke and delete act only on the subject's own rows; release acts on every owner, agent
//!   and reference column that holds the subject;
//! - a TEXT column of those kinds holds an old id from the legacy system; it names the subject
//!   when `platform_legacy_id_map` maps that old id to the subject. The map is read once, before
//!   any delete, and its own rows are deleted last;
//! - `delete_row` tables lose the rows that belong to the subject; every other table except the
//!   tombstone and the ledger has the subject's BLOB columns re-pointed to the seeded erased
//!   actor, and its TEXT columns set to NULL.
//!
//! The application carries the erasure to every cell that `presence_regions` names, before the
//! home cell deletes its presence rows; this function returns them for that walk.
use masjiduna_ports::ids::{ActorId, ERASED_ACTOR, SYSTEM_ACTOR};
use rusqlite::Connection;

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

fn hex(b: &[u8]) -> String {
    format!("X'{}'", b.iter().map(|x| format!("{x:02x}")).collect::<String>())
}

struct Plan {
    /// (table, erasure action, the actor columns: name, declared type, role)
    tables: Vec<(String, String, Vec<(String, String, String)>)>,
    /// The part_of foreign keys: (child table, child column, parent table, parent column)
    fks: Vec<(String, String, String, String)>,
}

fn plan(conn: &Connection) -> Result<Plan, String> {
    let mut st = conn.prepare("SELECT table_name, erasure FROM platform_data_table WHERE until IS NULL ORDER BY table_name").map_err(e)?;
    let rows: Vec<(String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut tables = Vec::new();
    let mut fks = Vec::new();
    for (t, action) in rows {
        let mut c = conn
            .prepare(
                "SELECT d.column_name, i.type, d.actor_role FROM platform_data_dictionary AS d JOIN pragma_table_info(?1) AS i ON i.name = d.column_name \
                 WHERE d.until IS NULL AND d.table_name = ?1 AND d.actor_role IN ('owner', 'agent', 'reference') ORDER BY d.column_name",
            )
            .map_err(e)?;
        let cols: Vec<(String, String, String)> =
            c.query_map([&t], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let mut f = conn
            .prepare(
                "SELECT f.\"from\", f.\"table\", f.\"to\" FROM pragma_foreign_key_list(?1) AS f JOIN platform_data_dictionary AS d \
                 ON d.table_name = ?1 AND d.column_name = f.\"from\" AND d.until IS NULL AND d.actor_role = 'part_of'",
            )
            .map_err(e)?;
        let list: Vec<(String, String, Option<String>)> = f.query_map([&t], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        for (from, parent, to) in list {
            fks.push((t.clone(), from, parent, to.unwrap_or_else(|| "rowid".to_string())));
        }
        tables.push((t, action, cols));
    }
    Ok(Plan { tables, fks })
}

/// The SQL condition "column `c` of type `ty` names the subject".
fn names(c: &str, ty: &str, s: &str, legacy: &str) -> String {
    if ty == "BLOB" {
        format!("{c} = {s}")
    } else {
        format!("{c} IN ({legacy})")
    }
}

/// The old ids that the legacy map gives the subject, as an SQL list (NULL when there is none).
fn legacy_ids(conn: &Connection, s: &str) -> Result<String, String> {
    let mut st = conn.prepare(&format!("SELECT source_id FROM platform_legacy_id_map WHERE target_id = {s} ORDER BY source_id")).map_err(e)?;
    let v: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    if v.is_empty() {
        return Ok("NULL".to_string());
    }
    Ok(v.iter().map(|x| format!("'{}'", x.replace('\'', "''"))).collect::<Vec<_>>().join(", "))
}

/// The SQL condition "this row of `table` is the subject's own": an owner column holds the
/// subject, or a part_of foreign key leads to a row that is the subject's own (at most `depth`
/// edges).
fn owned(p: &Plan, table: &str, s: &str, legacy: &str, depth: u32) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some((_, _, cols)) = p.tables.iter().find(|(t, _, _)| t == table) {
        parts.extend(cols.iter().filter(|(_, _, r)| r == "owner").map(|(c, ty, _)| names(c, ty, s, legacy)));
    }
    if depth > 0 {
        for (child, col, parent, pcol) in &p.fks {
            if child == table && parent != table {
                let inner = owned(p, parent, s, legacy, depth - 1);
                if inner != "0" {
                    parts.push(format!("{col} IN (SELECT {pcol} FROM {parent} WHERE {inner})"));
                }
            }
        }
    }
    if parts.is_empty() {
        "0".to_string()
    } else {
        parts.join(" OR ")
    }
}

fn columns(conn: &Connection, table: &str) -> Result<Vec<String>, String> {
    let mut st = conn.prepare("SELECT name FROM pragma_table_info(?1)").map_err(e)?;
    let v: Vec<String> = st.query_map([table], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    Ok(v)
}

/// The regions of the cells that hold a stub of the actor, from the home cell's presence rows.
pub fn presence_regions(conn: &Connection, actor: &ActorId) -> Result<Vec<String>, String> {
    let mut st = conn.prepare("SELECT region FROM identity_actor_presence WHERE actor_id = ?1 ORDER BY region").map_err(e)?;
    let v: Vec<String> = st.query_map([&actor.0 .0[..]], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    Ok(v)
}

/// What one run did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Erased {
    pub revoked: usize,
    pub deleted: usize,
    pub released: usize,
    /// Whether this run set erased_at (false when it was set already).
    pub marked: bool,
}

/// Erases the actor in this cell. Running it again changes nothing.
pub fn erase_actor(conn: &Connection, actor: &ActorId, now: i64) -> Result<Erased, String> {
    if *actor == ERASED_ACTOR || *actor == SYSTEM_ACTOR {
        return Err("the seeded actors are not erased".to_string());
    }
    let s = hex(&actor.0 .0);
    let p = plan(conn)?;
    let legacy = legacy_ids(conn, &s)?;
    let mut out = Erased::default();
    // 1. Revoke the subject's own active rows and withdraw its pending requests, so that no
    //    released row is active. A grant the subject gave someone else stays active.
    for (t, _, _) in &p.tables {
        let have = columns(conn, t)?;
        if have.iter().any(|c| c == "revoked_at") {
            let w = owned(&p, t, &s, &legacy, 3);
            if w == "0" {
                continue;
            }
            let by = if have.iter().any(|c| c == "revoked_by") { format!(", revoked_by = {}", hex(&SYSTEM_ACTOR.0 .0)) } else { String::new() };
            out.revoked += conn.execute(&format!("UPDATE {t} SET revoked_at = {now}{by} WHERE ({w}) AND revoked_at IS NULL"), []).map_err(e)?;
        }
    }
    out.revoked += conn
        .execute(&format!("UPDATE stewardship_request SET status = 'withdrawn', updated_at = {now} WHERE actor_id = {s} AND status = 'pending'"), [])
        .map_err(e)?;
    // 2. Delete the subject's own content: the rows of delete_row tables that belong to it. A
    //    row that another row still points at is deleted on a later pass. The legacy map goes
    //    last, so that a stop part way leaves the map that finds the other old-id rows.
    let mut deletes: Vec<(String, String)> = p
        .tables
        .iter()
        .filter(|(_, a, _)| a == "delete_row")
        .map(|(t, _, _)| (t.clone(), owned(&p, t, &s, &legacy, 3)))
        .filter(|(_, w)| w != "0")
        .collect();
    deletes.sort_by_key(|(t, _)| t == "platform_legacy_id_map");
    let mut pending: Vec<(String, String)> = deletes;
    for _pass in 0..8 {
        let mut next = Vec::new();
        for (t, w) in pending {
            match conn.execute(&format!("DELETE FROM {t} WHERE ({w})"), []) {
                Ok(n) => out.deleted += n,
                Err(x) if x.to_string().contains("FOREIGN KEY") => next.push((t, w)),
                Err(x) => return Err(format!("delete from {t}: {x}")),
            }
        }
        pending = next;
        if pending.is_empty() {
            break;
        }
    }
    if let Some((t, _)) = pending.first() {
        return Err(format!("delete from {t}: a row that is not the subject's still points at it"));
    }
    // 3. Mark: erased_at once, and the ledger row once.
    let before: Option<i64> = conn.query_row(&format!("SELECT erased_at FROM identity_actor WHERE id = {s}"), [], |r| r.get(0)).map_err(e)?;
    if before.is_none() {
        conn.execute(&format!("UPDATE identity_actor SET erased_at = {now} WHERE id = {s}"), []).map_err(e)?;
        out.marked = true;
    }
    let in_ledger: i64 = conn.query_row(&format!("SELECT count(*) FROM privacy_erasure_ledger WHERE actor_id = {s}"), [], |r| r.get(0)).map_err(e)?;
    if in_ledger == 0 {
        conn.execute(&format!("INSERT INTO privacy_erasure_ledger (actor_id, erased_at) VALUES ({s}, {now})"), []).map_err(e)?;
    }
    // 4. Release every remaining column that names the subject.
    let erased = hex(&ERASED_ACTOR.0 .0);
    for (t, action, cols) in &p.tables {
        if action == "tombstone" || action == "ledger" {
            continue;
        }
        for (c, ty, _) in cols {
            let to = if ty == "BLOB" { erased.clone() } else { "NULL".to_string() };
            let w = names(c, ty, &s, &legacy);
            out.released += conn.execute(&format!("UPDATE {t} SET {c} = {to} WHERE {w}"), []).map_err(e)?;
        }
    }
    Ok(out)
}

/// Every column of the subject's kinds that still holds the subject, outside the tombstone and
/// the ledger: (table, column, rows). Empty after a complete erasure. `old_ids` are the
/// subject's legacy ids, read before the erasure deleted the map rows that hold them.
pub fn scan(conn: &Connection, actor: &ActorId, old_ids: &[String]) -> Result<Vec<(String, String, i64)>, String> {
    let s = hex(&actor.0 .0);
    let p = plan(conn)?;
    let mut legacy = legacy_ids(conn, &s)?;
    if legacy == "NULL" && !old_ids.is_empty() {
        legacy = old_ids.iter().map(|x| format!("'{}'", x.replace('\'', "''"))).collect::<Vec<_>>().join(", ");
    }
    let mut found = Vec::new();
    for (t, action, cols) in &p.tables {
        if action == "tombstone" || action == "ledger" {
            continue;
        }
        for (c, ty, _) in cols {
            let w = names(c, ty, &s, &legacy);
            let n: i64 = conn.query_row(&format!("SELECT count(*) FROM {t} WHERE {w}"), [], |r| r.get(0)).map_err(e)?;
            if n != 0 {
                found.push((t.clone(), c.clone(), n));
            }
        }
    }
    Ok(found)
}
