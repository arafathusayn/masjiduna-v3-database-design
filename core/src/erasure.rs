// SPDX-License-Identifier: AGPL-3.0-only
//! Model of the erasure of one actor in one cell, and of a restore followed by a replay of the
//! erasure ledger.
//!
//! Schema objects: every table, by its dictionary row: `delete_row` tables lose the subject's
//! rows, the other tables keep their rows and release their actor columns (the `_release`
//! triggers); `identity_actor.erased_at` (set once, `identity_actor_erased_once`);
//! `privacy_erasure_ledger`; the partial unique indexes on active rows, which are why active rows
//! are revoked first.
//!
//! A row is reduced to what erasure acts on: whether its table is permanent, whether erasure
//! deletes it, whose own row it is (its `owner` column, or the owner of its parent through a
//! `part_of` foreign key), its other actor columns (`agent` and `reference` in the dictionary),
//! whose personal value it holds (if any), and whether it is an active row. The dictionary rules
//! (residency.rs) give the well-formedness that the theorems need: a permanent row's erasure is
//! release, and a row that holds an actor's personal value is that actor's own and is deleted by
//! erasure.
//!
//! Erasure is four steps that may stop after any step and be run again from the start:
//! revoke, delete, mark, release. Revoke and delete act only on the subject's own rows; release
//! acts on every column that names the subject. Release refuses to move an actor that is not
//! marked erased, as the release triggers do.
//!
//! Not modelled: a `set_null` table and free text of anyone (`subject` `any`). Nothing finds a
//! person inside free text; an erasure request names those rows, and the application clears them.
use vstd::prelude::*;

verus! {

/// The seeded erased actor. No subject of an erasure is this actor.
pub open spec fn erased_actor() -> int {
    1
}

pub struct Row {
    pub permanent: bool,
    /// The table's erasure action is delete_row.
    pub deletes: bool,
    /// The actor whose own row this is: the owner column, or the owner of the parent row through
    /// a part_of foreign key. None for a row that is the mosque's or the cell's.
    pub owner: Option<int>,
    /// The other actor columns of the row (agents and references), by position.
    pub actors: Seq<int>,
    /// The actor whose personal value the row holds.
    pub personal_of: Option<int>,
    /// A row that a partial unique index on active rows counts.
    pub active: bool,
}

pub struct Db {
    pub rows: Map<nat, Row>,
    /// Actors whose identity_actor.erased_at is set.
    pub erased: Set<int>,
    /// The erasure ledger, in order.
    pub ledger: Seq<int>,
}

/// The dictionary rules, as they apply to rows.
pub open spec fn row_wf(r: Row) -> bool {
    &&& (r.permanent ==> !r.deletes)
    &&& (r.personal_of is Some ==> r.deletes && r.owner == r.personal_of)
}

pub open spec fn wf(db: Db) -> bool {
    forall|k: nat| db.rows.dom().contains(k) ==> row_wf(#[trigger] db.rows[k])
}

pub open spec fn names(r: Row, s: int) -> bool {
    r.owner == Some(s) || r.actors.contains(s) || r.personal_of == Some(s)
}

/// The row is the subject's own.
pub open spec fn owns(r: Row, s: int) -> bool {
    r.owner == Some(s)
}

// ---------------------------------------------------------------------------------------
// The four steps.
// ---------------------------------------------------------------------------------------

/// 1. Revoke the subject's own active rows (grants, attributes) and withdraw its pending
/// requests. A row the subject only granted or decided is someone else's and stays active.
pub open spec fn revoke_row(r: Row, s: int) -> Row {
    if owns(r, s) {
        Row { active: false, ..r }
    } else {
        r
    }
}

pub open spec fn revoke(db: Db, s: int) -> Db {
    Db { rows: db.rows.map_values(|r: Row| revoke_row(r, s)), ..db }
}

/// 2. Delete the subject's own content: every row of a delete_row table that is the subject's.
pub open spec fn deleted(r: Row, s: int) -> bool {
    r.deletes && owns(r, s)
}

pub open spec fn delete(db: Db, s: int) -> Db {
    Db { rows: db.rows.restrict(db.rows.dom().filter(|k: nat| !deleted(db.rows[k], s))), ..db }
}

/// 3. Set erased_at, once, and write the ledger row, once.
pub open spec fn mark(db: Db, s: int) -> Db {
    if db.erased.contains(s) {
        db
    } else {
        Db { erased: db.erased.insert(s), ledger: db.ledger.push(s), ..db }
    }
}

/// 4. Release: every actor column that names the subject is re-pointed to the erased actor. The
/// release triggers allow it only from an actor whose erased_at is set.
pub open spec fn release_row(r: Row, s: int) -> Row {
    Row {
        owner: if r.owner == Some(s) { Some(erased_actor()) } else { r.owner },
        actors: r.actors.map_values(|a: int| if a == s { erased_actor() } else { a }),
        ..r
    }
}

pub open spec fn release(db: Db, s: int) -> Db {
    if db.erased.contains(s) {
        Db { rows: db.rows.map_values(|r: Row| release_row(r, s)), ..db }
    } else {
        db
    }
}

/// The first `n` steps, in order.
pub open spec fn steps(db: Db, s: int, n: nat) -> Db {
    if n == 0 {
        db
    } else if n == 1 {
        revoke(db, s)
    } else if n == 2 {
        delete(revoke(db, s), s)
    } else if n == 3 {
        mark(delete(revoke(db, s), s), s)
    } else {
        release(mark(delete(revoke(db, s), s), s), s)
    }
}

pub open spec fn erase(db: Db, s: int) -> Db {
    steps(db, s, 4)
}

/// After the erasure of `s`, nothing in the cell names `s`: no actor column, no personal value.
pub open spec fn clean(db: Db, s: int) -> bool {
    forall|k: nat| db.rows.dom().contains(k) ==> !names(#[trigger] db.rows[k], s)
}

// ---------------------------------------------------------------------------------------
// Theorems.
// ---------------------------------------------------------------------------------------

proof fn lemma_released_row(r: Row, s: int)
    requires
        s != erased_actor(),
    ensures
        !release_row(r, s).actors.contains(s),
        release_row(r, s).owner != Some(s),
        r.owner != Some(s) ==> release_row(r, s).owner == r.owner,
        release_row(r, s).actors.len() == r.actors.len(),
        forall|i: int| 0 <= i < r.actors.len() ==> release_row(r, s).actors[i] == (if r.actors[i] == s { erased_actor() } else { r.actors[i] }),
        release_row(r, s).personal_of == r.personal_of,
        release_row(r, s).permanent == r.permanent,
        release_row(r, s).deletes == r.deletes,
        release_row(r, s).active == r.active,
        r.actors.contains(s) || release_row(r, s).actors =~= r.actors,
        names(r, s) || release_row(r, s) == r,
        forall|t: int| t != erased_actor() && t != s ==> (release_row(r, s).actors.contains(t) <==> r.actors.contains(t)),
{
    let m = release_row(r, s).actors;
    assert(m.len() == r.actors.len());
    if m.contains(s) {
        let i = choose|i: int| 0 <= i < m.len() && m[i] == s;
        assert(m[i] == (if r.actors[i] == s { erased_actor() } else { r.actors[i] }));
    }
    if !r.actors.contains(s) {
        assert forall|i: int| 0 <= i < m.len() implies m[i] == r.actors[i] by {
            assert(r.actors[i] != s);
        }
        assert(m =~= r.actors);
    }
    if !names(r, s) {
        assert(m =~= r.actors);
        assert(release_row(r, s) == r);
    }
    assert forall|t: int| t != erased_actor() && t != s implies (m.contains(t) <==> r.actors.contains(t)) by {
        if m.contains(t) {
            let i = choose|i: int| 0 <= i < m.len() && m[i] == t;
            assert(r.actors[i] == t);
        }
        if r.actors.contains(t) {
            let i = choose|i: int| 0 <= i < r.actors.len() && r.actors[i] == t;
            assert(m[i] == t);
        }
    }
}

/// The ledger and erased_at are written together, so a marked actor is in the ledger.
pub open spec fn ledger_wf(db: Db) -> bool {
    forall|s: int| db.erased.contains(s) ==> db.ledger.contains(s)
}

/// 1. Complete: after erase(s), nothing names s, and s is marked erased and in the ledger.
pub proof fn theorem_erase_is_complete(db: Db, s: int)
    requires
        wf(db),
        ledger_wf(db),
        s != erased_actor(),
    ensures
        clean(erase(db, s), s),
        erase(db, s).erased.contains(s),
        erase(db, s).ledger.contains(s),
        wf(erase(db, s)),
        ledger_wf(erase(db, s)),
{
    let d1 = revoke(db, s);
    let d2 = delete(d1, s);
    let d3 = mark(d2, s);
    let d4 = release(d3, s);
    assert(d3.erased.contains(s));
    assert forall|k: nat| d4.rows.dom().contains(k) implies !names(#[trigger] d4.rows[k], s) && row_wf(d4.rows[k]) by {
        let r = db.rows[k];
        assert(row_wf(r));
        lemma_released_row(d3.rows[k], s);
        assert(!deleted(revoke_row(r, s), s));
    }
    if !d2.erased.contains(s) {
        assert(d3.ledger[d3.ledger.len() - 1] == s);
        assert(d2.erased == db.erased && d2.ledger == db.ledger);
        assert forall|t: int| d3.erased.contains(t) implies d3.ledger.contains(t) by {
            if t != s {
                assert(d2.erased.contains(t));
                assert(d2.ledger.contains(t));
                let i = choose|i: int| 0 <= i < d2.ledger.len() && d2.ledger[i] == t;
                assert(d3.ledger[i] == t);
            } else {
                assert(d3.ledger[d3.ledger.len() - 1] == s);
            }
        }
    }
}

/// 2. Rows that do not name s are unchanged, and kept.
pub proof fn theorem_other_rows_unchanged(db: Db, s: int, k: nat)
    requires
        s != erased_actor(),
        db.rows.dom().contains(k),
        !names(db.rows[k], s),
    ensures
        erase(db, s).rows.dom().contains(k),
        erase(db, s).rows[k] == db.rows[k],
{
    let r = db.rows[k];
    assert(revoke_row(r, s) == r);
    lemma_released_row(r, s);
}

/// 2a. The subject's own content is gone: a row of a delete_row table that is the subject's own
/// is not in the cell after the erasure.
pub proof fn theorem_own_content_deleted(db: Db, s: int, k: nat)
    requires
        db.rows.dom().contains(k),
        owns(db.rows[k], s),
        db.rows[k].deletes,
    ensures
        !erase(db, s).rows.dom().contains(k),
{
    assert(deleted(revoke_row(db.rows[k], s), s));
}

/// 2b. Bystanders: a row that is not the subject's own is kept, its active flag is unchanged,
/// its owner is unchanged, and it differs from before only in the actor columns that held the
/// subject, which now hold the erased actor.
pub proof fn theorem_bystander_rows_kept(db: Db, s: int, k: nat)
    requires
        wf(db),
        s != erased_actor(),
        db.rows.dom().contains(k),
        !owns(db.rows[k], s),
    ensures
        erase(db, s).rows.dom().contains(k),
        erase(db, s).rows[k] == release_row(db.rows[k], s),
        erase(db, s).rows[k].active == db.rows[k].active,
        erase(db, s).rows[k].owner == db.rows[k].owner,
        erase(db, s).rows[k].personal_of == db.rows[k].personal_of,
        erase(db, s).rows[k].actors.len() == db.rows[k].actors.len(),
        forall|i: int|
            0 <= i < db.rows[k].actors.len() ==> #[trigger] erase(db, s).rows[k].actors[i] == (if db.rows[k].actors[i] == s {
                erased_actor()
            } else {
                db.rows[k].actors[i]
            }),
{
    let r = db.rows[k];
    assert(revoke_row(r, s) == r);
    assert(!deleted(r, s));
    let d3 = mark(delete(revoke(db, s), s), s);
    assert(d3.erased.contains(s));
    assert(d3.rows[k] == r);
    lemma_released_row(r, s);
}

/// 3. A permanent table keeps every row.
pub proof fn theorem_permanent_rows_kept(db: Db, s: int, k: nat)
    requires
        wf(db),
        db.rows.dom().contains(k),
        db.rows[k].permanent,
    ensures
        erase(db, s).rows.dom().contains(k),
        erase(db, s).rows[k].permanent,
{
    assert(row_wf(db.rows[k]));
}

/// 4. Release creates no active row owned by the erased actor, so two erased people never
/// collide on a partial unique index of active rows (those indexes are keyed by the owner).
pub proof fn theorem_release_adds_no_active_row(db: Db, s: int, k: nat)
    requires
        s != erased_actor(),
        erase(db, s).rows.dom().contains(k),
        erase(db, s).rows[k].active,
        erase(db, s).rows[k].owner == Some(erased_actor()),
    ensures
        db.rows[k].active,
        db.rows[k].owner == Some(erased_actor()),
{
    let r = db.rows[k];
    let d3 = mark(delete(revoke(db, s), s), s);
    lemma_released_row(d3.rows[k], s);
    if owns(r, s) {
        assert(!revoke_row(r, s).active);
    } else {
        assert(revoke_row(r, s) == r);
    }
}

/// 5. Release refuses an actor that is not marked erased: nothing changes.
pub proof fn theorem_release_needs_erased_at(db: Db, s: int)
    requires
        !db.erased.contains(s),
    ensures
        release(db, s) == db,
{
}

proof fn lemma_erase_of_clean(e: Db, s: int)
    requires
        clean(e, s),
        e.erased.contains(s),
        s != erased_actor(),
    ensures
        revoke(e, s) == e,
        delete(e, s) == e,
        mark(e, s) == e,
        release(e, s) == e,
{
    assert forall|k: nat| e.rows.dom().contains(k) implies revoke_row(e.rows[k], s) == e.rows[k] && !deleted(e.rows[k], s)
        && release_row(e.rows[k], s) == e.rows[k] by {
        let r = e.rows[k];
        assert(!names(r, s));
        lemma_released_row(r, s);
    }
    assert(revoke(e, s).rows =~= e.rows);
    assert(delete(e, s).rows =~= e.rows);
    assert(release(e, s).rows =~= e.rows);
}

/// 6. Twice equals once.
pub proof fn theorem_erase_is_idempotent(db: Db, s: int)
    requires
        wf(db),
        ledger_wf(db),
        s != erased_actor(),
    ensures
        erase(erase(db, s), s) == erase(db, s),
{
    let e = erase(db, s);
    theorem_erase_is_complete(db, s);
    lemma_erase_of_clean(e, s);
}

/// 7. Resumable: if the steps stop after any of them, running the erasure again from the start
/// gives the same database as one run that did not stop.
pub proof fn theorem_erase_is_resumable(db: Db, s: int, n: nat)
    requires
        wf(db),
        ledger_wf(db),
        s != erased_actor(),
        n <= 4,
    ensures
        erase(steps(db, s, n), s) == erase(db, s),
{
    let d1 = revoke(db, s);
    let d2 = delete(d1, s);
    let d3 = mark(d2, s);
    // revoke is idempotent and the later steps keep a revoked row revoked
    assert(revoke(d1, s).rows =~= d1.rows);
    assert(revoke(d1, s) == d1);
    assert(delete(d2, s).rows =~= d2.rows);
    assert(delete(d2, s) == d2);
    assert forall|k: nat| d2.rows.dom().contains(k) implies revoke_row(d2.rows[k], s) == d2.rows[k] by {
        let r = db.rows[k];
        if owns(r, s) {
            assert(revoke_row(revoke_row(r, s), s) == revoke_row(r, s));
        }
    }
    assert(revoke(d2, s).rows =~= d2.rows);
    assert(revoke(d2, s) == d2);
    assert(mark(d3, s) == d3);
    assert(revoke(d3, s).rows =~= d3.rows);
    assert(revoke(d3, s) == d3);
    assert(delete(d3, s).rows =~= d3.rows);
    assert(delete(d3, s) == d3);
    if n == 4 {
        theorem_erase_is_idempotent(db, s);
    }
}

// ---------------------------------------------------------------------------------------
// The decisions of the model, as functions the runner calls on each row of a real cell.
// ---------------------------------------------------------------------------------------

/// Whether erasure of the subject deletes the row: its table is delete_row and the row is the
/// subject's own.
pub fn goes_exec(deletes: bool, owned: bool) -> (r: bool)
    ensures
        forall|row: Row, s: int| row.deletes == deletes && (row.owner == Some(s)) == owned ==> r == deleted(row, s),
{
    deletes && owned
}

/// Whether erasure of the subject revokes the row (sets it inactive): it is the subject's own.
pub fn revoked_exec(active: bool, owned: bool) -> (r: bool)
    ensures
        forall|row: Row, s: int| row.active == active && (row.owner == Some(s)) == owned ==> r == (row.active
            && !revoke_row(row, s).active),
{
    active && owned
}

// ---------------------------------------------------------------------------------------
// Restore and replay.
// ---------------------------------------------------------------------------------------

/// The erasures of a ledger, replayed in order on a database (a restored backup).
pub open spec fn replay(db: Db, l: Seq<int>) -> Db
    decreases l.len(),
{
    if l.len() == 0 {
        db
    } else {
        erase(replay(db, l.drop_last()), l.last())
    }
}

proof fn lemma_erase_keeps_clean(d: Db, s: int, t: int)
    requires
        clean(d, t),
        s != erased_actor(),
        t != erased_actor(),
    ensures
        clean(erase(d, s), t),
{
    let d3 = mark(delete(revoke(d, s), s), s);
    assert forall|k: nat| erase(d, s).rows.dom().contains(k) implies !names(#[trigger] erase(d, s).rows[k], t) by {
        let r = d.rows[k];
        assert(!names(r, t));
        lemma_released_row(d3.rows[k], s);
        if t != s {
            assert(!d3.rows[k].actors.contains(t));
            assert(d3.rows[k].owner != Some(t));
        }
    }
}

proof fn lemma_replay_wf(db: Db, l: Seq<int>)
    requires
        wf(db),
        ledger_wf(db),
        forall|i: int| 0 <= i < l.len() ==> l[i] != erased_actor(),
    ensures
        wf(replay(db, l)),
        ledger_wf(replay(db, l)),
    decreases l.len(),
{
    if l.len() > 0 {
        let p = l.drop_last();
        assert forall|i: int| 0 <= i < p.len() implies p[i] != erased_actor() by {
            assert(p[i] == l[i]);
        }
        lemma_replay_wf(db, p);
        assert(l.last() == l[l.len() - 1]);
        theorem_erase_is_complete(replay(db, p), l.last());
    }
}

/// 8. Restore any earlier copy of the cell and replay the ledger: no erased subject is named.
pub proof fn theorem_restore_then_replay_is_clean(db: Db, l: Seq<int>, i: int)
    requires
        wf(db),
        ledger_wf(db),
        forall|j: int| 0 <= j < l.len() ==> l[j] != erased_actor(),
        0 <= i < l.len(),
    ensures
        clean(replay(db, l), l[i]),
    decreases l.len(),
{
    let p = l.drop_last();
    assert forall|j: int| 0 <= j < p.len() implies p[j] != erased_actor() by {
        assert(p[j] == l[j]);
    }
    lemma_replay_wf(db, p);
    assert(l.last() == l[l.len() - 1]);
    if i == l.len() - 1 {
        theorem_erase_is_complete(replay(db, p), l.last());
    } else {
        assert(p[i] == l[i]);
        theorem_restore_then_replay_is_clean(db, p, i);
        lemma_erase_keeps_clean(replay(db, p), l.last(), l[i]);
    }
}

} // verus!
