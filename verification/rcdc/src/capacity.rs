// SPDX-License-Identifier: AGPL-3.0-only
//! `rcdc --capacity <migrations-dir> <new-db-file> <mosques> <slots-per-mosque> <follows>`
//!
//! Builds a file database with the design's settings (WAL, FULL synchronization), fills it with
//! synthetic schedules (one slot a week per mosque, six times each), runs `ANALYZE`, prints the
//! query plans of the reads that a change notice makes, and times the whole notice flow (two
//! plans over 14 days and the verified deadline) for 1,000 mosques picked at random. It is not
//! part of `verify`: it is slow, and its timings depend on the machine.
use crate::alarms::{FOLLOWERS_SQL, WINDOW_SQL};
use crate::fixtures::uid;
use masjiduna_ports::ids::{MosqueId, Uuid};
use masjiduna_ports::reminder::{date_text, day_number, notice_deadline_ms, plan_loaded, Request, ScheduleSource, ZoneSource};
use masjiduna_sqlite::reminder::{SqliteScheduleSource, SqliteZoneSource};
use rusqlite::{params, Connection};
use std::path::Path;
use std::time::Instant;

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

fn id(kind: u16, n: u32) -> Vec<u8> {
    let lit = uid(kind, n);
    let h = &lit[2..lit.len() - 1];
    (0..16).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}

/// A small fixed pseudo-random sequence (xorshift), so every run writes the same rows.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn plan_text(conn: &Connection, sql: &str, args: &[&dyn rusqlite::ToSql]) -> Result<String, String> {
    let mut st = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).map_err(e)?;
    let rows: Vec<String> = st.query_map(args, |r| r.get::<_, String>(3)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    Ok(rows.join(" | "))
}

pub fn run(dir: &str, db: &str, mosques: u32, slots: u32, follows: u32) -> Result<(), String> {
    if Path::new(db).exists() {
        return Err(format!("{db} exists; give a new file"));
    }
    let mut conn = masjiduna_sqlite::connection::open_file(Path::new(db))?;
    masjiduna_sqlite::run::migrate_files(&mut conn, &crate::files(dir, Some("examples/later_features.sql"))?).map_err(|x| x.0)?;
    masjiduna_sqlite::run::provision(&conn, "bd", 1000).map_err(|x| x.0)?;
    let (stored, refused) = crate::alarms::load_all(&mut conn)?;
    println!("zones stored: {stored}, refused: {}", refused.len());
    conn.execute_batch("PRAGMA foreign_keys = OFF;").map_err(e)?;

    let t = Instant::now();
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let first = day_number("2026-01-05").ok_or("day")?;
    let kinds = ["fajr", "dhuhr", "asr", "maghrib", "isha", "jummah"];
    let base = [300, 795, 990, 1090, 1185, 810];
    let tx = conn.transaction().map_err(e)?;
    {
        let mut m = tx.prepare("INSERT INTO directory_mosque (id, name, country_code, timezone, content_updated_at, created_at, updated_at) VALUES (?1, 'M', 'BD', 'Asia/Dhaka', 1000, 1000, 1000)").map_err(e)?;
        let mut a = tx.prepare("INSERT INTO schedule_mosque_schedule (mosque_id, created_at, updated_at) VALUES (?1, 1000, 1000)").map_err(e)?;
        let mut r = tx.prepare("INSERT INTO schedule_revision (id, slot_id, recorded_at) VALUES (?1, ?2, 1000)").map_err(e)?;
        let mut s = tx.prepare("INSERT INTO schedule_slot (id, mosque_id, effective_date, current_revision_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 1000, 1000)").map_err(e)?;
        let mut tm = tx.prepare("INSERT INTO schedule_revision_time (revision_id, kind, minute) VALUES (?1, ?2, ?3)").map_err(e)?;
        let mut n: u32 = 0;
        for i in 0..mosques {
            let mid = id(0x55, i);
            m.execute([&mid]).map_err(e)?;
            a.execute([&mid]).map_err(e)?;
            for k in 0..slots {
                n += 1;
                let sid = id(0x56, n);
                let rid = id(0x57, n);
                r.execute(params![rid, sid]).map_err(e)?;
                s.execute(params![sid, mid, date_text(first + 7 * k as i64), rid]).map_err(e)?;
                for (j, kind) in kinds.iter().enumerate() {
                    tm.execute(params![rid, kind, base[j] + rng.below(30) as i64]).map_err(e)?;
                }
            }
        }
        let mut f = tx.prepare("INSERT INTO community_follow (id, actor_id, mosque_id, created_at) VALUES (?1, ?2, ?3, 1000)").map_err(e)?;
        let mut done = 0u32;
        let mut tries = 0u64;
        while done < follows && tries < follows as u64 * 2 {
            tries += 1;
            let actor = id(0x58, rng.below(follows as u64 / 3 + 1) as u32);
            let mosque = id(0x55, rng.below(mosques as u64) as u32);
            if f.execute(params![id(0x59, done), actor, mosque]).is_ok() {
                done += 1;
            }
        }
    }
    tx.commit().map_err(e)?;
    conn.execute_batch("ANALYZE; PRAGMA foreign_keys = ON;").map_err(e)?;
    let fill = t.elapsed();
    let count = |sql: &str| -> Result<i64, String> { conn.query_row(sql, [], |r| r.get(0)).map_err(e) };
    println!("filled in {:.1} s: {} mosques, {} slots, {} revisions, {} time rows, {} follows",
        fill.as_secs_f64(),
        count("SELECT count(*) FROM directory_mosque")?,
        count("SELECT count(*) FROM schedule_slot")?,
        count("SELECT count(*) FROM schedule_revision")?,
        count("SELECT count(*) FROM schedule_revision_time")?,
        count("SELECT count(*) FROM community_follow")?);
    let size: i64 = conn.query_row("SELECT page_count * page_size FROM pragma_page_count(), pragma_page_size()", [], |r| r.get(0)).map_err(e)?;
    println!("database size: {:.2} GiB", size as f64 / 1_073_741_824.0);

    let probe = id(0x55, mosques / 2);
    println!("\nquery plans");
    println!("- slots of a mosque: {}", plan_text(&conn, "SELECT s.effective_date, s.end_date, s.status, r.kind, s.current_revision_id FROM schedule_slot AS s JOIN schedule_revision AS r ON r.id = s.current_revision_id WHERE s.mosque_id = ?1 ORDER BY s.effective_date", &[&probe])?);
    println!("- times of a revision: {}", plan_text(&conn, "SELECT kind, ordinal, minute, day_offset FROM schedule_revision_time WHERE revision_id = ?1", &[&id(0x57, 1)])?);
    println!("- periods of a zone: {}", plan_text(&conn, "SELECT tz_version, starts_at, offset_s FROM platform_time_zone_period WHERE zone = ?1 AND until IS NULL ORDER BY starts_at IS NOT NULL, starts_at", &[&"Asia/Dhaka"])?);
    println!("- followers of a mosque: {}", plan_text(&conn, FOLLOWERS_SQL, &[&probe])?);
    println!("- SQL window: {}", plan_text(&conn, WINDOW_SQL, &[&probe, &"Asia/Dhaka", &"2026-03-01", &"2026-03-14", &0i64, &i64::MAX])?);

    // The notice flow for 1,000 mosques: load the schedule and zone, plan 14 days twice (before
    // and after; here the same schedule), and take the verified deadline.
    let today = first + 7 * (slots as i64 / 2);
    let req = Request { wanted: kinds.iter().map(|s| s.to_string()).collect(), lead_s: 3600, now_ms: 0, first_day: today, last_day: today + 13 };
    let mut zones = SqliteZoneSource { conn: &conn };
    let zone = zones.zone("Asia/Dhaka")?;
    let mut times = Vec::new();
    let mut alarms = 0usize;
    for _ in 0..1000 {
        let pick = id(0x55, rng.below(mosques as u64) as u32);
        let mut b = [0u8; 16];
        b.copy_from_slice(&pick);
        let t = Instant::now();
        let s = SqliteScheduleSource { conn: &conn }.schedule(&MosqueId(Uuid(b)))?;
        let before = plan_loaded(&s, &zone, &req)?;
        let after = plan_loaded(&s, &zone, &req)?;
        let _ = notice_deadline_ms(&before, &after)?;
        times.push(t.elapsed().as_secs_f64() * 1000.0);
        alarms += before.alarms.len();
    }
    times.sort_by(|a, b| a.total_cmp(b));
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    println!("\nnotice flow, 1,000 random mosques: mean {:.2} ms, p50 {:.2} ms, p99 {:.2} ms, max {:.2} ms; {} alarms planned per plan on average",
        mean, times[500], times[990], times[999], alarms / 1000);
    Ok(())
}
