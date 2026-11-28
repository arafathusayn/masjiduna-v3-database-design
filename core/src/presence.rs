//! Model of the presence protocol between two cells: the person's home cell and a cell that holds
//! a stub of the person.
//!
//! Schema objects: `identity_actor_presence` (home cell, home-only), `identity_actor` and
//! `identity_actor_residency` (the stub in the other cell), the foreign keys to identity_actor
//! that make a row in the other cell name only actors that exist there.
//!
//! No database can order writes in two files, so the order is a protocol of the application:
//! the home cell writes the presence row before the other cell creates the stub. The model proves
//! that, kept in that order, every stub has a presence row, and that an erasure which walks the
//! presence rows leaves nothing that names the person in either cell. Every step may be the last
//! one before a stop. The runner tests the protocol on two database files, and runs the wrong
//! order to show that the test can fail.
use crate::erasure::*;
use vstd::prelude::*;

verus! {

pub struct Cells {
    pub home: Db,
    pub other: Db,
    /// Actors whose home is the home cell.
    pub homed: Set<int>,
    /// identity_actor_presence rows in the home cell for the other cell.
    pub presence: Set<int>,
    /// Stubs in the other cell.
    pub stubs: Set<int>,
}

/// A row of the other cell may name an actor of the home cell only if that actor has a stub
/// there: the foreign key to identity_actor.
pub open spec fn rows_name_stubs(c: Cells) -> bool {
    forall|k: nat, a: int|
        c.other.rows.dom().contains(k) && c.homed.contains(a) && #[trigger] names(c.other.rows[k], a) ==> c.stubs.contains(a)
}

pub open spec fn inv(c: Cells) -> bool {
    &&& c.stubs.subset_of(c.presence)
    &&& rows_name_stubs(c)
    &&& wf(c.home) && ledger_wf(c.home)
    &&& wf(c.other) && ledger_wf(c.other)
    &&& !c.homed.contains(erased_actor())
}

// The steps. Each one is a transition that the application may make; a stop may come after any.

/// The home cell writes a presence row (with its basis: the trigger asks for a consent when the
/// mechanism needs one).
pub open spec fn write_presence(c: Cells, a: int) -> Cells {
    Cells { presence: c.presence.insert(a), ..c }
}

/// The other cell creates the stub. Allowed by the protocol only after the presence row.
pub open spec fn create_stub_allowed(c: Cells, a: int) -> bool {
    c.presence.contains(a)
}

pub open spec fn create_stub(c: Cells, a: int) -> Cells {
    Cells { stubs: c.stubs.insert(a), ..c }
}

/// The other cell writes a row (a review, a follow, an audit row). Its foreign keys hold.
pub open spec fn add_row_allowed(c: Cells, k: nat, r: Row) -> bool {
    &&& !c.other.rows.dom().contains(k)
    &&& row_wf(r)
    &&& forall|a: int| c.homed.contains(a) && names(r, a) ==> c.stubs.contains(a)
}

pub open spec fn add_row(c: Cells, k: nat, r: Row) -> Cells {
    Cells { other: Db { rows: c.other.rows.insert(k, r), ..c.other }, ..c }
}

/// Erasure, in the home cell.
pub open spec fn erase_home(c: Cells, a: int) -> Cells {
    Cells { home: erase(c.home, a), ..c }
}

/// Erasure carried along the presence row to the other cell: revoke, delete, mark the stub
/// erased, release.
pub open spec fn erase_other(c: Cells, a: int) -> Cells {
    if c.presence.contains(a) {
        Cells { other: erase(c.other, a), ..c }
    } else {
        c
    }
}

// The invariant holds after every step.

pub proof fn theorem_write_presence_keeps_inv(c: Cells, a: int)
    requires
        inv(c),
    ensures
        inv(write_presence(c, a)),
{
}

pub proof fn theorem_create_stub_keeps_inv(c: Cells, a: int)
    requires
        inv(c),
        create_stub_allowed(c, a),
    ensures
        inv(create_stub(c, a)),
{
    let n = create_stub(c, a);
    assert(n.stubs.subset_of(n.presence));
}

pub proof fn theorem_add_row_keeps_inv(c: Cells, k: nat, r: Row)
    requires
        inv(c),
        add_row_allowed(c, k, r),
    ensures
        inv(add_row(c, k, r)),
{
    let n = add_row(c, k, r);
    assert forall|j: nat, a: int|
        n.other.rows.dom().contains(j) && n.homed.contains(a) && #[trigger] names(n.other.rows[j], a) implies n.stubs.contains(a) by {
        if j != k {
            assert(c.other.rows[j] == n.other.rows[j]);
        }
    }
    assert forall|j: nat| n.other.rows.dom().contains(j) implies row_wf(#[trigger] n.other.rows[j]) by {
        if j != k {
            assert(c.other.rows[j] == n.other.rows[j]);
        }
    }
}

proof fn lemma_erase_keeps_stub_rule(c: Cells, a: int)
    requires
        inv(c),
        a != erased_actor(),
        c.presence.contains(a),
    ensures
        rows_name_stubs(erase_other(c, a)),
{
    let n = erase_other(c, a);
    assert forall|k: nat, b: int|
        n.other.rows.dom().contains(k) && n.homed.contains(b) && #[trigger] names(n.other.rows[k], b) implies n.stubs.contains(b) by {
        if b != a {
            lemma_erased_row_names_only_old(c.other, a, k, b);
        } else {
            theorem_erase_is_complete(c.other, a);
        }
    }
}

/// A row after the erasure of `a` names an actor `b` (not the erased actor, not `a`) only if
/// the row named `b` before.
pub proof fn lemma_erased_row_names_only_old(db: Db, a: int, k: nat, b: int)
    requires
        a != erased_actor(),
        b != erased_actor(),
        b != a,
        erase(db, a).rows.dom().contains(k),
        names(erase(db, a).rows[k], b),
    ensures
        db.rows.dom().contains(k),
        names(db.rows[k], b),
{
    let r = db.rows[k];
    let d3 = mark(delete(revoke(db, a), a), a);
    let m = release_row(d3.rows[k], a).actors;
    if erase(db, a).rows[k].actors.contains(b) {
        let i = choose|i: int| 0 <= i < m.len() && m[i] == b;
        assert(d3.rows[k].actors[i] == b);
        assert(d3.rows[k].actors == r.actors);
    }
}

pub proof fn theorem_erase_keeps_inv(c: Cells, a: int)
    requires
        inv(c),
        a != erased_actor(),
    ensures
        inv(erase_home(c, a)),
        inv(erase_other(c, a)),
{
    theorem_erase_is_complete(c.home, a);
    if c.presence.contains(a) {
        theorem_erase_is_complete(c.other, a);
        lemma_erase_keeps_stub_rule(c, a);
    }
}

/// The theorem: from any state the steps can reach, an erasure that walks the presence rows
/// leaves nothing in either cell that names the person.
pub proof fn theorem_walk_erases_everywhere(c: Cells, a: int)
    requires
        inv(c),
        c.homed.contains(a),
    ensures
        clean(erase_other(erase_home(c, a), a).home, a),
        clean(erase_other(erase_home(c, a), a).other, a),
{
    assert(a != erased_actor());
    let h = erase_home(c, a);
    theorem_erase_is_complete(c.home, a);
    if c.presence.contains(a) {
        theorem_erase_is_complete(c.other, a);
    } else {
        // no presence row, so no stub, so no row of the other cell names the person
        assert forall|k: nat| h.other.rows.dom().contains(k) implies !names(#[trigger] h.other.rows[k], a) by {
            if names(h.other.rows[k], a) {
                assert(c.stubs.contains(a));
            }
        }
    }
}

/// Without the protocol's order a stub can exist with no presence row, and then the walk misses
/// the other cell: the order is what the theorem rests on.
pub proof fn witness_stub_before_presence_is_missed(c: Cells, a: int, k: nat)
    requires
        inv(c),
        c.homed.contains(a),
        !c.presence.contains(a),
        !c.other.rows.dom().contains(k),
    ensures
        ({
            let wrong = add_row(create_stub(c, a), k, Row { permanent: false, deletes: true, owner: Some(a), actors: seq![], personal_of: Some(a), active: true });
            !clean(erase_other(erase_home(wrong, a), a).other, a)
        }),
{
    let r = Row { permanent: false, deletes: true, owner: Some(a), actors: seq![], personal_of: Some(a), active: true };
    let wrong = add_row(create_stub(c, a), k, r);
    let done = erase_other(erase_home(wrong, a), a);
    assert(done.other.rows.dom().contains(k));
    assert(done.other.rows[k] == r);
    assert(names(r, a));
}

} // verus!
