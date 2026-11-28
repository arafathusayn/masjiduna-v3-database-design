//! Model of identifier allocation.
//!
//! Schema objects: `INTEGER PRIMARY KEY AUTOINCREMENT` on directory_mosque, schedule_revision,
//! platform_audit_log, platform_domain_event and platform_public_change.
//!
//! SQLite keeps a high-water mark for an AUTOINCREMENT table. A new row gets the mark plus one,
//! and deleting rows never lowers the mark. A plain `INTEGER PRIMARY KEY` gives the largest
//! live identifier plus one, so it hands out a deleted identifier again.
use vstd::prelude::*;

verus! {

pub ghost struct Alloc {
    /// Identifiers of the rows that exist now.
    pub live: Set<int>,
    /// Every identifier that has ever been given to a row.
    pub issued: Set<int>,
    /// The high-water mark.
    pub high: int,
}

pub open spec fn inv(s: Alloc) -> bool {
    &&& s.high >= 0
    &&& forall|id: int| s.live.contains(id) ==> s.issued.contains(id)
    &&& forall|id: int| s.issued.contains(id) ==> 1 <= id <= s.high
}

pub open spec fn empty() -> Alloc {
    Alloc { live: Set::empty(), issued: Set::empty(), high: 0 }
}

/// INSERT without an identifier.
pub open spec fn insert_auto(s: Alloc) -> Alloc {
    Alloc { live: s.live.insert(s.high + 1), issued: s.issued.insert(s.high + 1), high: s.high + 1 }
}

/// INSERT with an identifier chosen by the caller. Only the import does this.
pub open spec fn insert_explicit(s: Alloc, id: int) -> Alloc {
    Alloc {
        live: s.live.insert(id),
        issued: s.issued.insert(id),
        high: if id > s.high {
            id
        } else {
            s.high
        },
    }
}

pub open spec fn delete(s: Alloc, id: int) -> Alloc {
    Alloc { live: s.live.remove(id), issued: s.issued, high: s.high }
}

pub enum Op {
    InsertAuto,
    InsertExplicit(int),
    Delete(int),
}

pub open spec fn op_valid(s: Alloc, op: Op) -> bool {
    match op {
        Op::InsertAuto => true,
        Op::InsertExplicit(id) => id >= 1 && !s.live.contains(id),
        Op::Delete(id) => s.live.contains(id),
    }
}

pub open spec fn step(s: Alloc, op: Op) -> Alloc {
    if !op_valid(s, op) {
        s
    } else {
        match op {
            Op::InsertAuto => insert_auto(s),
            Op::InsertExplicit(id) => insert_explicit(s, id),
            Op::Delete(id) => delete(s, id),
        }
    }
}

pub proof fn lemma_step_keeps_inv(s: Alloc, op: Op)
    requires
        inv(s),
    ensures
        inv(step(s, op)),
{
}

pub open spec fn run(s: Alloc, ops: Seq<Op>) -> Alloc
    decreases ops.len(),
{
    if ops.len() == 0 {
        s
    } else {
        run(step(s, ops[0]), ops.subrange(1, ops.len() as int))
    }
}

pub proof fn lemma_run_keeps_inv(s: Alloc, ops: Seq<Op>)
    requires
        inv(s),
    ensures
        inv(run(s, ops)),
    decreases ops.len(),
{
    if ops.len() > 0 {
        lemma_step_keeps_inv(s, ops[0]);
        lemma_run_keeps_inv(step(s, ops[0]), ops.subrange(1, ops.len() as int));
    }
}

/// After any history of inserts and deletes, the next automatic identifier has never been
/// used before, and it is larger than every identifier ever used.
pub proof fn theorem_auto_id_is_never_reused(ops: Seq<Op>)
    ensures
        ({
            let s = run(empty(), ops);
            let next = s.high + 1;
            !s.issued.contains(next) && forall|id: int| s.issued.contains(id) ==> id < next
        }),
{
    lemma_run_keeps_inv(empty(), ops);
}

/// What a plain `INTEGER PRIMARY KEY` does: the largest live identifier plus one.
pub open spec fn plain_next(max_live: int) -> int {
    max_live + 1
}

/// The contrast. With a plain key, deleting the newest row and inserting again reuses its
/// identifier. This is why the roots use AUTOINCREMENT and are never deleted.
pub proof fn witness_plain_key_reuses_an_identifier()
    ensures
        ({
            // Rows 1 and 2 existed. Row 2 is deleted, so the largest live identifier is 1.
            let issued = set![1int, 2int];
            issued.contains(plain_next(1))
        }),
{
}

/// The model's prediction of the next automatic identifier.
pub fn next_auto_exec(high: u64) -> (r: u64)
    requires
        high < u64::MAX,
    ensures
        r as int == insert_auto(Alloc { live: Set::empty(), issued: Set::empty(), high: high as int }).high,
{
    high + 1
}

} // verus!
