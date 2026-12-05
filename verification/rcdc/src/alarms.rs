// SPDX-License-Identifier: AGPL-3.0-only
//! Jamaat alarms on the engine (`jamaat-alarms.md`).
//!
//! - **Every zone.** Every zone of the tz database embedded by `jiff-tzdb` (pinned by
//!   `Cargo.lock`, so every machine reads the same data) goes through the loader, which stores
//!   it only if the verified `zone_ok_exec` accepts it.
//! - **Clock-change matrix.** For six zones, local times at and around every clock change from
//!   2000 to 2040 (and every change of Asia/Dhaka), plus 23:59 and 00:00 of those days, are read
//!   three ways: the verified `resolve_exec` on the zone as stored, the SQL of `RESOLVE_SQL` on
//!   the stored rows, and `jiff`'s own reading with its `compatible` rule (RFC 5545). All three
//!   must agree. `jiff` also wrote the rows, so it checks the reading, not the data; the rows are
//!   checked against an independent implementation outside this program (section 6 of the
//!   alarms document).
//! - **Property.** proptest draws local times from 1900 to 2100 in every stored zone, with a
//!   fixed seed, and asks the same three readings to agree.
//! - **Scenarios.** Schedules written through SQL, planned through the ports, and compared with
//!   instants worked out by hand from each zone's offsets, one per rule.
use crate::fixtures::uid;
use masjiduna_core::zone::{resolve_exec, Zone};
use masjiduna_ports::ids::{MosqueId, Uuid};
use masjiduna_ports::reminder::{changed_count, date_text, day_number, notice_deadline_ms, plan, Plan, Request, ZoneSource, MAX_LEAD_S, MAX_PLAN_DAYS};
use masjiduna_sqlite::reminder::{
    handle_event, load_zone, mosques_with_unknown_zone, slot_disagreements, tz_version, zone_names, SqliteScheduleSource, SqliteZoneSource,
};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use rusqlite::{params, Connection};

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

pub const MATRIX_ZONES: &[&str] =
    &["UTC", "Asia/Dhaka", "Europe/London", "America/New_York", "Australia/Lord_Howe", "Pacific/Chatham"];


/// The instant of local time `l` (wall-clock seconds) in `zone`, by SQL on the stored rows, by
/// RFC 5545 section 3.3.5: the first period whose local span holds l; else the gap rule, the
/// offset of the period before the one whose local start is past l.
pub const RESOLVE_SQL: &str = "SELECT COALESCE(
  (SELECT ?2 - p.offset_s FROM platform_time_zone_period AS p
   WHERE p.zone = ?1 AND p.until IS NULL
     AND (p.starts_at IS NULL OR p.starts_at / 1000 + p.offset_s <= ?2)
     AND (p.ends_at IS NULL OR ?2 < p.ends_at / 1000 + p.offset_s)
   ORDER BY p.starts_at IS NOT NULL, p.starts_at LIMIT 1),
  (SELECT ?2 - b.offset_s FROM platform_time_zone_period AS p
   JOIN platform_time_zone_period AS b ON b.zone = p.zone AND b.until IS NULL AND b.ends_at = p.starts_at
   WHERE p.zone = ?1 AND p.until IS NULL AND p.starts_at IS NOT NULL
     AND p.starts_at / 1000 + b.offset_s <= ?2 AND ?2 < p.starts_at / 1000 + p.offset_s
   ORDER BY p.starts_at LIMIT 1))";

fn sql_resolve(conn: &Connection, zone: &str, l: i64) -> Result<Option<i64>, String> {
    conn.query_row(RESOLVE_SQL, params![zone, l], |r| r.get(0)).map_err(e)
}

fn jiff_resolve(tz: &jiff::tz::TimeZone, l: i64) -> Result<i64, String> {
    let dt = jiff::Timestamp::from_second(l).map_err(|x| x.to_string())?.to_zoned_datetime(jiff::tz::TimeZone::UTC).datetime();
    Ok(tz.to_ambiguous_timestamp(dt).compatible().map_err(|x| x.to_string())?.as_second())
}

/// One local time read three ways.
pub struct Reading {
    pub zone: String,
    pub local: i64,
    pub core: i64,
    pub sql: Option<i64>,
    pub jiff: i64,
}

fn read(conn: &Connection, zone: &Zone, name: &str, tz: &jiff::tz::TimeZone, l: i64) -> Result<Reading, String> {
    Ok(Reading { zone: name.into(), local: l, core: resolve_exec(zone, l), sql: sql_resolve(conn, name, l)?, jiff: jiff_resolve(tz, l)? })
}

fn agree(r: &Reading) -> bool {
    r.sql == Some(r.core) && r.core == r.jiff
}

/// Loads every zone of the tz database. Returns (stored, refused names).
pub fn load_all(conn: &mut Connection) -> Result<(usize, Vec<String>), String> {
    let mut stored = 0;
    let mut refused = Vec::new();
    for n in zone_names() {
        match load_zone(conn, &n, 1_000) {
            Ok(_) => stored += 1,
            Err(_) => refused.push(n),
        }
    }
    Ok((stored, refused))
}

/// The clock-change matrix.
pub fn matrix(conn: &Connection) -> Result<Vec<Reading>, String> {
    let db = jiff::tz::TimeZoneDatabase::bundled();
    let mut src = SqliteZoneSource { conn };
    let mut out = Vec::new();
    let from = 946_684_800; // 2000-01-01
    let to = 2_240_524_800; // 2041-01-01
    for name in MATRIX_ZONES {
        let tz = db.get(name).map_err(|x| x.to_string())?;
        let z = src.zone(name)?.zone;
        let mut prev = z.initial;
        for (k, at) in z.ats.iter().enumerate() {
            let next = z.offs[k];
            if (*at >= from && *at < to) || *name == "Asia/Dhaka" {
                let before = at + prev; // the wall clock reaches this when the change happens
                let after = at + next; // and shows this right after it
                let lo = before.min(after);
                let hi = before.max(after);
                let day = before.div_euclid(86_400) * 86_400;
                let mut ls = vec![lo - 3600, lo - 1, lo, lo + 1, (lo + hi) / 2, hi - 1, hi, hi + 1, hi + 3600];
                ls.extend([day + 86_340, day + 86_400, day - 60, day]);
                for l in ls {
                    out.push(read(conn, &z, name, &tz, l)?);
                }
            }
            prev = next;
        }
    }
    Ok(out)
}

/// proptest over every stored zone. Returns the number of cases.
pub fn property(conn: &Connection, cases: u32) -> Result<usize, String> {
    let db = jiff::tz::TimeZoneDatabase::bundled();
    let mut st = conn.prepare("SELECT name FROM platform_time_zone ORDER BY name").map_err(e)?;
    let names: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut src = SqliteZoneSource { conn };
    let mut zones = Vec::new();
    for n in &names {
        zones.push((n.clone(), src.zone(n)?.zone, db.get(n).map_err(|x| x.to_string())?));
    }
    let config = Config { cases, failure_persistence: None, ..Config::default() };
    let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &[7u8; 32]);
    let mut runner = TestRunner::new_with_rng(config, rng);
    let strategy = (0..zones.len(), -2_208_988_800i64..4_133_980_800i64); // 1900 to 2101
    runner
        .run(&strategy, |(i, l)| {
            let (name, z, tz) = &zones[i];
            let r = read(conn, z, name, tz, l).map_err(TestCaseError::fail)?;
            prop_assert!(agree(&r), "{} local {}: core {} sql {:?} jiff {}", r.zone, r.local, r.core, r.sql, r.jiff);
            Ok(())
        })
        .map_err(|x| x.to_string())?;
    Ok(cases as usize)
}

// ---------------------------------------------------------------------------------------
// Scenarios.
// ---------------------------------------------------------------------------------------

struct Db<'c> {
    conn: &'c Connection,
    n: u32,
}

fn hex(lit: &str) -> Vec<u8> {
    let h = &lit[2..lit.len() - 1];
    (0..16).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}

impl Db<'_> {
    fn id(&mut self) -> Vec<u8> {
        self.n += 1;
        hex(&uid(0x77, self.n))
    }
    fn mosque(&mut self, tz: &str) -> Result<Vec<u8>, String> {
        let id = self.id();
        self.conn
            .execute(
                "INSERT INTO directory_mosque (id, name, country_code, timezone, content_updated_at, created_at, updated_at) VALUES (?1, 'M', 'BD', ?2, 1000, 1000, 1000)",
                params![id, tz],
            )
            .map_err(e)?;
        self.conn
            .execute("INSERT INTO schedule_mosque_schedule (mosque_id, created_at, updated_at) VALUES (?1, 1000, 1000)", [&id])
            .map_err(e)?;
        Ok(id)
    }
    /// A revision of slot `slot` with the given (kind, ordinal, "HH:MM", day_offset) rows.
    fn revision(&mut self, slot: &[u8], pred: Option<&[u8]>, kind: &str, end: Option<&str>, times: &[(&str, i64, &str, i64)]) -> Result<Vec<u8>, String> {
        let id = self.id();
        self.conn
            .execute(
                "INSERT INTO schedule_revision (id, slot_id, kind, predecessor_id, end_date, recorded_at) VALUES (?1, ?2, ?3, ?4, ?5, 1000)",
                params![id, slot, kind, pred, end],
            )
            .map_err(e)?;
        for (k, ord, hm, off) in times {
            let minute = hm[0..2].parse::<i64>().unwrap_or(0) * 60 + hm[3..5].parse::<i64>().unwrap_or(0);
            self.conn
                .execute(
                    "INSERT INTO schedule_revision_time (revision_id, kind, ordinal, minute, day_offset) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, k, ord, minute, off],
                )
                .map_err(e)?;
        }
        Ok(id)
    }
    fn slot(&mut self, mosque: &[u8], start: &str, end: Option<&str>, times: &[(&str, i64, &str, i64)]) -> Result<(Vec<u8>, Vec<u8>), String> {
        let id = self.id();
        // The command writes the end date on the slot and on its revision (O1 is open; a
        // command that writes both the same keeps the two readings equal).
        let rev = self.revision(&id, None, "times", end, times)?;
        self.conn
            .execute(
                "INSERT INTO schedule_slot (id, mosque_id, effective_date, end_date, current_revision_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 1000, 1000)",
                params![id, mosque, start, end, rev],
            )
            .map_err(e)?;
        Ok((id, rev))
    }
    /// The domain event a schedule command writes with its change; returns its position.
    fn event(&mut self, mosque: &[u8], kind: &str, slot: &[u8], prev: Option<&[u8]>, occurred_at: i64) -> Result<i64, String> {
        let text = |b: &[u8]| -> String {
            let mut a = [0u8; 16];
            a.copy_from_slice(b);
            Uuid(a).to_text()
        };
        let payload = match prev {
            Some(p) => format!("{{\"slot\": \"{}\", \"previous_revision\": \"{}\"}}", text(slot), text(p)),
            None => format!("{{\"slot\": \"{}\"}}", text(slot)),
        };
        let id = self.id();
        let seq: i64 = self
            .conn
            .query_row("SELECT count(*) + 1 FROM platform_domain_event WHERE aggregate_id = ?1", [mosque], |r| r.get(0))
            .map_err(e)?;
        self.conn
            .execute(
                "INSERT INTO platform_domain_event (id, aggregate_type, aggregate_id, sequence, type, payload, occurred_at) VALUES (?1, 'schedule', ?2, ?3, ?4, ?5, ?6)",
                params![id, mosque, seq, kind, payload, occurred_at],
            )
            .map_err(e)?;
        self.conn.query_row("SELECT position FROM platform_domain_event WHERE id = ?1", [&id], |r| r.get(0)).map_err(e)
    }
    fn correct(&mut self, slot: &[u8], pred: &[u8], times: &[(&str, i64, &str, i64)]) -> Result<Vec<u8>, String> {
        let end: Option<String> = self.conn.query_row("SELECT end_date FROM schedule_slot WHERE id = ?1", [slot], |r| r.get(0)).map_err(e)?;
        let rev = self.revision(slot, Some(pred), "times", end.as_deref(), times)?;
        self.conn.execute("UPDATE schedule_slot SET current_revision_id = ?2 WHERE id = ?1", params![slot, rev]).map_err(e)?;
        Ok(rev)
    }
}

fn mid(id: &[u8]) -> MosqueId {
    let mut b = [0u8; 16];
    b.copy_from_slice(id);
    MosqueId(Uuid(b))
}

/// A plan over [first, last]; a range longer than `MAX_PLAN_DAYS` is planned in pieces, as a
/// phone that holds a longer range would.
fn plan_of(conn: &Connection, mosque: &[u8], wanted: &[&str], lead_s: i64, now_ms: i64, first: &str, last: &str) -> Result<Plan, String> {
    let (d0, d1) = (day_number(first).ok_or("bad first day")?, day_number(last).ok_or("bad last day")?);
    let mut out: Option<Plan> = None;
    let mut d = d0;
    while d <= d1 {
        let end = (d + MAX_PLAN_DAYS - 1).min(d1);
        let req = Request { wanted: wanted.iter().map(|s| s.to_string()).collect(), lead_s, now_ms, first_day: d, last_day: end };
        let p = plan(&mut SqliteScheduleSource { conn }, &mut SqliteZoneSource { conn }, &mid(mosque), &req)?;
        match &mut out {
            Some(o) => o.alarms.extend(p.alarms),
            None => out = Some(p),
        }
        d = end + 1;
    }
    out.ok_or_else(|| "empty plan range".to_string())
}

/// The plan as (date, kind, ordinal, instant as UTC "YYYY-MM-DDTHH:MM").
fn rows(p: &Plan) -> Vec<(String, String, u8, String)> {
    p.alarms
        .iter()
        .map(|a| {
            let t = jiff::Timestamp::from_second(a.instant).map(|t| t.strftime("%Y-%m-%dT%H:%M").to_string()).unwrap_or_default();
            (masjiduna_ports::reminder::date_text(a.day), p.kinds[a.kind as usize].clone(), a.ordinal, t)
        })
        .collect()
}

fn expect(name: &str, got: Vec<(String, String, u8, String)>, want: &[(&str, &str, u8, &str)]) -> Result<(), String> {
    let mut g = got.clone();
    g.sort();
    let mut w: Vec<(String, String, u8, String)> = want.iter().map(|(a, b, c, d)| (a.to_string(), b.to_string(), *c, d.to_string())).collect();
    w.sort();
    if g == w {
        Ok(())
    } else {
        Err(format!("{name}: got {g:?}, want {w:?}"))
    }
}

/// Unix milliseconds of a UTC "YYYY-MM-DDTHH:MM".
fn utc_ms(s: &str) -> i64 {
    let d = day_number(&s[0..10]).unwrap_or(0);
    let m = s[11..13].parse::<i64>().unwrap_or(0) * 60 + s[14..16].parse::<i64>().unwrap_or(0);
    (d * 86_400 + m * 60) * 1000
}

/// The occurrences of a mosque whose instant is in [t0, t1) (Unix ms), by SQL alone: days from
/// `first` to `last`, the effective slot of each day (spec 8.2, read as the adapter reads O1 and
/// O2), the rows of its current revision, and the instant by `RESOLVE_SQL`.
pub const WINDOW_SQL: &str = "WITH RECURSIVE day(d) AS (
    SELECT ?3 UNION ALL SELECT date(d, '+1 day') FROM day WHERE d < ?4
  ),
  eff AS (
    SELECT day.d AS d, s.current_revision_id AS rev, s.end_date AS end_date
    FROM day JOIN schedule_slot AS s ON s.id = (
      SELECT s2.id FROM schedule_slot AS s2 JOIN schedule_revision AS r2 ON r2.id = s2.current_revision_id
      WHERE s2.mosque_id = ?1 AND s2.status = 'active' AND r2.kind = 'times' AND s2.effective_date <= day.d
      ORDER BY s2.effective_date DESC LIMIT 1)
  ),
  occ AS (
    SELECT eff.d AS d, t.kind AS kind, t.ordinal AS ordinal,
           unixepoch(eff.d) + t.day_offset * 86400 + t.minute * 60 AS l
    FROM eff JOIN schedule_revision_time AS t ON t.revision_id = eff.rev
    WHERE eff.end_date IS NULL OR eff.end_date >= eff.d
  ),
  res AS (
    SELECT occ.d, occ.kind, occ.ordinal, COALESCE(
      (SELECT occ.l - p.offset_s FROM platform_time_zone_period AS p
       WHERE p.zone = ?2 AND p.until IS NULL
         AND (p.starts_at IS NULL OR p.starts_at / 1000 + p.offset_s <= occ.l)
         AND (p.ends_at IS NULL OR occ.l < p.ends_at / 1000 + p.offset_s)
       ORDER BY p.starts_at IS NOT NULL, p.starts_at LIMIT 1),
      (SELECT occ.l - b.offset_s FROM platform_time_zone_period AS p
       JOIN platform_time_zone_period AS b ON b.zone = p.zone AND b.until IS NULL AND b.ends_at = p.starts_at
       WHERE p.zone = ?2 AND p.until IS NULL AND p.starts_at IS NOT NULL
         AND p.starts_at / 1000 + b.offset_s <= occ.l AND occ.l < p.starts_at / 1000 + p.offset_s
       ORDER BY p.starts_at LIMIT 1)) AS instant
    FROM occ
  )
  SELECT d, kind, ordinal, instant FROM res WHERE instant * 1000 >= ?5 AND instant * 1000 < ?6 ORDER BY instant, kind, ordinal";

pub fn window(conn: &Connection, mosque: &[u8], zone: &str, first: &str, last: &str, t0: i64, t1: i64) -> Result<Vec<(String, String, u8, i64)>, String> {
    let mut st = conn.prepare(WINDOW_SQL).map_err(e)?;
    let r = st
        .query_map(params![mosque, zone, first, last, t0, t1], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u8, r.get(3)?)))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    Ok(r)
}

/// Who must hear about a change of a mosque: the followers of the mosque (account holders).
/// Phones without an account hear through the mosque's push topic; nothing about them is stored.
pub const FOLLOWERS_SQL: &str = "SELECT actor_id FROM community_follow WHERE mosque_id = ?1 ORDER BY actor_id";

const ALL: &[&str] = &["fajr", "dhuhr", "asr", "maghrib", "isha", "jummah"];

pub struct Scenario {
    pub name: &'static str,
    pub rule: &'static str,
    pub result: Result<(), String>,
}

pub fn scenarios(conn: &Connection) -> Result<Vec<Scenario>, String> {
    let mut db = Db { conn, n: 0 };
    let mut out = Vec::new();
    let mut add = |name: &'static str, rule: &'static str, result: Result<(), String>| out.push(Scenario { name, rule, result });
    let early = utc_ms("2000-01-01T00:00");

    // S1. A plain week day in Dhaka (UTC+6, no clock change since 2009).
    let dhaka = db.mosque("Asia/Dhaka")?;
    let day = [("fajr", 1, "05:00", 0), ("dhuhr", 1, "13:15", 0), ("asr", 1, "16:30", 0), ("maghrib", 1, "18:10", 0), ("isha", 1, "19:45", 0)];
    let (s1, r1) = db.slot(&dhaka, "2026-03-10", None, &day)?;
    let p1 = plan_of(conn, &dhaka, ALL, 900, early, "2026-03-10", "2026-03-10")?;
    add("plain day in Dhaka", "R1 R2 R9", expect("S1", rows(&p1), &[
        ("2026-03-10", "fajr", 1, "2026-03-09T23:00"), ("2026-03-10", "dhuhr", 1, "2026-03-10T07:15"),
        ("2026-03-10", "asr", 1, "2026-03-10T10:30"), ("2026-03-10", "maghrib", 1, "2026-03-10T12:10"),
        ("2026-03-10", "isha", 1, "2026-03-10T13:45"),
    ]).and_then(|_| if p1.alarms.iter().all(|a| a.at == a.instant - 900) { Ok(()) } else { Err("lead not applied".into()) }));

    // S2. A same-day correction of Isha: the old time never rings, the deadline is the old alarm.
    let before = plan_of(conn, &dhaka, ALL, 900, early, "2026-03-10", "2026-03-11")?;
    let mut fixed = day.to_vec();
    fixed[4] = ("isha", 1, "20:00", 0);
    db.correct(&s1, &r1, &fixed)?;
    let after = plan_of(conn, &dhaka, ALL, 900, early, "2026-03-10", "2026-03-11")?;
    let old_isha = utc_ms("2026-03-10T13:45") - 900_000;
    add("same-day correction", "R2 R4 R5 R11", (|| {
        let isha: Vec<_> = rows(&after).into_iter().filter(|r| r.1 == "isha").collect();
        expect("S2 isha", isha, &[("2026-03-10", "isha", 1, "2026-03-10T14:00"), ("2026-03-11", "isha", 1, "2026-03-11T14:00")])?;
        let d = notice_deadline_ms(&before, &after)?;
        if d != Some(old_isha) {
            return Err(format!("S2 deadline {d:?}, want {old_isha}"));
        }
        if changed_count(&before, &after) != 2 {
            return Err(format!("S2 changed {}, want 2", changed_count(&before, &after)));
        }
        if after.alarms.len() != before.alarms.len() {
            return Err("S2: a correction added or lost an alarm".into());
        }
        Ok(())
    })());

    // S3. A second Fajr jamaat (ordinal 2) and only the kinds asked for.
    let m3 = db.mosque("Asia/Dhaka")?;
    db.slot(&m3, "2026-03-10", None, &[("fajr", 1, "05:00", 0), ("fajr", 2, "05:45", 0), ("isha", 1, "19:45", 0)])?;
    let p3 = plan_of(conn, &m3, &["fajr"], 0, early, "2026-03-10", "2026-03-10")?;
    add("second jamaat", "R5 R7", expect("S3", rows(&p3), &[("2026-03-10", "fajr", 1, "2026-03-09T23:00"), ("2026-03-10", "fajr", 2, "2026-03-09T23:45")]));

    // S4. Isha after midnight in London summer (BST, UTC+1): day offset 1 is the next local day.
    let ldn = db.mosque("Europe/London")?;
    db.slot(&ldn, "2026-06-20", Some("2026-06-20"), &[("isha", 1, "00:30", 1)])?;
    let p4 = plan_of(conn, &ldn, ALL, 0, early, "2026-06-19", "2026-06-21")?;
    add("Isha after midnight", "R8", expect("S4", rows(&p4), &[("2026-06-20", "isha", 1, "2026-06-20T23:30")]));

    // S4b. Isha after midnight that lands in London's spring gap (2026-03-29, 01:00 GMT to
    // 02:00 BST): local 01:30 does not occur, read with the offset before (UTC+0).
    let ldn2 = db.mosque("Europe/London")?;
    db.slot(&ldn2, "2026-03-28", Some("2026-03-28"), &[("isha", 1, "01:30", 1)])?;
    let p4b = plan_of(conn, &ldn2, ALL, 0, early, "2026-03-28", "2026-03-28")?;
    add("Isha after midnight in a gap", "R8 R9", expect("S4b", rows(&p4b), &[("2026-03-28", "isha", 1, "2026-03-29T01:30")]));

    // S5. An end date ends its slot and does not bring back the older slot.
    let m5 = db.mosque("Asia/Dhaka")?;
    db.slot(&m5, "2026-03-01", None, &[("fajr", 1, "05:10", 0)])?;
    db.slot(&m5, "2026-03-10", Some("2026-03-11"), &[("fajr", 1, "05:00", 0)])?;
    let p5 = plan_of(conn, &m5, ALL, 0, early, "2026-03-09", "2026-03-12")?;
    add("end date does not reactivate", "R1", expect("S5", rows(&p5), &[
        ("2026-03-09", "fajr", 1, "2026-03-08T23:10"), ("2026-03-10", "fajr", 1, "2026-03-09T23:00"), ("2026-03-11", "fajr", 1, "2026-03-10T23:00"),
    ]));

    // S6. A cancelled slot is not effective; the previous slot continues.
    let m6 = db.mosque("Asia/Dhaka")?;
    db.slot(&m6, "2026-03-01", None, &[("fajr", 1, "05:10", 0)])?;
    let (c6, _) = db.slot(&m6, "2026-03-15", None, &[("fajr", 1, "05:30", 0)])?;
    // Cancelled both ways (O2 is open): the status, and a current revision of kind cancellation.
    let c6rev: Vec<u8> = conn.query_row("SELECT current_revision_id FROM schedule_slot WHERE id = ?1", [&c6], |r| r.get(0)).map_err(e)?;
    let cancel = db.revision(&c6, Some(&c6rev), "cancellation", None, &[])?;
    conn.execute("UPDATE schedule_slot SET current_revision_id = ?2, status = 'cancelled' WHERE id = ?1", params![c6, cancel]).map_err(e)?;
    let p6 = plan_of(conn, &m6, ALL, 0, early, "2026-03-15", "2026-03-15")?;
    add("cancellation", "R1 R13", expect("S6", rows(&p6), &[("2026-03-15", "fajr", 1, "2026-03-14T23:10")]));

    // S7. No row, no ring: a revision without Asr gives no Asr alarm.
    let m7 = db.mosque("Asia/Dhaka")?;
    db.slot(&m7, "2026-03-10", None, &[("fajr", 1, "05:00", 0)])?;
    let p7 = plan_of(conn, &m7, ALL, 0, early, "2026-03-10", "2026-03-10")?;
    add("missing time", "R6", expect("S7", rows(&p7), &[("2026-03-10", "fajr", 1, "2026-03-09T23:00")]));

    // S8. New York: 02:30 on 2026-03-08 is in the gap (EST to EDT) and is read with EST
    // (UTC-5); 01:30 on 2026-11-01 occurs twice and is the first (EDT, UTC-4).
    let ny = db.mosque("America/New_York")?;
    db.slot(&ny, "2026-03-08", Some("2026-03-08"), &[("fajr", 1, "02:30", 0)])?;
    db.slot(&ny, "2026-11-01", Some("2026-11-01"), &[("fajr", 1, "01:30", 0)])?;
    let p8 = plan_of(conn, &ny, ALL, 0, early, "2026-03-08", "2026-11-01")?;
    add("New York gap and fold", "R9", expect("S8", rows(&p8), &[("2026-03-08", "fajr", 1, "2026-03-08T07:30"), ("2026-11-01", "fajr", 1, "2026-11-01T05:30")]));

    // S9. Lord Howe moves by half an hour (UTC+10:30 and +11): 02:15 on 2026-10-04 is in the
    // gap (read with +10:30), 01:45 on 2026-04-05 occurs twice (first, +11).
    let lh = db.mosque("Australia/Lord_Howe")?;
    db.slot(&lh, "2026-10-04", Some("2026-10-04"), &[("fajr", 1, "02:15", 0)])?;
    db.slot(&lh, "2026-04-05", Some("2026-04-05"), &[("fajr", 1, "01:45", 0)])?;
    let p9 = plan_of(conn, &lh, ALL, 0, early, "2026-04-05", "2026-10-04")?;
    add("Lord Howe half-hour change", "R9", expect("S9", rows(&p9), &[("2026-04-05", "fajr", 1, "2026-04-04T14:45"), ("2026-10-04", "fajr", 1, "2026-10-03T15:45")]));

    // S10. Chatham (UTC+12:45 and +13:45): 03:00 on 2026-09-27 is in the gap (+12:45), 03:00 on
    // 2026-04-05 occurs twice (first, +13:45).
    let ch = db.mosque("Pacific/Chatham")?;
    db.slot(&ch, "2026-09-27", Some("2026-09-27"), &[("fajr", 1, "03:00", 0)])?;
    db.slot(&ch, "2026-04-05", Some("2026-04-05"), &[("fajr", 1, "03:00", 0)])?;
    let p10 = plan_of(conn, &ch, ALL, 0, early, "2026-04-05", "2026-09-27")?;
    add("Chatham quarter-hour zone", "R9", expect("S10", rows(&p10), &[("2026-04-05", "fajr", 1, "2026-04-04T13:15"), ("2026-09-27", "fajr", 1, "2026-09-26T14:15")]));

    // S11. Never late: a jamaat whose instant has passed has no alarm; one whose alarm time has
    // passed but whose instant is ahead still has it.
    let at_asr = utc_ms("2026-03-10T10:30");
    let p11a = plan_of(conn, &m3, &["isha"], 900, utc_ms("2026-03-10T13:45"), "2026-03-10", "2026-03-10")?;
    let p11b = plan_of(conn, &m3, &["isha"], 900, utc_ms("2026-03-10T13:40"), "2026-03-10", "2026-03-10")?;
    let _ = at_asr;
    add("never late", "R12", if p11a.alarms.is_empty() && p11b.alarms.len() == 1 { Ok(()) } else { Err(format!("S11: {} and {} alarms", p11a.alarms.len(), p11b.alarms.len())) });

    // S12. The SQL window query agrees with the verified plan for every mosque above: ended
    // slots, cancelled slots, day offsets, gaps and repeats, half- and quarter-hour zones.
    let cases: Vec<(&Vec<u8>, &str, &str, &str)> = vec![
        (&dhaka, "Asia/Dhaka", "2026-03-08", "2026-03-13"), (&m3, "Asia/Dhaka", "2026-03-09", "2026-03-11"),
        (&ldn, "Europe/London", "2026-06-18", "2026-06-22"), (&ldn2, "Europe/London", "2026-03-27", "2026-03-30"),
        (&m5, "Asia/Dhaka", "2026-03-08", "2026-03-13"), (&m6, "Asia/Dhaka", "2026-03-13", "2026-03-17"),
        (&m7, "Asia/Dhaka", "2026-03-09", "2026-03-11"), (&ny, "America/New_York", "2026-03-07", "2026-03-09"),
        (&ny, "America/New_York", "2026-10-31", "2026-11-02"), (&lh, "Australia/Lord_Howe", "2026-04-04", "2026-04-06"),
        (&lh, "Australia/Lord_Howe", "2026-10-03", "2026-10-05"), (&ch, "Pacific/Chatham", "2026-04-04", "2026-04-06"),
        (&ch, "Pacific/Chatham", "2026-09-26", "2026-09-28"),
    ];
    let mut window_problems = Vec::new();
    let mut window_rows = 0;
    for (m, z, first, last) in &cases {
        let sql = window(conn, m, z, first, last, i64::MIN / 2, i64::MAX / 2)?;
        let core = plan_of(conn, m, ALL, 0, early, first, last)?;
        let mut core_rows: Vec<(String, String, u8, i64)> =
            core.alarms.iter().map(|a| (date_text(a.day), core.kinds[a.kind as usize].clone(), a.ordinal, a.instant)).collect();
        let mut sql_sorted = sql.clone();
        core_rows.sort();
        sql_sorted.sort();
        window_rows += core_rows.len();
        if core_rows != sql_sorted {
            window_problems.push(format!("{z} {first}..{last}: sql {sql_sorted:?} core {core_rows:?}"));
        }
    }
    add("SQL window equals the plan, every mosque", "R1 R2 R8 R9 R13", if window_problems.is_empty() && window_rows > 0 { Ok(()) } else { Err(window_problems.join("; ")) });

    // S13. Who must hear: the followers of the mosque, by its index.
    let a1 = hex(&uid(0xa, 1));
    let a2 = hex(&uid(0xa, 2));
    for (i, a) in [&a1, &a2].iter().enumerate() {
        let fid = db.id();
        conn.execute("INSERT INTO community_follow (id, actor_id, mosque_id, created_at) VALUES (?1, ?2, ?3, ?4)", params![fid, a, dhaka, 1000 + i as i64])
            .map_err(e)?;
    }
    let mut st = conn.prepare(FOLLOWERS_SQL).map_err(e)?;
    let who: Vec<Vec<u8>> = st.query_map([&dhaka], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let plan_text: String = conn
        .prepare(&format!("EXPLAIN QUERY PLAN {FOLLOWERS_SQL}"))
        .map_err(e)?
        .query_map([&dhaka], |r| r.get::<_, String>(3))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?
        .join("; ");
    add("who must hear", "R11", if who == vec![a1.clone(), a2.clone()] && plan_text.contains("community_follow_mosque_actor_ix") { Ok(()) } else { Err(format!("S13: {} rows, plan {plan_text}", who.len())) });

    // S14. A mosque whose zone is misspelt is found; a notice row keeps its deadline.
    let bad = db.mosque("Asia/Dhka")?;
    let unknown = mosques_with_unknown_zone(conn)?;
    let ev = db.id();
    conn.execute(
        "INSERT INTO platform_domain_event (id, aggregate_type, aggregate_id, sequence, type, payload, occurred_at) VALUES (?1, 'schedule', ?2, 1, 'schedule.revised', '{}', 1000)",
        params![ev, dhaka],
    )
    .map_err(e)?;
    let pos: i64 = conn.query_row("SELECT position FROM platform_domain_event WHERE id = ?1", [&ev], |r| r.get(0)).map_err(e)?;
    let version = tz_version();
    conn.execute(
        "INSERT INTO reminder_notice (event_position, mosque_id, first_day, last_day, changed, deadline_at, tz_version, sent_at, created_at) VALUES (?1, ?2, '2026-03-10', '2026-03-11', 2, ?3, ?4, ?5, 1000)",
        params![pos, dhaka, old_isha, version, old_isha + 60_000],
    )
    .map_err(e)?;
    let late: i64 = conn
        .query_row("SELECT count(*) FROM reminder_notice WHERE deadline_at IS NOT NULL AND (sent_at IS NULL OR sent_at > deadline_at)", [], |r| r.get(0))
        .map_err(e)?;
    let refused = conn
        .execute(
            "INSERT INTO reminder_notice (event_position, mosque_id, first_day, last_day, changed, deadline_at, tz_version, created_at) VALUES (?1, ?2, '2026-03-10', '2026-03-11', 1, NULL, ?3, 1000)",
            params![pos + 1000, dhaka, version],
        )
        .is_err();
    add("unknown zone, late notice", "R10 R11", if unknown.len() == 1 && unknown[0].0 == bad && late == 1 && refused { Ok(()) } else { Err(format!("S14: unknown {} late {late} refused {refused}", unknown.len())) });

    // S16. The consumer rebuilds the plan before a change from stored rows alone (the earlier
    // revision is permanent) and finds the same deadline as a plan taken before the write.
    let now = utc_ms("2026-03-09T12:00");
    let today = "2026-03-09";
    let until = date_text(day_number(today).unwrap_or(0) + MAX_PLAN_DAYS - 1);
    let m16 = db.mosque("Asia/Dhaka")?;
    let (s16, r16) = db.slot(&m16, "2026-03-01", None, &[("fajr", 1, "05:00", 0), ("isha", 1, "19:45", 0)])?;
    let before16 = plan_of(conn, &m16, ALL, MAX_LEAD_S, now, today, &until)?;
    let r16b = db.correct(&s16, &r16, &[("fajr", 1, "05:00", 0), ("isha", 1, "20:15", 0)])?;
    let after16 = plan_of(conn, &m16, ALL, MAX_LEAD_S, now, today, &until)?;
    let want16 = notice_deadline_ms(&before16, &after16)?;
    let pos16 = db.event(&m16, "schedule.revised", &s16, Some(&r16), now)?;
    let n16 = handle_event(conn, pos16, now)?;
    let _ = r16b;
    add("consumer: correction rebuilt from stored rows", "R11", if n16.deadline_ms == want16 && want16.is_some() && n16.changed == changed_count(&before16, &after16) && n16.first_day == "2026-03-08" { Ok(()) } else { Err(format!("S16: consumer {:?}/{} want {want16:?}/{}", n16.deadline_ms, n16.changed, changed_count(&before16, &after16))) });

    // S17. The same for a cancellation (status and a cancellation revision, O2 open).
    let m17 = db.mosque("Asia/Dhaka")?;
    db.slot(&m17, "2026-03-01", None, &[("fajr", 1, "05:10", 0)])?;
    let (s17, r17) = db.slot(&m17, "2026-03-10", None, &[("fajr", 1, "05:30", 0)])?;
    let before17 = plan_of(conn, &m17, ALL, MAX_LEAD_S, now, today, &until)?;
    let c17 = db.revision(&s17, Some(&r17), "cancellation", None, &[])?;
    conn.execute("UPDATE schedule_slot SET current_revision_id = ?2, status = 'cancelled' WHERE id = ?1", params![s17, c17]).map_err(e)?;
    let after17 = plan_of(conn, &m17, ALL, MAX_LEAD_S, now, today, &until)?;
    let want17 = notice_deadline_ms(&before17, &after17)?;
    let pos17 = db.event(&m17, "schedule.cancelled", &s17, None, now)?;
    let n17 = handle_event(conn, pos17, now)?;
    add("consumer: cancellation rebuilt from stored rows", "R11 R13", if n17.deadline_ms == want17 && want17 == Some(utc_ms("2026-03-09T23:30") - MAX_LEAD_S * 1000) { Ok(()) } else { Err(format!("S17: consumer {:?} want {want17:?}", n17.deadline_ms)) });

    // S18. The consumer runs again for the same event (the delivery lifecycle retries): it returns
    // the stored notice, and a consumer that runs hours late does not move the deadline.
    let again = handle_event(conn, pos16, now + 6 * 3_600_000)?;
    add("consumer: a retry returns the stored notice", "R11", if again.deadline_ms == n16.deadline_ms && again.changed == n16.changed { Ok(()) } else { Err(format!("S18: {:?} against {:?}", again.deadline_ms, n16.deadline_ms)) });

    // S19. A new slot (the commonest change): the change replaces the older slot's times from
    // its start; the deadline is the first replaced alarm (05:10 on the 12th, 60 min before).
    let m19 = db.mosque("Asia/Dhaka")?;
    db.slot(&m19, "2026-03-01", None, &[("fajr", 1, "05:10", 0)])?;
    let (s19, _) = db.slot(&m19, "2026-03-12", None, &[("fajr", 1, "05:00", 0)])?;
    let pos19 = db.event(&m19, "schedule.revised", &s19, None, now)?;
    let n19 = handle_event(conn, pos19, now)?;
    add("consumer: a new slot", "R1 R11", if n19.deadline_ms == Some(utc_ms("2026-03-11T23:10") - MAX_LEAD_S * 1000) && n19.changed > 0 { Ok(()) } else { Err(format!("S19: {:?}, {} changed", n19.deadline_ms, n19.changed)) });

    // S20. Isha 00:30 with day offset 1 in London summer, corrected to 00:45 at 00:10 local on
    // the next day (23:10Z): the occurrence belongs to yesterday's date and rings today, so the
    // consumer's range starts yesterday. Deadline: 00:30 BST is 23:30Z, 60 min before is 22:30Z,
    // already past: an inherent late notice, counted as one.
    let m20 = db.mosque("Europe/London")?;
    let (s20, r20) = db.slot(&m20, "2026-06-19", None, &[("isha", 1, "00:30", 1)])?;
    db.correct(&s20, &r20, &[("isha", 1, "00:45", 1)])?;
    let at20 = utc_ms("2026-06-20T23:10");
    let pos20 = db.event(&m20, "schedule.revised", &s20, Some(&r20), at20)?;
    let n20 = handle_event(conn, pos20, at20)?;
    add("consumer: Isha after midnight, corrected after midnight", "R8 R11", if n20.deadline_ms == Some(utc_ms("2026-06-20T22:30")) && n20.first_day == "2026-06-20" { Ok(()) } else { Err(format!("S20: {:?}, first day {}", n20.deadline_ms, n20.first_day)) });

    // S15. The two readings of O1 and O2 agree on every slot written here, and the schema
    // accepts a slot on which they disagree: nothing but the command keeps them equal.
    let agreed = slot_disagreements(conn)?;
    let m15 = db.mosque("Asia/Dhaka")?;
    let (s15, _) = db.slot(&m15, "2026-03-10", None, &[("fajr", 1, "05:00", 0)])?;
    let accepted = conn.execute("UPDATE schedule_slot SET end_date = '2026-03-12' WHERE id = ?1", [&s15]).map_err(e)? == 1;
    let after15 = slot_disagreements(conn)?;
    add("O1 and O2: the schema does not tie the two readings", "R1 R13", if agreed == 0 && accepted && after15 == 1 { Ok(()) } else { Err(format!("S15: agreed {agreed}, accepted {accepted}, after {after15}")) });
    Ok(out)
}

/// Every alarm check, as model results of the report.
pub fn run(schema: &str, later: &str) -> Result<Vec<crate::models::ModelResult>, String> {
    use crate::models::ModelResult;
    let mut conn = crate::build(schema, Some(later))?;
    let mut out = Vec::new();
    let (stored, refused) = load_all(&mut conn)?;
    out.push(ModelResult {
        name: "every tz zone through the verified loader",
        objects: "platform_time_zone, platform_time_zone_period, zone.rs zone_ok_exec",
        result: if refused.is_empty() && stored > 0 { Ok(stored) } else { Err(format!("{stored} stored, refused: {}", refused.join(", "))) },
    });
    let rows = matrix(&conn)?;
    let bad: Vec<String> = rows.iter().filter(|r| !agree(r)).take(5).map(|r| format!("{} {}: core {} sql {:?} jiff {}", r.zone, r.local, r.core, r.sql, r.jiff)).collect();
    out.push(ModelResult {
        name: "clock-change matrix: verified reading, SQL and jiff agree",
        objects: "zone.rs resolve_exec, RESOLVE_SQL, platform_time_zone_period",
        result: if bad.is_empty() && !rows.is_empty() { Ok(rows.len()) } else { Err(bad.join("; ")) },
    });
    out.push(ModelResult {
        name: "proptest: local times 1900 to 2100 in every zone",
        objects: "zone.rs resolve_exec, RESOLVE_SQL",
        result: property(&conn, 20_000),
    });
    let rp = replay(&conn, 200, 900, MAX_LEAD_S, &[0, 60, 900, 3600, 21_600], 5000)?;
    // A phone whose lead is longer than the server's: on-time notices no longer protect it.
    let inverse = replay(&conn, 200, MAX_LEAD_S, 900, &[900], 20_000)?;
    if std::env::var_os("MASJIDUNA_REPLAY_REPORT").is_some() {
        for (d, n, ok, bad, late) in &rp {
            eprintln!("replay delay {d} s: {n} edits, {late} notices late, stale rings: {ok} with the notice by its deadline, {bad} with it late");
        }
        for (d, n, ok, bad, late) in &inverse {
            eprintln!("replay, phone lead 60 min over server lead 15 min, delay {d} s: {n} edits, {late} late, stale rings: {ok} on time, {bad} late");
        }
    }
    let sound = rp.iter().all(|r| r.2 == 0);
    let sensitive = rp.iter().any(|r| r.3 > 0) && inverse.iter().any(|r| r.2 > 0);
    out.push(ModelResult {
        name: "synthetic replay: no stale ring when the notice meets its deadline",
        objects: "reminder.rs plan_exec, notice_deadline_exec; synthetic edits, not the legacy history",
        result: if sound && sensitive { Ok(rp.iter().map(|r| r.1 as usize).sum()) } else { Err(format!("{rp:?}")) },
    });
    out.push(ModelResult {
        name: "day numbers and dates against the engine, 1900 to 2100",
        objects: "ports reminder day_number, date_text; SQLite date(), unixepoch()",
        result: days_against_engine(&conn),
    });
    for s in scenarios(&conn)? {
        out.push(ModelResult { name: s.name, objects: s.rule, result: s.result.map(|_| 1) });
    }
    Ok(out)
}

/// Synthetic replay (not the legacy history: that lives only in production and was not read).
/// Edits shaped like the legacy app's: a time is changed and applies at once, to every day.
/// A phone keeps the plan it made at its last sync (lead 15 min); the server takes the
/// deadline from plans with the longest lead (60 min); the phone learns the change after a
/// delay. A stale ring is an alarm of the phone's old plan that rings after the edit and before
/// the phone learns it, for an occurrence the edit moved or removed.
/// Returns (edits, stale rings when the notice arrived by its deadline, stale rings when late,
/// late notices) per delay.
pub fn replay(conn: &Connection, edits: u32, phone_lead: i64, server_lead: i64, delays: &[i64], base: u32) -> Result<Vec<(i64, u32, usize, usize, usize)>, String> {
    let mut db = Db { conn, n: base };
    let mut out = Vec::new();
    for &delay in delays {
        let m = db.mosque("Asia/Dhaka")?;
        let mut times = vec![("fajr", 1, 300i64), ("dhuhr", 1, 795), ("asr", 1, 990), ("maghrib", 1, 1090), ("isha", 1, 1185)];
        let as_rows = |t: &Vec<(&'static str, i64, i64)>| -> Vec<(String, i64, String, i64)> {
            t.iter().map(|(k, o, mi)| (k.to_string(), *o, format!("{:02}:{:02}", mi / 60, mi % 60), 0)).collect()
        };
        let rows0 = as_rows(&times);
        let refs: Vec<(&str, i64, &str, i64)> = rows0.iter().map(|(k, o, h, d)| (k.as_str(), *o, h.as_str(), *d)).collect();
        let (slot, mut rev) = db.slot(&m, "2026-03-01", None, &refs)?;
        let mut rng = 0x2545_f491_4f6c_dd1du64 ^ delay as u64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        let (mut on_time_stale, mut late_stale, mut late) = (0usize, 0usize, 0usize);
        for _ in 0..edits {
            // The edit happens at a random minute of March 2026 (Dhaka time).
            let tau_ms = utc_ms("2026-03-01T00:00") + (next() % (30 * 1440)) as i64 * 60_000;
            let first = masjiduna_ports::reminder::date_text((tau_ms / 1000 + 21_600).div_euclid(86_400));
            let last = masjiduna_ports::reminder::date_text((tau_ms / 1000 + 21_600).div_euclid(86_400) + 13);
            let phone_old = plan_of(conn, &m, ALL, phone_lead, tau_ms, &first, &last)?;
            let server_old = plan_of(conn, &m, ALL, server_lead, tau_ms, &first, &last)?;
            let k = (next() % times.len() as u64) as usize;
            let shift = (next() % 51) as i64 - 25;
            times[k].2 = (times[k].2 + if shift == 0 { 5 } else { shift }).clamp(0, 1439);
            let rows = as_rows(&times);
            let refs: Vec<(&str, i64, &str, i64)> = rows.iter().map(|(k, o, h, d)| (k.as_str(), *o, h.as_str(), *d)).collect();
            rev = db.correct(&slot, &rev, &refs)?;
            let server_new = plan_of(conn, &m, ALL, server_lead, tau_ms, &first, &last)?;
            let phone_new = plan_of(conn, &m, ALL, phone_lead, tau_ms, &first, &last)?;
            let deadline = notice_deadline_ms(&server_old, &server_new)?;
            let learned = tau_ms + delay * 1000;
            let stale = phone_old
                .alarms
                .iter()
                .filter(|a| a.at * 1000 >= tau_ms && a.at * 1000 < learned)
                .filter(|a| !phone_new.alarms.iter().any(|b| b.day == a.day && b.kind == a.kind && b.ordinal == a.ordinal && b.instant == a.instant))
                .count();
            let on_time = deadline.map(|d| learned <= d).unwrap_or(true);
            if on_time {
                on_time_stale += stale;
            } else {
                late += 1;
                late_stale += stale;
            }
        }
        out.push((delay, edits, on_time_stale, late_stale, late));
    }
    Ok(out)
}

/// `day_number` and `date_text` (hand-written, not verified) against the engine's own calendar,
/// for every day from 1900-01-01 to 2100-12-31.
pub fn days_against_engine(conn: &Connection) -> Result<usize, String> {
    let mut st = conn
        .prepare(
            "WITH RECURSIVE d(n) AS (SELECT -25567 UNION ALL SELECT n + 1 FROM d WHERE n < 47846)
             SELECT n, date(n * 86400, 'unixepoch'), unixepoch(date(n * 86400, 'unixepoch')) / 86400 FROM d",
        )
        .map_err(e)?;
    let rows: Vec<(i64, String, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for (n, s, back) in &rows {
        if date_text(*n) != *s || day_number(s) != Some(*back) || *back != *n {
            return Err(format!("day {n}: engine {s}, date_text {}, day_number {:?}", date_text(*n), day_number(s)));
        }
    }
    Ok(rows.len())
}
