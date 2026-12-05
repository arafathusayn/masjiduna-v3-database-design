// SPDX-License-Identifier: AGPL-3.0-only
//! The SQLite side of the reminder ports, and the tz loader.
//!
//! - `SqliteZoneSource` reads a zone's current rows of `platform_time_zone_period`.
//! - `SqliteScheduleSource` reads a mosque's slots and the time rows of their current revisions.
//! - `load_zone` reads a zone from the tz database embedded by `jiff-tzdb` (pinned by
//!   `Cargo.lock`), checks it with the verified `zone_ok_exec`, and stores it as the zone's
//!   current rows.
//!
//! Open decisions O1 and O2 of `jamaat-alarms.md` are not settled by the spec. Until the owner
//! settles them, this adapter reads a slot as cancelled when its status is `cancelled` or its
//! current revision is of kind `cancellation`, and reads its end from `schedule_slot.end_date`.
//! `slot_disagreements` lists the slots for which the other reading would differ.
use masjiduna_core::reminder::{Slot, Time};
use masjiduna_core::zone::{zone_ok_exec, Zone};
use masjiduna_ports::ids::MosqueId;
use masjiduna_ports::reminder::{day_number, LoadedSchedule, LoadedZone, ScheduleSource, ZoneSource};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

/// Periods are stored up to this instant (2101-01-01T00:00:00Z); the last stored period runs on
/// without an end. Plans and notices are exact for instants before it.
pub const HORIZON_S: i64 = 4_133_980_800;

pub struct SqliteZoneSource<'c> {
    pub conn: &'c Connection,
}

impl ZoneSource for SqliteZoneSource<'_> {
    fn zone(&mut self, name: &str) -> Result<LoadedZone, String> {
        let mut st = self
            .conn
            .prepare(
                "SELECT tz_version, starts_at, offset_s FROM platform_time_zone_period
                 WHERE zone = ?1 AND until IS NULL ORDER BY starts_at IS NOT NULL, starts_at",
            )
            .map_err(e)?;
        let rows: Vec<(String, Option<i64>, i64)> = st
            .query_map([name], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(e)?
            .collect::<Result<_, _>>()
            .map_err(e)?;
        let Some(first) = rows.first() else {
            return Err(format!("no current periods for zone {name}"));
        };
        if first.1.is_some() {
            return Err(format!("zone {name}: the first period has a start"));
        }
        let version = first.0.clone();
        let mut zone = Zone { initial: first.2, ats: Vec::new(), offs: Vec::new() };
        for (v, starts, off) in &rows[1..] {
            if *v != version {
                return Err(format!("zone {name}: current rows from two tz versions"));
            }
            let s = starts.ok_or_else(|| format!("zone {name}: two periods without a start"))?;
            zone.ats.push(s.div_euclid(1000));
            zone.offs.push(*off);
        }
        if !zone_ok_exec(&zone) {
            return Err(format!("zone {name} ({version}) breaks the conditions of zone.rs"));
        }
        Ok(LoadedZone { name: name.to_string(), tz_version: version, zone })
    }
}

pub struct SqliteScheduleSource<'c> {
    pub conn: &'c Connection,
}

impl ScheduleSource for SqliteScheduleSource<'_> {
    fn schedule(&mut self, mosque: &MosqueId) -> Result<LoadedSchedule, String> {
        load_schedule(self.conn, mosque, None)
    }
}

/// What one slot was before a change, as the change's event says (section 11 payload,
/// identifiers only): `{"slot": <uuid>, "previous_revision": <uuid or null>}` for
/// `schedule.revised`, `{"slot": <uuid>}` for `schedule.cancelled`. Revisions are permanent, so
/// the slot's earlier revision is still stored. A slot's own `end_date` keeps no history, so a
/// change of it alone cannot be rebuilt (open decision O1).
pub enum Before {
    /// The slot pointed at this revision.
    Revision(Vec<u8>),
    /// The change added the slot.
    Absent,
    /// The change cancelled the slot; before, it was not cancelled.
    NotCancelled,
}

/// The mosque's schedule; with `patch`, as it was before the change to that slot.
pub fn load_schedule(conn: &Connection, mosque: &MosqueId, patch: Option<(&[u8], &Before)>) -> Result<LoadedSchedule, String> {
    {
        let id = mosque.0 .0.to_vec();
        let timezone: String = conn
            .query_row("SELECT timezone FROM directory_mosque WHERE id = ?1", [&id], |r| r.get(0))
            .optional()
            .map_err(e)?
            .ok_or("no such mosque")?;
        let mut st = conn.prepare("SELECT code FROM schedule_time_kind ORDER BY code").map_err(e)?;
        let kinds: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        if kinds.len() > 256 {
            return Err("more than 256 time kinds".into());
        }
        let kind_of: HashMap<&str, u8> = kinds.iter().enumerate().map(|(i, k)| (k.as_str(), i as u8)).collect();
        let mut st = conn
            .prepare(
                "SELECT s.effective_date, s.end_date, s.status, r.kind, s.current_revision_id, s.id
                 FROM schedule_slot AS s JOIN schedule_revision AS r ON r.id = s.current_revision_id
                 WHERE s.mosque_id = ?1 ORDER BY s.effective_date",
            )
            .map_err(e)?;
        type Row = (String, Option<String>, String, String, Vec<u8>, Vec<u8>);
        let all: Vec<Row> = st
            .query_map([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            .map_err(e)?
            .collect::<Result<_, _>>()
            .map_err(e)?;
        let mut rows: Vec<(String, Option<String>, String, String, Vec<u8>)> = Vec::new();
        for (start, end, status, rkind, rev, sid) in all {
            match patch {
                Some((slot, before)) if slot == sid.as_slice() => match before {
                    Before::Absent => {}
                    Before::NotCancelled => {
                        // Cancelled by status alone, the current revision held the times; cancelled
                        // by a revision of kind cancellation, its predecessor held them (O2).
                        let held = if rkind == "cancellation" {
                            conn.query_row("SELECT predecessor_id FROM schedule_revision WHERE id = ?1", [&rev], |r| r.get::<_, Option<Vec<u8>>>(0))
                                .map_err(e)?
                                .ok_or("a cancellation revision without a predecessor")?
                        } else {
                            rev
                        };
                        rows.push((start, end, "active".into(), "times".into(), held));
                    }
                    Before::Revision(prev) => {
                        let (pkind, pslot): (String, Vec<u8>) = conn
                            .query_row("SELECT kind, slot_id FROM schedule_revision WHERE id = ?1", [prev], |r| Ok((r.get(0)?, r.get(1)?)))
                            .map_err(e)?;
                        if pslot != sid {
                            return Err("the previous revision belongs to another slot".into());
                        }
                        rows.push((start, end, status, pkind, prev.clone()));
                    }
                },
                _ => rows.push((start, end, status, rkind, rev)),
            }
        }
        let mut slots = Vec::new();
        let mut times = Vec::new();
        let mut tq = conn
            .prepare("SELECT kind, ordinal, minute, day_offset FROM schedule_revision_time WHERE revision_id = ?1")
            .map_err(e)?;
        for (n, (start, end, status, rkind, rev)) in rows.iter().enumerate() {
            let start = day_number(start).ok_or("bad effective_date")?;
            let end = match end {
                Some(x) => Some(day_number(x).ok_or("bad end_date")?),
                None => None,
            };
            let cancelled = status == "cancelled" || rkind == "cancellation";
            slots.push(Slot { start, end, cancelled, rev: n as u64 });
            let ts: Vec<(String, i64, i64, i64)> = tq
                .query_map([rev], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .map_err(e)?
                .collect::<Result<_, _>>()
                .map_err(e)?;
            for (kind, ordinal, minute, day_offset) in ts {
                let kind = *kind_of.get(kind.as_str()).ok_or("unknown time kind")?;
                let ordinal = u8::try_from(ordinal).map_err(|_| "ordinal above 255")?;
                let minute = u16::try_from(minute).map_err(|_| "minute out of range")?;
                let day_offset = u8::try_from(day_offset).map_err(|_| "day offset out of range")?;
                times.push(Time { rev: n as u64, kind, ordinal, minute, day_offset });
            }
        }
        Ok(LoadedSchedule { timezone, kinds, slots, times })
    }
}

/// What the reminder consumer wrote for one event.
pub struct Notice {
    pub mosque: Vec<u8>,
    pub first_day: String,
    pub last_day: String,
    pub changed: usize,
    pub deadline_ms: Option<i64>,
    pub tz_version: String,
}

/// The reminder consumer's step for one `schedule.revised` or `schedule.cancelled` event: the
/// mosque's plans before and after the change, the verified deadline, and the `reminder_notice`
/// row, written with `sent_at` NULL. Sending the push is the caller's; it sets `sent_at` when the
/// push service accepts the notice.
///
/// - The plans are taken at the event's `occurred_at`, not when the consumer runs, so a consumer
///   that runs late cannot move the deadline later and hide a late notice.
/// - They cover the mosque's local yesterday (an occurrence with day offset 1 rings today) and
///   `MAX_PLAN_DAYS` days from today, with every kind and the longest lead `MAX_LEAD_S`: every
///   range and lead a phone may hold.
/// - The plan after the change reads the current rows. When two changes of a mosque come close
///   together, the first notice is judged against the second's result too; its deadline is then
///   no later than it would be against its own.
/// - A second call for the same event (the delivery lifecycle retries) returns the stored row.
pub fn handle_event(conn: &Connection, position: i64, now_ms: i64) -> Result<Notice, String> {
    use masjiduna_ports::reminder::{changed_count, date_text, local_day, notice_deadline_ms, plan_loaded, Plan, Request, MAX_LEAD_S, MAX_PLAN_DAYS};
    type Stored = (Vec<u8>, String, String, i64, Option<i64>, String);
    let stored: Option<Stored> = conn
        .query_row(
            "SELECT mosque_id, first_day, last_day, changed, deadline_at, tz_version FROM reminder_notice WHERE event_position = ?1",
            [position],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()
        .map_err(e)?;
    if let Some((mosque, first_day, last_day, changed, deadline_ms, tz_version)) = stored {
        return Ok(Notice { mosque, first_day, last_day, changed: changed as usize, deadline_ms, tz_version });
    }
    type Ev = (Vec<u8>, String, Option<String>, Option<String>, i64);
    let (mosque, kind, slot, prev, occurred_at): Ev = conn
        .query_row(
            "SELECT aggregate_id, type, json_extract(payload, '$.slot'), json_extract(payload, '$.previous_revision'), occurred_at
             FROM platform_domain_event WHERE position = ?1",
            [position],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(e)?;
    let slot = masjiduna_ports::ids::Uuid::parse_text(&slot.ok_or("event without a slot")?).ok_or("bad slot id")?;
    let before = match kind.as_str() {
        "schedule.revised" => match prev {
            Some(p) => Before::Revision(masjiduna_ports::ids::Uuid::parse_text(&p).ok_or("bad revision id")?.0.to_vec()),
            None => Before::Absent,
        },
        "schedule.cancelled" => Before::NotCancelled,
        other => return Err(format!("not a schedule event: {other}")),
    };
    if mosque.len() != 16 {
        return Err("bad mosque id".into());
    }
    let mut b = [0u8; 16];
    b.copy_from_slice(&mosque);
    let mid = MosqueId(masjiduna_ports::ids::Uuid(b));
    let old = load_schedule(conn, &mid, Some((&slot.0, &before)))?;
    let new = load_schedule(conn, &mid, None)?;
    let zone = SqliteZoneSource { conn }.zone(&new.timezone)?;
    let today = local_day(&zone.zone, occurred_at);
    // Two requests, because one plan holds at most MAX_PLAN_DAYS days: yesterday, then the
    // phone's longest range from today.
    let ranges = [(today - 1, today - 1), (today, today + MAX_PLAN_DAYS - 1)];
    let both = |s: &LoadedSchedule| -> Result<Plan, String> {
        let mut out: Option<Plan> = None;
        for (a, b) in ranges {
            let req = Request { wanted: s.kinds.clone(), lead_s: MAX_LEAD_S, now_ms: occurred_at, first_day: a, last_day: b };
            let p = plan_loaded(s, &zone, &req)?;
            match &mut out {
                Some(o) => o.alarms.extend(p.alarms),
                None => out = Some(p),
            }
        }
        out.ok_or_else(|| "no plan".to_string())
    };
    let p_old = both(&old)?;
    let p_new = both(&new)?;
    let deadline_ms = notice_deadline_ms(&p_old, &p_new)?;
    let changed = changed_count(&p_old, &p_new);
    let n = Notice {
        mosque,
        first_day: date_text(today - 1),
        last_day: date_text(today + MAX_PLAN_DAYS - 1),
        changed,
        deadline_ms,
        tz_version: zone.tz_version.clone(),
    };
    conn.execute(
        "INSERT INTO reminder_notice (event_position, mosque_id, first_day, last_day, changed, deadline_at, tz_version, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![position, n.mosque, n.first_day, n.last_day, n.changed as i64, n.deadline_ms, n.tz_version, now_ms],
    )
    .map_err(e)?;
    Ok(n)
}

/// Slots whose two readings of O1 or O2 differ: the slot's end date against its current
/// revision's, or its status against its current revision's kind.
pub fn slot_disagreements(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT count(*) FROM schedule_slot AS s JOIN schedule_revision AS r ON r.id = s.current_revision_id
         WHERE s.end_date IS NOT r.end_date OR ((s.status = 'cancelled') <> (r.kind = 'cancellation'))",
        [],
        |r| r.get(0),
    )
    .map_err(e)
}

/// The tz database the loader reads: the one embedded by `jiff-tzdb`, whose version is pinned
/// by `Cargo.lock`. So every machine (a developer's, CI, the server) stores the same periods, and
/// a new tz release reaches the database only through a reviewed dependency update.
pub fn tz_version() -> &'static str {
    jiff_tzdb::VERSION
}

/// The names of every zone in that database, sorted.
pub fn zone_names() -> Vec<String> {
    let mut names: Vec<String> = jiff_tzdb::available().map(|n| n.to_string()).collect();
    names.sort();
    names.dedup();
    names
}

/// The periods of zone `name`, as stored rows: (starts_at in ms or None for the first period,
/// ends_at in ms or None for the last, offset in seconds).
pub fn read_periods(name: &str) -> Result<Vec<(Option<i64>, Option<i64>, i64)>, String> {
    let tz = jiff::tz::TimeZoneDatabase::bundled().get(name).map_err(|x| format!("{name}: {x}"))?;
    let first = tz.to_offset(jiff::Timestamp::MIN).seconds() as i64;
    let mut starts: Vec<(i64, i64)> = Vec::new();
    for t in tz.following(jiff::Timestamp::MIN) {
        let s = t.timestamp().as_second();
        if s >= HORIZON_S {
            break;
        }
        let off = t.offset().seconds() as i64;
        // jiff also reports changes of abbreviation or DST flag that keep the offset; they are
        // not a change of the clock, so they do not start a period.
        let prev = starts.last().map(|p| p.1).unwrap_or(first);
        if off != prev {
            starts.push((s, off));
        }
    }
    let mut rows = Vec::with_capacity(starts.len() + 1);
    rows.push((None, starts.first().map(|p| p.0 * 1000), first));
    for (i, (s, off)) in starts.iter().enumerate() {
        rows.push((Some(s * 1000), starts.get(i + 1).map(|p| p.0 * 1000), *off));
    }
    Ok(rows)
}

/// Stores zone `name` as its current rows, in one transaction: the old current rows are closed,
/// the new ones inserted. Refused, and nothing written, when the zone breaks the conditions of
/// zone.rs.
pub fn load_zone(conn: &mut Connection, name: &str, now_ms: i64) -> Result<usize, String> {
    let version = tz_version();
    let rows = read_periods(name)?;
    let zone = Zone {
        initial: rows[0].2,
        ats: rows[1..].iter().map(|r| r.0.unwrap_or(0) / 1000).collect(),
        offs: rows[1..].iter().map(|r| r.2).collect(),
    };
    if !zone_ok_exec(&zone) {
        return Err(format!("zone {name} ({version}) breaks the conditions of zone.rs; not stored"));
    }
    let tx = conn.transaction().map_err(e)?;
    let known: i64 = tx.query_row("SELECT count(*) FROM platform_time_zone WHERE name = ?1", [name], |r| r.get(0)).map_err(e)?;
    if known == 0 {
        tx.execute("INSERT INTO platform_time_zone (name, tz_version, created_at) VALUES (?1, ?2, ?3)", params![name, version, now_ms])
            .map_err(e)?;
    }
    tx.execute("UPDATE platform_time_zone_period SET until = ?2 WHERE zone = ?1 AND until IS NULL", params![name, now_ms])
        .map_err(e)?;
    {
        let mut ins = tx
            .prepare(
                "INSERT INTO platform_time_zone_period (zone, tz_version, starts_at, ends_at, offset_s, since)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )
            .map_err(e)?;
        for (s, en, off) in &rows {
            ins.execute(params![name, version, s, en, off, now_ms]).map_err(e)?;
        }
    }
    tx.commit().map_err(e)?;
    Ok(rows.len())
}

/// R10 on the old table: the mosques whose `timezone` is not a current name of
/// `platform_time_zone`. Every alarm of such a mosque would be computed in a wrong zone or not at
/// all, so the operator fixes each one.
pub fn mosques_with_unknown_zone(conn: &Connection) -> Result<Vec<(Vec<u8>, String)>, String> {
    let mut st = conn
        .prepare(
            "SELECT m.id, m.timezone FROM directory_mosque AS m
             WHERE NOT EXISTS (SELECT 1 FROM platform_time_zone AS z WHERE z.name = m.timezone AND z.retired_at IS NULL)
             ORDER BY m.id",
        )
        .map_err(e)?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    Ok(rows)
}
