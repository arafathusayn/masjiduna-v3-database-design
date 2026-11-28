// SPDX-License-Identifier: AGPL-3.0-only
//! Model of schedule history (rewrite spec section 8.2).
//!
//! Schema objects:
//!   schedule_revision                      AUTOINCREMENT id, permanent rows
//!   schedule_revision_no_update / _no_delete   triggers that abort every edit and delete
//!   schedule_slot.current_revision_id      the pointer to the corrected schedule
//!   schedule_slot_revision_belongs(_insert)    triggers: the pointer must name a revision
//!                                              of the same slot
//!
//! A revision's identifier is its position in the list, starting at 1.
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub struct Rev {
    pub slot: u64,
    /// None for an imported revision whose recording time is not known.
    pub recorded_at: Option<u64>,
}

pub ghost struct Sched {
    pub revs: Seq<Rev>,
    pub current: Map<u64, int>,
}

pub open spec fn empty() -> Sched {
    Sched { revs: Seq::empty(), current: Map::empty() }
}

/// Revision `id` exists and is a revision of `slot`.
pub open spec fn belongs(revs: Seq<Rev>, slot: u64, id: int) -> bool {
    1 <= id <= revs.len() && revs[id - 1].slot == slot
}

/// Every slot points to one of its own revisions.
pub open spec fn inv(s: Sched) -> bool {
    forall|slot: u64| #[trigger] s.current.dom().contains(slot) ==> belongs(s.revs, slot, s.current[slot])
}

pub enum Op {
    AddRevision(Rev),
    InsertSlot(u64, int),
    PointSlot(u64, int),
    EditRevision(int, Rev),
    DeleteRevision(int),
}

/// What the engine does with each statement. A statement that a trigger aborts changes nothing.
pub open spec fn step(s: Sched, op: Op) -> Sched {
    match op {
        Op::AddRevision(r) => Sched { revs: s.revs.push(r), current: s.current },
        Op::InsertSlot(slot, id) => if !s.current.dom().contains(slot) && belongs(s.revs, slot, id) {
            Sched { revs: s.revs, current: s.current.insert(slot, id) }
        } else {
            s
        },
        Op::PointSlot(slot, id) => if s.current.dom().contains(slot) && belongs(s.revs, slot, id) {
            Sched { revs: s.revs, current: s.current.insert(slot, id) }
        } else {
            s
        },
        Op::EditRevision(_, _) => s,
        Op::DeleteRevision(_) => s,
    }
}

pub open spec fn run(s: Sched, ops: Seq<Op>) -> Sched
    decreases ops.len(),
{
    if ops.len() == 0 {
        s
    } else {
        run(step(s, ops[0]), ops.subrange(1, ops.len() as int))
    }
}

pub open spec fn is_prefix(a: Seq<Rev>, b: Seq<Rev>) -> bool {
    a.len() <= b.len() && forall|k: int| 0 <= k < a.len() ==> a[k] == b[k]
}

pub proof fn lemma_step(s: Sched, op: Op)
    requires
        inv(s),
    ensures
        inv(step(s, op)),
        is_prefix(s.revs, step(s, op).revs),
{
    let t = step(s, op);
    assert forall|slot: u64| #[trigger] t.current.dom().contains(slot) implies belongs(
        t.revs,
        slot,
        t.current[slot],
    ) by {
        if s.current.dom().contains(slot) {
            assert(belongs(s.revs, slot, s.current[slot]));
        }
    }
}

pub proof fn lemma_run(s: Sched, ops: Seq<Op>)
    requires
        inv(s),
    ensures
        inv(run(s, ops)),
        is_prefix(s.revs, run(s, ops).revs),
    decreases ops.len(),
{
    if ops.len() > 0 {
        lemma_step(s, ops[0]);
        lemma_run(step(s, ops[0]), ops.subrange(1, ops.len() as int));
    }
}

/// Whatever statements run, every slot always points to a revision of that slot.
pub proof fn theorem_pointer_always_belongs(ops: Seq<Op>)
    ensures
        inv(run(empty(), ops)),
{
    lemma_run(empty(), ops);
}

/// A recorded revision is permanent: no later statement changes or removes it, and its
/// identifier is never given to another revision.
pub proof fn theorem_revisions_are_permanent(s: Sched, ops: Seq<Op>, id: int)
    requires
        inv(s),
        1 <= id <= s.revs.len(),
    ensures
        id <= run(s, ops).revs.len(),
        run(s, ops).revs[id - 1] == s.revs[id - 1],
{
    lemma_run(s, ops);
}

/// The newest revision of `slot` among the first `upto` revisions, or 0 when there is none.
pub open spec fn latest(revs: Seq<Rev>, slot: u64, upto: int) -> int
    decreases upto,
{
    if upto <= 0 {
        0
    } else if upto <= revs.len() && revs[upto - 1].slot == slot {
        upto
    } else {
        latest(revs, slot, upto - 1)
    }
}

pub proof fn lemma_latest_ignores_later_rows(a: Seq<Rev>, b: Seq<Rev>, slot: u64, upto: int)
    requires
        is_prefix(a, b),
        upto <= a.len(),
    ensures
        latest(a, slot, upto) == latest(b, slot, upto),
    decreases upto,
{
    if upto > 0 {
        lemma_latest_ignores_later_rows(a, b, slot, upto - 1);
    }
}

/// History question 2, by position: "what was the schedule when revision `upto` was the
/// newest row" has one answer, and no later statement can change it.
pub proof fn theorem_history_by_revision_is_stable(s: Sched, ops: Seq<Op>, slot: u64, upto: int)
    requires
        inv(s),
        upto <= s.revs.len(),
    ensures
        latest(s.revs, slot, upto) == latest(run(s, ops).revs, slot, upto),
{
    lemma_run(s, ops);
    lemma_latest_ignores_later_rows(s.revs, run(s, ops).revs, slot, upto);
}

pub open spec fn known_by(r: Rev, t: u64) -> bool {
    r.recorded_at is Some && r.recorded_at->0 <= t
}

pub open spec fn latest_at(revs: Seq<Rev>, slot: u64, t: u64, upto: int) -> int
    decreases upto,
{
    if upto <= 0 {
        0
    } else if upto <= revs.len() && revs[upto - 1].slot == slot && known_by(revs[upto - 1], t) {
        upto
    } else {
        latest_at(revs, slot, t, upto - 1)
    }
}

/// History question 2, by time: the newest revision of `slot` recorded at or before `t`.
pub open spec fn known_at(revs: Seq<Rev>, slot: u64, t: u64) -> int {
    latest_at(revs, slot, t, revs.len() as int)
}

pub proof fn lemma_latest_at_ignores_later_rows(a: Seq<Rev>, b: Seq<Rev>, slot: u64, t: u64, upto: int)
    requires
        is_prefix(a, b),
        upto <= a.len(),
    ensures
        latest_at(a, slot, t, upto) == latest_at(b, slot, t, upto),
    decreases upto,
{
    if upto > 0 {
        lemma_latest_at_ignores_later_rows(a, b, slot, t, upto - 1);
    }
}

/// The answer for time `t` stays the same when the new revision is stamped later than `t`.
/// The database does not enforce that stamp. It is an obligation on the command handler.
pub proof fn theorem_history_by_time_is_stable(revs: Seq<Rev>, r: Rev, slot: u64, t: u64)
    requires
        !(r.slot == slot && known_by(r, t)),
    ensures
        known_at(revs.push(r), slot, t) == known_at(revs, slot, t),
{
    let after = revs.push(r);
    assert(after[after.len() - 1] == r);
    lemma_latest_at_ignores_later_rows(revs, after, slot, t, revs.len() as int);
}

/// The obligation is needed: a revision stamped in the past changes the answer for that time.
pub proof fn witness_backdated_stamp_changes_history()
    ensures
        known_at(seq![Rev { slot: 1, recorded_at: Some(10) }], 1, 7) == 0,
        known_at(
            seq![Rev { slot: 1, recorded_at: Some(10) }].push(Rev { slot: 1, recorded_at: Some(5) }),
            1,
            7,
        ) == 2,
{
    reveal_with_fuel(latest_at, 3);
}

/// The model's prediction of the two "belongs" triggers.
pub fn belongs_exec(revs: &Vec<Rev>, slot: u64, id: usize) -> (r: bool)
    ensures
        r == belongs(revs@, slot, id as int),
{
    id >= 1 && id <= revs.len() && revs[id - 1].slot == slot
}

/// The model's answer to history question 2 by position.
pub fn latest_exec(revs: &Vec<Rev>, slot: u64, upto: usize) -> (r: usize)
    ensures
        r as int == latest(revs@, slot, upto as int),
{
    let mut n: usize = upto;
    while n > 0
        invariant
            latest(revs@, slot, n as int) == latest(revs@, slot, upto as int),
        decreases n,
    {
        if n <= revs.len() && revs[n - 1].slot == slot {
            return n;
        }
        n -= 1;
    }
    0
}

} // verus!
