//! Regions on the engine: the residency triggers, the erasure plan of the dictionary, a backup
//! restored and the ledger replayed, two cells side by side with the presence protocol, the fleet
//! rule, and the type rules of identifiers and law-owned values.
use crate::fixtures;
use masjiduna_core::ledger::{fleet_check_exec, Entry};
use masjiduna_ports::ids::{ActorId, Uuid};
use masjiduna_sqlite::erasure::{erase_actor, presence_regions, scan};
use rusqlite::Connection;

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

fn lit(name: &str) -> String {
    fixtures::named(name).unwrap_or_default()
}

fn id_of(name: &str) -> Result<ActorId, String> {
    let l = lit(name);
    let hex = l.trim_start_matches("X'").trim_end_matches('\'');
    let bytes: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)).collect::<Result<_, _>>().map_err(|x| x.to_string())?;
    Uuid::from_slice(&bytes).map(ActorId).ok_or_else(|| "bad id".to_string())
}

/// Refused by a trigger whose message contains `text`.
fn refused(r: Result<(), rusqlite::Error>, text: &str) -> Result<bool, String> {
    match r {
        Ok(()) => Ok(false),
        Err(x) if x.to_string().contains(text) => Ok(true),
        Err(x) => Err(format!("refused for another reason: {x}")),
    }
}

// ---------------------------------------------------------------------------------------
// The mosque residency trigger.
// ---------------------------------------------------------------------------------------
pub fn run_mosque_residency(schema: &str) -> Result<usize, String> {
    let conn = crate::build(schema, None)?;
    let bare = crate::build_unprovisioned(schema, None)?;
    let msg = "the country does not belong to this cell";
    // DE is mapped to the other region for this test only; mappings are migration rows.
    conn.execute_batch("INSERT INTO platform_region_country (country_code, region, since) VALUES ('DE', 'eu', 1000)").map_err(e)?;
    let insert = |c: &Connection, country: &str, n: u32| {
        c.execute_batch(&format!(
            "INSERT INTO directory_mosque (id, name, country_code, timezone, content_updated_at, created_at, updated_at) \
             VALUES ({}, 'M', '{country}', 'Asia/Dhaka', 1000, 1000, 1000)",
            fixtures::uid(0xb, n)
        ))
    };
    let cases = [
        ("a country of this cell", &conn, "BD", false),
        ("a country of another cell", &conn, "DE", true),
        ("a country with no current row", &conn, "NP", true),
        ("no cell row", &bare, "BD", true),
    ];
    for (n, (name, c, country, want)) in cases.iter().enumerate() {
        if refused(insert(c, country, 100 + n as u32), msg)? != *want {
            return Err(format!("{name}: expected refused = {want}"));
        }
    }
    // A mosque of this cell cannot move to a country of another cell.
    if !refused(conn.execute_batch(&format!("UPDATE directory_mosque SET country_code = 'DE' WHERE id = {}", fixtures::uid(0xb, 100))), msg)? {
        return Err("an update to a country of another cell was not refused".to_string());
    }
    Ok(cases.len() + 1)
}

// ---------------------------------------------------------------------------------------
// Every home-only table: an actor who lives here, a stub, an erased actor (no residency), and
// no cell row.
// ---------------------------------------------------------------------------------------
pub fn run_home_only(schema: &str) -> Result<usize, String> {
    let conn = crate::build(schema, None)?;
    let bare = crate::build_unprovisioned(schema, None)?;
    let mut st = conn.prepare("SELECT table_name FROM platform_data_table WHERE until IS NULL AND residency = 'home_only' ORDER BY table_name").map_err(e)?;
    let tables: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let msg = "the actor does not live in this cell";
    let mut n = 0;
    for t in &tables {
        let template = fixtures::template(t).ok_or_else(|| format!("no template row for {t}"))?;
        let row = fixtures::pairs(&fixtures::expand(template), ";")?;
        let has_actor = row.iter().any(|(c, _)| c == "actor_id");
        let tries: Vec<(&str, Option<&str>, bool, &Connection)> = if has_actor {
            vec![("home actor", Some("ACTOR"), false, &conn), ("stub", Some("STUB"), true, &conn), ("no residency", Some("GONE"), true, &conn), ("no cell", Some("ACTOR"), true, &bare)]
        } else {
            vec![("home actor's parent", None, false, &conn), ("no cell", None, true, &bare)]
        };
        for (name, actor, want, c) in tries {
            let mut r = row.clone();
            if let Some(a) = actor {
                for (col, v) in r.iter_mut() {
                    if col == "actor_id" {
                        *v = lit(a);
                    }
                }
            }
            let names: Vec<&str> = r.iter().map(|(c, _)| c.as_str()).collect();
            let vals: Vec<&str> = r.iter().map(|(_, v)| v.as_str()).collect();
            let mut sql = String::from("SAVEPOINT home; ");
            for s in fixtures::setup(t) {
                let mut one = fixtures::expand(s);
                for (col, v) in &r {
                    one = one.replace(&format!("{{{col}}}"), v);
                }
                sql.push_str(&one);
                sql.push_str("; ");
            }
            sql.push_str(&format!("INSERT INTO {t} ({}) VALUES ({});", names.join(", "), vals.join(", ")));
            let res = c.execute_batch(&sql);
            c.execute_batch("ROLLBACK TO home; RELEASE home").map_err(e)?;
            let got = refused(res, msg).map_err(|x| format!("{t}, {name}: {x}"))?;
            if got != want {
                return Err(format!("{t}, {name}: expected refused = {want}, got {got}"));
            }
            n += 1;
        }
    }
    Ok(n)
}

// ---------------------------------------------------------------------------------------
// The erasure plan of the dictionary on a cell filled with one actor's rows in every table.
// ---------------------------------------------------------------------------------------

/// Inserts the template row of every table with each actor column, and each identifier that may
/// be an actor's, set to `subject`. Returns the number of tables filled.
fn fill(conn: &Connection, subject: &str) -> Result<usize, String> {
    let old = format!("'{OLD_ID}'");
    fill_with(conn, &|_role, text| Some(if text { old.clone() } else { subject.to_string() }), None, &[subject, &old], &[])
}

/// The fill, with the value of each actor column chosen by its dictionary role (`pick` returns
/// None to keep the template's value), and `swap` replacing one literal in the setup rows.
/// `marks` are the values that make a row one that must land.
fn fill_with(
    conn: &Connection,
    pick: &dyn Fn(Option<&str>, bool) -> Option<String>,
    swap: Option<(&str, &str)>,
    marks: &[&str],
    skip: &[&str],
) -> Result<usize, String> {
    let mut st = conn
        .prepare("SELECT table_name FROM platform_data_table WHERE until IS NULL AND table_name NOT IN ('platform_cell', 'identity_actor', 'identity_actor_residency') ORDER BY table_name")
        .map_err(e)?;
    let tables: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut n = 0;
    for t in tables.iter().filter(|t| !skip.contains(&t.as_str())) {
        let template = fixtures::template(t).ok_or_else(|| format!("no template row for {t}"))?;
        let mut row = fixtures::pairs(&fixtures::expand(template), ";")?;
        let mut c = conn
            .prepare(
                "SELECT column_name, actor_role FROM platform_data_dictionary WHERE until IS NULL AND table_name = ?1 \
                 AND category = 'pseudonym' AND subject IN ('actor', 'any')",
            )
            .map_err(e)?;
        let cols: Vec<(String, Option<String>)> = c.query_map([t], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let text: Vec<String> = {
            let mut q = conn.prepare("SELECT name FROM pragma_table_info(?1) WHERE type = 'TEXT'").map_err(e)?;
            let v: Vec<String> = q.query_map([t], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
            v
        };
        for (col, role) in cols {
            // a revocation is the system's; the rows of the fill are active
            if col == "revoked_by" {
                continue;
            }
            let Some(value) = pick(role.as_deref(), text.contains(&col)) else { continue };
            match row.iter_mut().find(|(x, _)| *x == col) {
                Some(x) => x.1 = value,
                None => row.push((col, value)),
            }
        }
        if t == "mcp_grant" {
            for x in row.iter_mut().filter(|(c, _)| c == "id") {
                x.1 = lit("GRANT");
            }
        }
        let mut sql = String::new();
        for s in fixtures::setup(t) {
            if s.contains("INTO mcp_grant ") {
                continue;
            }
            // the tables share setup rows (a lookup row, a parent row); the first one wins
            let mut one = fixtures::expand(s).replacen("INSERT INTO", "INSERT OR IGNORE INTO", 1);
            if let Some((from, to)) = swap {
                one = one.replace(from, to);
            }
            for (col, v) in &row {
                one = one.replace(&format!("{{{col}}}"), v);
            }
            sql.push_str(&one);
            sql.push_str("; ");
        }
        let names: Vec<&str> = row.iter().map(|(c, _)| c.as_str()).collect();
        let vals: Vec<&str> = row.iter().map(|(_, v)| v.as_str()).collect();
        // a lookup table's own template row may be a setup row of a table filled before it
        sql.push_str(&format!("INSERT OR IGNORE INTO {t} ({}) VALUES ({});", names.join(", "), vals.join(", ")));
        conn.execute_batch(&sql).map_err(|x| format!("fill {t}: {x}"))?;
        // the last statement is the table's own row: it must land when it names the subject
        if conn.changes() == 0 && vals.iter().any(|v| marks.contains(v)) {
            return Err(format!("fill {t}: the row was not inserted"));
        }
        n += 1;
    }
    Ok(n)
}

/// The subject's id in the legacy system, in the fill.
const OLD_ID: &str = "legacy-1";

fn permanent_counts(conn: &Connection) -> Result<Vec<(String, i64)>, String> {
    let mut st = conn
        .prepare("SELECT DISTINCT tbl_name FROM sqlite_schema WHERE type = 'trigger' AND sql LIKE '%BEFORE DELETE%' AND sql LIKE '%RAISE%' ORDER BY tbl_name")
        .map_err(e)?;
    let tables: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    tables.into_iter().map(|t| conn.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0)).map(|n| (t, n)).map_err(e)).collect()
}

pub fn run_erasure(schema: &str) -> Result<usize, String> {
    let conn = crate::build(schema, None)?;
    let s = lit("ACTOR");
    let actor = id_of("ACTOR")?;
    let filled = fill(&conn, &s)?;
    let old = vec![OLD_ID.to_string()];
    // The other test actor's rows must stay; give it a profile.
    conn.execute_batch(&format!("INSERT INTO identity_profile (actor_id, display_name, created_at, updated_at) VALUES ({}, 'Other', 1000, 1000)", lit("ACTOR2")))
        .map_err(e)?;
    if scan(&conn, &actor, &old)?.is_empty() {
        return Err("the fill left no row that names the subject".to_string());
    }
    // A backup taken before the erasure.
    let path = std::env::temp_dir().join(format!("masjiduna-rcdc-backup-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    conn.execute_batch(&format!("VACUUM INTO '{}'", path.display())).map_err(e)?;
    let before = permanent_counts(&conn)?;
    let rows_before = snapshot(&conn)?;
    let first = erase_actor(&conn, &actor, 5000)?;
    let compared = compare_with_model(&conn, &rows_before, &snapshot(&conn)?, &rusqlite::types::Value::Blob(actor.0 .0.to_vec()), &old)?;
    let left = scan(&conn, &actor, &old)?;
    if !left.is_empty() {
        return Err(format!("after erasure these columns still name the subject: {left:?}"));
    }
    if permanent_counts(&conn)? != before {
        return Err("a permanent table lost or gained a row".to_string());
    }
    let other: i64 = conn.query_row(&format!("SELECT count(*) FROM identity_profile WHERE actor_id = {}", lit("ACTOR2")), [], |r| r.get(0)).map_err(e)?;
    if other != 1 {
        return Err("another actor's row was changed".to_string());
    }
    let again = erase_actor(&conn, &actor, 6000)?;
    if again != Default::default() || !first.marked {
        return Err(format!("a second run changed something: {again:?}"));
    }
    // Restore the backup, replay the ledger of the live cell, scan again.
    let ledger: Vec<Vec<u8>> = {
        let mut st = conn.prepare("SELECT actor_id FROM privacy_erasure_ledger WHERE actor_id IS NOT NULL ORDER BY seq").map_err(e)?;
        let v: Vec<Vec<u8>> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        v
    };
    let restored = masjiduna_sqlite::connection::open_file(&path)?;
    if scan(&restored, &actor, &old)?.is_empty() {
        return Err("the backup does not hold the subject's rows".to_string());
    }
    for a in &ledger {
        let who = Uuid::from_slice(a).map(ActorId).ok_or("bad ledger id")?;
        erase_actor(&restored, &who, 7000)?;
    }
    let left = scan(&restored, &actor, &old)?;
    drop(restored);
    let _ = std::fs::remove_file(&path);
    if !left.is_empty() {
        return Err(format!("after restore and replay these columns still name the subject: {left:?}"));
    }
    Ok(filled + compared + 4)
}

// ---------------------------------------------------------------------------------------
// Bystanders: erasing one person must not touch other people's rows.
// ---------------------------------------------------------------------------------------

/// Every row of every table, as (column names, values), sorted, for a before/after comparison.
fn snapshot(conn: &Connection) -> Result<Snap, String> {
    let tables = masjiduna_sqlite::schema::table_names(conn)?;
    let mut out = Vec::new();
    for t in tables {
        let mut st = conn.prepare(&format!("SELECT * FROM {t}")).map_err(e)?;
        let names: Vec<String> = st.column_names().map(|x| x.to_string()).collect();
        let n = names.len();
        let mut rows = st.query([]).map_err(e)?;
        let mut v = Vec::new();
        while let Some(r) = rows.next().map_err(e)? {
            v.push((0..n).map(|i| r.get(i)).collect::<Result<Vec<rusqlite::types::Value>, _>>().map_err(e)?);
        }
        v.sort_by_key(|r| format!("{r:?}"));
        out.push((t, names, v));
    }
    Ok(out)
}

type Snap = Vec<(String, Vec<String>, Vec<Vec<rusqlite::types::Value>>)>;

/// The verified model's decision for every row, compared with what the engine did. For each row
/// before the erasure the runner finds, from the dictionary, whether it is the subject's own (an
/// owner column holds the subject, or a part_of foreign key leads to a row that is); the
/// verified `goes_exec` and `revoked_exec` say whether the row must be gone and whether it must
/// be revoked; the engine's row after the erasure, matched by primary key, must agree.
fn compare_with_model(conn: &Connection, before: &Snap, after: &Snap, subject: &rusqlite::types::Value, old_ids: &[String]) -> Result<usize, String> {
    use masjiduna_core::erasure::{goes_exec, revoked_exec};
    use rusqlite::types::Value;
    let erased = Value::Blob(masjiduna_ports::ids::ERASED_ACTOR.0 .0.to_vec());
    let released = |v: &Value| if v == subject { erased.clone() } else { v.clone() };
    let find = |snap: &Snap, t: &str| snap.iter().find(|(x, _, _)| x == t).map(|(_, n, r)| (n.clone(), r.clone()));
    // the owned rows of each table, by table name and row index, to a fixed point
    let mut owned: std::collections::HashSet<(String, usize)> = std::collections::HashSet::new();
    let mut meta: Vec<(String, bool, Vec<usize>, Vec<(usize, String, String)>)> = Vec::new();
    for (t, names, _) in before {
        let erasure: Option<String> = conn.query_row("SELECT erasure FROM platform_data_table WHERE until IS NULL AND table_name = ?1", [t], |r| r.get(0)).ok();
        let Some(erasure) = erasure else { continue };
        if erasure == "tombstone" || erasure == "ledger" {
            continue;
        }
        let r = roles(conn, t)?;
        let owners: Vec<usize> = names.iter().enumerate().filter(|(_, n)| r.iter().any(|(c, ro)| c == *n && ro == "owner")).map(|(i, _)| i).collect();
        let mut parts = Vec::new();
        let mut f = conn.prepare("SELECT \"from\", \"table\", \"to\" FROM pragma_foreign_key_list(?1)").map_err(e)?;
        let fks: Vec<(String, String, String)> = f.query_map([t], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        for (from, parent, to) in fks {
            if r.iter().any(|(c, ro)| *c == from && ro == "part_of") {
                let i = names.iter().position(|n| *n == from).ok_or("no column")?;
                parts.push((i, parent, to));
            }
        }
        meta.push((t.clone(), erasure == "delete_row", owners, parts));
    }
    loop {
        let mut grew = false;
        for (t, _, owners, parts) in &meta {
            let (_, rows) = find(before, t).ok_or("no table")?;
            for (k, row) in rows.iter().enumerate() {
                if owned.contains(&(t.clone(), k)) {
                    continue;
                }
                let mut own = owners.iter().any(|&i| row[i] == *subject || matches!(&row[i], Value::Text(x) if old_ids.contains(x)));
                for (i, parent, to) in parts {
                    if let Some((pn, prow)) = find(before, parent) {
                        let pi = pn.iter().position(|n| n == to).ok_or("no parent column")?;
                        own |= prow.iter().enumerate().any(|(pk, pr)| pr[pi] == row[*i] && owned.contains(&(parent.clone(), pk)));
                    }
                }
                if own {
                    owned.insert((t.clone(), k));
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    let mut n = 0;
    for (t, deletes, _, _) in &meta {
        let (names, rows) = find(before, t).ok_or("no table")?;
        let (_, now) = find(after, t).ok_or("no table after")?;
        let mut st = conn.prepare("SELECT name FROM pragma_table_info(?1) WHERE pk > 0 ORDER BY pk").map_err(e)?;
        let pk: Vec<String> = st.query_map([t], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let pk: Vec<usize> = pk.iter().filter_map(|c| names.iter().position(|n| n == c)).collect();
        let revoked_at = names.iter().position(|n| n == "revoked_at");
        for (k, row) in rows.iter().enumerate() {
            let own = owned.contains(&(t.clone(), k));
            let key: Vec<Value> = pk.iter().map(|&i| released(&row[i])).collect();
            let later = now.iter().find(|r| pk.iter().map(|&i| r[i].clone()).collect::<Vec<_>>() == key);
            let must_go = goes_exec(*deletes, own);
            if must_go != later.is_none() {
                return Err(format!("{t}, row {k}: the model says {}, the engine {}", if must_go { "gone" } else { "kept" }, if later.is_none() { "deleted it" } else { "kept it" }));
            }
            if let (Some(i), Some(l)) = (revoked_at, later) {
                let active = row[i] == Value::Null;
                let must_revoke = revoked_exec(active, own);
                let was_revoked = active && l[i] != Value::Null;
                if must_revoke != was_revoked {
                    return Err(format!("{t}, row {k}: the model says revoked = {must_revoke}, the engine {was_revoked}"));
                }
            }
            n += 1;
        }
    }
    Ok(n)
}

fn roles(conn: &Connection, table: &str) -> Result<Vec<(String, String)>, String> {
    let mut st = conn
        .prepare("SELECT column_name, actor_role FROM platform_data_dictionary WHERE until IS NULL AND table_name = ?1 AND actor_role IS NOT NULL")
        .map_err(e)?;
    let v = st.query_map([table], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    Ok(v)
}

/// A is erased. B owns a row in every table, and A sits in every agent and reference column of
/// those rows; A also submitted, decided and last edited the mosque that the rows hang from.
/// After the erasure every one of those rows exists, its active flags are unchanged, and it
/// differs only in the agent and reference columns that held A, now the erased actor.
pub fn run_bystander(schema: &str) -> Result<usize, String> {
    let conn = crate::build(schema, None)?;
    let (a, b) = (lit("ACTOR"), lit("ACTOR2"));
    let a_id = id_of("ACTOR")?;
    let old_b = "'legacy-2'".to_string();
    conn.execute_batch(&format!(
        "INSERT INTO directory_mosque (id, name, country_code, timezone, status, submitted_by, content_updated_by, content_updated_at, created_at, updated_at) \
         VALUES ({m}, 'Mosque', 'BD', 'Asia/Dhaka', 'pending', {a}, {a}, 1000, 1000, 1000); \
         UPDATE directory_mosque SET status = 'published', decided_by = {a}, decided_at = 1000 WHERE id = {m};",
        m = lit("MOSQUE")
    ))
    .map_err(|x| format!("the subject's mosque: {x}"))?;
    let pick = |role: Option<&str>, text: bool| match role {
        Some("owner") => Some(if text { old_b.clone() } else { b.clone() }),
        Some("agent") | Some("reference") => Some(a.clone()),
        _ => None,
    };
    let filled = fill_with(&conn, &pick, Some((&a, &b)), &[&a, &b, &old_b], &["directory_mosque"])?;
    let before = snapshot(&conn)?;
    erase_actor(&conn, &a_id, 5000)?;
    let after = snapshot(&conn)?;
    let erased = rusqlite::types::Value::Blob(masjiduna_ports::ids::ERASED_ACTOR.0 .0.to_vec());
    let a_val = rusqlite::types::Value::Blob(a_id.0 .0.to_vec());
    let mut checked = 0;
    let mut wrong: Vec<String> = Vec::new();
    for ((t, names, rows), (_, _, got)) in before.iter().zip(after.iter()) {
        if t == "identity_actor" || t == "privacy_erasure_ledger" {
            continue;
        }
        let moved: Vec<usize> = {
            let r = roles(&conn, t)?;
            names.iter().enumerate().filter(|(_, n)| r.iter().any(|(c, ro)| c == *n && (ro == "agent" || ro == "reference"))).map(|(i, _)| i).collect()
        };
        let owner: Vec<usize> = {
            let r = roles(&conn, t)?;
            names.iter().enumerate().filter(|(_, n)| r.iter().any(|(c, ro)| c == *n && ro == "owner")).map(|(i, _)| i).collect()
        };
        // A's own rows (only A's residency here) go; every other row stays, A released.
        let mut want: Vec<Vec<rusqlite::types::Value>> = rows
            .iter()
            .filter(|r| !owner.iter().any(|&i| r[i] == a_val))
            .map(|r| r.iter().enumerate().map(|(i, v)| if moved.contains(&i) && *v == a_val { erased.clone() } else { v.clone() }).collect())
            .collect();
        want.sort_by_key(|r| format!("{r:?}"));
        if &want != got {
            let lost = want.iter().filter(|r| !got.contains(r)).count();
            let extra = got.iter().filter(|r| !want.contains(r)).count();
            wrong.push(format!("{t} ({lost} kept rows gone or changed, {extra} rows not as release leaves them)"));
        }
        checked += 1;
    }
    if !wrong.is_empty() {
        return Err(format!("after the erasure of A, other people's rows were changed in {} tables: {}", wrong.len(), wrong.join(", ")));
    }
    let stragglers = scan(&conn, &a_id, &[])?;
    if !stragglers.is_empty() {
        return Err(format!("after the erasure these columns still name A: {stragglers:?}"));
    }
    let compared = compare_with_model(&conn, &before, &after, &a_val, &[])?;
    Ok(filled + checked + compared)
}

// ---------------------------------------------------------------------------------------
// Two cells: the fleet rule, a stub, the presence protocol, and the wrong order.
// ---------------------------------------------------------------------------------------
fn cell(schema: &str, region: &str) -> Result<Connection, String> {
    let mut conn = masjiduna_sqlite::connection::open_memory()?;
    masjiduna_sqlite::run::migrate_files(&mut conn, &crate::files(schema, None)?).map_err(|x| x.0)?;
    masjiduna_sqlite::run::provision(&conn, region, 1000).map_err(|x| x.0)?;
    // DE is given to the other region for this test only.
    conn.execute_batch("INSERT INTO platform_region_country (country_code, region, since) VALUES ('DE', 'eu', 1000)").map_err(e)?;
    Ok(conn)
}

fn ledger_entries(conn: &Connection) -> Result<Vec<Entry>, String> {
    let mut st = conn.prepare("SELECT version, checksum FROM platform_schema_migration ORDER BY version").map_err(e)?;
    let rows: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    rows.into_iter()
        .map(|(v, h)| {
            let b: Vec<u8> = (0..32).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16)).collect::<Result<_, _>>().map_err(|x| x.to_string())?;
            let arr: [u8; 32] = b.try_into().map_err(|_| "bad checksum")?;
            Ok(Entry { version: v as u64, sum: masjiduna_ports::migration::words(&arr) })
        })
        .collect()
}

pub fn run_two_cells(schema: &str) -> Result<usize, String> {
    let bd = cell(schema, "bd")?;
    let eu = cell(schema, "eu")?;
    // The fleet rule: both ledgers are prefixes of the same files.
    let files: Vec<Entry> = crate::files(schema, None)?.iter().map(|f| Entry { version: f.version.0, sum: f.checksum() }).collect();
    if !fleet_check_exec(&files, &vec![ledger_entries(&bd)?, ledger_entries(&eu)?]) {
        return Err("the two cells' ledgers are not prefixes of the same files".to_string());
    }
    let (a, a_id) = (lit("ACTOR"), id_of("ACTOR")?);
    let mosque = fixtures::uid(0xb, 7);
    bd.execute_batch(&format!(
        "INSERT INTO identity_actor (id, kind) VALUES ({a}, 'user');
         INSERT INTO identity_actor_residency (actor_id, region, since) VALUES ({a}, 'bd', 1000);
         INSERT INTO identity_profile (actor_id, display_name, created_at, updated_at) VALUES ({a}, 'Name', 1000, 1000);"
    ))
    .map_err(e)?;
    eu.execute_batch(&format!(
        "INSERT INTO directory_mosque (id, name, country_code, timezone, content_updated_at, created_at, updated_at) VALUES ({mosque}, 'M', 'DE', 'Europe/Berlin', 1000, 1000, 1000);"
    ))
    .map_err(e)?;
    // 1. The protocol in order: presence at home, then the stub abroad, then a row abroad.
    bd.execute_batch(&format!("INSERT INTO identity_actor_presence (actor_id, region, first_at, mechanism) VALUES ({a}, 'eu', 2000, 'contract')")).map_err(e)?;
    eu.execute_batch(&format!(
        "INSERT INTO identity_actor (id, kind) VALUES ({a}, 'user');
         INSERT INTO identity_actor_residency (actor_id, region, since) VALUES ({a}, 'bd', 2000);
         INSERT INTO community_follow (id, actor_id, mosque_id, created_at) VALUES ({}, {a}, {mosque}, 2000);",
        fixtures::uid(0xc, 70)
    ))
    .map_err(e)?;
    // The stub's cell refuses the person's own rows.
    let msg = "the actor does not live in this cell";
    for sql in [
        format!("INSERT INTO identity_profile (actor_id, display_name, created_at, updated_at) VALUES ({a}, 'Name', 1000, 1000)"),
        format!("INSERT INTO privacy_consent (id, actor_id, purpose, notice_version, notice_locale, is_explicit, given_at) VALUES ({}, {a}, 'community', 'v1', 'bn', 1, 1000)", fixtures::uid(0xc, 71)),
        format!("INSERT INTO mcp_grant (id, client, actor_id, resource, granted_at) VALUES ({}, {}, {a}, 'https://mcp.example/mcp', 1000)", fixtures::uid(0x10, 9), lit("CLIENT")),
    ] {
        if !refused(eu.execute_batch(&sql), msg)? {
            return Err(format!("the stub's cell accepted a home-only row: {sql}"));
        }
    }
    // A mechanism that needs a consent is refused without one.
    if !refused(bd.execute_batch(&format!("INSERT INTO identity_actor_presence (actor_id, region, first_at, mechanism) VALUES ({a}, 'bd', 2000, 'consent')")), "needs a consent")? {
        return Err("a presence row on consent without a consent was accepted".to_string());
    }
    // 2. Erasure walks the presence rows: home first, then every cell they name.
    let regions = presence_regions(&bd, &a_id)?;
    erase_actor(&bd, &a_id, 3000)?;
    for r in &regions {
        match r.as_str() {
            "eu" => erase_actor(&eu, &a_id, 3000).map(|_| ())?,
            other => return Err(format!("no test cell for region {other}")),
        }
    }
    for (name, c) in [("home", &bd), ("other", &eu)] {
        let left = scan(c, &a_id, &[])?;
        if !left.is_empty() {
            return Err(format!("after the walk the {name} cell still names the person: {left:?}"));
        }
    }
    let stub_erased: Option<i64> = eu.query_row(&format!("SELECT erased_at FROM identity_actor WHERE id = {a}"), [], |r| r.get(0)).map_err(e)?;
    if stub_erased.is_none() {
        return Err("the stub was not marked erased".to_string());
    }
    // 3. The wrong order: a stub with no presence row. The walk misses that cell, and the scan
    //    finds the person there: the test can fail.
    let (b, b_id) = (lit("ACTOR2"), id_of("ACTOR2")?);
    bd.execute_batch(&format!(
        "INSERT INTO identity_actor (id, kind) VALUES ({b}, 'user'); INSERT INTO identity_actor_residency (actor_id, region, since) VALUES ({b}, 'bd', 1000);"
    ))
    .map_err(e)?;
    eu.execute_batch(&format!(
        "INSERT INTO identity_actor (id, kind) VALUES ({b}, 'user');
         INSERT INTO identity_actor_residency (actor_id, region, since) VALUES ({b}, 'bd', 2000);
         INSERT INTO community_follow (id, actor_id, mosque_id, created_at) VALUES ({}, {b}, {mosque}, 2000);",
        fixtures::uid(0xc, 72)
    ))
    .map_err(e)?;
    if !presence_regions(&bd, &b_id)?.is_empty() {
        return Err("the wrong-order case has a presence row".to_string());
    }
    erase_actor(&bd, &b_id, 4000)?;
    if scan(&eu, &b_id, &[])?.is_empty() {
        return Err("the wrong order went unnoticed: the scan of the other cell found nothing".to_string());
    }
    Ok(9)
}

// ---------------------------------------------------------------------------------------
// Type rules of regions: identifiers and law-owned values.
// ---------------------------------------------------------------------------------------

/// The lookups whose values a law owns (or the owner of the platform decides, for regions).
pub const LAW_LOOKUPS: &[&str] = &[
    "privacy_legal_class",
    "privacy_purpose",
    "privacy_lawful_basis",
    "privacy_refusal_ground",
    "privacy_request_kind",
    "privacy_transfer_mechanism",
    "privacy_jurisdiction",
    "platform_region",
];

pub fn region_type_rules(conn: &Connection) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let tables = masjiduna_sqlite::schema::table_names(conn)?;
    let ty = |t: &str, c: &str| -> Result<String, String> {
        conn.query_row("SELECT type FROM pragma_table_info(?1) WHERE name = ?2", [t, c], |r| r.get(0)).map_err(e)
    };
    for t in &tables {
        let mut f = conn.prepare("SELECT \"from\", \"table\", \"to\" FROM pragma_foreign_key_list(?1)").map_err(e)?;
        let fks: Vec<(String, String, Option<String>)> = f.query_map([t], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let sql: String = conn.query_row("SELECT sql FROM sqlite_schema WHERE type = 'table' AND name = ?1", [t], |r| r.get(0)).map_err(e)?;
        for (from, parent, to) in &fks {
            // A foreign key column has the type of the column it names.
            let to = to.clone().unwrap_or_default();
            if !to.is_empty() && ty(t, from)? != ty(parent, &to)? {
                out.push(format!("{t}.{from} is {} but {parent}.{to} is {}", ty(t, from)?, ty(parent, &to)?));
            }
            // A law-owned value is a row of its lookup, never a CHECK list on the column.
            if LAW_LOOKUPS.contains(&parent.as_str()) {
                let lower = sql.to_ascii_lowercase();
                if lower.contains(&format!("check ({from} in (")) || lower.contains(&format!("check ({from} not in (")) {
                    out.push(format!("{t}.{from} names law-owned values in a CHECK list"));
                }
            }
        }
        // An INTEGER key is allowed only where nothing references it and it never leaves the cell.
        let pk: Vec<(String, String)> = {
            let mut s = conn.prepare("SELECT name, type FROM pragma_table_info(?1) WHERE pk > 0").map_err(e)?;
            let v: Vec<(String, String)> = s.query_map([t], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
            v
        };
        let residency: Option<String> =
            conn.query_row("SELECT residency FROM platform_data_table WHERE table_name = ?1 AND until IS NULL", [t], |r| r.get(0)).ok();
        if pk.len() == 1 && pk[0].1 == "INTEGER" && matches!(residency.as_deref(), Some("local") | Some("home_only")) {
            for other in &tables {
                let mut f = conn.prepare("SELECT \"table\", \"to\" FROM pragma_foreign_key_list(?1)").map_err(e)?;
                let parents: Vec<(String, Option<String>)> = f.query_map([other], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
                if parents.iter().any(|(p, to)| p == t && to.as_deref().is_none_or(|c| c == pk[0].0)) {
                    out.push(format!("{other} references the INTEGER key of {t}, a {} table", residency.clone().unwrap_or_default()));
                }
            }
        }
    }
    // A table that is the same in every cell names no actor but the seeded ones, which every
    // cell holds: its rows are copied to every cell.
    let mut st = conn.prepare("SELECT table_name FROM platform_data_table WHERE until IS NULL AND residency = 'same_everywhere' ORDER BY table_name").map_err(e)?;
    let same: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for t in &same {
        let mut f = conn.prepare("SELECT \"from\" FROM pragma_foreign_key_list(?1) WHERE \"table\" = 'identity_actor'").map_err(e)?;
        let cols: Vec<String> = f.query_map([t], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        for c in cols {
            let n: i64 = conn
                .query_row(&format!("SELECT count(*) FROM {t} WHERE {c} IS NOT NULL AND {c} NOT IN ({}, {})", lit("ERASED"), lit("SYSTEM")), [], |r| r.get(0))
                .map_err(e)?;
            if n != 0 {
                out.push(format!("{t}.{c} names an actor that is not seeded, in a table that is the same in every cell"));
            }
        }
    }
    for l in LAW_LOOKUPS {
        if !tables.iter().any(|t| t == l) {
            out.push(format!("the lookup {l} is missing"));
        }
    }
    Ok(out)
}

/// The published columns that hold personal or sensitive data: what the public directory shows
/// about a person.
pub fn published_personal(conn: &Connection) -> Result<Vec<(String, String, String, String)>, String> {
    let mut st = conn
        .prepare(
            "SELECT table_name, column_name, category, subject FROM platform_data_dictionary WHERE until IS NULL AND is_published = 1 \
             AND category IN ('personal', 'sensitive') ORDER BY table_name, column_name",
        )
        .map_err(e)?;
    let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    Ok(v)
}
