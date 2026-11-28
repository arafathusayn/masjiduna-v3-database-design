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

} // verus!
