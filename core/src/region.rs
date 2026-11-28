// SPDX-License-Identifier: AGPL-3.0-only
//! The region of a place, from the current rows of `platform_region_country`.
//!
//! Schema objects: `platform_region_country` (current rows: country, subdivision, region; the
//! subdivision 0 here is the empty subdivision '', the whole country),
//! `platform_region_country_current_uq` (one current row for each country and subdivision), and
//! the mosque triggers `directory_mosque_region_insert` and `directory_mosque_region_country`,
//! which take the most specific row: the row of the mosque's (country, subdivision) if there is
//! one, else the row of its country as a whole. Codes are numbered by the adapter; 0 is no
//! subdivision.
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub struct MapRow {
    pub country: u64,
    /// 0 is the whole country.
    pub sub: u64,
    pub region: u64,
}

/// The unique index: one current row for each (country, subdivision).
pub open spec fn rows_unique(rows: Seq<MapRow>) -> bool {
    forall|i: int, j: int|
        0 <= i < rows.len() && 0 <= j < rows.len() && #[trigger] rows[i].country == #[trigger] rows[j].country
            && rows[i].sub == rows[j].sub ==> i == j
}

pub open spec fn has_row(rows: Seq<MapRow>, c: u64, s: u64) -> bool {
    exists|i: int| 0 <= i < rows.len() && #[trigger] rows[i].country == c && rows[i].sub == s
}

pub open spec fn row_says(rows: Seq<MapRow>, c: u64, s: u64, region: u64) -> bool {
    exists|i: int| 0 <= i < rows.len() && #[trigger] rows[i].country == c && rows[i].sub == s && rows[i].region == region
}

/// The row that decides a place: the subdivision's own row if it has one, else the country's.
pub open spec fn deciding_sub(rows: Seq<MapRow>, c: u64, s: u64) -> u64 {
    if s != 0 && has_row(rows, c, s) {
        s
    } else {
        0
    }
}

/// A cell of `region` accepts a mosque at (c, s): the deciding row names its region.
pub open spec fn accepts(rows: Seq<MapRow>, region: u64, c: u64, s: u64) -> bool {
    row_says(rows, c, deciding_sub(rows, c, s), region)
}

/// With one current row for each key, at most one region accepts a place: no mosque is accepted
/// by two cells.
pub proof fn theorem_one_region_for_a_place(rows: Seq<MapRow>, c: u64, s: u64, r1: u64, r2: u64)
    requires
        rows_unique(rows),
        accepts(rows, r1, c, s),
        accepts(rows, r2, c, s),
    ensures
        r1 == r2,
{
    let d = deciding_sub(rows, c, s);
    let i = choose|i: int| 0 <= i < rows.len() && #[trigger] rows[i].country == c && rows[i].sub == d && rows[i].region == r1;
    let j = choose|j: int| 0 <= j < rows.len() && #[trigger] rows[j].country == c && rows[j].sub == d && rows[j].region == r2;
    assert(i == j);
}

/// Without the unique index two cells could accept the same place: the index is what the theorem
/// rests on.
pub proof fn witness_two_rows_two_cells()
    ensures
        ({
            let rows = seq![MapRow { country: 1, sub: 0, region: 1 }, MapRow { country: 1, sub: 0, region: 2 }];
            !rows_unique(rows) && accepts(rows, 1, 1, 0) && accepts(rows, 2, 1, 0)
        }),
{
    let rows = seq![MapRow { country: 1, sub: 0, region: 1 }, MapRow { country: 1, sub: 0, region: 2 }];
    assert(rows[0].country == 1 && rows[0].sub == 0 && rows[0].region == 1);
    assert(rows[1].country == 1 && rows[1].sub == 0 && rows[1].region == 2);
    assert(!rows_unique(rows)) by {
        assert(rows[0].country == rows[1].country && rows[0].sub == rows[1].sub);
    }
}

fn find(rows: &Vec<MapRow>, c: u64, s: u64) -> (r: Option<usize>)
    ensures
        r matches Some(i) ==> i < rows.len() && rows@[i as int].country == c && rows@[i as int].sub == s,
        r is None ==> !has_row(rows@, c, s),
{
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            0 <= i <= rows.len(),
            forall|k: int| 0 <= k < i ==> !(#[trigger] rows@[k].country == c && rows@[k].sub == s),
        decreases rows.len() - i,
    {
        if rows[i].country == c && rows[i].sub == s {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The region whose cell accepts a mosque at (c, s), if any. The runner compares it with the
/// mosque triggers on SQLite.
pub fn resolve_exec(rows: &Vec<MapRow>, c: u64, s: u64) -> (r: Option<u64>)
    requires
        rows_unique(rows@),
    ensures
        forall|region: u64| accepts(rows@, region, c, s) <==> r == Some(region),
{
    let d = if s != 0 {
        match find(rows, c, s) {
            Some(_) => s,
            None => 0,
        }
    } else {
        0
    };
    assert(d == deciding_sub(rows@, c, s));
    match find(rows, c, d) {
        Some(i) => {
            let region = rows[i].region;
            assert forall|x: u64| accepts(rows@, x, c, s) <==> Some(region) == Some(x) by {
                if accepts(rows@, x, c, s) {
                    let j = choose|j: int| 0 <= j < rows@.len() && #[trigger] rows@[j].country == c && rows@[j].sub == d && rows@[j].region == x;
                    assert(j == i as int);
                }
                if x == region {
                    assert(rows@[i as int].country == c && rows@[i as int].sub == d && rows@[i as int].region == x);
                }
            }
            Some(region)
        },
        None => None,
    }
}

// A change to the map. Schema objects: `platform_region_country_keeps_held_insert` and
// `platform_region_country_keeps_held_until`, which refuse a change after which a mosque this
// cell holds no longer resolves to this cell's region. They read only the mosques of the changed
// country; the theorem below is why that is enough.

/// Every held mosque (a place: country, subdivision) is accepted by this cell's region.
pub open spec fn held_ok(rows: Seq<MapRow>, region: u64, held: Seq<(u64, u64)>) -> bool {
    forall|i: int| 0 <= i < held.len() ==> #[trigger] accepts(rows, region, held[i].0, held[i].1)
}

/// The two maps say the same for every country but `k`: an INSERT of a row of `k`, or the
/// closing of a row of `k`.
pub open spec fn same_outside(a: Seq<MapRow>, b: Seq<MapRow>, k: u64) -> bool {
    forall|c: u64, s: u64, r: u64| c != k ==> (#[trigger] row_says(a, c, s, r) <==> row_says(b, c, s, r))
}

proof fn lemma_has_row_is_some_region(rows: Seq<MapRow>, c: u64, s: u64)
    ensures
        has_row(rows, c, s) <==> exists|r: u64| #[trigger] row_says(rows, c, s, r),
{
    if has_row(rows, c, s) {
        let i = choose|i: int| 0 <= i < rows.len() && #[trigger] rows[i].country == c && rows[i].sub == s;
        assert(row_says(rows, c, s, rows[i].region));
    }
    if exists|r: u64| #[trigger] row_says(rows, c, s, r) {
        let r = choose|r: u64| #[trigger] row_says(rows, c, s, r);
        let i = choose|i: int| 0 <= i < rows.len() && #[trigger] rows[i].country == c && rows[i].sub == s && rows[i].region == r;
        assert(rows[i].country == c && rows[i].sub == s);
    }
}

proof fn lemma_other_country_same(a: Seq<MapRow>, b: Seq<MapRow>, k: u64, region: u64, c: u64, s: u64)
    requires
        same_outside(a, b, k),
        c != k,
    ensures
        accepts(a, region, c, s) <==> accepts(b, region, c, s),
{
    lemma_has_row_is_some_region(a, c, s);
    lemma_has_row_is_some_region(b, c, s);
    if exists|r: u64| #[trigger] row_says(a, c, s, r) {
        let r = choose|r: u64| #[trigger] row_says(a, c, s, r);
        assert(row_says(b, c, s, r));
    }
    if exists|r: u64| #[trigger] row_says(b, c, s, r) {
        let r = choose|r: u64| #[trigger] row_says(b, c, s, r);
        assert(row_says(a, c, s, r));
    }
    assert(deciding_sub(a, c, s) == deciding_sub(b, c, s));
    assert(row_says(a, c, deciding_sub(a, c, s), region) <==> row_says(b, c, deciding_sub(b, c, s), region));
}

/// The theorem: if every held mosque resolved here before a change of country `k`, and every
/// held mosque of `k` still does, then every held mosque still does. So the triggers, which
/// check the mosques of the changed country, keep every held mosque in this cell.
pub proof fn theorem_change_keeps_other_countries(a: Seq<MapRow>, b: Seq<MapRow>, k: u64, region: u64, held: Seq<(u64, u64)>)
    requires
        held_ok(a, region, held),
        same_outside(a, b, k),
        forall|i: int| 0 <= i < held.len() && held[i].0 == k ==> #[trigger] accepts(b, region, held[i].0, held[i].1),
    ensures
        held_ok(b, region, held),
{
    assert forall|i: int| 0 <= i < held.len() implies #[trigger] accepts(b, region, held[i].0, held[i].1) by {
        if held[i].0 != k {
            assert(accepts(a, region, held[i].0, held[i].1));
            lemma_other_country_same(a, b, k, region, held[i].0, held[i].1);
        }
    }
}

/// What the triggers check after a change of country `k`: every held mosque of `k` resolves to
/// this cell's region. The runner compares it with the triggers on SQLite.
pub fn held_of_country_exec(rows: &Vec<MapRow>, region: u64, held: &Vec<(u64, u64)>, k: u64) -> (r: bool)
    requires
        rows_unique(rows@),
    ensures
        r == (forall|i: int| 0 <= i < held@.len() && held@[i].0 == k ==> #[trigger] accepts(rows@, region, held@[i].0, held@[i].1)),
{
    let mut i: usize = 0;
    while i < held.len()
        invariant
            0 <= i <= held.len(),
            rows_unique(rows@),
            forall|j: int| 0 <= j < i && held@[j].0 == k ==> #[trigger] accepts(rows@, region, held@[j].0, held@[j].1),
        decreases held.len() - i,
    {
        let (c, s) = held[i];
        if c == k {
            let got = resolve_exec(rows, c, s);
            if got != Some(region) {
                assert(!accepts(rows@, region, held@[i as int].0, held@[i as int].1));
                return false;
            }
            assert(accepts(rows@, region, c, s));
        }
        i += 1;
    }
    true
}

} // verus!
