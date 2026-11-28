// SPDX-License-Identifier: AGPL-3.0-only
//! The dictionary rules: what every table and column must say about personal data, residency and
//! erasure, checked against the schema itself.
//!
//! Schema objects: `platform_data_table` and `platform_data_dictionary` (current rows), and the
//! catalogue: columns, NOT NULL, foreign keys, and the BEFORE triggers that refuse a DELETE, fix
//! a column, carry a release exception, or keep a home-only table in the actor's cell. The adapter
//! reads those into the structs below; this module decides. The migration flow calls
//! `check_exec` next to the additive gate, so a migration that adds a column with no dictionary
//! row, or a row that breaks a rule, is refused.
use vstd::prelude::*;

verus! {

// Category of a column.
pub const CAT_NONE: u8 = 0;
/// An identifier that is, or may be, an actor's.
pub const CAT_PSEUDONYM: u8 = 1;
/// Personal only through an actor column of the same row, which a release re-points.
pub const CAT_ATTACHED: u8 = 2;
pub const CAT_PERSONAL: u8 = 3;
pub const CAT_SENSITIVE: u8 = 4;
pub const CAT_SECRET_HASH: u8 = 5;

// Whom a column is about.
pub const SUBJ_NONE: u8 = 0;
pub const SUBJ_ACTOR: u8 = 1;
pub const SUBJ_NON_ACTOR: u8 = 2;
/// Free text that may name anyone.
pub const SUBJ_ANY: u8 = 3;

// Residency of a table.
pub const RES_HOME_ONLY: u8 = 0;
pub const RES_LOCAL: u8 = 1;
pub const RES_SAME_EVERYWHERE: u8 = 2;
pub const RES_CELL_LOG: u8 = 3;

// Erasure action of a table.
pub const ER_DELETE_ROW: u8 = 0;
pub const ER_RELEASE: u8 = 1;
pub const ER_SET_NULL: u8 = 2;
pub const ER_KEEP: u8 = 3;
/// identity_actor: the row stays as the tombstone.
pub const ER_TOMBSTONE: u8 = 4;
/// privacy_erasure_ledger: keeps the id of an erased subject, so a replay reaches a restore.
pub const ER_LEDGER: u8 = 5;

// What an erasure of an actor does through a column (the dictionary's actor_role).
pub const ROLE_NONE: u8 = 0;
/// The row is the person's own: revoked, and deleted in a delete_row table.
pub const ROLE_OWNER: u8 = 1;
/// The person acted on a row that is someone else's or the mosque's: only released.
pub const ROLE_AGENT: u8 = 2;
/// An id that may be an actor's, with no foreign key: only released.
pub const ROLE_REFERENCE: u8 = 3;
/// A foreign key to a row of the same owner: the row goes with its parent.
pub const ROLE_PART_OF: u8 = 4;

/// One column, as the catalogue and the dictionary describe it.
#[derive(Clone, Copy)]
pub struct Col {
    /// Current dictionary rows for this column.
    pub described: u64,
    pub cat: u8,
    pub subj: u8,
    pub nullable: bool,
    /// A BEFORE UPDATE trigger with no WHEN refuses a change of this column.
    pub fixed: bool,
    /// The column has a release trigger: a change only to the seeded erased actor, from an
    /// actor whose erased_at is set.
    pub release: bool,
    /// The column has a foreign key to identity_actor.
    pub actor_fk: bool,
    pub published: bool,
    /// The legal class is 'public'.
    pub public_class: bool,
    pub role: u8,
    /// For a part_of column: it is a foreign key, and the table it names has an owner or a
    /// part_of column.
    pub part_of_ok: bool,
}

/// One table.
pub struct Tab {
    /// Current platform_data_table rows for this table.
    pub described: u64,
    pub residency: u8,
    pub erasure: u8,
    /// A BEFORE DELETE trigger refuses every delete.
    pub permanent: bool,
    /// The table has its home-only trigger.
    pub home_trigger: bool,
    /// The table has an actor column, or a foreign key to a home-only table.
    pub home_link: bool,
    pub cols: Vec<Col>,
}

pub open spec fn is_personal(cat: u8) -> bool {
    cat == CAT_PERSONAL || cat == CAT_SENSITIVE
}

/// An identifier that may be the subject's must be movable to the erased actor, unless the
/// erasure deletes every row in which it holds the subject: an owner column of a delete_row
/// table. An agent or a reference in a delete_row table sits in rows that are someone else's,
/// which are kept, so it needs the release path too. An identifier of a person who is not an
/// actor names a row that the erasure deletes. The tombstone and the ledger keep the id on
/// purpose.
pub open spec fn needs_release(c: Col, erasure: u8) -> bool {
    c.cat == CAT_PSEUDONYM && c.subj != SUBJ_NON_ACTOR && !(erasure == ER_DELETE_ROW && c.role == ROLE_OWNER) && erasure
        != ER_TOMBSTONE && erasure != ER_LEDGER
}

/// An identifier that is, or may be, an actor's.
pub open spec fn actor_bearing(c: Col) -> bool {
    c.cat == CAT_PSEUDONYM && (c.subj == SUBJ_ACTOR || c.subj == SUBJ_ANY)
}

/// The role rules: every actor-bearing id says what erasure does through it, and each role sits
/// on the right kind of column.
pub open spec fn role_ok(c: Col) -> bool {
    &&& c.role <= ROLE_PART_OF
    &&& (actor_bearing(c) ==> c.role == ROLE_OWNER || c.role == ROLE_AGENT || c.role == ROLE_REFERENCE)
    &&& (c.role == ROLE_OWNER ==> actor_bearing(c))
    &&& (c.role == ROLE_AGENT ==> c.cat == CAT_PSEUDONYM && c.subj == SUBJ_ACTOR)
    &&& (c.role == ROLE_REFERENCE ==> c.cat == CAT_PSEUDONYM && c.subj == SUBJ_ANY)
    &&& (c.role == ROLE_PART_OF ==> c.part_of_ok)
}

/// The column rules. `permanent` and `erasure` are the table's.
pub open spec fn col_ok(permanent: bool, erasure: u8, c: Col) -> bool {
    // 1. exactly one dictionary row
    &&& c.described == 1
    // 5. a foreign key to the actor table is a pseudonym
    &&& (c.actor_fk ==> c.cat == CAT_PSEUDONYM)
    // 6. a published column is of the public class
    &&& (c.published ==> c.public_class)
    // 2 and 3, for an actor or a named person: no such column in a permanent table, and its
    //    row is deleted or the column is set to NULL
    &&& (is_personal(c.cat) && c.subj != SUBJ_ANY ==> !permanent && (erasure == ER_DELETE_ROW || (erasure == ER_SET_NULL
        && c.nullable)))
    // 2 and 3, for free text of anyone: the row can be deleted, or the text set to NULL or edited
    &&& (is_personal(c.cat) && c.subj == SUBJ_ANY ==> !permanent || c.nullable || !c.fixed)
    // an attached value only where the table's erasure is release
    &&& (c.cat == CAT_ATTACHED ==> erasure == ER_RELEASE)
    // every identifier that may be the subject's has a release path
    &&& (needs_release(c, erasure) ==> c.release || !c.fixed)
    &&& role_ok(c)
}

pub open spec fn cols_ok(permanent: bool, erasure: u8, cols: Seq<Col>) -> bool {
    forall|j: int| 0 <= j < cols.len() ==> col_ok(permanent, erasure, #[trigger] cols[j])
}

/// The table rules.
pub open spec fn tab_head_ok(t: Tab) -> bool {
    &&& t.described == 1
    // 4. a home-only table holds its trigger, and only a home-only table does
    &&& (t.residency == RES_HOME_ONLY <==> t.home_trigger)
    &&& (t.residency == RES_HOME_ONLY ==> t.home_link)
    // a table whose rows erasure deletes can be deleted from
    &&& (t.erasure == ER_DELETE_ROW ==> !t.permanent)
}

/// A personal, sensitive or secret value of an actor.
pub open spec fn holds_actor_value(c: Col) -> bool {
    c.subj == SUBJ_ACTOR && (is_personal(c.cat) || c.cat == CAT_SECRET_HASH)
}

pub open spec fn has_owner(cols: Seq<Col>) -> bool {
    exists|j: int| 0 <= j < cols.len() && (#[trigger] cols[j].role == ROLE_OWNER || cols[j].role == ROLE_PART_OF)
}

pub open spec fn has_actor_value(cols: Seq<Col>) -> bool {
    exists|j: int| 0 <= j < cols.len() && holds_actor_value(#[trigger] cols[j])
}

/// An actor's own value sits only in a row that is that actor's: the table is delete_row and has
/// an owner column or a part_of column, so the erasure of the owner deletes it. A table with no
/// owner (a mosque's staff, the people of a session) is never reached by an actor's erasure.
pub open spec fn ownership_ok(t: Tab) -> bool {
    has_actor_value(t.cols@) ==> t.erasure == ER_DELETE_ROW && has_owner(t.cols@)
}

pub open spec fn tab_ok(t: Tab) -> bool {
    tab_head_ok(t) && cols_ok(t.permanent, t.erasure, t.cols@) && ownership_ok(t)
}

/// The whole rule: no dictionary row names a table or column that does not exist, and every
/// table passes.
pub open spec fn dictionary_ok(ts: Seq<Tab>, orphans: u64) -> bool {
    orphans == 0 && forall|i: int| 0 <= i < ts.len() ==> tab_ok(#[trigger] ts[i])
}

pub fn col_ok_exec(permanent: bool, erasure: u8, c: &Col) -> (r: bool)
    ensures
        r == col_ok(permanent, erasure, *c),
{
    let personal = c.cat == CAT_PERSONAL || c.cat == CAT_SENSITIVE;
    let release_needed = c.cat == CAT_PSEUDONYM && c.subj != SUBJ_NON_ACTOR && !(erasure == ER_DELETE_ROW && c.role
        == ROLE_OWNER) && erasure != ER_TOMBSTONE && erasure != ER_LEDGER;
    c.described == 1 && (!c.actor_fk || c.cat == CAT_PSEUDONYM) && (!c.published || c.public_class) && (!(personal
        && c.subj != SUBJ_ANY) || (!permanent && (erasure == ER_DELETE_ROW || (erasure == ER_SET_NULL && c.nullable))))
        && (!(personal && c.subj == SUBJ_ANY) || !permanent || c.nullable || !c.fixed) && (c.cat != CAT_ATTACHED
        || erasure == ER_RELEASE) && (!release_needed || c.release || !c.fixed) && role_ok_exec(c)
}

pub fn role_ok_exec(c: &Col) -> (r: bool)
    ensures
        r == role_ok(*c),
{
    let bearing = c.cat == CAT_PSEUDONYM && (c.subj == SUBJ_ACTOR || c.subj == SUBJ_ANY);
    c.role <= ROLE_PART_OF && (!bearing || c.role == ROLE_OWNER || c.role == ROLE_AGENT || c.role == ROLE_REFERENCE)
        && (c.role != ROLE_OWNER || bearing) && (c.role != ROLE_AGENT || (c.cat == CAT_PSEUDONYM && c.subj
        == SUBJ_ACTOR)) && (c.role != ROLE_REFERENCE || (c.cat == CAT_PSEUDONYM && c.subj == SUBJ_ANY)) && (c.role
        != ROLE_PART_OF || c.part_of_ok)
}

/// Where a table fails: at its own rules, or at a column.
pub enum Failure {
    Table,
    Column(usize),
}

pub fn tab_check_exec(t: &Tab) -> (r: Option<Failure>)
    ensures
        (r matches None) <==> tab_ok(*t),
        r matches Some(Failure::Column(j)) ==> j < t.cols.len() && !col_ok(t.permanent, t.erasure, t.cols@[j as int]),
        r matches Some(Failure::Table) ==> !tab_head_ok(*t) || !ownership_ok(*t),
{
    let head = t.described == 1 && ((t.residency == RES_HOME_ONLY) == t.home_trigger) && (t.residency != RES_HOME_ONLY
        || t.home_link) && (t.erasure != ER_DELETE_ROW || !t.permanent);
    if !head {
        return Some(Failure::Table);
    }
    let mut j: usize = 0;
    while j < t.cols.len()
        invariant
            0 <= j <= t.cols.len(),
            forall|k: int| 0 <= k < j ==> col_ok(t.permanent, t.erasure, #[trigger] t.cols@[k]),
        decreases t.cols.len() - j,
    {
        if !col_ok_exec(t.permanent, t.erasure, &t.cols[j]) {
            return Some(Failure::Column(j));
        }
        j += 1;
    }
    let mut owner = false;
    let mut value = false;
    let mut j: usize = 0;
    while j < t.cols.len()
        invariant
            0 <= j <= t.cols.len(),
            owner == exists|k: int| 0 <= k < j && (#[trigger] t.cols@[k].role == ROLE_OWNER || t.cols@[k].role == ROLE_PART_OF),
            value == exists|k: int| 0 <= k < j && holds_actor_value(#[trigger] t.cols@[k]),
        decreases t.cols.len() - j,
    {
        let c = &t.cols[j];
        if c.role == ROLE_OWNER || c.role == ROLE_PART_OF {
            owner = true;
        }
        if c.subj == SUBJ_ACTOR && (c.cat == CAT_PERSONAL || c.cat == CAT_SENSITIVE || c.cat == CAT_SECRET_HASH) {
            value = true;
        }
        j += 1;
    }
    if value && !(t.erasure == ER_DELETE_ROW && owner) {
        return Some(Failure::Table);
    }
    None
}

/// The check the migration flow calls. None means every rule holds; otherwise the first table
/// that fails, and where.
pub fn check_exec(ts: &Vec<Tab>, orphans: u64) -> (r: Option<(usize, Failure)>)
    ensures
        (r matches None) <==> dictionary_ok(ts@, orphans),
        r matches Some((i, _)) ==> orphans != 0 || (i < ts.len() && !tab_ok(ts@[i as int])),
{
    if orphans != 0 {
        return Some((0, Failure::Table));
    }
    let mut i: usize = 0;
    while i < ts.len()
        invariant
            0 <= i <= ts.len(),
            orphans == 0,
            forall|k: int| 0 <= k < i ==> tab_ok(#[trigger] ts@[k]),
        decreases ts.len() - i,
    {
        match tab_check_exec(&ts[i]) {
            Some(f) => {
                return Some((i, f));
            },
            None => {},
        }
        i += 1;
    }
    None
}

/// What passing means for a permanent table: no column in it holds a personal or sensitive
/// value of an actor or a named person.
pub proof fn theorem_permanent_holds_no_personal_value(ts: Seq<Tab>, orphans: u64, i: int, j: int)
    requires
        dictionary_ok(ts, orphans),
        0 <= i < ts.len(),
        ts[i].permanent,
        0 <= j < ts[i].cols@.len(),
        ts[i].cols@[j].subj != SUBJ_ANY,
    ensures
        !is_personal(ts[i].cols@[j].cat),
{
    assert(tab_ok(ts[i]));
    assert(col_ok(ts[i].permanent, ts[i].erasure, ts[i].cols@[j]));
}

/// What passing means for an attached value: every identifier of the row that may be an actor's
/// can be moved to the erased actor, so after the release no actor column of the row names the
/// subject and the value is attached to no one.
pub proof fn theorem_attached_rows_can_be_released(ts: Seq<Tab>, orphans: u64, i: int, a: int, j: int)
    requires
        dictionary_ok(ts, orphans),
        0 <= i < ts.len(),
        0 <= a < ts[i].cols@.len(),
        ts[i].cols@[a].cat == CAT_ATTACHED,
        0 <= j < ts[i].cols@.len(),
        ts[i].cols@[j].cat == CAT_PSEUDONYM,
        ts[i].cols@[j].subj != SUBJ_NON_ACTOR,
    ensures
        ts[i].erasure == ER_RELEASE,
        ts[i].cols@[j].release || !ts[i].cols@[j].fixed,
{
    assert(tab_ok(ts[i]));
    assert(col_ok(ts[i].permanent, ts[i].erasure, ts[i].cols@[a]));
    assert(col_ok(ts[i].permanent, ts[i].erasure, ts[i].cols@[j]));
}

/// What passing means for an actor's own value: the erasure of its owner reaches it. It sits in
/// a delete_row table that has an owner or a part_of column, and that column has the right kind.
pub proof fn theorem_actor_values_are_owned(ts: Seq<Tab>, orphans: u64, i: int, j: int)
    requires
        dictionary_ok(ts, orphans),
        0 <= i < ts.len(),
        0 <= j < ts[i].cols@.len(),
        holds_actor_value(ts[i].cols@[j]),
    ensures
        ts[i].erasure == ER_DELETE_ROW,
        exists|o: int|
            0 <= o < ts[i].cols@.len() && (#[trigger] ts[i].cols@[o].role == ROLE_OWNER && actor_bearing(ts[i].cols@[o])
                || ts[i].cols@[o].role == ROLE_PART_OF && ts[i].cols@[o].part_of_ok),
{
    assert(tab_ok(ts[i]));
    assert(has_actor_value(ts[i].cols@));
    let o = choose|o: int| 0 <= o < ts[i].cols@.len() && (#[trigger] ts[i].cols@[o].role == ROLE_OWNER || ts[i].cols@[o].role == ROLE_PART_OF);
    assert(col_ok(ts[i].permanent, ts[i].erasure, ts[i].cols@[o]));
}

/// A column with no dictionary row is refused: the example of a migration that adds a column
/// and forgets its classification.
pub proof fn witness_undescribed_column_is_refused(t: Tab)
    requires
        t.cols@.len() == 1,
        t.cols@[0].described == 0,
    ensures
        !dictionary_ok(seq![t], 0),
{
    assert(seq![t][0] == t);
    assert(!col_ok(t.permanent, t.erasure, t.cols@[0]));
}

} // verus!
