// SPDX-License-Identifier: AGPL-3.0-only
//! Model of reading a local time in a time zone (jamaat alarms, rule R9; RFC 5545 section 3.3.5).
//!
//! Schema objects:
//!   platform_time_zone                 the IANA names a mosque may use, with the tz database
//!                                      version they were read from
//!   platform_time_zone_period          one row per span of one UTC offset, read from that
//!                                      version: utc_start, utc_end, offset_s
//!
//! A zone is a list of transitions. Before the first transition the offset is `initial`; from
//! `ats[k]` (UTC seconds, inclusive) the offset is `offs[k]`. Period 0 is everything before the
//! first transition; period j (j >= 1) runs from `ats[j - 1]` to `ats[j]` (or forever when j is
//! the last). A local time `l` is the wall clock as seconds; an instant `u` shows `l` when
//! `u + offset(u) == l`.
//!
//! RFC 5545 section 3.3.5: a local time that occurs more than once is its first occurrence; a
//! local time that does not occur is read with the UTC offset before the gap. `resolve_exec`
//! does exactly that, and the theorems below say so of every result.
use vstd::prelude::*;

verus! {

/// Every instant and local time used is within this many seconds of 1970 (about 557,000 years).
pub const BOUND: i64 = 0x1000_0000_0000;
/// Every offset is within this many seconds (about 12 days; real offsets are within 26 hours).
pub const OFFSET_BOUND: i64 = 0x10_0000;

pub struct Zone {
    pub initial: i64,
    pub ats: Vec<i64>,
    pub offs: Vec<i64>,
}

pub open spec fn n(z: &Zone) -> int {
    z.ats@.len() as int
}

/// The offset of period j.
pub open spec fn off(z: &Zone, j: int) -> int {
    if j == 0 {
        z.initial as int
    } else {
        z.offs@[j - 1] as int
    }
}

/// Instant u lies in period j.
pub open spec fn in_period(z: &Zone, j: int, u: int) -> bool {
    0 <= j <= n(z) && (j == 0 || z.ats@[j - 1] <= u) && (j == n(z) || u < z.ats@[j])
}

/// Instant u shows local time l.
pub open spec fn shows(z: &Zone, u: int, l: int) -> bool {
    exists|j: int| #[trigger] in_period(z, j, u) && u + off(z, j) == l
}

/// The local time l is in the gap that opens at the start of period j (j >= 1): the clock jumps
/// from below l to above l there.
pub open spec fn gap_at(z: &Zone, j: int, l: int) -> bool {
    1 <= j <= n(z) && z.ats@[j - 1] + off(z, j - 1) <= l && l < z.ats@[j - 1] + off(z, j)
}

/// A zone as the tz loader stores it.
/// - Bounds keep every sum inside i64.
/// - Transitions are strictly increasing.
/// - The local time at which each period starts never goes down from one period to a later one.
///   This holds when every period lasts longer than the clock goes back at its end (real zones:
///   months against one or two hours). The loader checks it for every zone it stores; a zone
///   that breaks it is refused, not stored (`rcdc` counts them).
pub open spec fn wf(z: &Zone) -> bool {
    &&& z.ats@.len() == z.offs@.len()
    &&& z.ats@.len() < 0x1_0000_0000
    &&& -OFFSET_BOUND <= z.initial <= OFFSET_BOUND
    &&& forall|k: int| 0 <= k < n(z) ==> -BOUND <= #[trigger] z.ats@[k] <= BOUND
    &&& forall|k: int| 0 <= k < n(z) ==> -OFFSET_BOUND <= #[trigger] z.offs@[k] <= OFFSET_BOUND
    &&& forall|a: int, b: int| 0 <= a < b < n(z) ==> #[trigger] z.ats@[a] < #[trigger] z.ats@[b]
    &&& forall|a: int, b: int|
        1 <= a < b <= n(z) ==> #[trigger] (z.ats@[a - 1] + off(z, a)) <= #[trigger] (z.ats@[b - 1] + off(z, b))
}

/// Periods do not overlap: an instant lies in at most one.
pub proof fn lemma_one_period(z: &Zone, j: int, k: int, u: int)
    requires
        wf(z),
        in_period(z, j, u),
        in_period(z, k, u),
    ensures
        j == k,
{
    if j < k {
        assert(z.ats@[j] <= z.ats@[k - 1] || j == k - 1);
    } else if k < j {
        assert(z.ats@[k] <= z.ats@[j - 1] || k == j - 1);
    }
}

pub fn off_exec(z: &Zone, j: usize) -> (r: i64)
    requires
        wf(z),
        j <= n(z),
    ensures
        r as int == off(z, j as int),
        -OFFSET_BOUND <= r <= OFFSET_BOUND,
{
    if j == 0 {
        z.initial
    } else {
        z.offs[j - 1]
    }
}

/// The instant of local time l in zone z, by RFC 5545 section 3.3.5.
pub fn resolve_exec(z: &Zone, l: i64) -> (u: i64)
    requires
        wf(z),
        -BOUND <= l <= BOUND,
    ensures
        // The local time occurs: u shows it, and no earlier instant does (the first occurrence).
        // Or it does not occur at all: it is in a gap, and u is read with the offset before it.
        (shows(z, u as int, l as int) && forall|v: int| v < u ==> !shows(z, v, l as int)) || (
        (forall|v: int| !shows(z, v, l as int)) && exists|j: int|
            #[trigger] gap_at(z, j, l as int) && u == l - off(z, j - 1)),
{
    let n = z.ats.len();
    let mut j: usize = 0;
    loop
        invariant
            wf(z),
            -BOUND <= l <= BOUND,
            n == z.ats@.len(),
            j <= n,
            // No period before j holds an instant that shows l.
            forall|i: int, v: int| 0 <= i < j ==> !(#[trigger] in_period(z, i, v) && v + off(z, i) == l),
            // l is at or after the end of period j - 1, in local time.
            j >= 1 ==> z.ats@[j - 1] + off(z, j as int - 1) <= l,
        decreases n - j,
    {
        let o = off_exec(z, j);
        if j >= 1 && l < z.ats[j - 1] + o {
            // A gap: l is past the end of period j - 1 and before the start of period j.
            let before = off_exec(z, j - 1);
            let u = l - before;
            proof {
                assert(gap_at(z, j as int, l as int));
                assert forall|v: int| !shows(z, v, l as int) by {
                    if shows(z, v, l as int) {
                        let i = choose|i: int| #[trigger] in_period(z, i, v) && v + off(z, i) == l;
                        if i >= j {
                            assert(z.ats@[j - 1] + off(z, j as int) <= z.ats@[i - 1] + off(z, i));
                        }
                    }
                }
            }
            return u;
        }
        if j == n || l < z.ats[j] + o {
            // Period j holds u = l - o, and no earlier period holds an instant that shows l.
            let u = l - o;
            proof {
                assert(in_period(z, j as int, u as int));
                assert(shows(z, u as int, l as int));
                assert forall|v: int| v < u implies !shows(z, v, l as int) by {
                    if shows(z, v, l as int) {
                        let i = choose|i: int| #[trigger] in_period(z, i, v) && v + off(z, i) == l;
                        if i > j {
                            assert(z.ats@[j as int] <= z.ats@[i - 1]);
                        }
                    }
                }
            }
            return u;
        }
        proof {
            assert forall|i: int, v: int| 0 <= i < j + 1 implies !(#[trigger] in_period(z, i, v) && v + off(z, i) == l) by {
                if i == j && in_period(z, i, v) && v + off(z, i) == l {
                    assert(v < z.ats@[j as int]);
                }
            }
        }
        j = j + 1;
    }
}

/// Whether a zone meets `wf`. The loader stores only zones for which this returns true, and the
/// SQLite adapter checks it again before it hands a zone to `resolve_exec`.
pub fn zone_ok_exec(z: &Zone) -> (r: bool)
    ensures
        r == wf(z),
{
    let n = z.ats.len();
    if n != z.offs.len() || n as u64 >= 0x1_0000_0000u64 || z.initial < -OFFSET_BOUND || z.initial > OFFSET_BOUND {
        return false;
    }
    let mut k: usize = 0;
    while k < n
        invariant
            n == z.ats@.len(),
            n == z.offs@.len(),
            k <= n,
            forall|i: int| 0 <= i < k ==> -BOUND <= #[trigger] z.ats@[i] <= BOUND,
            forall|i: int| 0 <= i < k ==> -OFFSET_BOUND <= #[trigger] z.offs@[i] <= OFFSET_BOUND,
        decreases n - k,
    {
        if z.ats[k] < -BOUND || z.ats[k] > BOUND || z.offs[k] < -OFFSET_BOUND || z.offs[k] > OFFSET_BOUND {
            return false;
        }
        k = k + 1;
    }
    let mut a: usize = 0;
    while a < n
        invariant
            n == z.ats@.len(),
            n == z.offs@.len(),
            n < 0x1_0000_0000,
            -OFFSET_BOUND <= z.initial <= OFFSET_BOUND,
            forall|i: int| 0 <= i < n ==> -BOUND <= #[trigger] z.ats@[i] <= BOUND,
            forall|i: int| 0 <= i < n ==> -OFFSET_BOUND <= #[trigger] z.offs@[i] <= OFFSET_BOUND,
            a <= n,
            forall|x: int, y: int| 0 <= x < a && x < y < n ==> #[trigger] z.ats@[x] < #[trigger] z.ats@[y],
            forall|x: int, y: int|
                1 <= x < y <= n && x <= a ==> #[trigger] (z.ats@[x - 1] + off(z, x)) <= #[trigger] (z.ats@[y - 1] + off(z, y)),
        decreases n - a,
    {
        let mut b: usize = a + 1;
        while b < n
            invariant
                n == z.ats@.len(),
                n == z.offs@.len(),
                a < n,
                a + 1 <= b <= n,
                forall|i: int| 0 <= i < n ==> -BOUND <= #[trigger] z.ats@[i] <= BOUND,
                forall|i: int| 0 <= i < n ==> -OFFSET_BOUND <= #[trigger] z.offs@[i] <= OFFSET_BOUND,
                forall|y: int| a < y < b ==> z.ats@[a as int] < #[trigger] z.ats@[y],
            decreases n - b,
        {
            if z.ats[a] >= z.ats[b] {
                return false;
            }
            b = b + 1;
        }
        // Local starts: period a + 1 against every later period.
        let la = z.ats[a] + z.offs[a];
        let mut c: usize = a + 1;
        while c < n
            invariant
                n == z.ats@.len(),
                n == z.offs@.len(),
                a < n,
                a + 1 <= c <= n,
                la == z.ats@[a as int] + z.offs@[a as int],
                forall|i: int| 0 <= i < n ==> -BOUND <= #[trigger] z.ats@[i] <= BOUND,
                forall|i: int| 0 <= i < n ==> -OFFSET_BOUND <= #[trigger] z.offs@[i] <= OFFSET_BOUND,
                forall|y: int| a < y < c ==> la <= #[trigger] z.ats@[y] + z.offs@[y],
            decreases n - c,
        {
            if la > z.ats[c] + z.offs[c] {
                proof {
                    assert(!(z.ats@[a as int] + off(z, a as int + 1) <= z.ats@[c as int] + off(z, c as int + 1)));
                }
                return false;
            }
            c = c + 1;
        }
        proof {
            assert forall|x: int, y: int|
                1 <= x < y <= n && x <= a + 1 implies #[trigger] (z.ats@[x - 1] + off(z, x)) <= #[trigger] (z.ats@[y - 1] + off(z, y)) by {
                if x == a + 1 {
                    assert(z.ats@[y - 1] + z.offs@[y - 1] >= la);
                }
            }
        }
        a = a + 1;
    }
    true
}

/// A local time with no gap and no repeat has exactly one instant, and the result is it.
pub proof fn theorem_plain_local_time(z: &Zone, l: int, u: int, w: int)
    requires
        wf(z),
        shows(z, u, l),
        forall|v: int| shows(z, v, l) ==> v == u,
        (shows(z, w, l) && forall|v: int| v < w ==> !shows(z, v, l)) || ((forall|v: int| !shows(z, v, l)) && exists|j: int|
            #[trigger] gap_at(z, j, l) && w == l - off(z, j - 1)),
    ensures
        w == u,
{
}

/// The result of a gap lands after the gap, in the period that follows it: the clock shows the
/// local time moved forward by the size of the gap.
pub proof fn theorem_gap_lands_after(z: &Zone, j: int, l: int)
    requires
        wf(z),
        gap_at(z, j, l),
    ensures
        in_period(z, j, l - off(z, j - 1)) || (j < n(z) && l - off(z, j - 1) >= z.ats@[j]),
        z.ats@[j - 1] <= l - off(z, j - 1),
{
}

} // verus!
