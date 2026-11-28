// SPDX-License-Identifier: AGPL-3.0-only
//! Reads the facts that the verified dictionary check (`masjiduna_core::residency`) decides on:
//! the current rows of `platform_data_table` and `platform_data_dictionary`, and from the
//! catalogue each column's NOT NULL, its foreign keys, and the BEFORE triggers of its table.
//! This module decides nothing; a value it cannot map makes the table or column undescribed, so
//! the check refuses it.
use crate::schema::table_names;
use crate::sqltext::{is_word, lex, K};
use masjiduna_core::residency::*;
use masjiduna_ports::migration::Dictionary;
use rusqlite::Connection;

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

const TABLES: &str = "platform_data_table";
const COLUMNS: &str = "platform_data_dictionary";

fn exists(conn: &Connection, table: &str) -> Result<bool, String> {
    conn.query_row("SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = ?1", [table], |r| r.get::<_, i64>(0))
        .map(|n| n == 1)
        .map_err(e)
}

fn code(v: &str, list: &[&str]) -> Option<u8> {
    list.iter().position(|x| *x == v).map(|i| i as u8)
}
const CATS: &[&str] = &["none", "pseudonym", "attached", "personal", "sensitive", "secret_hash"];
const SUBJS: &[&str] = &["none", "actor", "non_actor", "any"];
const RESIDENCIES: &[&str] = &["home_only", "local", "same_everywhere", "cell_log"];
const ERASURES: &[&str] = &["delete_row", "release", "set_null", "keep", "tombstone", "ledger"];
/// Index 0 is no role (NULL); the others are the dictionary's actor_role values.
const ROLES: &[&str] = &["", "owner", "agent", "reference", "part_of"];

/// What the BEFORE triggers of a table say: whether one refuses every delete, which columns one
/// fixes (an UPDATE trigger with no WHEN), and whether one fixes every column.
struct Triggers {
    names: Vec<String>,
    refuses_delete: bool,
    fixed: Vec<String>,
    fixes_all: bool,
}

fn triggers(conn: &Connection, table: &str) -> Result<Triggers, String> {
    let mut st = conn.prepare("SELECT name, sql FROM sqlite_schema WHERE type = 'trigger' AND tbl_name = ?1").map_err(e)?;
    let rows: Vec<(String, String)> = st.query_map([table], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut t = Triggers { names: Vec::new(), refuses_delete: false, fixed: Vec::new(), fixes_all: false };
    for (name, sql) in rows {
        t.names.push(name);
        let toks = lex(&sql)?;
        let begin = toks.iter().position(|x| is_word(x, "BEGIN")).unwrap_or(toks.len());
        let head = &toks[..begin];
        let raises = toks[begin..].iter().any(|x| is_word(x, "RAISE"));
        let before = head.iter().any(|x| is_word(x, "BEFORE"));
        let has_when = head.iter().any(|x| is_word(x, "WHEN"));
        if !raises || !before || has_when {
            continue;
        }
        let on = head.iter().position(|x| is_word(x, "ON")).unwrap_or(head.len());
        if head[..on].iter().any(|x| is_word(x, "DELETE")) {
            t.refuses_delete = true;
        }
        if let Some(u) = head[..on].iter().position(|x| is_word(x, "UPDATE")) {
            if u + 1 < on && is_word(&head[u + 1], "OF") {
                t.fixed.extend(head[u + 2..on].iter().filter(|x| x.k == K::Word).map(|x| x.text.to_ascii_lowercase()));
            } else {
                t.fixes_all = true;
            }
        }
    }
    Ok(t)
}

/// The facts of every durable table.
pub fn read(conn: &Connection) -> Result<Dictionary, String> {
    let names = table_names(conn)?;
    let have_t = exists(conn, TABLES)?;
    let have_c = exists(conn, COLUMNS)?;
    let mut home_only: Vec<String> = Vec::new();
    if have_t {
        let mut st = conn.prepare(&format!("SELECT table_name FROM {TABLES} WHERE until IS NULL AND residency = 'home_only'")).map_err(e)?;
        home_only = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    }
    let mut tables = Vec::new();
    let mut labels = Vec::new();
    for t in &names {
        let (mut described, mut residency, mut erasure) = (0u64, 0u8, 0u8);
        if have_t {
            let mut st = conn.prepare(&format!("SELECT residency, erasure FROM {TABLES} WHERE table_name = ?1 AND until IS NULL")).map_err(e)?;
            let rows: Vec<(String, String)> = st.query_map([t], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
            described = rows.len() as u64;
            if let Some((r, x)) = rows.first() {
                match (code(r, RESIDENCIES), code(x, ERASURES)) {
                    (Some(a), Some(b)) => (residency, erasure) = (a, b),
                    _ => described = 0,
                }
            }
        }
        let trig = triggers(conn, t)?;
        let mut fk = conn.prepare("SELECT \"table\", \"from\" FROM pragma_foreign_key_list(?1)").map_err(e)?;
        let fks: Vec<(String, String)> = fk.query_map([t], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let home_link = fks.iter().any(|(p, _)| p == "identity_actor" || home_only.contains(p));
        let mut ci = conn.prepare("SELECT name, \"notnull\", pk FROM pragma_table_info(?1) ORDER BY cid").map_err(e)?;
        let cols: Vec<(String, i64, i64)> = ci.query_map([t], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let mut out = Vec::new();
        for (c, notnull, pk) in &cols {
            let mut col = Col {
                described: 0,
                cat: CAT_NONE,
                subj: SUBJ_NONE,
                nullable: *notnull == 0 && *pk == 0,
                fixed: trig.fixes_all || trig.fixed.contains(&c.to_ascii_lowercase()),
                release: trig.names.contains(&format!("{t}_{c}_release")),
                actor_fk: fks.iter().any(|(p, f)| p == "identity_actor" && f == c),
                published: false,
                public_class: false,
                role: ROLE_NONE,
                part_of_ok: false,
            };
            if have_c {
                let mut st = conn
                    .prepare(&format!(
                        "SELECT category, subject, legal_class, is_published, coalesce(actor_role, '') FROM {COLUMNS} WHERE table_name = ?1 AND column_name = ?2 AND until IS NULL"
                    ))
                    .map_err(e)?;
                let rows: Vec<(String, String, String, i64, String)> = st
                    .query_map([t, c], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                    .map_err(e)?
                    .collect::<Result<_, _>>()
                    .map_err(e)?;
                col.described = rows.len() as u64;
                if let Some((cat, subj, class, published, role)) = rows.first() {
                    match (code(cat, CATS), code(subj, SUBJS), code(role, ROLES)) {
                        (Some(a), Some(b), Some(r)) => {
                            col.cat = a;
                            col.subj = b;
                            col.role = r;
                        }
                        _ => col.described = 0,
                    }
                    if col.role == ROLE_PART_OF {
                        // the parent of the foreign key has an owner or a part_of column
                        if let Some((parent, _)) = fks.iter().find(|(_, f)| f == c) {
                            let n: i64 = conn
                                .query_row(
                                    &format!("SELECT count(*) FROM {COLUMNS} WHERE table_name = ?1 AND until IS NULL AND actor_role IN ('owner', 'part_of')"),
                                    [parent],
                                    |r| r.get(0),
                                )
                                .map_err(e)?;
                            col.part_of_ok = n > 0;
                        }
                    }
                    col.published = *published == 1;
                    col.public_class = class == "public";
                }
            }
            out.push(col);
        }
        tables.push(Tab {
            described,
            residency,
            erasure,
            permanent: trig.refuses_delete,
            home_trigger: trig.names.contains(&format!("{t}_home")),
            home_link,
            cols: out,
        });
        labels.push((t.clone(), cols.into_iter().map(|c| c.0).collect()));
    }
    let mut orphans = 0u64;
    if have_c {
        let mut st = conn
            .prepare(&format!(
                "SELECT count(*) FROM {COLUMNS} AS d WHERE d.until IS NULL AND NOT EXISTS \
                 (SELECT 1 FROM sqlite_schema AS s, pragma_table_info(s.name) AS c WHERE s.type = 'table' AND s.name = d.table_name AND c.name = d.column_name)"
            ))
            .map_err(e)?;
        orphans += st.query_row([], |r| r.get::<_, i64>(0)).map_err(e)? as u64;
    }
    if have_t {
        let mut st = conn
            .prepare(&format!("SELECT count(*) FROM {TABLES} AS d WHERE d.until IS NULL AND NOT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = d.table_name)"))
            .map_err(e)?;
        orphans += st.query_row([], |r| r.get::<_, i64>(0)).map_err(e)? as u64;
    }
    Ok(Dictionary { tables, orphans, names: labels })
}

/// Copies the current dictionary rows from `base` to a scratch copy of its schema.
pub fn copy_rows(base: &Connection, scratch: &Connection) -> Result<(), String> {
    for table in [TABLES, COLUMNS] {
        if !exists(base, table)? {
            continue;
        }
        let mut st = base.prepare(&format!("SELECT * FROM {table}")).map_err(e)?;
        let n = st.column_count();
        let marks: Vec<String> = (1..=n).map(|i| format!("?{i}")).collect();
        let insert = format!("INSERT INTO {table} VALUES ({})", marks.join(", "));
        let mut rows = st.query([]).map_err(e)?;
        while let Some(r) = rows.next().map_err(e)? {
            let vals: Vec<rusqlite::types::Value> = (0..n).map(|i| r.get(i)).collect::<Result<_, _>>().map_err(e)?;
            scratch.execute(&insert, rusqlite::params_from_iter(vals)).map_err(e)?;
        }
    }
    Ok(())
}
