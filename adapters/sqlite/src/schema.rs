// SPDX-License-Identifier: AGPL-3.0-only
//! Reads the durable schema from the engine into the structs of the verified gate.
//!
//! This is ordinary Rust. Verus does not check it. It decides nothing: it reports what the
//! engine says, and the verified `admitted_exec` decides.
use crate::sqltext::{checks_of_table, is_word, lex, parse};
use masjiduna_core::additive::{Column, Rule, Table};
use masjiduna_core::tri::Expr;
use rusqlite::Connection;
use std::collections::HashMap;

/// Gives each distinct string one number, so equal text gives equal numbers.
#[derive(Default)]
pub struct Interner {
    map: HashMap<String, u64>,
}

impl Interner {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn intern(&mut self, s: &str) -> u64 {
        let next = self.map.len() as u64 + 1;
        *self.map.entry(s.to_string()).or_insert(next)
    }
}

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

/// The durable tables: type `table` in the main schema, not `sqlite_%`. Virtual and shadow
/// tables are not part of the durable schema. Returns (name, strict).
pub fn durable_tables(conn: &Connection) -> Result<Vec<(String, bool)>, String> {
    let mut stmt = conn
        .prepare("SELECT name, strict FROM pragma_table_list WHERE schema = 'main' AND type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name")
        .map_err(err)?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0))).map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}

/// Names of tables that are virtual or shadow tables.
pub fn non_durable_tables(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare("SELECT name FROM pragma_table_list WHERE schema = 'main' AND type IN ('virtual', 'shadow')")
        .map_err(err)?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}

fn or_chain(e: &Expr, out: &mut Vec<usize>) -> bool {
    match e {
        Expr::Cond(i) => {
            out.push(*i);
            true
        }
        Expr::Or(a, b) => or_chain(a, out) && or_chain(b, out),
        _ => false,
    }
}

/// A CHECK is a closed set only when it is exactly `x IN (a, b, ...)`: one IN group, no
/// BETWEEN, no NOT anywhere, no other condition. Returns the operand and the members.
pub fn closed_set(expr: &str) -> Result<Option<(String, Vec<String>)>, String> {
    let toks = lex(expr)?;
    if toks.iter().any(|t| is_word(t, "NOT")) {
        return Ok(None);
    }
    // A CHECK the parser cannot read is a text rule. A text rule must stay exactly the same,
    // which is the strictest reading, so this cannot let a change through.
    let Ok(p) = parse(expr) else {
        return Ok(None);
    };
    if p.ins.len() != 1 || !p.betweens.is_empty() || p.leaves.len() != p.ins[0].members.len() {
        return Ok(None);
    }
    let mut seen = Vec::new();
    if !or_chain(&p.tree, &mut seen) {
        return Ok(None);
    }
    let want: Vec<usize> = p.ins[0].members.iter().map(|(c, _)| *c).collect();
    if seen != want {
        return Ok(None);
    }
    Ok(Some((p.ins[0].operand.trim().to_string(), p.ins[0].members.iter().map(|(_, m)| m.trim().to_string()).collect())))
}

/// Token texts joined by one space: the text form of a rule.
pub fn normal_text(sql: &str) -> Result<String, String> {
    Ok(lex(sql)?.iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join(" "))
}

fn table_sql(conn: &Connection, table: &str) -> Result<String, String> {
    conn.query_row("SELECT sql FROM sqlite_schema WHERE type = 'table' AND name = ?1", [table], |r| r.get(0)).map_err(err)
}

/// One string rule before interning: name, def, members.
struct RawRule {
    name: String,
    def: String,
    members: Vec<String>,
}

fn rules_of(conn: &Connection, table: &str) -> Result<Vec<RawRule>, String> {
    let mut out = Vec::new();
    for d in checks_of_table(table, &table_sql(conn, table)?)? {
        match closed_set(&d.expr)? {
            Some((operand, members)) => out.push(RawRule { name: format!("check:{}", d.name), def: format!("in:{operand}"), members }),
            None => out.push(RawRule { name: format!("check:{}", d.name), def: format!("check {}", normal_text(&d.expr)?), members: Vec::new() }),
        }
    }
    let mut stmt = conn
        .prepare("SELECT type, name, sql FROM sqlite_schema WHERE type IN ('index', 'trigger') AND tbl_name = ?1 AND sql IS NOT NULL ORDER BY name")
        .map_err(err)?;
    let rows: Vec<(String, String, String)> = stmt
        .query_map([table], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(err)?
        .collect::<Result<_, _>>()
        .map_err(err)?;
    for (ty, name, sql) in rows {
        let text = normal_text(&sql)?;
        if ty == "trigger" {
            out.push(RawRule { name: format!("trigger:{name}"), def: format!("trigger {text}"), members: Vec::new() });
        } else {
            let toks = lex(&sql)?;
            if toks.len() > 1 && is_word(&toks[1], "UNIQUE") {
                out.push(RawRule { name: format!("index:{name}"), def: format!("index {text}"), members: Vec::new() });
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// The column's identity for the gate: declared type, default, hidden flag and foreign keys.
/// A foreign key is read without its `id`: SQLite renumbers the keys of a table when a column
/// with a new key is added, so the number is not part of an old column.
fn columns_of(conn: &Connection, table: &str, names: &mut Interner) -> Result<Vec<Column>, String> {
    let mut fks: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT \"from\", \"table\", \"to\", on_update, on_delete, \"match\", id, seq FROM pragma_foreign_key_list(?1)")
            .map_err(err)?;
        let rows = stmt
            .query_map([table], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    format!(
                        "{}({:?})|update={}|delete={}|match={}|position={}",
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, i64>(7)?
                    ),
                ))
            })
            .map_err(err)?;
        for row in rows {
            let (from, text) = row.map_err(err)?;
            fks.entry(from).or_default().push(text);
        }
    }
    let mut stmt = conn
        .prepare("SELECT name, type, \"notnull\", dflt_value, pk, hidden FROM pragma_table_xinfo(?1) ORDER BY cid")
        .map_err(err)?;
    let rows: Vec<(String, String, bool, Option<String>, bool, i64)> = stmt
        .query_map([table], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0, r.get(3)?, r.get::<_, i64>(4)? != 0, r.get(5)?)))
        .map_err(err)?
        .collect::<Result<_, _>>()
        .map_err(err)?;
    let mut out = Vec::new();
    for (name, ty, not_null, dflt, pk, hidden) in rows {
        let mut fk = fks.remove(&name).unwrap_or_default();
        fk.sort();
        let ty_text = format!("type={}|default={:?}|hidden={hidden}|fk=[{}]", ty.to_uppercase(), dflt, fk.join(","));
        out.push(Column {
            name: names.intern(&format!("column:{name}")),
            ty: names.intern(&ty_text),
            not_null,
            has_default: dflt.is_some(),
            primary_key: pk,
        });
    }
    Ok(out)
}

/// The schema as the gate sees it, tables in name order.
pub fn read_schema(conn: &Connection, names: &mut Interner) -> Result<Vec<Table>, String> {
    let mut out = Vec::new();
    for (t, strict) in durable_tables(conn)? {
        let cols = columns_of(conn, &t, names)?;
        let rules = rules_of(conn, &t)?
            .into_iter()
            .map(|r| Rule {
                name: names.intern(&r.name),
                def: names.intern(&r.def),
                members: r.members.iter().map(|m| names.intern(&format!("member:{m}"))).collect(),
            })
            .collect();
        out.push(Table { name: names.intern(&format!("table:{t}")), cols, rules, strict });
    }
    Ok(out)
}

/// The names of the durable tables, in the order `read_schema` returns them.
pub fn table_names(conn: &Connection) -> Result<Vec<String>, String> {
    Ok(durable_tables(conn)?.into_iter().map(|(n, _)| n).collect())
}
