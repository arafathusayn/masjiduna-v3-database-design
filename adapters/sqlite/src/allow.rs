// SPDX-License-Identifier: AGPL-3.0-only
//! The allow-list: the first of the two checks on a migration file.
//!
//! This is ordinary Rust. Verus does not check it. It refuses every statement that is not one of
//! the forms below, and it refuses some forms of the allowed statements that could hide a change.
//! The second check, the verified gate, then compares the schema before and after.
use crate::split::Statement;
use crate::sqltext::{is_punct, is_word, Tok, K};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Allowed {
    CreateTable(String),
    CreateIndex { name: String, table: String, unique: bool },
    CreateTrigger { name: String, table: String },
    CreateView(String),
    AddColumn(String),
    AddConstraint(String),
    DropConstraint(String),
    Insert(String),
    /// `UPDATE t SET until = <integer> WHERE c = <literal> AND ... AND until IS NULL`: the
    /// closing of current rows of a table with history. The runner checks that `t` is one.
    CloseHistory(String),
}

/// The ledger table. Only the runner writes it.
pub const LEDGER: &str = "platform_schema_migration";
/// The one row that says which region a database is. Only the runner writes it.
pub const CELL: &str = "platform_cell";

fn word_at(t: &[Tok], i: usize) -> String {
    t.get(i).map(|x| x.text.to_ascii_uppercase()).unwrap_or_default()
}

fn name_at(t: &[Tok], i: usize, what: &str) -> Result<String, String> {
    let tok = t.get(i).ok_or_else(|| format!("{what} has no name"))?;
    if tok.k != K::Word {
        return Err(format!("{what} name `{}` is not a plain identifier", tok.text));
    }
    if tok.text.contains('.') {
        return Err(format!("{what} name `{}` names a schema; only the main schema is allowed", tok.text));
    }
    if tok.text.to_ascii_lowercase().starts_with("sqlite_") {
        return Err(format!("{what} name `{}` starts with sqlite_", tok.text));
    }
    if is_word(tok, "IF") {
        return Err(format!("{what} uses IF NOT EXISTS, which can hide an object that already exists"));
    }
    Ok(tok.text.clone())
}

/// The first word `ON` at parenthesis depth 0 in `t[from..to]`.
fn on_at_depth0(t: &[Tok], from: usize, to: usize) -> Option<usize> {
    let mut depth = 0i32;
    for i in from..to.min(t.len()) {
        if is_punct(&t[i], "(") {
            depth += 1;
        } else if is_punct(&t[i], ")") {
            depth -= 1;
        } else if depth == 0 && is_word(&t[i], "ON") {
            return Some(i);
        }
    }
    None
}

fn check_trigger_body(t: &[Tok], name: &str) -> Result<(), String> {
    let begin = t.iter().position(|x| is_word(x, "BEGIN")).ok_or_else(|| format!("trigger {name} has no BEGIN"))?;
    let end = t.len().checked_sub(1).filter(|&e| e > begin && is_word(&t[e], "END")).ok_or_else(|| format!("trigger {name} does not end with END"))?;
    let body = &t[begin + 1..end];
    for x in body {
        for w in ["INSERT", "UPDATE", "DELETE", "REPLACE", "DROP", "ALTER", "CREATE", "PRAGMA", "ATTACH"] {
            if is_word(x, w) {
                return Err(format!("trigger {name}: its body holds {w}; a trigger body may hold SELECT statements only"));
            }
        }
    }
    let mut start = 0usize;
    let mut depth = 0i32;
    for i in 0..=body.len() {
        let at_end = i == body.len();
        if !at_end && is_punct(&body[i], "(") {
            depth += 1;
        } else if !at_end && is_punct(&body[i], ")") {
            depth -= 1;
        } else if at_end || (depth == 0 && is_punct(&body[i], ";")) {
            if start < i && !is_word(&body[start], "SELECT") {
                return Err(format!("trigger {name}: a body statement starts with `{}`; only SELECT is allowed", body[start].text));
            }
            start = i + 1;
        }
    }
    Ok(())
}

/// Classifies one statement, or refuses it with the reason.
pub fn classify(st: &Statement) -> Result<Allowed, String> {
    let t = &st.toks;
    if t.is_empty() {
        return Err("empty statement".to_string());
    }
    match word_at(t, 0).as_str() {
        "CREATE" => {
            let mut i = 1;
            let unique = word_at(t, 1) == "UNIQUE";
            if unique {
                i = 2;
            }
            match word_at(t, i).as_str() {
                "TABLE" if !unique => {
                    let name = name_at(t, i + 1, "CREATE TABLE")?;
                    if !t.get(i + 2).map(|x| is_punct(x, "(")).unwrap_or(false) {
                        return Err(format!("CREATE TABLE {name} must list its columns; CREATE TABLE ... AS SELECT is not allowed"));
                    }
                    Ok(Allowed::CreateTable(name))
                }
                "INDEX" => {
                    let name = name_at(t, i + 1, "CREATE INDEX")?;
                    let on = on_at_depth0(t, i + 2, t.len()).ok_or_else(|| format!("index {name} has no ON"))?;
                    let table = name_at(t, on + 1, "the table of an index")?;
                    Ok(Allowed::CreateIndex { name, table, unique })
                }
                "TRIGGER" if !unique => {
                    let name = name_at(t, i + 1, "CREATE TRIGGER")?;
                    let begin = t.iter().position(|x| is_word(x, "BEGIN")).ok_or_else(|| format!("trigger {name} has no BEGIN"))?;
                    let on = on_at_depth0(t, i + 2, begin).ok_or_else(|| format!("trigger {name} has no ON"))?;
                    let table = name_at(t, on + 1, "the table of a trigger")?;
                    check_trigger_body(t, &name)?;
                    Ok(Allowed::CreateTrigger { name, table })
                }
                "VIEW" if !unique => Ok(Allowed::CreateView(name_at(t, i + 1, "CREATE VIEW")?)),
                other => Err(format!("CREATE {}{other} is not allowed", if unique { "UNIQUE " } else { "" })),
            }
        }
        "ALTER" => {
            if word_at(t, 1) != "TABLE" {
                return Err(format!("ALTER {} is not allowed", word_at(t, 1)));
            }
            let table = name_at(t, 2, "ALTER TABLE")?;
            match (word_at(t, 3).as_str(), word_at(t, 4).as_str()) {
                ("ADD", "CONSTRAINT") => Ok(Allowed::AddConstraint(table)),
                ("ADD", _) => Ok(Allowed::AddColumn(table)),
                ("DROP", "CONSTRAINT") => Ok(Allowed::DropConstraint(table)),
                (a, b) => Err(format!("ALTER TABLE {table} {a} {b} is not allowed")),
            }
        }
        "INSERT" => {
            if word_at(t, 1) != "INTO" {
                return Err(format!("INSERT {} is not allowed; only a plain INSERT INTO", word_at(t, 1)));
            }
            let table = name_at(t, 2, "INSERT INTO")?;
            if table.eq_ignore_ascii_case(LEDGER) {
                return Err(format!("INSERT INTO {LEDGER} is not allowed; only the runner writes the ledger"));
            }
            if table.eq_ignore_ascii_case(CELL) {
                return Err(format!("INSERT INTO {CELL} is not allowed; only the runner provisions a cell"));
            }
            for w in t.windows(2) {
                if is_word(&w[0], "ON") && is_word(&w[1], "CONFLICT") {
                    return Err(format!("INSERT INTO {table} ... ON CONFLICT is not allowed"));
                }
            }
            Ok(Allowed::Insert(table))
        }
        "UPDATE" => close_history(t),
        other => Err(format!("a statement that starts with {other} is not allowed")),
    }
}

/// The one UPDATE form: `UPDATE t SET until = <integer> WHERE` followed by `c = <literal>`
/// terms and `until IS NULL`, joined by AND. Nothing else: no other column, no expression, no
/// subquery, no OR.
fn close_history(t: &[Tok]) -> Result<Allowed, String> {
    let table = name_at(t, 1, "UPDATE")?;
    let refuse = || Err(format!("UPDATE {table} is not allowed; the only UPDATE is `UPDATE {table} SET until = <integer> WHERE c = <literal> AND ... AND until IS NULL`"));
    let head = word_at(t, 2) == "SET" && word_at(t, 3) == "UNTIL" && t.get(4).map(|x| is_punct(x, "=")).unwrap_or(false);
    let when = t.get(5).map(|x| x.k == K::Num).unwrap_or(false) && word_at(t, 6) == "WHERE";
    if !head || !when {
        return refuse();
    }
    let mut i = 7;
    let mut current = false;
    loop {
        if word_at(t, i) == "UNTIL" && word_at(t, i + 1) == "IS" && word_at(t, i + 2) == "NULL" {
            current = true;
            i += 3;
        } else if t.get(i).map(|x| x.k == K::Word).unwrap_or(false)
            && t.get(i + 1).map(|x| is_punct(x, "=")).unwrap_or(false)
            && t.get(i + 2).map(|x| x.k == K::Str || x.k == K::Num).unwrap_or(false)
        {
            i += 3;
        } else {
            return refuse();
        }
        if i == t.len() {
            break;
        }
        if word_at(t, i) != "AND" {
            return refuse();
        }
        i += 1;
    }
    if !current {
        return Err(format!("UPDATE {table} must close only current rows: its WHERE needs `until IS NULL`"));
    }
    Ok(Allowed::CloseHistory(table))
}

/// Checks every statement of a file. The first refused statement refuses the whole file.
pub fn check_file(stmts: &[Statement]) -> Result<Vec<Allowed>, String> {
    let mut out = Vec::new();
    for (n, st) in stmts.iter().enumerate() {
        let first_line: String = st.text.lines().next().unwrap_or("").chars().take(100).collect();
        out.push(classify(st).map_err(|e| format!("statement {}: {e}: `{first_line}`", n + 1))?);
    }
    Ok(out)
}
