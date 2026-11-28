// SPDX-License-Identifier: AGPL-3.0-only
//! Runs every decision of the schema against the engine and asks the verified judge.
//!
//! For each test row the engine is asked three separate things:
//!   1. the value of each condition, from the condition's own SQL text;
//!   2. the value of the whole expression, from the text stored in `sqlite_schema`;
//!   3. what it really does with the row: a real INSERT for a CHECK, the real index contents
//!      for a partial index, a real INSERT or UPDATE for a trigger.
//! The run fails unless 2 equals the parsed structure applied to 1, and 3 equals what 2 implies.
use crate::fixtures::{self, Spec};
use crate::walk::{insert_row, Fail};
use masjiduna_sqlite::sqltext::{self, DKind, Parsed, RawDecision, K};
use masjiduna_core::coupling::{push_between_rules, push_in_rules, push_never_null_rule};
use masjiduna_core::coverage::{
    consistent_exec, judge, outcome_seen_exec, value_seen_exec, Forbid, Obs, PairKind, Verdict,
};
use masjiduna_core::tri::{eval_exec, tri_eq, well_formed_exec, Kind, Tri};
use rusqlite::Connection;

#[derive(Clone, Debug)]
pub struct ColInfo {
    pub name: String,
    pub ty: String,
    pub not_null: bool,
    pub pk: bool,
}

pub fn table_columns(conn: &Connection, table: &str) -> Result<Vec<ColInfo>, String> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_xinfo({table})")).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ColInfo {
                name: r.get::<_, String>(1)?,
                ty: r.get::<_, String>(2)?,
                not_null: r.get::<_, i64>(3)? != 0,
                pk: r.get::<_, i64>(5)? != 0,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn tri_char(t: Tri) -> char {
    match t {
        Tri::True => 'T',
        Tri::False => 'F',
        Tri::Null => 'N',
    }
}

fn to_tri(v: Option<i64>, what: &str) -> Result<Tri, String> {
    match v {
        None => Ok(Tri::Null),
        Some(0) => Ok(Tri::False),
        Some(1) => Ok(Tri::True),
        Some(other) => Err(format!("{what} gave {other}, which is not a boolean")),
    }
}

pub struct CondReport {
    pub text: String,
    pub seen_true: bool,
    pub seen_false: bool,
    pub seen_null: bool,
    pub affect: Verdict,
    pub keep0: Verdict,
    pub keep1: Verdict,
}

pub struct DecisionReport {
    pub table: String,
    pub name: String,
    pub kind: DKind,
    pub rows: usize,
    pub conds: Vec<CondReport>,
    pub coupling_rules: usize,
    pub failures: Vec<String>,
}

type Row = Vec<(String, String)>;

fn set(row: &mut Row, col: &str, val: &str) {
    match row.iter_mut().find(|(c, _)| c == col) {
        Some(entry) => entry.1 = val.to_string(),
        None => row.push((col.to_string(), val.to_string())),
    }
}

fn get<'a>(row: &'a Row, col: &str) -> Option<&'a str> {
    row.iter().find(|(c, _)| c == col).map(|(_, v)| v.as_str())
}

/// Values derived from the shape of a decision with one plain rule.
fn derive(parsed: &Parsed, expr: &str, cols: &[ColInfo], referenced: &[String]) -> Result<Option<Vec<(String, Vec<String>)>>, String> {
    let ty = |c: &str| cols.iter().find(|x| x.name == c).map(|x| x.ty.to_uppercase()).unwrap_or_default();
    let int = |s: &str| s.replace(' ', "").parse::<i64>().ok();
    let strings = |lens: &[i64]| lens.iter().filter(|n| **n >= 0).map(|n| format!("'{}'", "a".repeat(*n as usize))).collect::<Vec<_>>();
    // Which column, and whether the rule is about its length.
    let operand = |text: &str| -> Option<(String, bool)> {
        let t = text.trim();
        if referenced.iter().any(|c| c == t) {
            return Some((t.to_string(), false));
        }
        let inner = t.strip_prefix("length(")?.strip_suffix(')')?;
        referenced.iter().any(|c| c == inner.trim()).then(|| (inner.trim().to_string(), true))
    };
    if parsed.betweens.len() == 1 && parsed.leaves.len() == 2 {
        let g = &parsed.betweens[0];
        if let (Some((col, by_len)), Some(lo), Some(hi)) = (operand(&g.operand), int(&g.lo), int(&g.hi)) {
            let points = [lo - 1, lo, hi, hi + 1];
            let vals = if by_len { strings(&points) } else { points.iter().map(|n| n.to_string()).collect() };
            return Ok(Some(vec![(col, vals)]));
        }
    }
    if parsed.ins.len() == 1 && parsed.leaves.len() == parsed.ins[0].members.len() {
        let g = &parsed.ins[0];
        if let Some((col, false)) = operand(&g.operand) {
            let mut vals: Vec<String> = g.members.iter().map(|(_, m)| m.trim().to_string()).collect();
            vals.push(if ty(&col) == "INTEGER" { "99".to_string() } else { "'zz_none'".to_string() });
            return Ok(Some(vec![(col, vals)]));
        }
    }
    if parsed.leaves.len() != 1 || !parsed.betweens.is_empty() || !parsed.ins.is_empty() {
        return Ok(None);
    }
    let toks = sqltext::lex(expr)?;
    let t: Vec<&str> = toks.iter().map(|x| x.text.as_str()).collect();
    let is_cmp = |s: &str| matches!(s, ">" | ">=" | "<" | "<=" | "=");
    let is_col = |s: &str| referenced.iter().any(|c| c == s);
    match t.as_slice() {
        [c, op, n] if is_col(c) && is_cmp(op) && toks[2].k == K::Num => {
            let n = int(n).ok_or("bad number")?;
            Ok(Some(vec![(c.to_string(), vec![(n - 1).to_string(), n.to_string(), (n + 1).to_string()])]))
        }
        ["length", "(", c, ")", op, n] if is_col(c) && is_cmp(op) && toks[5].k == K::Num => {
            let n = int(n).ok_or("bad number")?;
            Ok(Some(vec![(c.to_string(), strings(&[n - 1, n, n + 1]))]))
        }
        ["length", "(", "trim", "(", c, ")", ")", ">", "0"] if is_col(c) => {
            Ok(Some(vec![(c.to_string(), vec!["'x'".to_string(), "'   '".to_string()])]))
        }
        ["json_valid", "(", c, ")"] if is_col(c) => {
            Ok(Some(vec![(c.to_string(), vec!["'{}'".to_string(), "'x'".to_string()])]))
        }
        [a, op, b] if is_col(a) && is_col(b) && is_cmp(op) => {
            if ty(b) == "INTEGER" {
                Ok(Some(vec![
                    (b.to_string(), vec!["1000".to_string()]),
                    (a.to_string(), vec!["999".to_string(), "1000".to_string(), "1001".to_string()]),
                ]))
            } else {
                Ok(Some(vec![
                    (b.to_string(), vec!["'2026-03-10'".to_string()]),
                    (a.to_string(), vec!["'2026-03-09'".to_string(), "'2026-03-10'".to_string(), "'2026-03-11'".to_string()]),
                ]))
            }
        }
        _ => Ok(None),
    }
}

/// The rows to try for one decision, as lists of column overrides.
fn vectors(d: &RawDecision, parsed: &Parsed, cols: &[ColInfo], referenced: &[String]) -> Result<Vec<Row>, String> {
    let spec = fixtures::explicit(&d.name).or_else(|| if d.kind == DKind::Check { fixtures::by_suffix(&d.name) } else { None });
    let product = |lists: Vec<(String, Vec<String>)>| -> Vec<Row> {
        let mut rows: Vec<Row> = vec![Vec::new()];
        for (col, vals) in lists {
            let mut next = Vec::new();
            for row in &rows {
                for v in &vals {
                    let mut r = row.clone();
                    r.push((col.clone(), v.clone()));
                    next.push(r);
                }
            }
            rows = next;
        }
        rows
    };
    let with_nulls = |mut lists: Vec<(String, Vec<String>)>| {
        for (col, vals) in lists.iter_mut() {
            let nullable = cols.iter().any(|c| &c.name == col && !c.not_null && !c.pk);
            if nullable && !vals.iter().any(|v| v == "NULL") {
                vals.push("NULL".to_string());
            }
        }
        lists
    };
    match spec {
        Some(Spec::Rows(s)) => {
            let mut rows = Vec::new();
            for part in fixtures::expand(s).split(";;") {
                rows.push(fixtures::pairs(part, ",")?);
            }
            Ok(rows)
        }
        Some(Spec::Product(s)) => {
            let mut lists = Vec::new();
            for (col, list) in fixtures::pairs(&fixtures::expand(s), ";")? {
                let col = if col == "$" {
                    if referenced.len() != 1 {
                        return Err(format!("'$' used but the decision names {} columns", referenced.len()));
                    }
                    referenced[0].clone()
                } else {
                    col
                };
                let inner = list.strip_prefix('[').and_then(|x| x.strip_suffix(']')).ok_or("fixture list needs [ ]")?;
                lists.push((col, inner.split('|').map(|v| v.trim().to_string()).collect()));
            }
            Ok(product(with_nulls(lists)))
        }
        None => match derive(parsed, &d.expr, cols, referenced)? {
            Some(lists) => Ok(product(with_nulls(lists))),
            None => Err("no test values: add an entry in fixtures.rs".to_string()),
        },
    }
}

fn insert_sql(table: &str, row: &Row) -> String {
    let names: Vec<&str> = row.iter().map(|(c, _)| c.as_str()).collect();
    let vals: Vec<&str> = row.iter().map(|(_, v)| v.as_str()).collect();
    format!("INSERT INTO {table} ({}) VALUES ({})", names.join(", "), vals.join(", "))
}

fn exec(conn: &Connection, sql: &str) -> Result<(), String> {
    conn.execute_batch(sql).map_err(|e| e.to_string())
}

fn one_int(conn: &Connection, sql: &str) -> Result<Option<i64>, String> {
    conn.query_row(sql, [], |r| r.get::<_, Option<i64>>(0)).map_err(|e| format!("{sql}: {e}"))
}

/// What the engine really did with one row.
fn observe(conn: &Connection, d: &RawDecision, row: &Row) -> Result<bool, String> {
    match d.kind {
        DKind::Check => match insert_row(conn, &d.table, row) {
            Ok(()) => Ok(true),
            Err(Fail::Engine(e)) => {
                let msg = e.to_string();
                if msg == format!("CHECK constraint failed: {}", d.name) {
                    Ok(false)
                } else {
                    Err(format!("the row was refused for another reason: {msg}"))
                }
            }
            Err(Fail::Harness(h)) => Err(h),
        },
        DKind::IndexWhere => {
            // The index entries before and after the one insert. A table may hold seed rows.
            let entries = |conn: &Connection| -> Result<i64, String> {
                exec(conn, &format!("ANALYZE {}", d.table))?;
                let stat: Option<String> = conn
                    .query_row("SELECT stat FROM sqlite_stat1 WHERE idx = ?1", [&d.name], |r| r.get(0))
                    .map(Some)
                    .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e.to_string()) })?;
                Ok(stat.and_then(|s| s.split(' ').next().and_then(|n| n.parse::<i64>().ok())).unwrap_or(0))
            };
            let before = entries(conn)?;
            let rows_before = one_int(conn, &format!("SELECT count(*) FROM {}", d.table))?.unwrap_or(0);
            insert_row(conn, &d.table, row).map_err(|e| format!("an index test row must be valid: {}", e.text()))?;
            let after = entries(conn)?;
            // Control: the table itself must report one more row, so "no new entry" is a real reading.
            let rows_after = one_int(conn, &format!("SELECT count(*) FROM {}", d.table))?.unwrap_or(0);
            if rows_after != rows_before + 1 {
                return Err(format!("expected one more row in {}, found {rows_before} then {rows_after}", d.table));
            }
            Ok(after > before)
        }
        DKind::TriggerWhen => {
            let sql: String = conn
                .query_row("SELECT sql FROM sqlite_schema WHERE type = 'trigger' AND name = ?1", [&d.name], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            let toks = sqltext::lex(&sql)?;
            // The message is the string after RAISE(ABORT, ...), not any other string of the trigger.
            let raise = toks.iter().position(|t| sqltext::is_word(t, "RAISE")).ok_or("the trigger has no RAISE")?;
            let message = toks[raise..].iter().find(|t| t.k == K::Str).map(|t| t.text.trim_matches('\'').to_string()).ok_or("the trigger raises no message")?;
            // SQLite runs every BEFORE trigger before it checks a constraint. So a CHECK failure
            // shows that this trigger did not abort the statement.
            let fires = |r: Result<(), rusqlite::Error>| match r {
                Ok(()) => Ok(false),
                Err(e) if e.to_string() == message => Ok(true),
                Err(e) if e.to_string().starts_with("CHECK constraint failed: ") => Ok(false),
                Err(e) => Err(format!("the statement failed for another reason: {e}")),
            };
            let on = toks.iter().position(|t| sqltext::is_word(t, "ON")).ok_or("trigger without ON")?;
            let is_update = toks[..on].iter().any(|t| sqltext::is_word(t, "UPDATE"));
            if d.name == "schedule_slot_revision_belongs" {
                // The slot exists and points to its own revision 1. Then the pointer is changed.
                let mut base = row.clone();
                set(&mut base, "current_revision_id", &fixtures::named("REV1").ok_or("no REV1")?);
                exec(conn, &insert_sql(&d.table, &base))?;
                let target = get(row, "current_revision_id").ok_or("no current_revision_id")?;
                let id = get(row, "id").ok_or("no id")?;
                fires(conn.execute_batch(&format!("UPDATE schedule_slot SET current_revision_id = {target} WHERE id = {id}")))
            } else if !is_update {
                fires(conn.execute_batch(&insert_sql(&d.table, row)))
            } else {
                // Insert the row as it was (x = old_x), then update every x that has an old_x.
                let olds = old_columns(&d.expr)?;
                if olds.is_empty() {
                    // The WHEN reads only NEW. Insert the table's template row, which is valid,
                    // then update the columns of `UPDATE OF` to the test row's values.
                    let of = toks[..on].windows(2).position(|w| sqltext::is_word(&w[0], "UPDATE") && sqltext::is_word(&w[1], "OF"));
                    let Some(of) = of else {
                        return Err("an UPDATE trigger with no OF list and no OLD column in its WHEN has no test procedure".to_string());
                    };
                    let cols: Vec<String> = toks[of + 2..on].iter().filter(|t| t.k != K::Punct).map(|t| t.text.clone()).collect();
                    let template = fixtures::template(&d.table).ok_or_else(|| format!("no template row for table {}", d.table))?;
                    let base: Row = fixtures::pairs(&fixtures::expand(template), ";")?;
                    let mut sets = Vec::new();
                    for c in &cols {
                        let new = get(row, c).ok_or_else(|| format!("no {c} in the test row"))?.to_string();
                        sets.push(format!("{c} = {new}"));
                    }
                    insert_row(conn, &d.table, &base).map_err(|e| format!("the row before the UPDATE: {}", e.text()))?;
                    return fires(conn.execute_batch(&format!("UPDATE {} SET {} WHERE rowid = last_insert_rowid()", d.table, sets.join(", "))));
                }
                let mut base: Row = row.iter().filter(|(c, _)| !c.starts_with("old_")).cloned().collect();
                let mut sets = Vec::new();
                for c in &olds {
                    let old = get(row, &format!("old_{c}")).ok_or_else(|| format!("no old_{c} in the test row"))?.to_string();
                    let new = get(row, c).ok_or_else(|| format!("no {c} in the test row"))?.to_string();
                    set(&mut base, c, &old);
                    sets.push(format!("{c} = {new}"));
                }
                insert_row(conn, &d.table, &base).map_err(|e| format!("the row before the UPDATE: {}", e.text()))?;
                fires(conn.execute_batch(&format!("UPDATE {} SET {} WHERE rowid = last_insert_rowid()", d.table, sets.join(", "))))
            }
        }
    }
}

/// The columns that an expression names as OLD.x.
fn old_columns(expr: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for t in sqltext::lex(expr)? {
        if let Some(c) = t.text.strip_prefix("OLD.") {
            if !out.iter().any(|x| x == c) {
                out.push(c.to_string());
            }
        }
    }
    Ok(out)
}

pub fn run_decision(conn: &Connection, d: &RawDecision) -> DecisionReport {
    let mut report = DecisionReport {
        table: d.table.clone(),
        name: d.name.clone(),
        kind: d.kind.clone(),
        rows: 0,
        conds: Vec::new(),
        coupling_rules: 0,
        failures: Vec::new(),
    };
    if let Err(e) = run_inner(conn, d, &mut report) {
        report.failures.push(e);
    }
    report
}

fn run_inner(conn: &Connection, d: &RawDecision, report: &mut DecisionReport) -> Result<(), String> {
    let parsed = sqltext::parse(&d.expr)?;
    let n = parsed.leaves.len();
    if !well_formed_exec(&parsed.tree, n) {
        return Err("the parsed structure names a condition that does not exist".to_string());
    }
    let kind = if d.kind == DKind::Check { Kind::Check } else { Kind::Filter };
    let cols = table_columns(conn, &d.table)?;
    let mut col_names: Vec<String> = cols.iter().map(|c| c.name.clone()).collect();
    // A trigger WHEN can name OLD.x. The harness gives it a pseudo column old_x: the value the
    // row holds before the UPDATE. observe() inserts the row with x = old_x, then updates x.
    let olds = old_columns(&d.expr)?;
    for c in &olds {
        col_names.push(format!("old_{c}"));
    }
    let referenced = sqltext::referenced_columns(&d.expr.replace("OLD.", "old_"), &col_names)?;
    if referenced.is_empty() {
        return Err("the decision names no column".to_string());
    }

    // Coupling rules. Each is used only after the engine confirms its premise.
    let mut forb: Vec<Forbid> = Vec::new();
    for g in &parsed.betweens {
        if one_int(conn, &format!("SELECT ({}) <= ({})", g.lo, g.hi))? != Some(1) {
            return Err(format!("BETWEEN bounds are not ordered: {} and {}", g.lo, g.hi));
        }
        push_between_rules(&mut forb, g.lo_cond, g.hi_cond);
    }
    for g in &parsed.ins {
        for (x, (ci, mi)) in g.members.iter().enumerate() {
            for (cj, mj) in g.members.iter().skip(x + 1) {
                if one_int(conn, &format!("SELECT ({mi}) = ({mj})"))? != Some(0) {
                    return Err(format!("IN members are not distinct: {mi} and {mj}"));
                }
                push_in_rules(&mut forb, *ci, *cj);
                push_in_rules(&mut forb, *cj, *ci);
            }
        }
    }
    // `x IS y` and `x IS NOT y` are never NULL themselves (x IS NULL is one case). The rule is
    // applied only to a leaf whose one top-level operator is IS; the engine readings of every row
    // are then checked against it by consistent_exec, so a wrong premise fails the run.
    for (i, leaf) in parsed.leaves.iter().enumerate() {
        let toks = sqltext::lex(leaf)?;
        let mut depth = 0i32;
        let mut is_ops = 0usize;
        let mut other_ops = 0usize;
        for t in &toks {
            if sqltext::is_punct(t, "(") {
                depth += 1;
            } else if sqltext::is_punct(t, ")") {
                depth -= 1;
            } else if depth == 0 {
                if sqltext::is_word(t, "IS") {
                    is_ops += 1;
                } else if t.k == K::Punct || sqltext::is_word(t, "AND") || sqltext::is_word(t, "OR") || sqltext::is_word(t, "IN")
                    || sqltext::is_word(t, "LIKE") || sqltext::is_word(t, "GLOB") || sqltext::is_word(t, "BETWEEN")
                {
                    other_ops += 1;
                }
            }
        }
        if is_ops == 1 && other_ops == 0 {
            push_never_null_rule(&mut forb, i);
        }
    }
    report.coupling_rules = forb.len();

    let template = fixtures::template(&d.table).ok_or_else(|| format!("no template row for table {}", d.table))?;
    let base: Row = fixtures::pairs(&fixtures::expand(template), ";")?;
    let tries = vectors(d, &parsed, &cols, &referenced)?;
    let strip_new = |s: &str| s.replace("NEW.", "pr.").replace("OLD.", "pr.old_");
    let probe = if olds.is_empty() { format!("probe_{}", d.table) } else { format!("probe_{}", d.name) };
    let extra: String = olds.iter().map(|c| format!(", NULL AS old_{c}")).collect();
    exec(conn, &format!("CREATE TEMP TABLE IF NOT EXISTS {probe} AS SELECT *{extra} FROM main.{} WHERE 0", d.table))?;

    let mut obs: Vec<Obs> = Vec::new();
    let mut null_seen: Vec<String> = Vec::new();
    for (vi, overrides) in tries.iter().enumerate() {
        let mut row = base.clone();
        for (c, v) in overrides {
            if !col_names.iter().any(|x| x == c) {
                return Err(format!("fixture names unknown column {c}"));
            }
            set(&mut row, c, v);
        }
        for c in &referenced {
            match get(&row, c) {
                None => return Err(format!("column {c} has no value in the test row")),
                Some("NULL") if !null_seen.contains(c) => null_seen.push(c.clone()),
                _ => {}
            }
        }
        exec(conn, "SAVEPOINT rcdc_row")?;
        let result = (|| -> Result<Obs, String> {
            for s in fixtures::setup_for(&d.name, &d.table) {
                let mut sql = fixtures::expand(s);
                for (c, v) in &row {
                    sql = sql.replace(&format!("{{{c}}}"), v);
                }
                exec(conn, &sql)?;
            }
            // 1 and 2: condition values and the value of the whole expression.
            exec(conn, &insert_sql(&format!("temp.{probe}"), &row))?;
            let mut select: Vec<String> = parsed.leaves.iter().map(|l| format!("({})", strip_new(l))).collect();
            select.push(format!("({})", strip_new(&d.expr)));
            let sql = format!("SELECT {} FROM temp.{probe} AS pr", select.join(", "));
            let values: Vec<Option<i64>> = conn
                .query_row(&sql, [], |r| (0..=n).map(|i| r.get::<_, Option<i64>>(i)).collect())
                .map_err(|e| format!("{sql}: {e}"))?;
            let mut conds = Vec::new();
            for (i, v) in values.iter().take(n).enumerate() {
                conds.push(to_tri(*v, &parsed.leaves[i])?);
            }
            let whole = to_tri(values[n], "the whole expression")?;
            if !tri_eq(whole, eval_exec(&parsed.tree, &conds)) {
                return Err("the parsed structure disagrees with the engine on the whole expression".to_string());
            }
            // 3: what the engine really does.
            let outcome = observe(conn, d, &row)?;
            Ok(Obs { conds, outcome })
        })();
        exec(conn, "ROLLBACK TO rcdc_row")?;
        exec(conn, "RELEASE rcdc_row")?;
        let o = result.map_err(|e| format!("row {} ({}): {e}", vi + 1, describe(overrides)))?;
        if !consistent_exec(&o, &parsed.tree, kind, &forb, n) {
            return Err(format!(
                "row {} ({}): the engine's action does not follow from the condition values, or a coupling rule is false",
                vi + 1,
                describe(overrides)
            ));
        }
        obs.push(o);
    }
    report.rows = obs.len();

    if !outcome_seen_exec(&obs, true) {
        report.failures.push("the decision never had the outcome 1".to_string());
    }
    if !outcome_seen_exec(&obs, false) {
        report.failures.push("the decision never had the outcome 0".to_string());
    }
    for c in &referenced {
        let nullable = cols.iter().any(|x| &x.name == c && !x.not_null && !x.pk);
        if nullable && !null_seen.contains(c) {
            report.failures.push(format!("nullable column {c} was never NULL in a test row"));
        }
    }
    for i in 0..n {
        let cr = CondReport {
            text: parsed.leaves[i].clone(),
            seen_true: value_seen_exec(&obs, i, Tri::True),
            seen_false: value_seen_exec(&obs, i, Tri::False),
            seen_null: value_seen_exec(&obs, i, Tri::Null),
            affect: judge(&parsed.tree, kind, &forb, n, &obs, i, PairKind::Affect),
            keep0: judge(&parsed.tree, kind, &forb, n, &obs, i, PairKind::Keep0),
            keep1: judge(&parsed.tree, kind, &forb, n, &obs, i, PairKind::Keep1),
        };
        if !cr.seen_true || !cr.seen_false {
            report.failures.push(format!("condition {} did not take both TRUE and FALSE", i + 1));
        }
        match cr.affect {
            Verdict::Covered(_, _) => {}
            Verdict::Infeasible => report.failures.push(format!("condition {} can never change the outcome: it is dead", i + 1)),
            Verdict::Uncovered => report.failures.push(format!("condition {}: no pair shows that it changes the outcome", i + 1)),
        }
        if matches!(cr.keep0, Verdict::Uncovered) {
            report.failures.push(format!("condition {}: a keep-0 pair is possible and was not tested", i + 1));
        }
        if matches!(cr.keep1, Verdict::Uncovered) {
            report.failures.push(format!("condition {}: a keep-1 pair is possible and was not tested", i + 1));
        }
        report.conds.push(cr);
    }
    Ok(())
}

fn describe(overrides: &Row) -> String {
    overrides
        .iter()
        .map(|(c, v)| {
            let short = if v.len() > 24 { format!("{}...", &v[..21]) } else { v.clone() };
            format!("{c}={short}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}
