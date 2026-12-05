// SPDX-License-Identifier: AGPL-3.0-only
//! The reminder ports: what the jamaat alarm plan needs from outside (a mosque's published
//! schedule and a time zone), and the two flows written once against them: the plan a phone
//! schedules, and the deadline of the notice for a change (`jamaat-alarms.md`).
//!
//! Every precondition of the verified plan is established here by a verified check of the core
//! (`zone_ok_exec`, `slots_ok_exec`, `times_ok_exec`) or by a bound written below; an input that
//! fails one is refused with an error, never planned.
use crate::ids::MosqueId;
use masjiduna_core::reminder::{
    notice_deadline_exec, plan_exec, slots_ok_exec, times_ok_exec, Alarm, Slot, Time, DAY_BOUND, DAY_S,
};
use masjiduna_core::zone::{zone_ok_exec, Zone};

/// The longest lead a phone may choose, and the longest plan (days) it may hold. The server
/// computes every notice deadline with exactly these, every kind and its range, so a phone
/// inside them never hears a stale alarm when its notice meets the deadline (a phone with a
/// longer lead or range could). Interim values: open decision O9 of `jamaat-alarms.md`.
pub const MAX_LEAD_S: i64 = 3_600;
pub const MAX_PLAN_DAYS: i64 = 60;

/// A zone as an adapter stores it, with the tz database version it was read from.
pub struct LoadedZone {
    pub name: String,
    pub tz_version: String,
    pub zone: Zone,
}

pub trait ZoneSource {
    fn zone(&mut self, name: &str) -> Result<LoadedZone, String>;
}

/// A mosque's schedule as plain values. `kinds[k]` is the code of time kind k (`Time.kind`).
/// Days are day numbers (days since 1970-01-01, local dates); `Slot.rev` and `Time.rev` are
/// small numbers the adapter gives each revision it read.
pub struct LoadedSchedule {
    pub timezone: String,
    pub kinds: Vec<String>,
    pub slots: Vec<Slot>,
    pub times: Vec<Time>,
}

pub trait ScheduleSource {
    fn schedule(&mut self, mosque: &MosqueId) -> Result<LoadedSchedule, String>;
}

/// What one listener asked for.
pub struct Request {
    /// The kind codes that ring (for example "fajr", "jummah").
    pub wanted: Vec<String>,
    /// Seconds before the jamaat; 0 to one day.
    pub lead_s: i64,
    pub now_ms: i64,
    /// The first and last local day of the plan, as day numbers, both included.
    pub first_day: i64,
    pub last_day: i64,
}

pub struct Plan {
    pub tz_version: String,
    pub kinds: Vec<String>,
    pub alarms: Vec<Alarm>,
}

/// The plan of one listener for one mosque (rules R1, R2, R5 to R9, R12; reminder.rs).
pub fn plan(
    schedules: &mut dyn ScheduleSource,
    zones: &mut dyn ZoneSource,
    mosque: &MosqueId,
    req: &Request,
) -> Result<Plan, String> {
    let s = schedules.schedule(mosque)?;
    let z = zones.zone(&s.timezone)?;
    plan_loaded(&s, &z, req)
}

/// The same plan from a schedule and a zone already loaded (the change consumer loads the
/// schedule before and after a change once each).
pub fn plan_loaded(s: &LoadedSchedule, z: &LoadedZone, req: &Request) -> Result<Plan, String> {
    if z.name != s.timezone {
        return Err(format!("zone {} given for a schedule in {}", z.name, s.timezone));
    }
    if !zone_ok_exec(&z.zone) {
        return Err(format!("zone {} ({}) breaks the conditions of zone.rs", z.name, z.tz_version));
    }
    if !slots_ok_exec(&s.slots) {
        return Err("two slots of the mosque share a start date".into());
    }
    if !times_ok_exec(&s.times) {
        return Err("a time row is out of range or repeats a kind and ordinal of its revision".into());
    }
    if !(0..=MAX_LEAD_S).contains(&req.lead_s) || MAX_LEAD_S > DAY_S {
        return Err(format!("lead {} s is outside 0 to {MAX_LEAD_S}", req.lead_s));
    }
    if req.last_day - req.first_day + 1 > MAX_PLAN_DAYS {
        return Err(format!("a plan holds at most {MAX_PLAN_DAYS} days"));
    }
    let d1 = req.last_day.checked_add(1).ok_or("last day too large")?;
    if !(-DAY_BOUND <= req.first_day && req.first_day <= d1 && d1 <= DAY_BOUND) {
        return Err("plan days out of range".into());
    }
    let wanted: Vec<bool> = s.kinds.iter().map(|k| req.wanted.iter().any(|w| w == k)).collect();
    // Floor division: a time of now inside the second of the instant counts as not ahead.
    let now_s = req.now_ms.div_euclid(1000);
    let alarms = plan_exec(&z.zone, &s.slots, &s.times, &wanted, req.lead_s, now_s, req.first_day, d1);
    Ok(Plan { tz_version: z.tz_version.clone(), kinds: s.kinds.clone(), alarms })
}

/// The deadline of the notice for a change, in Unix milliseconds: the earliest alarm time of
/// the old plan that the new plan moves or removes (R11). None when the change moves nothing.
pub fn notice_deadline_ms(old: &Plan, new: &Plan) -> Result<Option<i64>, String> {
    if old.kinds != new.kinds {
        return Err("the two plans number the time kinds differently".into());
    }
    Ok(notice_deadline_exec(&old.alarms, &new.alarms).map(|s| s * 1000))
}

/// The number of alarms of the old plan that the new plan moves or removes.
pub fn changed_count(old: &Plan, new: &Plan) -> usize {
    old.alarms
        .iter()
        .filter(|a| {
            !new.alarms.iter().any(|b| b.day == a.day && b.kind == a.kind && b.ordinal == a.ordinal && b.instant == a.instant)
        })
        .count()
}

/// The mosque's local date at an instant, as a day number: the offset of the period that holds
/// the instant, by the zone's transitions.
pub fn local_day(z: &Zone, now_ms: i64) -> i64 {
    let s = now_ms.div_euclid(1000);
    let mut off = z.initial;
    for (k, at) in z.ats.iter().enumerate() {
        if *at <= s {
            off = z.offs[k];
        } else {
            break;
        }
    }
    (s + off).div_euclid(DAY_S)
}

/// A day number from a local date `YYYY-MM-DD` (proleptic Gregorian), and back.
pub fn day_number(date: &str) -> Option<i64> {
    let b = date.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y: i64 = date[0..4].parse().ok()?;
    let m: i64 = date[5..7].parse().ok()?;
    let d: i64 = date[8..10].parse().ok()?;
    if !(1..=12).contains(&m) || d < 1 || d > month_days(y, m) {
        return None;
    }
    // Days from civil, after H. Hinnant's algorithm.
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

pub fn date_text(day: i64) -> String {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

fn month_days(y: i64, m: i64) -> i64 {
    match m {
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
