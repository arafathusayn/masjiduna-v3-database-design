// SPDX-License-Identifier: AGPL-3.0-only
//! Model of the presence protocol between a person's home cell and any number of other cells
//! that hold a stub of the person.
//!
//! Schema objects: `identity_actor_presence` (home cell, home-only: one row for each other cell
//! that holds a stub), `identity_actor` and `identity_actor_residency` (the stub in each other
//! cell), the foreign keys to identity_actor that make a row in a cell name only actors that
//! exist there.
//!
//! No database can order writes in two files, so the order is a protocol of the application:
//! the home cell writes the presence row for a cell before that cell creates the stub. The model
//! proves that, kept in that order, every stub has a presence row, and that an erasure which
//! walks the presence rows leaves nothing that names the person in any cell. Every step may be
//! the last one before a stop. The runner tests the protocol on database files, and runs the
//! wrong order to show that the test can fail.
use crate::erasure::*;
use vstd::prelude::*;

verus! {

pub struct Cells {
    pub home: Db,
    /// The other cells, by region.
    pub others: Map<int, Db>,
    /// Actors whose home is the home cell.
    pub homed: Set<int>,
    /// identity_actor_presence rows in the home cell: (actor, other cell).
    pub presence: Set<(int, int)>,
    /// Stubs: (actor, other cell).
    pub stubs: Set<(int, int)>,
}

/// A row of another cell may name an actor of the home cell only if that actor has a stub
/// there: the foreign key to identity_actor.
pub open spec fn rows_name_stubs(c: Cells) -> bool {
    forall|o: int, k: nat, a: int|
        c.others.dom().contains(o) && c.others[o].rows.dom().contains(k) && c.homed.contains(a) && #[trigger] names(
            c.others[o].rows[k],
            a,
        ) ==> c.stubs.contains((a, o))
}

pub open spec fn others_wf(others: Map<int, Db>) -> bool {
    forall|o: int| others.dom().contains(o) ==> wf(#[trigger] others[o]) && ledger_wf(others[o])
}

pub open spec fn inv(c: Cells) -> bool {
    &&& c.stubs.subset_of(c.presence)
    &&& rows_name_stubs(c)
    &&& wf(c.home) && ledger_wf(c.home)
    &&& others_wf(c.others)
    &&& !c.homed.contains(erased_actor())
}

// The steps. Each one is a transition that the application may make; a stop may come after any.

/// The home cell writes a presence row for cell `o` (with its basis: the trigger asks for a
/// consent when the mechanism needs one).
pub open spec fn write_presence(c: Cells, a: int, o: int) -> Cells {
    Cells { presence: c.presence.insert((a, o)), ..c }
}

/// Cell `o` creates the stub. Allowed by the protocol only after the presence row.
pub open spec fn create_stub_allowed(c: Cells, a: int, o: int) -> bool {
    c.presence.contains((a, o))
}

pub open spec fn create_stub(c: Cells, a: int, o: int) -> Cells {
    Cells { stubs: c.stubs.insert((a, o)), ..c }
}

/// Cell `o` writes a row (a review, a follow, an audit row). Its foreign keys hold.
pub open spec fn add_row_allowed(c: Cells, o: int, k: nat, r: Row) -> bool {
    &&& c.others.dom().contains(o)
    &&& !c.others[o].rows.dom().contains(k)
    &&& row_wf(r)
    &&& forall|a: int| c.homed.contains(a) && names(r, a) ==> c.stubs.contains((a, o))
}

pub open spec fn add_row(c: Cells, o: int, k: nat, r: Row) -> Cells {
    Cells { others: c.others.insert(o, Db { rows: c.others[o].rows.insert(k, r), ..c.others[o] }), ..c }
}

/// Erasure, in the home cell.
pub open spec fn erase_home(c: Cells, a: int) -> Cells {
    Cells { home: erase(c.home, a), ..c }
}

/// Erasure carried along the presence rows to every other cell they name: revoke, delete, mark
/// the stub erased, release.
pub open spec fn walk_cell(c: Cells, a: int, o: int, d: Db) -> Db {
    if c.presence.contains((a, o)) {
        erase(d, a)
    } else {
        d
    }
}

pub open spec fn erase_others(c: Cells, a: int) -> Cells {
    Cells { others: c.others.map_entries(|o: int, d: Db| walk_cell(c, a, o, d)), ..c }
}

// The invariant holds after every step.

pub proof fn theorem_write_presence_keeps_inv(c: Cells, a: int, o: int)
    requires
        inv(c),
    ensures
        inv(write_presence(c, a, o)),
{
}

pub proof fn theorem_create_stub_keeps_inv(c: Cells, a: int, o: int)
    requires
        inv(c),
        create_stub_allowed(c, a, o),
    ensures
        inv(create_stub(c, a, o)),
{
    let n = create_stub(c, a, o);
    assert(n.stubs.subset_of(n.presence));
}

pub proof fn theorem_add_row_keeps_inv(c: Cells, o: int, k: nat, r: Row)
    requires
        inv(c),
        add_row_allowed(c, o, k, r),
    ensures
        inv(add_row(c, o, k, r)),
{
    let n = add_row(c, o, k, r);
    assert forall|p: int, j: nat, a: int|
        n.others.dom().contains(p) && n.others[p].rows.dom().contains(j) && n.homed.contains(a) && #[trigger] names(
            n.others[p].rows[j],
            a,
        ) implies n.stubs.contains((a, p)) by {
        if p != o || j != k {
            assert(c.others[p].rows[j] == n.others[p].rows[j]);
        }
    }
    assert forall|p: int| n.others.dom().contains(p) implies wf(#[trigger] n.others[p]) && ledger_wf(n.others[p]) by {
        if p == o {
            assert forall|j: nat| n.others[p].rows.dom().contains(j) implies row_wf(#[trigger] n.others[p].rows[j]) by {
                if j != k {
                    assert(c.others[p].rows[j] == n.others[p].rows[j]);
                }
            }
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
        inv(erase_others(c, a)),
{
    theorem_erase_is_complete(c.home, a);
    let n = erase_others(c, a);
    assert forall|o: int| n.others.dom().contains(o) implies wf(#[trigger] n.others[o]) && ledger_wf(n.others[o]) by {
        assert(n.others[o] == walk_cell(c, a, o, c.others[o]));
        if c.presence.contains((a, o)) {
            theorem_erase_is_complete(c.others[o], a);
        }
    }
    assert forall|o: int, k: nat, b: int|
        n.others.dom().contains(o) && n.others[o].rows.dom().contains(k) && n.homed.contains(b) && #[trigger] names(
            n.others[o].rows[k],
            b,
        ) implies n.stubs.contains((b, o)) by {
        assert(n.others[o] == walk_cell(c, a, o, c.others[o]));
        if c.presence.contains((a, o)) {
            if b != a {
                lemma_erased_row_names_only_old(c.others[o], a, k, b);
            } else {
                theorem_erase_is_complete(c.others[o], a);
            }
        }
    }
}

/// The theorem: from any state the steps can reach, an erasure that walks the presence rows
/// leaves nothing in any cell that names the person.
pub proof fn theorem_walk_erases_everywhere(c: Cells, a: int)
    requires
        inv(c),
        c.homed.contains(a),
    ensures
        clean(erase_others(erase_home(c, a), a).home, a),
        forall|o: int|
            erase_others(erase_home(c, a), a).others.dom().contains(o) ==> clean(
                #[trigger] erase_others(erase_home(c, a), a).others[o],
                a,
            ),
{
    assert(a != erased_actor());
    let h = erase_home(c, a);
    let n = erase_others(h, a);
    theorem_erase_is_complete(c.home, a);
    assert forall|o: int| n.others.dom().contains(o) implies clean(#[trigger] n.others[o], a) by {
        assert(n.others[o] == walk_cell(h, a, o, h.others[o]));
        assert(h.others[o] == c.others[o]);
        if c.presence.contains((a, o)) {
            theorem_erase_is_complete(c.others[o], a);
        } else {
            // no presence row for o, so no stub there, so no row of o names the person
            assert forall|k: nat| c.others[o].rows.dom().contains(k) implies !names(#[trigger] c.others[o].rows[k], a) by {
                if names(c.others[o].rows[k], a) {
                    assert(c.stubs.contains((a, o)));
                }
            }
        }
    }
}

/// Without the protocol's order a stub can exist with no presence row, and then the walk misses
/// that cell: the order is what the theorem rests on.
pub proof fn witness_stub_before_presence_is_missed(c: Cells, a: int, o: int, k: nat)
    requires
        inv(c),
        c.homed.contains(a),
        !c.presence.contains((a, o)),
        c.others.dom().contains(o),
        !c.others[o].rows.dom().contains(k),
    ensures
        ({
            let wrong = add_row(
                create_stub(c, a, o),
                o,
                k,
                Row { permanent: false, deletes: true, owner: Some(a), actors: seq![], personal_of: Some(a), active: true },
            );
            !clean(erase_others(erase_home(wrong, a), a).others[o], a)
        }),
{
    let r = Row { permanent: false, deletes: true, owner: Some(a), actors: seq![], personal_of: Some(a), active: true };
    let wrong = add_row(create_stub(c, a, o), o, k, r);
    let done = erase_others(erase_home(wrong, a), a);
    assert(done.others[o] == walk_cell(erase_home(wrong, a), a, o, wrong.others[o]));
    assert(done.others[o].rows.dom().contains(k));
    assert(done.others[o].rows[k] == r);
    assert(names(r, a));
}

} // verus!
