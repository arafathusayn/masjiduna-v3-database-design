// SPDX-License-Identifier: AGPL-3.0-only
//! Compares the verified models with the engine.
//!
//! Each test runs many statements on SQLite. Before each statement it asks a function that
//! Verus verified what the engine should do, and it fails on the first disagreement.
//! Foreign keys are off in these tests, so a row does not need its parent rows. No rule tested
//! here depends on a foreign key.
use crate::fixtures;
use masjiduna_sqlite::sqltext::{self, K};
use masjiduna_sqlite::run::{gate_on_scratch, migrate_files, new_file, MigrationFile, Refusal};
use masjiduna_core::ids::next_auto_exec;
use masjiduna_core::partial_unique::{insert_allowed, update_allowed, Row};
use masjiduna_core::revision::command_exec;
use masjiduna_core::schedule::{belongs_exec, latest_exec, Rev};
use rusqlite::Connection;

pub struct ModelResult {
    pub name: &'static str,
    pub objects: &'static str,
    pub result: Result<usize, String>,
}

/// A small fixed pseudo-random sequence, so every run does the same statements.
struct Rng(u64);

impl Rng {
    fn next(&mut self, bound: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % bound
    }
}

fn err_text(r: Result<(), rusqlite::Error>) -> Result<(), String> {
    r.map_err(|e| e.to_string())
}

/// Row identifiers of the models: kind 0xc for rows, 0xa for actors (1 and 2 live in the test
/// cell, see fixtures::BASE), 0xb for mosques, 0xd for schedule revisions, 0xe for MCP clients.
fn uuid(n: u64) -> String {
    fixtures::uid(0xc, n as u32)
}
fn actor(n: u64) -> String {
    fixtures::uid(0xa, n as u32)
}
fn mosque(n: u64) -> String {
    fixtures::uid(0xb, n as u32)
}
fn client(n: u64) -> String {
    fixtures::uid(0xe, n as u32)
}
/// Revision n of the schedule model. UUIDv7 identifiers of one cell are made in time order, so
/// the byte order of the ids is the order of insertion; the model's positions rely on that.
/// Revision 0 is no revision: it sorts before every real one.
fn rev(n: usize) -> String {
    fixtures::uid(0xd, n as u32)
}
fn rev_number(b: &[u8]) -> Result<usize, String> {
    if b.len() != 16 || b[10..12] != [0, 0xd] {
        return Err(format!("not a revision id of the model: {b:?}"));
    }
    Ok(u32::from_be_bytes([b[12], b[13], b[14], b[15]]) as usize)
}

// ---------------------------------------------------------------------------------------
// Triggers that have no WHEN.
// ---------------------------------------------------------------------------------------
pub fn unconditional_triggers(conn: &Connection, list: &[(String, String, String)]) -> Vec<(String, Result<(), String>)> {
    list.iter().map(|(name, table, sql)| (name.clone(), fire(conn, table, sql))).collect()
}

fn fire(conn: &Connection, table: &str, sql: &str) -> Result<(), String> {
    let toks = sqltext::lex(sql)?;
    let message = toks
        .iter()
        .find(|t| t.k == K::Str)
        .map(|t| t.text.trim_matches('\'').to_string())
        .ok_or("the trigger raises no message")?;
    let is_delete = toks.iter().any(|t| sqltext::is_word(t, "DELETE"));
    let is_update = toks.iter().any(|t| sqltext::is_word(t, "UPDATE"));
    let template = fixtures::template(table).ok_or_else(|| format!("no template row for {table}"))?;
    let row = fixtures::pairs(&fixtures::expand(template), ";")?;
    let names: Vec<&str> = row.iter().map(|(c, _)| c.as_str()).collect();
    let vals: Vec<&str> = row.iter().map(|(_, v)| v.as_str()).collect();
    err_text(conn.execute_batch("SAVEPOINT trig"))?;
    let result = (|| -> Result<(), String> {
        for s in fixtures::setup(table) {
            let mut one = fixtures::expand(s);
            for (c, v) in &row {
                one = one.replace(&format!("{{{c}}}"), v);
            }
            err_text(conn.execute_batch(&one)).map_err(|e| format!("setup: {e}"))?;
        }
        err_text(conn.execute_batch(&format!("INSERT INTO {table} ({}) VALUES ({})", names.join(", "), vals.join(", "))))
            .map_err(|e| format!("could not insert the test row: {e}"))?;
        let stmt = if is_delete {
            format!("DELETE FROM {table}")
        } else if is_update {
            // `BEFORE UPDATE OF a, b` fires only for a listed column, so update the first one.
            let of = toks.windows(2).position(|w| sqltext::is_word(&w[0], "UPDATE") && sqltext::is_word(&w[1], "OF"));
            let col = match of {
                Some(i) => toks.get(i + 2).map(|t| t.text.clone()).ok_or("UPDATE OF lists no column")?,
                None => names[names.len() - 1].to_string(),
            };
            format!("UPDATE {table} SET {col} = {col}")
        } else {
            return Err("the trigger is neither for DELETE nor for UPDATE".to_string());
        };
        match conn.execute_batch(&stmt) {
            Ok(()) => Err(format!("the engine ran `{stmt}`")),
            Err(e) if e.to_string() == message => Ok(()),
            Err(e) => Err(format!("refused with another message: {e}")),
        }
    })();
    err_text(conn.execute_batch("ROLLBACK TO trig; RELEASE trig"))?;
    result
}

// ---------------------------------------------------------------------------------------
// Partial unique indexes.
// ---------------------------------------------------------------------------------------
struct IndexCase {
    name: &'static str,
    objects: &'static str,
    table: &'static str,
    pk: &'static str,
    /// The primary-key literal of row `uid`.
    key: fn(u64) -> String,
    /// `column = value` pairs for a row with this key and membership.
    cols: fn(u64, u64, bool) -> Vec<(&'static str, String)>,
    /// The row as each index of the case sees it.
    project: fn(u64, u64, bool) -> Vec<Row>,
    deletable: bool,
    /// When set, an UPDATE may change only these columns: the row keeps its keys and only its
    /// membership changes. Other columns are fixed by a trigger.
    update_only: Option<&'static [&'static str]>,
    /// A lifecycle governs the membership: a new row starts as a member (the initial state),
    /// and a row that left can never come back (every other state is final).
    starts_member: bool,
}

fn opt<T: ToString>(present: bool, v: T) -> String {
    if present {
        v.to_string()
    } else {
        "NULL".to_string()
    }
}

fn index_cases() -> Vec<IndexCase> {
    let one = |k1, k2, member| vec![Row { k1, k2, member }];
    vec![
        IndexCase {
            name: "one active grant",
            objects: "stewardship_grant_one_active_uq, stewardship_grant_no_delete, stewardship_grant_fixed",
            table: "stewardship_grant",
            pk: "id",
            key: uuid,
            cols: |a, m, active| vec![("actor_id", actor(a)), ("mosque_id", mosque(m)), ("revoked_at", opt(!active, 5))],
            project: one,
            deletable: false,
            update_only: Some(&["revoked_at"]),
            starts_member: false,
        },
        IndexCase {
            name: "one pending request",
            objects: "stewardship_request_one_pending_uq, stewardship_request_status_start, stewardship_request_status_move",
            table: "stewardship_request",
            pk: "id",
            key: uuid,
            cols: |a, m, pending| {
                vec![
                    ("actor_id", actor(a)),
                    ("mosque_id", mosque(m)),
                    ("status", if pending { "'pending'" } else { "'approved'" }.to_string()),
                    ("created_at", "1000".to_string()),
                    ("updated_at", "1000".to_string()),
                ]
            },
            project: one,
            deletable: true,
            update_only: None,
            starts_member: true,
        },
        IndexCase {
            name: "one canonical slug",
            objects: "directory_mosque_slug_one_canonical_uq",
            table: "directory_mosque_slug",
            pk: "slug",
            key: |n| format!("'slug-{n}'"),
            cols: |m, _, canonical| vec![("mosque_id", mosque(m)), ("is_canonical", (canonical as i64).to_string()), ("created_at", "1000".to_string())],
            project: |m, _, canonical| vec![Row { k1: m, k2: 0, member: canonical }],
            deletable: true,
            update_only: None,
            starts_member: false,
        },
        IndexCase {
            name: "one program for each Hijri year",
            objects: "season_program_known_year_uq, season_program_unknown_year_uq",
            table: "season_program",
            pk: "id",
            key: uuid,
            cols: |m, y, known| {
                vec![
                    ("mosque_id", mosque(m)),
                    ("kind", "'ramadan'".to_string()),
                    ("hijri_year", opt(known, 1440 + y)),
                    ("created_at", "1000".to_string()),
                    ("updated_at", "1000".to_string()),
                ]
            },
            project: |m, y, known| vec![Row { k1: m, k2: y, member: known }, Row { k1: m, k2: 0, member: !known }],
            deletable: true,
            update_only: None,
            starts_member: false,
        },
        IndexCase {
            name: "one season for each country",
            objects: "season_season_country_uq, season_season_default_uq",
            table: "season_season",
            pk: "id",
            key: uuid,
            cols: |y, c, has_country| {
                vec![
                    ("kind", "'ramadan'".to_string()),
                    ("hijri_year", (1440 + y).to_string()),
                    ("country_code", opt(has_country, if c == 1 { "'BD'" } else { "'MY'" })),
                    ("created_at", "1000".to_string()),
                    ("updated_at", "1000".to_string()),
                ]
            },
            project: |y, c, has_country| vec![Row { k1: y, k2: c, member: has_country }, Row { k1: y, k2: 0, member: !has_country }],
            deletable: true,
            update_only: None,
            starts_member: false,
        },
        IndexCase {
            name: "one change for each activation key",
            objects: "platform_public_change_activation_key_uq",
            table: "platform_public_change",
            pk: "seq",
            key: |n| n.to_string(),
            cols: |a, b, has_key| {
                vec![
                    ("epoch", "'e1'".to_string()),
                    ("resource_type", "'mosque'".to_string()),
                    ("resource_id", mosque(1)),
                    ("public_revision", "1".to_string()),
                    ("operation", "'upsert'".to_string()),
                    ("activation_key", opt(has_key, format!("'key-{a}-{b}'"))),
                    ("created_at", "1000".to_string()),
                ]
            },
            project: one,
            deletable: true,
            update_only: None,
            starts_member: false,
        },
        IndexCase {
            name: "one active value of a subject attribute",
            objects: "access_subject_attribute_one_active_uq, access_subject_attribute_no_delete, access_subject_attribute_fixed",
            table: "access_subject_attribute",
            pk: "id",
            key: uuid,
            cols: |a, v, active| {
                vec![
                    ("actor_id", actor(a)),
                    ("attribute", "'suspended'".to_string()),
                    ("value", v.to_string()),
                    ("granted_at", "1000".to_string()),
                    ("revoked_at", opt(!active, 2000)),
                    ("revoked_by", opt(!active, actor(9))),
                ]
            },
            project: one,
            deletable: false,
            update_only: Some(&["revoked_at", "revoked_by"]),
            starts_member: false,
        },
        IndexCase {
            name: "one active MCP grant",
            objects: "mcp_grant_one_active_uq, mcp_grant_no_delete, mcp_grant_fixed",
            table: "mcp_grant",
            pk: "id",
            key: uuid,
            cols: |c, a, active| {
                vec![
                    ("client", client(c)),
                    ("actor_id", actor(a)),
                    ("resource", "'https://mcp.example/mcp'".to_string()),
                    ("granted_at", "1000".to_string()),
                    ("revoked_at", opt(!active, 2000)),
                ]
            },
            project: one,
            deletable: false,
            update_only: Some(&["revoked_at"]),
            starts_member: false,
        },
    ]
}

fn run_index_case(schema: &str, case: &IndexCase) -> Result<usize, String> {
    let conn = crate::build(schema, None)?;
    let mut rng = Rng(0x5eed_0001);
    // The live rows: their key, and one model list for each index of the case.
    let mut uids: Vec<u64> = Vec::new();
    let mut keys: Vec<(u64, u64)> = Vec::new();
    let mut members: Vec<bool> = Vec::new();
    let indexes = (case.project)(1, 1, true).len();
    let mut model: Vec<Vec<Row>> = vec![Vec::new(); indexes];
    let mut next_uid = 1u64;
    let mut compared = 0usize;
    let refused = |r: Result<(), rusqlite::Error>| -> Result<bool, String> {
        match r {
            Ok(()) => Ok(false),
            Err(e) if e.to_string().starts_with("UNIQUE constraint failed") => Ok(true),
            Err(e) => Err(format!("unexpected engine error: {e}")),
        }
    };
    for step in 0..600 {
        let (k1, k2, drawn) = (1 + rng.next(2), 1 + rng.next(2), rng.next(2) == 0);
        let choice = rng.next(10);
        let inserting = uids.is_empty() || choice < 5;
        let at_pick = if uids.is_empty() { 0 } else { rng.next(uids.len() as u64) as usize };
        // The lifecycle decides which membership a statement may ask for.
        let member = match (case.starts_member, inserting) {
            (false, _) => drawn,
            (true, true) => true,
            (true, false) => drawn && members[at_pick],
        };
        let rows = (case.project)(k1, k2, member);
        let cols = (case.cols)(k1, k2, member);
        if inserting {
            let predicted = (0..indexes).all(|i| insert_allowed(&model[i], &rows[i]));
            let names: Vec<&str> = cols.iter().map(|(c, _)| *c).collect();
            let vals: Vec<&str> = cols.iter().map(|(_, v)| v.as_str()).collect();
            let sql = format!("INSERT INTO {} ({}, {}) VALUES ({}, {})", case.table, case.pk, names.join(", "), (case.key)(next_uid), vals.join(", "));
            let ok = !refused(conn.execute_batch(&sql))?;
            if ok != predicted {
                return Err(format!("step {step}: model says insert allowed = {predicted}, engine says {ok}: {sql}"));
            }
            if ok {
                uids.push(next_uid);
                keys.push((k1, k2));
                members.push(member);
                for i in 0..indexes {
                    model[i].push(rows[i]);
                }
            }
            next_uid += 1;
        } else if choice < 9 {
            let at = at_pick;
            // With update_only, the row keeps its keys: only the membership changes.
            let (rows, cols) = match case.update_only {
                None => (rows, cols),
                Some(allowed) => {
                    let (o1, o2) = keys[at];
                    let r = (case.project)(o1, o2, member);
                    let c: Vec<(&'static str, String)> = (case.cols)(o1, o2, member).into_iter().filter(|(c, _)| allowed.contains(c)).collect();
                    (r, c)
                }
            };
            let predicted = (0..indexes).all(|i| update_allowed(&model[i], at, &rows[i]));
            let sets: Vec<String> = cols.iter().map(|(c, v)| format!("{c} = {v}")).collect();
            let sql = format!("UPDATE {} SET {} WHERE {} = {}", case.table, sets.join(", "), case.pk, (case.key)(uids[at]));
            let ok = !refused(conn.execute_batch(&sql))?;
            if ok != predicted {
                return Err(format!("step {step}: model says update allowed = {predicted}, engine says {ok}: {sql}"));
            }
            if ok {
                if case.update_only.is_none() {
                    keys[at] = (k1, k2);
                }
                members[at] = member;
                for i in 0..indexes {
                    model[i][at] = rows[i];
                }
            }
        } else {
            let at = at_pick;
            let sql = format!("DELETE FROM {} WHERE {} = {}", case.table, case.pk, (case.key)(uids[at]));
            match (conn.execute_batch(&sql), case.deletable) {
                (Ok(()), true) => {
                    uids.remove(at);
                    keys.remove(at);
                    members.remove(at);
                    for m in model.iter_mut() {
                        m.remove(at);
                    }
                }
                (Err(e), false) if e.to_string().contains("never deleted") => {}
                (r, _) => return Err(format!("step {step}: unexpected result of {sql}: {:?}", r.err().map(|e| e.to_string()))),
            }
        }
        compared += 1;
    }
    let count: i64 = conn.query_row(&format!("SELECT count(*) FROM {}", case.table), [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if count as usize != uids.len() {
        return Err(format!("the engine holds {count} rows and the model {}", uids.len()));
    }
    Ok(compared)
}

// ---------------------------------------------------------------------------------------
// Schedule history.
// ---------------------------------------------------------------------------------------
/// History question 2 asked of the engine: the newest revision of the slot up to revision
/// `upto`, by the byte order of the ids; 0 when there is none.
fn latest_in_engine(conn: &rusqlite::Connection, slot: u64, upto: usize) -> Result<usize, String> {
    let sql = format!("SELECT max(id) FROM schedule_revision WHERE slot_id = {} AND id <= {}", uuid(slot), rev(upto));
    let got: Option<Vec<u8>> = conn.query_row(&sql, [], |r| r.get(0)).map_err(|e| e.to_string())?;
    got.map(|b| rev_number(&b)).unwrap_or(Ok(0))
}

fn run_schedule(schema: &str) -> Result<usize, String> {
    let conn = crate::build(schema, None)?;
    let mut rng = Rng(0x5eed_0002);
    let mut revs: Vec<Rev> = Vec::new();
    let mut present = [false, false, false];
    let mut asked: Vec<(u64, usize, usize)> = Vec::new();
    let mut compared = 0usize;
    let trigger_refused = |r: Result<(), rusqlite::Error>, text: &str| -> Result<bool, String> {
        match r {
            Ok(()) => Ok(false),
            Err(e) if e.to_string().contains(text) => Ok(true),
            Err(e) => Err(format!("unexpected engine error: {e}")),
        }
    };
    let belongs_msg = "current_revision_id must be a revision of this slot";
    for step in 0..800 {
        let slot = 1 + rng.next(3);
        let pick = rng.next(revs.len() as u64 + 3) as usize;
        match rng.next(7) {
            0 | 1 => {
                let t = 1000 + step as u64;
                let id = rev(revs.len() + 1);
                err_text(conn.execute_batch(&format!("INSERT INTO schedule_revision (id, slot_id, recorded_at) VALUES ({id}, {}, {t})", uuid(slot))))?;
                revs.push(Rev { slot, recorded_at: Some(t) });
            }
            2 if !present[slot as usize - 1] => {
                let predicted = belongs_exec(&revs, slot, pick);
                let sql = format!(
                    "INSERT INTO schedule_slot (id, mosque_id, effective_date, current_revision_id, created_at, updated_at) VALUES ({}, {}, '2026-03-10', {}, 1000, 1000)",
                    uuid(slot),
                    mosque(slot),
                    rev(pick)
                );
                let ok = !trigger_refused(conn.execute_batch(&sql), belongs_msg)?;
                if ok != predicted {
                    return Err(format!("step {step}: model says slot insert allowed = {predicted}, engine says {ok}"));
                }
                present[slot as usize - 1] = ok;
            }
            2 | 3 if present[slot as usize - 1] => {
                let predicted = belongs_exec(&revs, slot, pick);
                let sql = format!("UPDATE schedule_slot SET current_revision_id = {} WHERE id = {}", rev(pick), uuid(slot));
                let ok = !trigger_refused(conn.execute_batch(&sql), belongs_msg)?;
                if ok != predicted {
                    return Err(format!("step {step}: model says pointer change allowed = {predicted}, engine says {ok}"));
                }
            }
            4 if !revs.is_empty() => {
                let id = rev(1 + rng.next(revs.len() as u64) as usize);
                if !trigger_refused(conn.execute_batch(&format!("UPDATE schedule_revision SET origin = 'import' WHERE id = {id}")), "permanent")? {
                    return Err(format!("step {step}: the engine edited revision {id}"));
                }
            }
            5 if !revs.is_empty() => {
                let id = rev(1 + rng.next(revs.len() as u64) as usize);
                if !trigger_refused(conn.execute_batch(&format!("DELETE FROM schedule_revision WHERE id = {id}")), "permanent")? {
                    return Err(format!("step {step}: the engine deleted revision {id}"));
                }
            }
            _ => {
                let upto = rng.next(revs.len() as u64 + 1) as usize;
                let predicted = latest_exec(&revs, slot, upto);
                let got = latest_in_engine(&conn, slot, upto)?;
                if got != predicted {
                    return Err(format!("step {step}: history answer {got}, model says {predicted}"));
                }
                asked.push((slot, upto, predicted));
            }
        }
        compared += 1;
    }
    // Every history question asked earlier still has the same answer.
    for (slot, upto, answer) in &asked {
        let got = latest_in_engine(&conn, *slot, *upto)?;
        if got != *answer || latest_exec(&revs, *slot, *upto) != *answer {
            return Err(format!("a history answer changed: slot {slot}, up to {upto}, was {answer}, now {got}"));
        }
        compared += 1;
    }
    // Every slot points to one of its own revisions.
    let bad: i64 = conn
        .query_row(
            "SELECT count(*) FROM schedule_slot s WHERE (SELECT slot_id FROM schedule_revision r WHERE r.id = s.current_revision_id) IS NOT s.id",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if bad != 0 {
        return Err(format!("{bad} slots point to a revision of another slot"));
    }
    Ok(compared)
}

// ---------------------------------------------------------------------------------------
// Identifiers.
// ---------------------------------------------------------------------------------------
fn run_ids(schema: &str) -> Result<usize, String> {
    let conn = crate::build(schema, None)?;
    let mut rng = Rng(0x5eed_0003);
    let mut high: u64 = 0;
    let mut live: Vec<u64> = Vec::new();
    let mut issued: Vec<u64> = Vec::new();
    let mut compared = 0usize;
    let cols = "epoch, resource_type, resource_id, public_revision, operation, created_at";
    let vals = format!("'e1', 'mosque', {}, 1, 'upsert', 1000", mosque(1));
    for step in 0..600 {
        match rng.next(5) {
            0 | 1 | 2 => {
                let predicted = next_auto_exec(high);
                err_text(conn.execute_batch(&format!("INSERT INTO platform_public_change ({cols}) VALUES ({vals})")))?;
                let got = conn.last_insert_rowid() as u64;
                if got != predicted {
                    return Err(format!("step {step}: the engine gave id {got}, the model says {predicted}"));
                }
                if issued.contains(&got) {
                    return Err(format!("step {step}: id {got} was given out twice"));
                }
                high = got;
                live.push(got);
                issued.push(got);
            }
            3 => {
                let id = 1 + rng.next(high + 5);
                if !live.contains(&id) {
                    err_text(conn.execute_batch(&format!("INSERT INTO platform_public_change (seq, {cols}) VALUES ({id}, {vals})")))?;
                    live.push(id);
                    issued.push(id);
                    if id > high {
                        high = id;
                    }
                }
            }
            _ if !live.is_empty() => {
                // Delete the newest row half of the time: that is the case a plain key gets wrong.
                let at = if rng.next(2) == 0 { live.iter().position(|x| *x == *live.iter().max().unwrap_or(&0)).unwrap_or(0) } else { rng.next(live.len() as u64) as usize };
                err_text(conn.execute_batch(&format!("DELETE FROM platform_public_change WHERE seq = {}", live[at])))?;
                live.remove(at);
            }
            _ => {}
        }
        compared += 1;
    }
    // The contrast: a plain INTEGER PRIMARY KEY gives a deleted identifier out again. Such keys
    // are left only on per-cell rows that nothing else names, like the ETL quarantine.
    err_text(conn.execute_batch(
        "INSERT INTO platform_etl_quarantine (id, source_table, reason, payload, created_at) VALUES (1, 's', 'r', '{}', 1000), (2, 's', 'r', '{}', 1000);
         DELETE FROM platform_etl_quarantine WHERE id = 2;
         INSERT INTO platform_etl_quarantine (source_table, reason, payload, created_at) VALUES ('s', 'r', '{}', 1000);",
    ))?;
    if conn.last_insert_rowid() != 2 {
        return Err(format!("expected the plain key to reuse id 2, got {}", conn.last_insert_rowid()));
    }
    Ok(compared + 1)
}

// ---------------------------------------------------------------------------------------
// Aggregate revision.
// ---------------------------------------------------------------------------------------
/// mosque(1) as bytes, for bound parameters.
const MOSQUE1: [u8; 16] = [0, 0, 0, 0, 0, 0, 0x70, 0, 0x80, 0, 0, 0x0b, 0, 0, 0, 1];

fn run_revision(schema: &str) -> Result<usize, String> {
    let conn = crate::build(schema, None)?;
    let mut rng = Rng(0x5eed_0004);
    err_text(conn.execute_batch(&format!(
        "INSERT INTO directory_mosque (id, name, country_code, timezone, content_updated_at, created_at, updated_at) VALUES ({}, 'M', 'BD', 'Asia/Dhaka', 1000, 1000, 1000)", mosque(1)
    )))?;
    let mut stored: u64 = 1;
    for step in 0..500 {
        let expected = stored + rng.next(3) - 1;
        let (next, wins) = command_exec(stored, expected);
        let changed = conn
            .execute("UPDATE directory_mosque SET revision = revision + 1 WHERE id = ?1 AND revision = ?2", rusqlite::params![MOSQUE1, expected as i64])
            .map_err(|e| e.to_string())?;
        let now: i64 = conn.query_row("SELECT revision FROM directory_mosque WHERE id = ?1", [MOSQUE1], |r| r.get(0)).map_err(|e| e.to_string())?;
        if (changed == 1) != wins || now as u64 != next {
            return Err(format!("step {step}: expected revision {expected}: engine changed {changed} row and holds {now}; the model says win = {wins}, revision {next}"));
        }
        stored = next;
    }
    Ok(500)
}

// ---------------------------------------------------------------------------------------
// Migrations, through the migrator.
// ---------------------------------------------------------------------------------------

/// Where a case must land. A case that lands anywhere else fails the run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Expect {
    Accepted,
    AllowList,
    Gate,
    Ledger,
    /// Refused by the verified dictionary check.
    Dictionary,
    /// A refusal that is none of the four: never an expected result.
    Other,
}

fn landed(r: &Result<Vec<u64>, Refusal>) -> Expect {
    match r {
        Ok(_) => Expect::Accepted,
        Err(e) if e.0.contains("refused by the allow-list") => Expect::AllowList,
        Err(e) if e.0.contains("the verified gate refused") => Expect::Gate,
        Err(e) if e.0.contains("the migration files and the ledger disagree") => Expect::Ledger,
        Err(e) if e.0.contains("the dictionary check refused") => Expect::Dictionary,
        Err(_) => Expect::Other,
    }
}

fn base_files(dir: &str) -> Result<Vec<MigrationFile>, String> {
    crate::files(dir, None)
}

/// Runs the migrations of `dir` and then `sql` as the next version, on a fresh database.
fn through_migrator(dir: &str, sql: &str) -> Result<Result<Vec<u64>, Refusal>, String> {
    let mut files = base_files(dir)?;
    files.push(new_file(files.len() as u64 + 1, "case", sql));
    let mut conn = masjiduna_sqlite::connection::open_memory()?;
    Ok(migrate_files(&mut conn, &files))
}

/// A database with the migrations of `dir` applied, and `extra` as one more version if given.
fn migrated(dir: &str, extra: Option<&str>) -> Result<Connection, String> {
    let mut files = base_files(dir)?;
    if let Some(x) = extra {
        files.push(new_file(files.len() as u64 + 1, "setup", x));
    }
    let mut conn = masjiduna_sqlite::connection::open_memory()?;
    migrate_files(&mut conn, &files).map_err(|e| e.0)?;
    Ok(conn)
}

/// The same table with one more NOT NULL column without a default, by a table rebuild.
fn rebuild_with_required_column(conn: &Connection, table: &str) -> Result<String, String> {
    let sql: String = conn
        .query_row("SELECT sql FROM sqlite_schema WHERE type = 'table' AND name = ?1", [table], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    // The new column goes after the last column, before the first table constraint.
    let at = sql.find("CONSTRAINT").ok_or("the table has no named constraint")?;
    let rebuilt = format!("{}required_extra TEXT NOT NULL,\n  {}", &sql[..at], &sql[at..]).replacen(table, &format!("{table}_rebuilt"), 1);
    Ok(format!("{rebuilt}; DROP TABLE {table}; ALTER TABLE {table}_rebuilt RENAME TO {table};"))
}

fn run_migrations(dir: &str, later: &str) -> Result<usize, String> {
    let later_text = std::fs::read_to_string(later).map_err(|e| format!("{later}: {e}"))?;
    let widen = "ALTER TABLE platform_locale DROP CONSTRAINT platform_locale_direction_closed; \
                 ALTER TABLE platform_locale ADD CONSTRAINT platform_locale_direction_closed CHECK (direction IN ('ltr', 'rtl', 'ttb'));";
    let mut compared = 0usize;

    // Through the whole migrator: allow-list, gate on a scratch copy, real run, gate, ledger.
    let cases: Vec<(&str, String, Expect)> = vec![
        ("the example file as the next version", later_text.clone(), Expect::Accepted),
        (
            "a nullable new column with its dictionary row",
            "ALTER TABLE directory_mosque ADD COLUMN accessibility_note TEXT; INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, since) VALUES ('directory_mosque', 'accessibility_note', 'none', 'none', 'public', 2000);".into(),
            Expect::Accepted,
        ),
        ("a new table with its dictionary rows", "CREATE TABLE community_poll (id BLOB PRIMARY KEY NOT NULL, mosque_id BLOB NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT) STRICT; CREATE INDEX community_poll_mosque_ix ON community_poll (mosque_id); INSERT INTO platform_data_table (table_name, residency, erasure, content_owner, since) VALUES ('community_poll', 'local', 'keep', 'mosque', 2000); INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, since) VALUES ('community_poll', 'id', 'none', 'none', 'public', 2000), ('community_poll', 'mosque_id', 'none', 'none', 'public', 2000);".into(), Expect::Accepted),
        // The dictionary check: a column or a table with no row, and rows that break a rule.
        ("a new column with no dictionary row", "ALTER TABLE directory_mosque ADD COLUMN accessibility_note TEXT;".into(), Expect::Dictionary),
        ("a new table with no dictionary rows", "CREATE TABLE community_poll (id BLOB PRIMARY KEY NOT NULL, mosque_id BLOB NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT) STRICT; CREATE INDEX community_poll_mosque_ix ON community_poll (mosque_id); ".into(), Expect::Dictionary),
        (
            "an actor's personal value in a table that no actor owns",
            "ALTER TABLE directory_mosque_staff ADD COLUMN added_by_phone TEXT; INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, since) VALUES ('directory_mosque_staff', 'added_by_phone', 'personal', 'actor', 'confidential', 2000);".into(),
            Expect::Dictionary,
        ),
        (
            "an owner role on a column that holds no actor id",
            "ALTER TABLE directory_mosque_staff ADD COLUMN badge TEXT; INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, actor_role, since) VALUES ('directory_mosque_staff', 'badge', 'none', 'none', 'public', 'owner', 2000);".into(),
            Expect::Dictionary,
        ),
        (
            "a personal column in a permanent table",
            "ALTER TABLE directory_mosque ADD COLUMN founder_name TEXT; INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, since) VALUES ('directory_mosque', 'founder_name', 'personal', 'non_actor', 'confidential', 2000);".into(),
            Expect::Dictionary,
        ),
        (
            "a home-only table without its home-only trigger",
            "CREATE TABLE identity_actor_badge (actor_id BLOB PRIMARY KEY NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT) STRICT; \
             INSERT INTO platform_data_table (table_name, residency, erasure, content_owner, since) VALUES ('identity_actor_badge', 'home_only', 'delete_row', 'person', 2000); INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, since) VALUES ('identity_actor_badge', 'actor_id', 'pseudonym', 'actor', 'confidential', 2000);".into(),
            Expect::Dictionary,
        ),
        (
            "an actor key that is not a pseudonym",
            "ALTER TABLE community_event ADD COLUMN host_actor_id BLOB REFERENCES identity_actor (id) ON DELETE RESTRICT; CREATE INDEX community_event_host_ix ON community_event (host_actor_id); \
             INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, since) VALUES ('community_event', 'host_actor_id', 'none', 'none', 'public', 2000);".into(),
            Expect::Dictionary,
        ),
        ("a new non-unique index", "CREATE INDEX community_event_title_ix ON community_event (title);".into(), Expect::Accepted),
        ("a closed set widened in place", widen.into(), Expect::Accepted),
        ("DROP TABLE", "DROP TABLE platform_schema_deprecation;".into(), Expect::AllowList),
        ("DROP INDEX", "DROP INDEX identity_profile_locale_ix;".into(), Expect::AllowList),
        ("RENAME COLUMN", "ALTER TABLE community_event RENAME COLUMN description TO body;".into(), Expect::AllowList),
        ("DROP COLUMN", "ALTER TABLE community_event DROP COLUMN description;".into(), Expect::AllowList),
        ("RENAME TO", "ALTER TABLE platform_schema_deprecation RENAME TO platform_schema_retired;".into(), Expect::AllowList),
        ("UPDATE", "UPDATE platform_locale SET label = 'x';".into(), Expect::AllowList),
        ("closing a row of a table with no history", "UPDATE platform_locale SET until = 5 WHERE code = 'bn' AND until IS NULL;".into(), Expect::AllowList),
        ("closing a person's residency rows", "UPDATE identity_actor_residency SET until = 1800000000000 WHERE region = 'bd' AND until IS NULL;".into(), Expect::AllowList),
        ("closing rows without until IS NULL", "UPDATE platform_region_country SET until = 1800000000000 WHERE country_code = 'AE';".into(), Expect::AllowList),
        ("closing rows with a second SET", "UPDATE platform_region_country SET until = 1800000000000, region = 'eu' WHERE country_code = 'AE' AND until IS NULL;".into(), Expect::AllowList),
        ("closing rows with OR", "UPDATE platform_region_country SET until = 1800000000000 WHERE country_code = 'AE' OR until IS NULL;".into(), Expect::AllowList),
        ("closing rows with a subquery", "UPDATE platform_region_country SET until = 1800000000000 WHERE country_code = (SELECT 'AE') AND until IS NULL;".into(), Expect::AllowList),
        ("closing rows with an expression for until", "UPDATE platform_region_country SET until = 1 + 1 WHERE country_code = 'AE' AND until IS NULL;".into(), Expect::AllowList),
        ("a retention rule for one law", "UPDATE privacy_retention SET until = 1800000000000 WHERE table_name = 'none' AND until IS NULL; INSERT INTO privacy_retention (table_name, jurisdiction, days, since) VALUES ('identity_profile', 'bd', 30, 1800000000000);".into(), Expect::Accepted),
        ("DELETE", "DELETE FROM platform_schema_deprecation;".into(), Expect::AllowList),
        ("PRAGMA", "PRAGMA foreign_keys = OFF;".into(), Expect::AllowList),
        ("INSERT OR REPLACE", "INSERT OR REPLACE INTO platform_locale (code, label, native_label) VALUES ('zz', 'x', 'x');".into(), Expect::AllowList),
        ("INSERT ... ON CONFLICT DO UPDATE", "INSERT INTO platform_locale (code, label, native_label) VALUES ('zz', 'x', 'x') ON CONFLICT (code) DO UPDATE SET label = 'y';".into(), Expect::AllowList),
        ("an INSERT into the ledger", "INSERT INTO platform_schema_migration (version, name, checksum, applied_at) VALUES (99, 'x', '0000000000000000000000000000000000000000000000000000000000000000', 1);".into(), Expect::AllowList),
        ("a trigger whose body deletes from an old table", "CREATE TABLE community_poll (id INTEGER PRIMARY KEY) STRICT; CREATE TRIGGER community_poll_wipe AFTER INSERT ON community_poll BEGIN DELETE FROM platform_schema_deprecation; END;".into(), Expect::AllowList),
        ("CREATE VIRTUAL TABLE", "CREATE VIRTUAL TABLE search_x USING fts5 (body);".into(), Expect::AllowList),
        ("CREATE TABLE IF NOT EXISTS", "CREATE TABLE IF NOT EXISTS platform_locale (code TEXT PRIMARY KEY) STRICT;".into(), Expect::AllowList),
        ("WITH prefix", "WITH x AS (SELECT 1) INSERT INTO platform_feed_epoch (epoch, started_at, reason) SELECT 'e', 1, 'r' FROM x;".into(), Expect::AllowList),
        ("an object named sqlite_", "CREATE TABLE sqlite_x (a INTEGER) STRICT;".into(), Expect::AllowList),
    ];
    for (name, sql, want) in &cases {
        let got = landed(&through_migrator(dir, sql)?);
        if got != *want {
            return Err(format!("migration case `{name}`: expected {want:?}, landed in {got:?}"));
        }
        compared += 1;
    }

    // The verified gate alone, on a scratch copy, with no allow-list in front of it.
    let not_in_table = "CREATE TABLE community_probe (id INTEGER PRIMARY KEY, kind TEXT NOT NULL, \
                        CONSTRAINT community_probe_kind_banned CHECK (kind NOT IN ('spam', 'scam'))) STRICT; \
                        INSERT INTO platform_data_table (table_name, residency, erasure, content_owner, since) VALUES ('community_probe', 'local', 'keep', 'mosque', 2000); \
                        INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, since) VALUES \
                        ('community_probe', 'id', 'none', 'none', 'public', 2000), ('community_probe', 'kind', 'none', 'none', 'public', 2000);";
    let base = migrated(dir, None)?;
    let with_probe = migrated(dir, Some(not_in_table))?;
    let rebuild = rebuild_with_required_column(&base, "platform_schema_deprecation")?;
    let gate_cases: Vec<(&str, &Connection, String)> = vec![
        ("dropped column", &base, "ALTER TABLE community_event DROP COLUMN description;".into()),
        ("renamed column", &base, "ALTER TABLE community_event RENAME COLUMN description TO body;".into()),
        ("dropped table", &base, "DROP TABLE platform_schema_deprecation;".into()),
        ("renamed table", &base, "ALTER TABLE platform_schema_deprecation RENAME TO platform_schema_retired;".into()),
        ("a new unique index on an existing table", &base, "CREATE UNIQUE INDEX community_event_title_uq ON community_event (title);".into()),
        ("a new trigger on an existing table", &base, "CREATE TRIGGER community_event_probe BEFORE DELETE ON community_event BEGIN SELECT RAISE(ABORT, 'x'); END;".into()),
        ("a new CHECK on an existing table", &base, "ALTER TABLE community_event ADD CONSTRAINT community_event_title_short CHECK (length(title) <= 500);".into()),
        ("a dropped CHECK", &base, "ALTER TABLE platform_locale DROP CONSTRAINT platform_locale_direction_closed;".into()),
        ("a closed set with a member removed", &base, "ALTER TABLE platform_locale DROP CONSTRAINT platform_locale_direction_closed; ALTER TABLE platform_locale ADD CONSTRAINT platform_locale_direction_closed CHECK (direction IN ('ltr'));".into()),
        ("a CHECK replaced by another expression under the same name", &base, "ALTER TABLE platform_locale DROP CONSTRAINT platform_locale_tag_start; ALTER TABLE platform_locale ADD CONSTRAINT platform_locale_tag_start CHECK (code GLOB '[a-z]*');".into()),
        ("a NOT IN list with a member added", &with_probe, "ALTER TABLE community_probe DROP CONSTRAINT community_probe_kind_banned; ALTER TABLE community_probe ADD CONSTRAINT community_probe_kind_banned CHECK (kind NOT IN ('spam', 'scam', 'news'));".into()),
        ("a new NOT NULL column with no default (table rebuild)", &base, rebuild),
        ("a non-STRICT new table", &base, "CREATE TABLE community_loose (id INTEGER PRIMARY KEY, note TEXT);".into()),
    ];
    for (name, conn, sql) in &gate_cases {
        let sql = sql.clone();
        match gate_on_scratch(conn, |c| c.execute_batch(&sql).map_err(|e| e.to_string())) {
            Err(e) if e.0.contains("the verified gate refused") => {}
            Err(e) => return Err(format!("gate case `{name}`: refused for another reason: {e}")),
            Ok(()) => return Err(format!("gate case `{name}`: the verified gate admitted it")),
        }
        compared += 1;
    }
    // The control: the same gate admits the widening and the NOT IN text kept unchanged.
    gate_on_scratch(&base, |c| c.execute_batch(widen).map_err(|e| e.to_string())).map_err(|e| format!("gate control: {e}"))?;
    compared += 1;

    // The remap of the example in a cell that already holds a mosque of the moved country is
    // refused; in a cell with none it is applied.
    for (region, mosque, want) in [("world", true, false), ("world", false, true)] {
        let mut c = masjiduna_sqlite::connection::open_memory()?;
        migrate_files(&mut c, &base_files(dir)?).map_err(|x| x.0)?;
        masjiduna_sqlite::run::provision(&c, region, 1000).map_err(|x| x.0)?;
        if mosque {
            c.execute_batch(&format!(
                "INSERT INTO directory_mosque (id, name, country_code, timezone, content_updated_at, created_at, updated_at) VALUES ({}, 'M', 'AE', 'UTC', 1000, 1000, 1000)",
                fixtures::uid(0xb, 77)
            ))
            .map_err(|x| x.to_string())?;
        }
        let r = migrate_files(&mut c, &crate::files(dir, Some(later))?);
        let held = matches!(&r, Err(x) if x.0.contains("moving them is not built"));
        if r.is_ok() != want || (!want && !held) {
            return Err(format!("the remap in a {region} cell {} a mosque of AE: {r:?}", if mosque { "with" } else { "without" }));
        }
        compared += 1;
    }

    // The ledger, through the verified plan_exec.
    let files = crate::files(dir, Some(later))?;
    let mut conn = masjiduna_sqlite::connection::open_memory()?;
    migrate_files(&mut conn, &files).map_err(|e| format!("ledger setup: {e}"))?;
    match migrate_files(&mut conn, &files) {
        Ok(v) if v.is_empty() => {}
        other => return Err(format!("ledger: a second run applied {other:?}")),
    }
    let mut edited = files.clone();
    let last = edited.len() - 1;
    edited[last] = new_file(edited[last].version.0, &edited[last].name, &format!("{} ", edited[last].text));
    if landed(&migrate_files(&mut conn, &edited)) != Expect::Ledger {
        return Err("ledger: a changed byte in an applied file was not refused".to_string());
    }
    if landed(&migrate_files(&mut conn, &files[..1])) != Expect::Ledger {
        return Err("ledger: a ledger row with no file was not refused".to_string());
    }
    let mut gap = base_files(dir)?;
    let next = gap.len() as u64 + 2;
    gap.push(new_file(next, "skips_a_version", "CREATE INDEX community_event_gap_ix ON community_event (title);"));
    let mut fresh = masjiduna_sqlite::connection::open_memory()?;
    if landed(&migrate_files(&mut fresh, &gap)) != Expect::Ledger {
        return Err("ledger: a missing version was not refused".to_string());
    }
    let applied: i64 = fresh.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if applied != 0 {
        return Err("ledger: a refused run applied something".to_string());
    }
    compared += 4;

    // Every row that was valid before the example migration is still accepted after it.
    let old_conn = crate::build(dir, None)?;
    let new_conn = crate::build(dir, Some(later))?;
    let new_bare = crate::build_unprovisioned(dir, Some(later))?;
    let tables = masjiduna_sqlite::schema::table_names(&old_conn)?;
    for t in &tables {
        let new_conn = if fixtures::UNPROVISIONED.contains(&t.as_str()) { &new_bare } else { &new_conn };
        let template = fixtures::template(t).ok_or_else(|| format!("no template row for {t}"))?;
        let row = fixtures::pairs(&fixtures::expand(template), ";")?;
        let names: Vec<&str> = row.iter().map(|(c, _)| c.as_str()).collect();
        let vals: Vec<&str> = row.iter().map(|(_, v)| v.as_str()).collect();
        let mut sql = String::from("SAVEPOINT old_row; ");
        for s in fixtures::setup(t) {
            let mut one = fixtures::expand(s);
            for (c, v) in &row {
                one = one.replace(&format!("{{{c}}}"), v);
            }
            sql.push_str(&one);
            sql.push_str("; ");
        }
        sql.push_str(&format!("INSERT INTO {t} ({}) VALUES ({}); ROLLBACK TO old_row; RELEASE old_row;", names.join(", "), vals.join(", ")));
        err_text(new_conn.execute_batch(&sql)).map_err(|e| format!("an old INSERT into {t} fails after the migration: {e}"))?;
        compared += 1;
    }
    Ok(compared)
}

pub fn run_all(schema: &str, later: &str) -> Result<Vec<ModelResult>, String> {
    let mut out = Vec::new();
    for case in index_cases() {
        out.push(ModelResult { name: case.name, objects: case.objects, result: run_index_case(schema, &case) });
    }
    out.push(ModelResult {
        name: "schedule history",
        objects: "schedule_revision, its no_update and no_delete triggers, schedule_slot_revision_belongs(_insert)",
        result: run_schedule(schema),
    });
    out.push(ModelResult {
        name: "identifiers are never reused",
        objects: "AUTOINCREMENT on platform_public_change; plain key on platform_etl_quarantine as the contrast",
        result: run_ids(schema),
    });
    out.push(ModelResult { name: "aggregate revision check", objects: "directory_mosque.revision", result: run_revision(schema) });
    out.push(ModelResult {
        name: "access decisions",
        objects: "the access tables, the launch policies of 0002, the policy loader and abac::decide_exec",
        result: crate::build(schema, None).and_then(|c| crate::scenarios::run_access(&c)),
    });
    out.push(ModelResult {
        name: "mosque residency",
        objects: "directory_mosque_region_insert, directory_mosque_region_country, platform_region_country, platform_cell, region::resolve_exec, every row of platform_region",
        result: crate::cells::run_mosque_residency(schema),
    });
    out.push(ModelResult {
        name: "map changes keep held mosques",
        objects: "platform_region_country_keeps_held_insert, platform_region_country_keeps_held_until, region::held_of_country_exec",
        result: crate::cells::run_map_changes(schema),
    });
    out.push(ModelResult {
        name: "copy of a filled cell",
        objects: "every table: its rows copied through the engine's checks into a fresh cell of the same region, compared row for row",
        result: crate::cells::run_copy(schema),
    });
    out.push(ModelResult {
        name: "home-only tables",
        objects: "every _home trigger: a home actor, a stub, no residency, no cell row",
        result: crate::cells::run_home_only(schema),
    });
    out.push(ModelResult {
        name: "erasure, backup, restore and replay",
        objects: "the dictionary's erasure plan (adapter erasure.rs), the _release triggers, privacy_erasure_ledger, identity_actor_erased_once",
        result: crate::cells::run_erasure(schema),
    });
    out.push(ModelResult {
        name: "bystanders of an erasure",
        objects: "the erasure plan: rows owned by another actor, with the subject in every agent and reference column, and the children of a mosque the subject submitted, decided and edited",
        result: crate::cells::run_bystander(schema),
    });
    out.push(ModelResult {
        name: "two cells",
        objects: "fleet_check_exec, identity_actor_presence, its consent trigger, stubs, the home-only triggers, the presence walk, the wrong order",
        result: crate::cells::run_two_cells(schema),
    });
    out.push(ModelResult {
        name: "migrations through the migrator",
        objects: "allow-list, verified gate (admitted_exec), verified ledger (plan_exec), examples/later_features.sql",
        result: run_migrations(schema, later),
    });
    Ok(out)
}
