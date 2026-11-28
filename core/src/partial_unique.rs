// SPDX-License-Identifier: AGPL-3.0-only
//! Model of a partial unique index.
//!
//! Schema objects with this shape:
//!   stewardship_grant_one_active_uq        key (actor, mosque), member when revoked_at IS NULL
//!   stewardship_request_one_pending_uq     key (actor, mosque), member when status = 'pending'
//!   directory_mosque_slug_one_canonical_uq key (mosque),        member when is_canonical = 1
//!   season_program_known_year_uq           key (mosque, kind, year), member when year is known
//!   season_program_unknown_year_uq         key (mosque, kind),  member when year is unknown
//!   platform_public_change_activation_key_uq key (activation key), member when it is not NULL
//!
//! The index lets a write through exactly when no other member row has the same key. The
//! theorems say that this guard keeps "at most one member row for each key" true for ever,
//! and that the guard refuses nothing it could have allowed.
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub struct Row {
    pub k1: u64,
    pub k2: u64,
    pub member: bool,
}

pub open spec fn conflict(a: Row, b: Row) -> bool {
    a.member && b.member && a.k1 == b.k1 && a.k2 == b.k2
}

/// At most one member row for each key.
pub open spec fn unique(rows: Seq<Row>) -> bool {
    forall|i: int, j: int| 0 <= i < rows.len() && 0 <= j < rows.len() && i != j ==> !conflict(rows[i], rows[j])
}

pub open spec fn insert_guard(rows: Seq<Row>, r: Row) -> bool {
    forall|i: int| 0 <= i < rows.len() ==> !conflict(#[trigger] rows[i], r)
}

pub open spec fn update_guard(rows: Seq<Row>, at: int, r: Row) -> bool {
    &&& 0 <= at < rows.len()
    &&& forall|i: int| 0 <= i < rows.len() && i != at ==> !conflict(#[trigger] rows[i], r)
}

pub proof fn lemma_insert_keeps_unique(rows: Seq<Row>, r: Row)
    requires
        unique(rows),
        insert_guard(rows, r),
    ensures
        unique(rows.push(r)),
{
}

/// The guard is exact: a refused insert would have broken uniqueness.
pub proof fn lemma_refused_insert_would_break(rows: Seq<Row>, r: Row)
    requires
        !insert_guard(rows, r),
    ensures
        !unique(rows.push(r)),
{
    let i = choose|i: int| 0 <= i < rows.len() && conflict(#[trigger] rows[i], r);
    let after = rows.push(r);
    assert(conflict(after[i], after[rows.len() as int]));
}

pub proof fn lemma_update_keeps_unique(rows: Seq<Row>, at: int, r: Row)
    requires
        unique(rows),
        update_guard(rows, at, r),
    ensures
        unique(rows.update(at, r)),
{
}

pub proof fn lemma_refused_update_would_break(rows: Seq<Row>, at: int, r: Row)
    requires
        0 <= at < rows.len(),
        !update_guard(rows, at, r),
    ensures
        !unique(rows.update(at, r)),
{
    let i = choose|i: int| 0 <= i < rows.len() && i != at && conflict(#[trigger] rows[i], r);
    let after = rows.update(at, r);
    assert(conflict(after[i], after[at]));
}

pub proof fn lemma_delete_keeps_unique(rows: Seq<Row>, at: int)
    requires
        unique(rows),
        0 <= at < rows.len(),
    ensures
        unique(rows.remove(at)),
{
    let after = rows.remove(at);
    assert forall|i: int, j: int| 0 <= i < after.len() && 0 <= j < after.len() && i != j implies !conflict(
        after[i],
        after[j],
    ) by {
        let i0 = if i < at { i } else { i + 1 };
        let j0 = if j < at { j } else { j + 1 };
        assert(after[i] == rows[i0]);
        assert(after[j] == rows[j0]);
    }
}

pub enum Op {
    Insert(Row),
    Update(int, Row),
    Delete(int),
}

/// The engine applies a write only when the index allows it. A refused write changes nothing.
pub open spec fn step(rows: Seq<Row>, op: Op) -> Seq<Row> {
    match op {
        Op::Insert(r) => if insert_guard(rows, r) {
            rows.push(r)
        } else {
            rows
        },
        Op::Update(at, r) => if update_guard(rows, at, r) {
            rows.update(at, r)
        } else {
            rows
        },
        Op::Delete(at) => if 0 <= at < rows.len() {
            rows.remove(at)
        } else {
            rows
        },
    }
}

pub open spec fn run(rows: Seq<Row>, ops: Seq<Op>) -> Seq<Row>
    decreases ops.len(),
{
    if ops.len() == 0 {
        rows
    } else {
        run(step(rows, ops[0]), ops.subrange(1, ops.len() as int))
    }
}

/// Whatever writes are tried, in any order and for ever, uniqueness holds.
pub proof fn theorem_unique_for_ever(ops: Seq<Op>)
    ensures
        unique(run(Seq::<Row>::empty(), ops)),
{
    lemma_run_keeps_unique(Seq::<Row>::empty(), ops);
}

pub proof fn lemma_run_keeps_unique(rows: Seq<Row>, ops: Seq<Op>)
    requires
        unique(rows),
    ensures
        unique(run(rows, ops)),
    decreases ops.len(),
{
    if ops.len() > 0 {
        match ops[0] {
            Op::Insert(r) => {
                if insert_guard(rows, r) {
                    lemma_insert_keeps_unique(rows, r);
                }
            },
            Op::Update(at, r) => {
                if update_guard(rows, at, r) {
                    lemma_update_keeps_unique(rows, at, r);
                }
            },
            Op::Delete(at) => {
                if 0 <= at < rows.len() {
                    lemma_delete_keeps_unique(rows, at);
                }
            },
        }
        lemma_run_keeps_unique(step(rows, ops[0]), ops.subrange(1, ops.len() as int));
    }
}

pub fn conflict_exec(a: &Row, b: &Row) -> (r: bool)
    ensures
        r == conflict(*a, *b),
{
    a.member && b.member && a.k1 == b.k1 && a.k2 == b.k2
}

/// The model's prediction of what the index does with an INSERT.
pub fn insert_allowed(rows: &Vec<Row>, r: &Row) -> (ok: bool)
    ensures
        ok == insert_guard(rows@, *r),
{
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows.len(),
            forall|k: int| 0 <= k < i ==> !conflict(#[trigger] rows@[k], *r),
        decreases rows.len() - i,
    {
        if conflict_exec(&rows[i], r) {
            return false;
        }
        i += 1;
    }
    true
}

/// The model's prediction of what the index does with an UPDATE of row `at`.
pub fn update_allowed(rows: &Vec<Row>, at: usize, r: &Row) -> (ok: bool)
    ensures
        ok == update_guard(rows@, at as int, *r),
{
    if at >= rows.len() {
        return false;
    }
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            at < rows.len(),
            i <= rows.len(),
            forall|k: int| 0 <= k < i && k != at ==> !conflict(#[trigger] rows@[k], *r),
        decreases rows.len() - i,
    {
        if i != at && conflict_exec(&rows[i], r) {
            return false;
        }
        i += 1;
    }
    true
}

/// The guard is not vacuous: it refuses a second active row and allows a revoked one.
pub proof fn witness_guard_refuses_and_allows()
    ensures
        !insert_guard(seq![Row { k1: 1, k2: 7, member: true }], Row { k1: 1, k2: 7, member: true }),
        insert_guard(seq![Row { k1: 1, k2: 7, member: true }], Row { k1: 1, k2: 7, member: false }),
        insert_guard(seq![Row { k1: 1, k2: 7, member: true }], Row { k1: 2, k2: 7, member: true }),
{
    let rows = seq![Row { k1: 1, k2: 7, member: true }];
    assert(conflict(rows[0], Row { k1: 1, k2: 7, member: true }));
}

} // verus!
