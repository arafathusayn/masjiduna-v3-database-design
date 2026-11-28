// SPDX-License-Identifier: AGPL-3.0-only
//! Model of the migration ledger, and the decision of which migration files are pending.
//!
//! Schema object: `platform_schema_migration` (version, name, checksum, applied_at).
//!
//! The migration runner reads the migration files and the ledger rows, and calls `plan_exec`.
//! The runner decides nothing about order or checksums itself. `plan_exec` returns the index
//! of the first pending file, or `None` when the files and the ledger disagree in any way.
use vstd::prelude::*;

verus! {

/// The 32 bytes of a SHA-256, as four words. Equality is exact.
#[derive(Clone, Copy)]
pub struct Checksum {
    pub w0: u64,
    pub w1: u64,
    pub w2: u64,
    pub w3: u64,
}

/// One migration file, or one ledger row: its version and the checksum of its text.
#[derive(Clone, Copy)]
pub struct Entry {
    pub version: u64,
    pub sum: Checksum,
}

/// The files are numbered 1, 2, ..., n, in order, with no gap.
pub open spec fn files_ok(files: Seq<Entry>) -> bool {
    forall|i: int| 0 <= i < files.len() ==> (#[trigger] files[i]).version == i + 1
}

/// The ledger is a prefix of the files: same versions, same checksums, nothing extra.
pub open spec fn ledger_ok(files: Seq<Entry>, applied: Seq<Entry>) -> bool {
    &&& applied.len() <= files.len()
    &&& forall|i: int| 0 <= i < applied.len() ==> #[trigger] applied[i] == files[i]
}

/// The plan: the index of the first pending file, or nothing when anything disagrees.
pub open spec fn plan(files: Seq<Entry>, applied: Seq<Entry>) -> Option<nat> {
    if files_ok(files) && ledger_ok(files, applied) {
        Some(applied.len())
    } else {
        None
    }
}

pub fn checksum_eq(a: &Checksum, b: &Checksum) -> (r: bool)
    ensures
        r == (*a == *b),
{
    a.w0 == b.w0 && a.w1 == b.w1 && a.w2 == b.w2 && a.w3 == b.w3
}

pub fn entry_eq(a: &Entry, b: &Entry) -> (r: bool)
    ensures
        r == (*a == *b),
{
    a.version == b.version && checksum_eq(&a.sum, &b.sum)
}

/// The decision. `Some(k)` means files `k..` are pending, in order, and `k == applied.len()`.
pub fn plan_exec(files: &Vec<Entry>, applied: &Vec<Entry>) -> (r: Option<usize>)
    ensures
        r.is_some() == plan(files@, applied@).is_some(),
        r.is_some() ==> r.unwrap() as nat == plan(files@, applied@).unwrap(),
{
    let mut i: usize = 0;
    while i < files.len()
        invariant
            i <= files.len(),
            forall|j: int| 0 <= j < i ==> (#[trigger] files@[j]).version == j + 1,
        decreases files.len() - i,
    {
        if i as u64 >= u64::MAX || files[i].version != i as u64 + 1 {
            assert(!files_ok(files@)) by {
                if i as u64 >= u64::MAX {
                    // A version is a u64, so position u64::MAX cannot hold version u64::MAX + 1.
                    assert(files@[i as int].version != i + 1);
                }
            }
            return None;
        }
        i += 1;
    }
    assert(files_ok(files@));
    if applied.len() > files.len() {
        return None;
    }
    let mut k: usize = 0;
    while k < applied.len()
        invariant
            applied.len() <= files.len(),
            k <= applied.len(),
            files_ok(files@),
            forall|j: int| 0 <= j < k ==> #[trigger] applied@[j] == files@[j],
        decreases applied.len() - k,
    {
        if !entry_eq(&applied[k], &files[k]) {
            assert(!ledger_ok(files@, applied@));
            return None;
        }
        k += 1;
    }
    assert(ledger_ok(files@, applied@));
    Some(applied.len())
}

/// Applying the first pending file and appending its row keeps the ledger a prefix, and the
/// next plan starts one file later.
pub proof fn theorem_apply_advances(files: Seq<Entry>, applied: Seq<Entry>)
    requires
        plan(files, applied) == Some(applied.len()),
        applied.len() < files.len(),
    ensures
        ledger_ok(files, applied.push(files[applied.len() as int])),
        plan(files, applied.push(files[applied.len() as int])) == Some((applied.len() + 1) as nat),
{
    let next = applied.push(files[applied.len() as int]);
    assert forall|i: int| 0 <= i < next.len() implies #[trigger] next[i] == files[i] by {
        if i < applied.len() {
            assert(next[i] == applied[i]);
        }
    }
}

/// An applied file is never pending again: no pending file has the version of an applied row.
pub proof fn theorem_applied_is_never_pending(files: Seq<Entry>, applied: Seq<Entry>, i: int, j: int)
    requires
        plan(files, applied).is_some(),
        0 <= i < applied.len(),
        applied.len() <= j < files.len(),
    ensures
        files[j].version != applied[i].version,
{
    assert(applied[i] == files[i]);
    assert(files[i].version == i + 1);
    assert(files[j].version == j + 1);
}

/// A ledger row whose checksum differs from its file refuses the whole run.
pub proof fn theorem_changed_checksum_refuses(files: Seq<Entry>, applied: Seq<Entry>, i: int)
    requires
        0 <= i < applied.len(),
        i < files.len(),
        applied[i].version == files[i].version,
        applied[i].sum != files[i].sum,
    ensures
        plan(files, applied).is_none(),
{
}

/// A gap in the file versions refuses the whole run.
pub proof fn theorem_gap_refuses(files: Seq<Entry>, applied: Seq<Entry>, i: int)
    requires
        0 <= i < files.len(),
        files[i].version != i + 1,
    ensures
        plan(files, applied).is_none(),
{
}

/// A ledger row with no file refuses the whole run.
pub proof fn theorem_row_without_file_refuses(files: Seq<Entry>, applied: Seq<Entry>)
    requires
        applied.len() > files.len(),
    ensures
        plan(files, applied).is_none(),
{
}

pub open spec fn sum(n: u64) -> Checksum {
    Checksum { w0: n, w1: 0, w2: 0, w3: 0 }
}

pub open spec fn entry(v: u64, n: u64) -> Entry {
    Entry { version: v, sum: sum(n) }
}

/// The rules are not vacuous. A fresh database has every file pending, a matching ledger
/// leaves the rest pending, and each kind of disagreement is refused.
pub proof fn witness_plans()
    ensures
        plan(seq![entry(1, 7), entry(2, 8)], Seq::empty()) == Some(0nat),
        plan(seq![entry(1, 7), entry(2, 8)], seq![entry(1, 7)]) == Some(1nat),
        plan(seq![entry(1, 7), entry(2, 8)], seq![entry(1, 7), entry(2, 8)]) == Some(2nat),
        // A changed byte in an applied file.
        plan(seq![entry(1, 7), entry(2, 8)], seq![entry(1, 9)]).is_none(),
        // Files 1 and 3: version 2 is missing.
        plan(seq![entry(1, 7), entry(3, 8)], Seq::empty()).is_none(),
        // A ledger row for version 2 with no file 2.
        plan(seq![entry(1, 7)], seq![entry(1, 7), entry(2, 8)]).is_none(),
{
    let f = seq![entry(1, 7), entry(2, 8)];
    assert(files_ok(f)) by {
        assert(f[0].version == 1 && f[1].version == 2);
    }
    let a1 = seq![entry(1, 7)];
    assert(ledger_ok(f, a1)) by {
        assert(a1[0] == f[0]);
    }
    assert(ledger_ok(f, f));
    let bad = seq![entry(1, 9)];
    assert(bad[0] != f[0]);
    let gap = seq![entry(1, 7), entry(3, 8)];
    assert(gap[1].version != 2);
}

// ---------------------------------------------------------------------------------------
// The fleet: one ledger for each cell, every cell running the same files. The fleet is
// consistent when each ledger is a prefix of the same file list. A cell that is behind is still a
// prefix, so cells are upgraded one at a time; the additive gate is what lets an older cell read
// what a newer one writes.
// ---------------------------------------------------------------------------------------

pub open spec fn fleet_ok(files: Seq<Entry>, cells: Seq<Seq<Entry>>) -> bool {
    files_ok(files) && forall|c: int| 0 <= c < cells.len() ==> ledger_ok(files, #[trigger] cells[c])
}

pub fn fleet_check_exec(files: &Vec<Entry>, cells: &Vec<Vec<Entry>>) -> (r: bool)
    ensures
        r == fleet_ok(files@, cells@.map_values(|l: Vec<Entry>| l@)),
{
    let ghost view = cells@.map_values(|l: Vec<Entry>| l@);
    let mut c: usize = 0;
    while c < cells.len()
        invariant
            0 <= c <= cells.len(),
            view == cells@.map_values(|l: Vec<Entry>| l@),
            forall|k: int| 0 <= k < c ==> ledger_ok(files@, #[trigger] view[k]),
            c > 0 ==> files_ok(files@),
        decreases cells.len() - c,
    {
        match plan_exec(files, &cells[c]) {
            Some(_) => {},
            None => {
                assert(view[c as int] == cells[c as int]@);
                return false;
            },
        }
        assert(view[c as int] == cells[c as int]@);
        c += 1;
    }
    if cells.len() == 0 {
        let empty: Vec<Entry> = Vec::new();
        let ok = plan_exec(files, &empty).is_some();
        if !ok {
            assert(ledger_ok(files@, empty@));
        }
        return ok;
    }
    true
}

/// Every cell has applied version `v` (and so every version before it).
pub open spec fn at_least(cells: Seq<Seq<Entry>>, v: u64) -> bool {
    forall|c: int| 0 <= c < cells.len() ==> (#[trigger] cells[c]).len() >= v
}

/// The check an operator runs before the second step of a remap: the fleet is consistent and
/// every cell is at version `v` or later.
pub fn fleet_at_least_exec(files: &Vec<Entry>, cells: &Vec<Vec<Entry>>, v: u64) -> (r: bool)
    ensures
        r == (fleet_ok(files@, cells@.map_values(|l: Vec<Entry>| l@)) && at_least(cells@.map_values(|l: Vec<Entry>| l@), v)),
{
    let ghost view = cells@.map_values(|l: Vec<Entry>| l@);
    if !fleet_check_exec(files, cells) {
        return false;
    }
    let mut c: usize = 0;
    while c < cells.len()
        invariant
            0 <= c <= cells.len(),
            view == cells@.map_values(|l: Vec<Entry>| l@),
            forall|k: int| 0 <= k < c ==> (#[trigger] view[k]).len() >= v,
        decreases cells.len() - c,
    {
        assert(view[c as int] == cells[c as int]@);
        if (cells[c].len() as u64) < v {
            return false;
        }
        c += 1;
    }
    true
}

/// What the check means: every cell has applied exactly file `v`. A remap's second version may
/// rely on its first only when this holds.
pub proof fn theorem_at_least_means_applied(files: Seq<Entry>, cells: Seq<Seq<Entry>>, v: u64, c: int)
    requires
        fleet_ok(files, cells),
        at_least(cells, v),
        1 <= v,
        0 <= c < cells.len(),
    ensures
        v <= files.len(),
        cells[c][v - 1] == files[v - 1],
        files[v - 1].version == v,
{
    assert(ledger_ok(files, cells[c]));
}

/// Upgrading one cell by its next file keeps the fleet consistent; no other cell changes.
pub proof fn theorem_upgrade_one_cell(files: Seq<Entry>, cells: Seq<Seq<Entry>>, c: int)
    requires
        fleet_ok(files, cells),
        0 <= c < cells.len(),
        cells[c].len() < files.len(),
    ensures
        fleet_ok(files, cells.update(c, cells[c].push(files[cells[c].len() as int]))),
{
    let next = cells.update(c, cells[c].push(files[cells[c].len() as int]));
    assert(ledger_ok(files, cells[c]));
    theorem_apply_advances(files, cells[c]);
    assert forall|k: int| 0 <= k < next.len() implies ledger_ok(files, #[trigger] next[k]) by {
        if k != c {
            assert(next[k] == cells[k]);
        }
    }
}

/// Two cells of a consistent fleet never diverge: the shorter ledger is a prefix of the longer.
pub proof fn theorem_cells_never_diverge(files: Seq<Entry>, cells: Seq<Seq<Entry>>, a: int, b: int, i: int)
    requires
        fleet_ok(files, cells),
        0 <= a < cells.len(),
        0 <= b < cells.len(),
        0 <= i < cells[a].len(),
        i < cells[b].len(),
    ensures
        cells[a][i] == cells[b][i],
{
    assert(ledger_ok(files, cells[a]));
    assert(ledger_ok(files, cells[b]));
}

} // verus!
