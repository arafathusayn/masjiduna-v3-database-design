// SPDX-License-Identifier: AGPL-3.0-only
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
fn regions(conn: &Connection) -> Result<Vec<String>, String> {
    let mut st = conn.prepare("SELECT code FROM platform_region WHERE retired_at IS NULL ORDER BY code").map_err(e)?;
    let v = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    Ok(v)
}

/// Mosque residency, for every region of platform_region: a cell for each, a country of each
/// region accepted in its own cell and refused in every other, a subdivision that falls back to
/// its country, a subdivision given to another region, a subdivision given to a region when its
/// country has no row, and a code with no row. Each cell's answer is compared with the verified
/// resolver (`region::resolve_exec`) on the current rows of platform_region_country.
pub fn run_mosque_residency(schema: &str) -> Result<usize, String> {
    use masjiduna_core::region::{resolve_exec, MapRow};
    let probe = cell(schema, "bd")?;
    let rs = regions(&probe)?;
    if rs.len() < 2 {
        return Err("fewer than two regions".to_string());
    }
    // A country of each region (the first by code), and the subdivision rows of the test.
    let mut country_of = Vec::new();
    for r in &rs {
        let c: String = probe
            .query_row("SELECT min(country_code) FROM platform_region_country WHERE region = ?1 AND subdivision = '' AND until IS NULL", [r], |x| x.get(0))
            .map_err(|x| format!("no country of region {r}: {x}"))?;
        country_of.push(c);
    }
    let extra = format!(
        "INSERT INTO platform_region_country (country_code, subdivision, region, since) VALUES ('{c0}', 'Y2', '{r1}', 1000), ('ZZ', 'Z3', '{r0}', 1000)",
        c0 = country_of[0],
        r0 = rs[0],
        r1 = rs[1]
    );
    let mut cells = Vec::new();
    for r in &rs {
        let c = cell(schema, r)?;
        c.execute_batch(&extra).map_err(e)?;
        cells.push((r.clone(), c));
    }
    let bare = crate::build_unprovisioned(schema, None)?;
    // The verified resolver, on the same current rows. Codes are numbered; '' is 0.
    let mut names: Vec<String> = vec![String::new()];
    let mut num = |x: &str| -> u64 {
        match names.iter().position(|n| n == x) {
            Some(i) => i as u64,
            None => {
                names.push(x.to_string());
                (names.len() - 1) as u64
            }
        }
    };
    let rows: Vec<(String, String, String)> = {
        let mut st = cells[0].1.prepare("SELECT country_code, subdivision, region FROM platform_region_country WHERE until IS NULL").map_err(e)?;
        let v = st.query_map([], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        v
    };
    let map: Vec<MapRow> = rows.iter().map(|(c, s, r)| MapRow { country: num(c), sub: num(s), region: num(r) }).collect();
    let mut places: Vec<(String, Option<String>)> = country_of.iter().map(|c| (c.clone(), None)).collect();
    places.push((country_of[0].clone(), Some("X1".into())));
    places.push((country_of[0].clone(), Some("Y2".into())));
    places.push(("ZZ".into(), Some("Z3".into())));
    places.push(("ZZ".into(), None));
    let msg = "the country does not belong to this cell";
    let mut n = 0u32;
    for (country, sub) in &places {
        let want = resolve_exec(&map, num(country), sub.as_deref().map(&mut num).unwrap_or(0));
        for (region, c) in &cells {
            n += 1;
            let sql = format!(
                "INSERT INTO directory_mosque (id, name, country_code, subdivision, timezone, content_updated_at, created_at, updated_at) \
                 VALUES ({}, 'M', '{country}', {}, 'UTC', 1000, 1000, 1000)",
                fixtures::uid(0xb, 100 + n),
                sub.as_ref().map(|x| format!("'{x}'")).unwrap_or("NULL".into())
            );
            let accepted = !refused(c.execute_batch(&sql), msg)?;
            let model = want == Some(num(region));
            if accepted != model {
                return Err(format!("{country}{} in the {region} cell: the engine {}, the verified resolver says {}", sub.as_ref().map(|x| format!("-{x}")).unwrap_or_default(), if accepted { "accepted" } else { "refused" }, if model { "accept" } else { "refuse" }));
            }
        }
    }
    if !refused(bare.execute_batch(&format!(
        "INSERT INTO directory_mosque (id, name, country_code, timezone, content_updated_at, created_at, updated_at) VALUES ({}, 'M', 'BD', 'UTC', 1000, 1000, 1000)",
        fixtures::uid(0xb, 999)
    )), msg)?
    {
        return Err("a database with no cell row accepted a mosque".to_string());
    }
    // A mosque of a cell cannot move to a place of another cell.
    let (_, first) = &cells[0];
    let id = fixtures::uid(0xb, 101);
    for (to, sub) in [(country_of[1].as_str(), "NULL"), (country_of[0].as_str(), "'Y2'"), ("ZZ", "NULL")] {
        if !refused(first.execute_batch(&format!("UPDATE directory_mosque SET country_code = '{to}', subdivision = {sub} WHERE id = {id}")), msg)? {
            return Err(format!("a mosque of the {} cell moved to {to} {sub}", rs[0]));
        }
    }
    Ok(n as usize + 4)
}

/// Map changes on a cell that holds mosques: each INSERT into platform_region_country and each
/// closing of a row is run on SQLite, and the engine's answer (accepted or refused) is compared
/// with the verified `region::held_of_country_exec` on the map as it would be after the change.
pub fn run_map_changes(schema: &str) -> Result<usize, String> {
    use masjiduna_core::region::{held_of_country_exec, MapRow};
    let c = cell(schema, "bd")?;
    c.execute_batch("INSERT INTO platform_region_country (country_code, subdivision, region, since) VALUES ('ZZ', 'Z3', 'bd', 1000)").map_err(e)?;
    for (n, (country, sub)) in [("BD", "NULL"), ("BD", "'13'"), ("ZZ", "'Z3'")].iter().enumerate() {
        c.execute_batch(&format!(
            "INSERT INTO directory_mosque (id, name, country_code, subdivision, timezone, content_updated_at, created_at, updated_at) VALUES ({}, 'M', '{country}', {sub}, 'UTC', 1000, 1000, 1000)",
            fixtures::uid(0xb, 300 + n as u32)
        ))
        .map_err(e)?;
    }
    let mut names: Vec<String> = vec![String::new()];
    let mut num = |x: &str| -> u64 {
        match names.iter().position(|n| n == x) {
            Some(i) => i as u64,
            None => {
                names.push(x.to_string());
                (names.len() - 1) as u64
            }
        }
    };
    let held: Vec<(String, String)> = {
        let mut st = c.prepare("SELECT country_code, COALESCE(subdivision, '') FROM directory_mosque").map_err(e)?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        v
    };
    let held: Vec<(u64, u64)> = held.iter().map(|(a, b)| (num(a), num(b))).collect();
    // (statement, country, the change to the model's rows: Insert(sub, region) or Close(sub))
    enum Change {
        Insert(&'static str, &'static str),
        Close(&'static str),
    }
    let steps: [(&str, Change); 8] = [
        ("BD", Change::Insert("13", "world")),
        ("BD", Change::Insert("14", "world")),
        ("BD", Change::Insert("13", "bd")),
        ("BD", Change::Close("13")),
        ("ZZ", Change::Close("Z3")),
        ("BD", Change::Close("")),
        ("ZZ", Change::Insert("", "world")),
        ("ZZ", Change::Close("Z3")),
    ];
    let msg = "moving them is not built";
    let mut n = 0;
    for (country, change) in steps {
        let rows: Vec<(String, String, String)> = {
            let mut st = c.prepare("SELECT country_code, subdivision, region FROM platform_region_country WHERE until IS NULL").map_err(e)?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
            v
        };
        let mut after: Vec<(String, String, String)> = rows.clone();
        let sql = match change {
            Change::Insert(sub, region) => {
                after.push((country.into(), sub.into(), region.into()));
                format!("INSERT INTO platform_region_country (country_code, subdivision, region, since) VALUES ('{country}', '{sub}', '{region}', 1800000000000)")
            }
            Change::Close(sub) => {
                after.retain(|(a, b, _)| !(a == country && b == sub));
                format!("UPDATE platform_region_country SET until = 1900000000000 WHERE country_code = '{country}' AND subdivision = '{sub}' AND until IS NULL")
            }
        };
        let model_rows: Vec<MapRow> = after.iter().map(|(a, b, r)| MapRow { country: num(a), sub: num(b), region: num(r) }).collect();
        let model_keeps = held_of_country_exec(&model_rows, num("bd"), &held, num(country));
        let refused_here = refused(c.execute_batch(&sql), msg)?;
        if refused_here == model_keeps {
            return Err(format!("`{sql}`: the engine {}, the verified model says {}", if refused_here { "refused it" } else { "accepted it" }, if model_keeps { "accept" } else { "refuse" }));
        }
        n += 1;
    }
    Ok(n)
}

// ---------------------------------------------------------------------------------------
// Copy a filled cell into a fresh one: what every move, split or merge of cells does.
// ---------------------------------------------------------------------------------------

fn literal(v: &rusqlite::types::Value) -> String {
    use rusqlite::types::Value;
    match v {
        Value::Null => "NULL".into(),
        Value::Integer(i) => i.to_string(),
        Value::Real(f) => format!("{f:?}"),
        Value::Text(t) => format!("'{}'", t.replace('\'', "''")),
        Value::Blob(b) => format!("X'{}'", b.iter().map(|x| format!("{x:02x}")).collect::<String>()),
    }
}

/// Tables with every parent before its children (a cycle is broken by name order; the copy
/// checks foreign keys at commit). A home-only table also comes after
/// identity_actor_residency, which no foreign key says: its trigger reads the residency row.
fn parents_first(conn: &Connection) -> Result<Vec<String>, String> {
    let all = masjiduna_sqlite::schema::table_names(conn)?;
    let mut parents = std::collections::HashMap::new();
    for t in &all {
        let mut f = conn.prepare("SELECT DISTINCT \"table\" FROM pragma_foreign_key_list(?1)").map_err(e)?;
        let mut p: Vec<String> = f.query_map([t], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let home: i64 = conn.query_row("SELECT count(*) FROM sqlite_schema WHERE type = 'trigger' AND name = ?1", [format!("{t}_home")], |r| r.get(0)).map_err(e)?;
        if home > 0 {
            p.push("identity_actor_residency".to_string());
        }
        parents.insert(t.clone(), p.into_iter().filter(|x| x != t).collect::<Vec<_>>());
    }
    let mut out: Vec<String> = Vec::new();
    while out.len() < all.len() {
        let next = all.iter().find(|t| !out.contains(t) && parents[*t].iter().all(|p| out.contains(p))).or_else(|| all.iter().find(|t| !out.contains(t)));
        out.push(next.ok_or("no table")?.clone());
    }
    Ok(out)
}

/// T1: fill every table of a cell, copy every row into a newly provisioned cell of the same
/// region through the engine's own checks (a row in a later state walks its lifecycle moves;
/// rows go in rowid order, which for schedule_revision is seq order), and compare the two cells
/// row for row by primary key. A row that the target's own triggers refuse is a blocker.
pub fn run_copy(schema: &str) -> Result<usize, String> {
    let src = crate::build(schema, None)?;
    fill(&src, &lit("ACTOR"))?;
    // The fill runs with foreign keys off, so a few fixture rows name a parent it did not insert.
    // A real cell has none (the adapter keeps foreign keys on): they are removed, and so are rows
    // that then lose their parent, until the source is a valid cell. Only the source's triggers
    // are dropped for this, so that permanent rows can be removed; the copy goes into a cell
    // that has every trigger.
    let triggers: Vec<String> = {
        let mut st = src.prepare("SELECT name FROM sqlite_schema WHERE type = 'trigger'").map_err(e)?;
        let v = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        v
    };
    for t in triggers {
        src.execute_batch(&format!("DROP TRIGGER {t}")).map_err(e)?;
    }
    let mut pruned = 0usize;
    loop {
        let dangling: Vec<(String, i64)> = {
            let mut st = src.prepare("SELECT \"table\", rowid FROM pragma_foreign_key_check").map_err(e)?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
            v
        };
        if dangling.is_empty() {
            break;
        }
        for (t, r) in dangling {
            src.execute_batch(&format!("DELETE FROM {t} WHERE rowid = {r}")).map_err(|x| format!("pruning {t}: {x}"))?;
            pruned += 1;
        }
    }
    if pruned > 20 {
        return Err(format!("{pruned} fixture rows had no parent: the fill is not a usable source"));
    }
    let kept = |_: &str| String::new();
    let dst = cell(schema, "bd")?;
    // The lifecycles as the migrations define them, loaded before any row is copied.
    let lifecycles = masjiduna_sqlite::lifecycle::load(&dst)?;
    dst.execute_batch("PRAGMA defer_foreign_keys = ON; BEGIN").map_err(e)?;
    let mut blockers: Vec<String> = Vec::new();
    let mut copied = 0;
    // The ledger is each cell's own: the target ran the same files itself.
    let own = ["platform_schema_migration"];
    for t in parents_first(&dst)? {
        if own.contains(&t.as_str()) {
            continue;
        }
        let mut st = src.prepare(&format!("SELECT * FROM {t}{} ORDER BY rowid", kept(&t))).map_err(e)?;
        let names: Vec<String> = st.column_names().map(|x| x.to_string()).collect();
        let n = names.len();
        let mut q = st.query([]).map_err(e)?;
        let mut rows = Vec::new();
        while let Some(r) = q.next().map_err(e)? {
            rows.push((0..n).map(|i| r.get(i)).collect::<Result<Vec<rusqlite::types::Value>, _>>().map_err(e)?);
        }
        let mut pk = dst.prepare("SELECT name FROM pragma_table_info(?1) WHERE pk > 0 ORDER BY pk").map_err(e)?;
        let pk: Vec<String> = pk.query_map([&t], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        for row in rows {
            let cond: Vec<String> = pk
                .iter()
                .map(|c| {
                    let i = names.iter().position(|x| x == c).unwrap_or(0);
                    if row[i] == rusqlite::types::Value::Null { format!("{c} IS NULL") } else { format!("{c} = {}", literal(&row[i])) }
                })
                .collect();
            let have: i64 = dst.query_row(&format!("SELECT count(*) FROM {t} WHERE {}", if cond.is_empty() { "0".into() } else { cond.join(" AND ") }), [], |r| r.get(0)).map_err(e)?;
            if have > 0 {
                continue; // a seeded row: compared below
            }
            let pairs: Vec<(String, String)> = names.iter().cloned().zip(row.iter().map(literal)).collect();
            dst.execute_batch("SAVEPOINT one").map_err(e)?;
            let lc = lifecycles.iter().find(|l| l.table == t);
            match crate::walk::insert_with(&dst, lc, &t, &pairs) {
                Ok(()) => {
                    dst.execute_batch("RELEASE one").map_err(e)?;
                    copied += 1;
                }
                Err(f) => {
                    dst.execute_batch("ROLLBACK TO one; RELEASE one").map_err(e)?;
                    blockers.push(format!("{t}: {}", f.text()));
                }
            }
        }
    }
    let dangling = |c: &Connection| -> Result<Vec<String>, String> {
        let mut st = c.prepare("SELECT \"table\", \"parent\", count(*) FROM pragma_foreign_key_check GROUP BY 1, 2").map_err(e)?;
        let v: Vec<String> = st
            .query_map([], |r| Ok(format!("{} -> {} ({} rows)", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))
            .map_err(e)?
            .collect::<Result<_, _>>()
            .map_err(e)?;
        Ok(v)
    };
    let in_copy = dangling(&dst)?;
    if !in_copy.is_empty() {
        blockers.push(format!("dangling foreign keys in the copy: {}", in_copy.join(", ")));
    }
    if let Err(x) = dst.execute_batch("COMMIT") {
        blockers.push(format!("commit (deferred foreign keys): {x}"));
        let _ = dst.execute_batch("ROLLBACK");
    }
    if !blockers.is_empty() {
        return Err(format!("the copy is refused for {} rows: {}", blockers.len(), blockers.join("; ")));
    }
    let rows_of = |c: &Connection, t: &str, filter: &str| -> Result<Vec<String>, String> {
        let mut st = c.prepare(&format!("SELECT * FROM {t}{filter}")).map_err(e)?;
        let n = st.column_count();
        let mut q = st.query([]).map_err(e)?;
        let mut v = Vec::new();
        while let Some(r) = q.next().map_err(e)? {
            let row: Vec<rusqlite::types::Value> = (0..n).map(|i| r.get(i)).collect::<Result<_, _>>().map_err(e)?;
            v.push(format!("{row:?}"));
        }
        v.sort();
        Ok(v)
    };
    let mut differ = Vec::new();
    for t in masjiduna_sqlite::schema::table_names(&src)? {
        if !own.contains(&t.as_str()) && rows_of(&src, &t, &kept(&t))? != rows_of(&dst, &t, "")? {
            differ.push(t.clone());
        }
    }
    if !differ.is_empty() {
        return Err(format!("after the copy these tables differ: {}", differ.join(", ")));
    }
    Ok(copied)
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
    let world = cell(schema, "world")?;
    // The fleet rule: every cell's ledger is a prefix of the same files.
    let files: Vec<Entry> = crate::files(schema, None)?.iter().map(|f| Entry { version: f.version.0, sum: f.checksum() }).collect();
    if !fleet_check_exec(&files, &vec![ledger_entries(&bd)?, ledger_entries(&eu)?, ledger_entries(&world)?]) {
        return Err("the cells' ledgers are not prefixes of the same files".to_string());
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

/// The number of officially assigned ISO 3166-1 alpha-2 codes in the list that was read.
const ISO_CODES: i64 = 249;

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
    // Every ISO 3166-1 alpha-2 code has exactly one current row (249 codes, the list read on
    // 2026-11-28; database-design.md, section 18).
    let (rows, codes): (i64, i64) = conn
        .query_row("SELECT count(*), count(DISTINCT country_code) FROM platform_region_country WHERE until IS NULL AND subdivision = ''", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(e)?;
    if rows != ISO_CODES || codes != ISO_CODES {
        out.push(format!("platform_region_country has {rows} current whole-country rows for {codes} codes; expected one for each of the {ISO_CODES} ISO codes"));
    }
    // No trigger and no CHECK names a region: regions are rows, so a region added later is
    // treated like the first ones.
    for code in regions(conn)? {
        let mut st = conn.prepare("SELECT name FROM sqlite_schema WHERE type IN ('table', 'trigger') AND sql LIKE ?1").map_err(e)?;
        let hits: Vec<String> = st.query_map([format!("%'{code}'%")], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        for h in hits {
            out.push(format!("{h} names the region '{code}' in its SQL"));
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
