// SPDX-License-Identifier: AGPL-3.0-only
//! Model of the jamaat alarm plan (the `reminder` context; rules R1, R2, R5 to R9, R11 and R12
//! of `jamaat-alarms.md`).
//!
//! Schema objects read (as plain values; the reminder context holds no foreign key into
//! `schedule`):
//!   schedule_slot            effective_date, end_date, status   -> Slot { start, end, cancelled }
//!   schedule_slot.current_revision_id                           -> Slot.rev
//!   schedule_revision_time   kind, ordinal, minute, day_offset  -> Time
//!   directory_mosque.timezone, platform_time_zone_period        -> zone::Zone
//!
//! A day is a local date as a day number (days since 1970-01-01). The plan is what one listener
//! (a phone) schedules for one mosque between two days: one alarm per occurrence it wants whose
//! instant is still ahead. The plan is a pure function of the published snapshot it was given;
//! whether that snapshot is still current when an alarm rings is outside this model (see R11).
use vstd::prelude::*;
use crate::zone::*;

verus! {

/// Days are within this many days of 1970 (about 2,870 years), so every local time fits BOUND.
pub const DAY_BOUND: i64 = 0x10_0000;
pub const DAY_S: i64 = 86_400;

#[derive(Clone, Copy)]
pub struct Slot {
    pub start: i64,
    pub end: Option<i64>,
    pub cancelled: bool,
    pub rev: u64,
}

#[derive(Clone, Copy)]
pub struct Time {
    pub rev: u64,
    pub kind: u8,
    pub ordinal: u8,
    pub minute: u16,
    pub day_offset: u8,
}

#[derive(Clone, Copy)]
pub struct Alarm {
    pub day: i64,
    pub kind: u8,
    pub ordinal: u8,
    pub instant: i64,
    pub at: i64,
}

// ---------------------------------------------------------------------------------------
// R1 and R13: the effective slot of a day.
// ---------------------------------------------------------------------------------------

/// Slot i may apply to day d: not cancelled, and started on or before d.
pub open spec fn applies(s: Seq<Slot>, i: int, d: int) -> bool {
    0 <= i < s.len() && !s[i].cancelled && s[i].start <= d
}

/// Slot i is the latest slot that may apply to day d.
pub open spec fn latest(s: Seq<Slot>, i: int, d: int) -> bool {
    applies(s, i, d) && forall|k: int| #[trigger] applies(s, k, d) ==> s[k].start <= s[i].start
}

pub open spec fn ended(sl: Slot, d: int) -> bool {
    match sl.end {
        Some(e) => e < d,
        None => false,
    }
}

/// Slot i is the effective slot of day d (spec 8.2: the latest applicable slot; its end date
/// ends it and does not bring back an older slot).
pub open spec fn effective(s: Seq<Slot>, i: int, d: int) -> bool {
    latest(s, i, d) && !ended(s[i], d)
}

/// Day d has no effective slot.
pub open spec fn no_effective(s: Seq<Slot>, d: int) -> bool {
    forall|i: int| !#[trigger] effective(s, i, d)
}

/// The schema's unique index (mosque_id, effective_date): no two slots of a mosque share a start.
pub open spec fn slots_wf(s: Seq<Slot>) -> bool {
    &&& s.len() < 0x1_0000_0000
    &&& forall|a: int, b: int| 0 <= a < b < s.len() ==> #[trigger] s[a].start != #[trigger] s[b].start
}

/// At most one slot is effective on a day.
pub proof fn lemma_one_effective(s: Seq<Slot>, i: int, k: int, d: int)
    requires
        slots_wf(s),
        effective(s, i, d),
        effective(s, k, d),
    ensures
        i == k,
{
    if i != k {
        assert(s[k].start <= s[i].start && s[i].start <= s[k].start);
        if i < k {
            assert(s[i].start != s[k].start);
        } else {
            assert(s[k].start != s[i].start);
        }
    }
}

pub fn effective_exec(slots: &Vec<Slot>, d: i64) -> (r: Option<usize>)
    requires
        slots_wf(slots@),
    ensures
        match r {
            Some(i) => effective(slots@, i as int, d as int),
            None => no_effective(slots@, d as int),
        },
{
    let mut best: Option<usize> = None;
    let mut i: usize = 0;
    while i < slots.len()
        invariant
            slots_wf(slots@),
            i <= slots@.len(),
            match best {
                Some(b) => b < i && applies(slots@, b as int, d as int) && forall|k: int|
                    0 <= k < i && #[trigger] applies(slots@, k, d as int) ==> slots@[k].start <= slots@[b as int].start,
                None => forall|k: int| 0 <= k < i ==> !#[trigger] applies(slots@, k, d as int),
            },
        decreases slots@.len() - i,
    {
        let sl = slots[i];
        if !sl.cancelled && sl.start <= d {
            match best {
                Some(b) => {
                    if slots[b].start < sl.start {
                        best = Some(i);
                    }
                },
                None => {
                    best = Some(i);
                },
            }
        }
        i = i + 1;
    }
    match best {
        Some(b) => {
            let ends = match slots[b].end {
                Some(e) => e < d,
                None => false,
            };
            if ends {
                proof {
                    assert forall|k: int| !#[trigger] effective(slots@, k, d as int) by {
                        if effective(slots@, k, d as int) {
                            lemma_one_effective(slots@, k, b as int, d as int);
                        }
                    }
                }
                None
            } else {
                Some(b)
            }
        },
        None => None,
    }
}

// ---------------------------------------------------------------------------------------
// R8 and R9: the local time and the instant of an occurrence.
// ---------------------------------------------------------------------------------------

pub open spec fn time_ok(t: Time) -> bool {
    t.minute <= 1439 && t.day_offset <= 1
}

/// The local time of row t on day d, as wall-clock seconds (R8: day offset 1 is on d + 1).
pub open spec fn local_of(d: int, t: Time) -> int {
    (d + t.day_offset as int) * DAY_S + t.minute as int * 60
}

/// u is the instant of local time l in z, by RFC 5545 section 3.3.5 (what `resolve_exec` returns).
pub open spec fn resolves(z: &Zone, l: int, u: int) -> bool {
    (shows(z, u, l) && forall|v: int| v < u ==> !shows(z, v, l)) || ((forall|v: int| !shows(z, v, l))
        && exists|j: int| #[trigger] gap_at(z, j, l) && u == l - off(z, j - 1))
}

/// Each local time has one instant: two instants that both resolve it are equal.
pub proof fn lemma_resolves_unique(z: &Zone, l: int, u: int, w: int)
    requires
        wf(z),
        resolves(z, l, u),
        resolves(z, l, w),
    ensures
        u == w,
{
    if shows(z, u, l) && shows(z, w, l) {
        if u < w {
            assert(!shows(z, u, l));
        } else if w < u {
            assert(!shows(z, w, l));
        }
    } else if !shows(z, u, l) && !shows(z, w, l) {
        let j = choose|j: int| #[trigger] gap_at(z, j, l) && u == l - off(z, j - 1);
        let k = choose|k: int| #[trigger] gap_at(z, k, l) && w == l - off(z, k - 1);
        if j < k {
            assert(z.ats@[j - 1] < z.ats@[k - 1]);
            assert(z.ats@[j - 1] + off(z, j) <= z.ats@[k - 1] + off(z, k - 1)) by {
                if j < k - 1 {
                    assert(z.ats@[j - 1] + off(z, j) <= z.ats@[k - 2] + off(z, k - 1));
                    assert(z.ats@[k - 2] < z.ats@[k - 1]);
                }
            }
        } else if k < j {
            assert(z.ats@[k - 1] + off(z, k) <= z.ats@[j - 1] + off(z, j - 1)) by {
                if k < j - 1 {
                    assert(z.ats@[k - 1] + off(z, k) <= z.ats@[j - 2] + off(z, j - 1));
                    assert(z.ats@[j - 2] < z.ats@[j - 1]);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// R5, R6, R7 and R12: the plan.
// ---------------------------------------------------------------------------------------

/// The schema's unique index (revision_id, kind, ordinal) and the time CHECKs.
pub open spec fn times_wf(ts: Seq<Time>) -> bool {
    &&& ts.len() < 0x1_0000_0000
    &&& forall|k: int| 0 <= k < ts.len() ==> time_ok(#[trigger] ts[k])
    &&& forall|a: int, b: int|
        0 <= a < b < ts.len() && #[trigger] ts[a].rev == #[trigger] ts[b].rev ==> !(ts[a].kind == ts[b].kind
            && ts[a].ordinal == ts[b].ordinal)
}

/// What the listener asked for: `wanted[kind]` says whether that kind rings.
pub open spec fn wants(wanted: Seq<bool>, kind: u8) -> bool {
    (kind as int) < wanted.len() && wanted[kind as int]
}

/// The occurrence (d, kind, ordinal) exists for this listener with instant u: day d has an
/// effective slot, its current revision has row k of that kind and ordinal (R2, R6, R7), the
/// listener wants the kind, and u is the instant of the row's local time (R8, R9).
pub open spec fn occurs(
    z: &Zone,
    s: Seq<Slot>,
    ts: Seq<Time>,
    wanted: Seq<bool>,
    d: int,
    k: int,
    u: int,
) -> bool {
    exists|i: int|
        #[trigger] effective(s, i, d) && 0 <= k < ts.len() && ts[k].rev == s[i].rev && wants(wanted, ts[k].kind)
            && resolves(z, local_of(d, ts[k]), u)
}

pub open spec fn same_key(a: Alarm, b: Alarm) -> bool {
    a.day == b.day && a.kind == b.kind && a.ordinal == b.ordinal
}

/// Alarm a is right: its occurrence exists with exactly a's instant, the alarm time is the lead
/// before it, and the instant is still ahead of now (R12).
pub open spec fn sound(
    z: &Zone,
    s: Seq<Slot>,
    ts: Seq<Time>,
    wanted: Seq<bool>,
    lead: int,
    now: int,
    a: Alarm,
) -> bool {
    exists|k: int|
        #[trigger] occurs(z, s, ts, wanted, a.day as int, k, a.instant as int) && ts[k].kind == a.kind
            && ts[k].ordinal == a.ordinal && a.at == a.instant - lead && now < a.instant
}

/// Every occurrence of day d with an instant ahead of now has an alarm in out.
pub open spec fn covers_day(
    z: &Zone,
    s: Seq<Slot>,
    ts: Seq<Time>,
    wanted: Seq<bool>,
    now: int,
    d: int,
    out: Seq<Alarm>,
) -> bool {
    forall|k: int, u: int|
        #[trigger] occurs(z, s, ts, wanted, d, k, u) && now < u ==> exists|p: int|
            0 <= p < out.len() && #[trigger] out[p].day == d && out[p].kind == ts[k].kind && out[p].ordinal
                == ts[k].ordinal
}

/// Alarm a came from a row before k of revision rev.
pub open spec fn from_row(ts: Seq<Time>, rev: u64, a: Alarm, k: int) -> bool {
    exists|q: int| 0 <= q < k && (#[trigger] ts[q]).rev == rev && ts[q].kind == a.kind && ts[q].ordinal == a.ordinal
}

pub open spec fn keys_unique(out: Seq<Alarm>) -> bool {
    forall|p: int, q: int| 0 <= p < q < out.len() ==> !same_key(#[trigger] out[p], #[trigger] out[q])
}

pub open spec fn plan_inputs_ok(z: &Zone, s: Seq<Slot>, ts: Seq<Time>, lead: int, d0: int, d1: int) -> bool {
    &&& wf(z)
    &&& slots_wf(s)
    &&& times_wf(ts)
    &&& 0 <= lead <= DAY_S
    &&& -DAY_BOUND <= d0 <= d1 <= DAY_BOUND
}

/// Whether the slots meet `slots_wf`.
pub fn slots_ok_exec(s: &Vec<Slot>) -> (r: bool)
    ensures
        r == slots_wf(s@),
{
    let n = s.len();
    if n as u64 >= 0x1_0000_0000u64 {
        return false;
    }
    let mut a: usize = 0;
    while a < n
        invariant
            n == s@.len(),
            n < 0x1_0000_0000,
            a <= n,
            forall|x: int, y: int| 0 <= x < a && x < y < n ==> #[trigger] s@[x].start != #[trigger] s@[y].start,
        decreases n - a,
    {
        let mut b: usize = a + 1;
        while b < n
            invariant
                n == s@.len(),
                a < n,
                a + 1 <= b <= n,
                forall|y: int| a < y < b ==> s@[a as int].start != #[trigger] s@[y].start,
            decreases n - b,
        {
            if s[a].start == s[b].start {
                return false;
            }
            b = b + 1;
        }
        a = a + 1;
    }
    true
}

/// Whether the time rows meet `times_wf`.
pub fn times_ok_exec(ts: &Vec<Time>) -> (r: bool)
    ensures
        r == times_wf(ts@),
{
    let n = ts.len();
    if n as u64 >= 0x1_0000_0000u64 {
        return false;
    }
    let mut k: usize = 0;
    while k < n
        invariant
            n == ts@.len(),
            k <= n,
            forall|i: int| 0 <= i < k ==> time_ok(#[trigger] ts@[i]),
        decreases n - k,
    {
        if ts[k].minute > 1439 || ts[k].day_offset > 1 {
            return false;
        }
        k = k + 1;
    }
    let mut a: usize = 0;
    while a < n
        invariant
            n == ts@.len(),
            n < 0x1_0000_0000,
            a <= n,
            forall|i: int| 0 <= i < n ==> time_ok(#[trigger] ts@[i]),
            forall|x: int, y: int|
                0 <= x < a && x < y < n && #[trigger] ts@[x].rev == #[trigger] ts@[y].rev ==> !(ts@[x].kind == ts@[y].kind
                    && ts@[x].ordinal == ts@[y].ordinal),
        decreases n - a,
    {
        let mut b: usize = a + 1;
        while b < n
            invariant
                n == ts@.len(),
                a < n,
                a + 1 <= b <= n,
                forall|y: int|
                    a < y < b && ts@[a as int].rev == #[trigger] ts@[y].rev ==> !(ts@[a as int].kind == ts@[y].kind
                        && ts@[a as int].ordinal == ts@[y].ordinal),
            decreases n - b,
        {
            if ts[a].rev == ts[b].rev && ts[a].kind == ts[b].kind && ts[a].ordinal == ts[b].ordinal {
                return false;
            }
            b = b + 1;
        }
        a = a + 1;
    }
    true
}

/// The alarms of one day, appended to out.
fn plan_day(
    z: &Zone,
    slots: &Vec<Slot>,
    times: &Vec<Time>,
    wanted: &Vec<bool>,
    lead: i64,
    now: i64,
    d: i64,
    Ghost(d0): Ghost<i64>,
    out: &mut Vec<Alarm>,
)
    requires
        plan_inputs_ok(z, slots@, times@, lead as int, d0 as int, d as int),
        d < DAY_BOUND,
        forall|p: int| 0 <= p < old(out)@.len() ==> d0 <= (#[trigger] old(out)@[p]).day < d,
        forall|p: int|
            0 <= p < old(out)@.len() ==> sound(z, slots@, times@, wanted@, lead as int, now as int, #[trigger] old(out)@[p]),
        keys_unique(old(out)@),
    ensures
        final(out)@.len() >= old(out)@.len(),
        forall|p: int| 0 <= p < old(out)@.len() ==> #[trigger] final(out)@[p] == old(out)@[p],
        forall|p: int| 0 <= p < final(out)@.len() ==> d0 <= (#[trigger] final(out)@[p]).day <= d,
        forall|p: int| 0 <= p < final(out)@.len() ==> sound(z, slots@, times@, wanted@, lead as int, now as int, #[trigger] final(out)@[p]),
        keys_unique(final(out)@),
        covers_day(z, slots@, times@, wanted@, now as int, d as int, final(out)@),
{
    let eff = effective_exec(slots, d);
    match eff {
        None => {
            proof {
                assert forall|k: int, u: int|
                    #[trigger] occurs(z, slots@, times@, wanted@, d as int, k, u) && now < u implies exists|p: int|
                        0 <= p < out@.len() && #[trigger] out@[p].day == d && out@[p].kind == times@[k].kind
                            && out@[p].ordinal == times@[k].ordinal by {
                    let i = choose|i: int|
                        #[trigger] effective(slots@, i, d as int) && 0 <= k < times@.len() && times@[k].rev == slots@[i].rev
                            && wants(wanted@, times@[k].kind) && resolves(z, local_of(d as int, times@[k]), u);
                    assert(!effective(slots@, i, d as int));
                }
            }
        },
        Some(si) => {
            let rev = slots[si].rev;
            let ghost start = out@.len();
            let mut k: usize = 0;
            while k < times.len()
                invariant
                    plan_inputs_ok(z, slots@, times@, lead as int, d0 as int, d as int),
                    d < DAY_BOUND,
                    effective(slots@, si as int, d as int),
                    rev == slots@[si as int].rev,
                    k <= times@.len(),
                    start == old(out)@.len(),
                    out@.len() >= start,
                    forall|p: int| 0 <= p < start ==> #[trigger] out@[p] == old(out)@[p],
                    forall|p: int| 0 <= p < start ==> d0 <= (#[trigger] out@[p]).day < d,
                    forall|p: int| start <= p < out@.len() ==> (#[trigger] out@[p]).day == d,
                    forall|p: int|
                        0 <= p < out@.len() ==> sound(z, slots@, times@, wanted@, lead as int, now as int, #[trigger] out@[p]),
                    keys_unique(out@),
                    // Every alarm of day d came from a row before k of the current revision.
                    forall|p: int| start <= p < out@.len() ==> from_row(times@, rev, #[trigger] out@[p], k as int),
                    // Every row before k that occurs ahead of now has its alarm.
                    forall|q: int, u: int|
                        0 <= q < k && #[trigger] occurs(z, slots@, times@, wanted@, d as int, q, u) && now < u
                            ==> exists|p: int|
                            0 <= p < out@.len() && #[trigger] out@[p].day == d && out@[p].kind == times@[q].kind
                                && out@[p].ordinal == times@[q].ordinal,
                decreases times@.len() - k,
            {
                let ghost out0 = out@;
                let t = times[k];
                let want = (t.kind as usize) < wanted.len() && wanted[t.kind as usize];
                if t.rev == rev && want {
                    let l = (d + t.day_offset as i64) * DAY_S + t.minute as i64 * 60;
                    let u = resolve_exec(z, l);
                    proof {
                        assert(resolves(z, local_of(d as int, t), u as int));
                        assert(occurs(z, slots@, times@, wanted@, d as int, k as int, u as int));
                    }
                    if now < u {
                        let a = Alarm { day: d, kind: t.kind, ordinal: t.ordinal, instant: u, at: u - lead };
                        proof {
                            assert(occurs(z, slots@, times@, wanted@, a.day as int, k as int, a.instant as int));
                            assert(times@[k as int].kind == a.kind && times@[k as int].ordinal == a.ordinal);
                            assert(sound(z, slots@, times@, wanted@, lead as int, now as int, a));
                            assert forall|p: int| 0 <= p < out@.len() implies !same_key(#[trigger] out@[p], a) by {
                                if p >= start {
                                    assert(from_row(times@, rev, out@[p], k as int));
                                    let q = choose|q: int|
                                        0 <= q < k && (#[trigger] times@[q]).rev == rev && times@[q].kind == out@[p].kind
                                            && times@[q].ordinal == out@[p].ordinal;
                                    assert(times@[q].rev == times@[k as int].rev);
                                }
                            }
                        }
                        let ghost prev = out@;
                        out.push(a);
                        proof {
                            assert(out@[out@.len() - 1] == a);
                        }
                    } else {
                        proof {
                            assert forall|w: int| #[trigger] occurs(z, slots@, times@, wanted@, d as int, k as int, w)
                                implies !(now < w) by {
                                let i = choose|i: int|
                                    #[trigger] effective(slots@, i, d as int) && 0 <= k < times@.len() && times@[k as int].rev
                                        == slots@[i].rev && wants(wanted@, times@[k as int].kind) && resolves(
                                        z,
                                        local_of(d as int, times@[k as int]),
                                        w,
                                    );
                                lemma_resolves_unique(z, local_of(d as int, t), u as int, w);
                            }
                        }
                    }
                } else {
                    proof {
                        assert forall|w: int| !#[trigger] occurs(z, slots@, times@, wanted@, d as int, k as int, w) by {
                            if occurs(z, slots@, times@, wanted@, d as int, k as int, w) {
                                let i = choose|i: int|
                                    #[trigger] effective(slots@, i, d as int) && 0 <= k < times@.len() && times@[k as int].rev
                                        == slots@[i].rev && wants(wanted@, times@[k as int].kind) && resolves(
                                        z,
                                        local_of(d as int, times@[k as int]),
                                        w,
                                    );
                                lemma_one_effective(slots@, i, si as int, d as int);
                            }
                        }
                    }
                }
                proof {
                    assert(out@.len() == out0.len() || (out@.len() == out0.len() + 1 && out@[out0.len() as int].day == d
                        && out@[out0.len() as int].kind == times@[k as int].kind && out@[out0.len() as int].ordinal
                        == times@[k as int].ordinal && times@[k as int].rev == rev));
                    assert forall|p: int| 0 <= p < out0.len() implies #[trigger] out@[p] == out0[p] by {}
                    assert forall|p: int| start <= p < out@.len() implies from_row(times@, rev, #[trigger] out@[p], k + 1) by {
                        if p < out0.len() {
                            assert(from_row(times@, rev, out0[p], k as int));
                            let q = choose|q: int|
                                0 <= q < k && (#[trigger] times@[q]).rev == rev && times@[q].kind == out0[p].kind
                                    && times@[q].ordinal == out0[p].ordinal;
                            assert(times@[q].rev == rev);
                        } else {
                            assert(times@[k as int].rev == rev);
                        }
                    }
                    assert forall|q: int, u: int|
                        0 <= q < k + 1 && #[trigger] occurs(z, slots@, times@, wanted@, d as int, q, u) && now < u implies exists|p: int|
                            0 <= p < out@.len() && #[trigger] out@[p].day == d && out@[p].kind == times@[q].kind
                                && out@[p].ordinal == times@[q].ordinal by {
                        if q < k {
                            let p = choose|p: int|
                                0 <= p < out0.len() && #[trigger] out0[p].day == d && out0[p].kind == times@[q].kind
                                    && out0[p].ordinal == times@[q].ordinal;
                            assert(out@[p] == out0[p]);
                        } else {
                            assert(out@.len() == out0.len() + 1);
                            let p = out0.len() as int;
                            assert(out@[p].day == d);
                        }
                    }
                }
                k = k + 1;
            }
        },
    }
}

/// The plan of one listener for one mosque: every alarm for days d0 (inclusive) to d1
/// (exclusive).
pub fn plan_exec(
    z: &Zone,
    slots: &Vec<Slot>,
    times: &Vec<Time>,
    wanted: &Vec<bool>,
    lead: i64,
    now: i64,
    d0: i64,
    d1: i64,
) -> (out: Vec<Alarm>)
    requires
        plan_inputs_ok(z, slots@, times@, lead as int, d0 as int, d1 as int),
    ensures
        // Sound: every alarm is for a day in range, its occurrence exists with exactly its
        // instant, and the instant is ahead of now. A replaced or missing time has no alarm.
        forall|p: int| 0 <= p < out@.len() ==> d0 <= (#[trigger] out@[p]).day < d1,
        forall|p: int| 0 <= p < out@.len() ==> sound(z, slots@, times@, wanted@, lead as int, now as int, #[trigger] out@[p]),
        // At most once: no two alarms share an occurrence.
        keys_unique(out@),
        // At least once: every occurrence in range that is still ahead has its alarm.
        forall|d: int| d0 <= d < d1 ==> #[trigger] covers_day(z, slots@, times@, wanted@, now as int, d, out@),
{
    let mut out: Vec<Alarm> = Vec::new();
    let mut d = d0;
    while d < d1
        invariant
            plan_inputs_ok(z, slots@, times@, lead as int, d0 as int, d1 as int),
            d0 <= d <= d1,
            forall|p: int| 0 <= p < out@.len() ==> d0 <= (#[trigger] out@[p]).day < d,
            forall|p: int| 0 <= p < out@.len() ==> sound(z, slots@, times@, wanted@, lead as int, now as int, #[trigger] out@[p]),
            keys_unique(out@),
            forall|e: int| d0 <= e < d ==> #[trigger] covers_day(z, slots@, times@, wanted@, now as int, e, out@),
        decreases d1 - d,
    {
        let ghost before = out@;
        plan_day(z, slots, times, wanted, lead, now, d, Ghost(d0), &mut out);
        proof {
            assert forall|e: int| d0 <= e < d + 1 implies #[trigger] covers_day(z, slots@, times@, wanted@, now as int, e, out@) by {
                if e < d {
                    assert(covers_day(z, slots@, times@, wanted@, now as int, e, before));
                    assert forall|k: int, u: int| #[trigger] occurs(z, slots@, times@, wanted@, e, k, u) && now < u implies exists|p: int|
                        0 <= p < out@.len() && #[trigger] out@[p].day == e && out@[p].kind == times@[k].kind
                            && out@[p].ordinal == times@[k].ordinal by {
                        let p = choose|p: int|
                            0 <= p < before.len() && #[trigger] before[p].day == e && before[p].kind == times@[k].kind
                                && before[p].ordinal == times@[k].ordinal;
                        assert(out@[p] == before[p]);
                    }
                }
            }
        }
        d = d + 1;
    }
    out
}

// ---------------------------------------------------------------------------------------
// R11: the deadline of a change notice.
// ---------------------------------------------------------------------------------------

/// Alarm a of the old plan is changed by the new plan: the new plan has no alarm for its
/// occurrence, or has one at another instant.
pub open spec fn changed(a: Alarm, new: Seq<Alarm>) -> bool {
    forall|q: int| 0 <= q < new.len() && same_key(a, #[trigger] new[q]) ==> new[q].instant != a.instant
}

/// The deadline of the notice for a change: the earliest alarm time among the old alarms that
/// the change moves or removes. A listener that learns the change after this time may already
/// have heard a wrong alarm. None when the change moves no alarm in the plan's range.
pub fn notice_deadline_exec(old: &Vec<Alarm>, new: &Vec<Alarm>) -> (r: Option<i64>)
    ensures
        match r {
            Some(t) => (exists|p: int| 0 <= p < old@.len() && changed(#[trigger] old@[p], new@) && old@[p].at == t)
                && forall|p: int| 0 <= p < old@.len() && changed(#[trigger] old@[p], new@) ==> t <= old@[p].at,
            None => forall|p: int| 0 <= p < old@.len() ==> !changed(#[trigger] old@[p], new@),
        },
{
    let mut best: Option<i64> = None;
    let mut p: usize = 0;
    while p < old.len()
        invariant
            p <= old@.len(),
            match best {
                Some(t) => (exists|x: int| 0 <= x < p && changed(#[trigger] old@[x], new@) && old@[x].at == t)
                    && forall|x: int| 0 <= x < p && changed(#[trigger] old@[x], new@) ==> t <= old@[x].at,
                None => forall|x: int| 0 <= x < p ==> !changed(#[trigger] old@[x], new@),
            },
        decreases old@.len() - p,
    {
        let a = old[p];
        let mut same = false;
        let mut q: usize = 0;
        while q < new.len()
            invariant
                q <= new@.len(),
                a == old@[p as int],
                same <==> exists|y: int| 0 <= y < q && same_key(a, #[trigger] new@[y]) && new@[y].instant == a.instant,
            decreases new@.len() - q,
        {
            let b = new[q];
            if b.day == a.day && b.kind == a.kind && b.ordinal == a.ordinal && b.instant == a.instant {
                same = true;
            }
            q = q + 1;
        }
        if !same {
            proof {
                assert(changed(a, new@));
            }
            match best {
                Some(t) => {
                    if a.at < t {
                        best = Some(a.at);
                    }
                },
                None => {
                    best = Some(a.at);
                },
            }
        } else {
            proof {
                let y = choose|y: int| 0 <= y < new@.len() && same_key(a, #[trigger] new@[y]) && new@[y].instant == a.instant;
                assert(!changed(a, new@));
            }
        }
        p = p + 1;
    }
    best
}

} // verus!
