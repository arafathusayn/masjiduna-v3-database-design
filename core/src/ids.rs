// SPDX-License-Identifier: AGPL-3.0-only
//! Model of identifier allocation, and the shape of a UUID version 7.
//!
//! Schema objects: `INTEGER PRIMARY KEY AUTOINCREMENT` on the per-cell sequences
//! (schedule_revision.seq, platform_domain_event.position, platform_public_change.seq and the
//! ledgers), and the UUIDv7 shape CHECKs on every identifier column.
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

// ---------------------------------------------------------------------------------------
// UUID version 7 (RFC 9562), stored as 16 bytes: 48 bits of Unix time in milliseconds, the
// version nibble 0111 in the high half of byte 6, and the variant bits 10 at the top of byte 8.
// The SQL CHECKs on every identifier column state the same three rules; the runner compares
// them with this function on the engine.
// ---------------------------------------------------------------------------------------

pub open spec fn is_uuid7(b: Seq<u8>) -> bool {
    &&& b.len() == 16
    &&& b[6] / 16 == 7
    &&& b[8] / 64 == 2
}

pub fn is_uuid7_exec(b: &[u8]) -> (r: bool)
    ensures r == is_uuid7(b@),
{
    if b.len() != 16 {
        return false;
    }
    b[6] / 16 == 7 && b[8] / 64 == 2
}

// ---------------------------------------------------------------------------------------
// Order. SQLite compares two BLOBs byte by byte (memcmp, then length). For two stored forms of
// the same length, that order equals the order of the big-endian numbers they hold, and a UUIDv7
// holds its 48-bit time in the first six bytes, so an earlier millisecond sorts first. Within one
// millisecond the order is the random bits' order: the history of a schedule therefore keeps
// its own sequence and does not rest on it.
// ---------------------------------------------------------------------------------------

pub open spec fn pow256(n: nat) -> nat
    decreases n,
{
    if n == 0 {
        1
    } else {
        256 * pow256((n - 1) as nat)
    }
}

/// The big-endian number of a byte string.
pub open spec fn be(s: Seq<u8>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else {
        s[0] as nat * pow256((s.len() - 1) as nat) + be(s.subrange(1, s.len() as int))
    }
}

/// The byte order of BLOBs of the same length: the first byte that differs decides.
pub open spec fn bytes_lt(a: Seq<u8>, b: Seq<u8>) -> bool
    decreases a.len(),
{
    if a.len() == 0 || b.len() == 0 {
        false
    } else if a[0] != b[0] {
        a[0] < b[0]
    } else {
        bytes_lt(a.subrange(1, a.len() as int), b.subrange(1, b.len() as int))
    }
}

pub proof fn lemma_pow256_pos(n: nat)
    ensures
        pow256(n) >= 1,
    decreases n,
{
    if n > 0 {
        lemma_pow256_pos((n - 1) as nat);
    }
}

pub proof fn lemma_be_bound(s: Seq<u8>)
    ensures
        be(s) < pow256(s.len()),
    decreases s.len(),
{
    if s.len() > 0 {
        let t = s.subrange(1, s.len() as int);
        lemma_be_bound(t);
        let p = pow256((s.len() - 1) as nat);
        assert(t.len() == s.len() - 1);
        assert(s[0] as nat <= 255);
        assert(be(s) == s[0] as nat * p + be(t));
        assert(s[0] as nat * p + be(t) < s[0] as nat * p + p);
        assert(s[0] as nat * p + p == (s[0] as nat + 1) * p) by (nonlinear_arith);
        assert((s[0] as nat + 1) * p <= 256 * p) by (nonlinear_arith)
            requires
                s[0] as nat <= 255,
        ;
    }
}

/// For byte strings of the same length, byte order is number order.
pub proof fn lemma_bytes_lt_is_be_lt(a: Seq<u8>, b: Seq<u8>)
    requires
        a.len() == b.len(),
    ensures
        bytes_lt(a, b) <==> be(a) < be(b),
    decreases a.len(),
{
    if a.len() > 0 {
        let n = a.len();
        let ta = a.subrange(1, n as int);
        let tb = b.subrange(1, n as int);
        let p = pow256((n - 1) as nat);
        lemma_be_bound(ta);
        lemma_be_bound(tb);
        assert(ta.len() == n - 1 && tb.len() == n - 1);
        let x = a[0] as nat;
        let y = b[0] as nat;
        if x < y {
            assert(x * p + be(ta) < y * p + be(tb)) by (nonlinear_arith)
                requires
                    x < y,
                    be(ta) < p,
            ;
        } else if y < x {
            assert(y * p + be(tb) < x * p + be(ta)) by (nonlinear_arith)
                requires
                    y < x,
                    be(tb) < p,
            ;
        } else {
            lemma_bytes_lt_is_be_lt(ta, tb);
        }
    }
}

/// The time of a UUIDv7: its first six bytes as a number of milliseconds.
pub open spec fn uuid7_ms(b: Seq<u8>) -> nat {
    be(b.subrange(0, 6))
}

/// An identifier made in an earlier millisecond sorts before one made later, by the byte order
/// that an index on the BLOB uses.
pub proof fn theorem_earlier_millisecond_sorts_first(a: Seq<u8>, b: Seq<u8>)
    requires
        is_uuid7(a),
        is_uuid7(b),
        uuid7_ms(a) < uuid7_ms(b),
    ensures
        bytes_lt(a, b),
        be(a) < be(b),
{
    lemma_prefix_decides(a, b, 6);
    lemma_bytes_lt_is_be_lt(a, b);
}

/// If the first k bytes, as numbers, are smaller, the whole string sorts first.
pub proof fn lemma_prefix_decides(a: Seq<u8>, b: Seq<u8>, k: nat)
    requires
        a.len() == b.len(),
        k <= a.len(),
        be(a.subrange(0, k as int)) < be(b.subrange(0, k as int)),
    ensures
        bytes_lt(a, b),
    decreases k,
{
    let pa = a.subrange(0, k as int);
    let pb = b.subrange(0, k as int);
    lemma_bytes_lt_is_be_lt(pa, pb);
    assert(k > 0);
    if a[0] != b[0] {
        assert(pa[0] == a[0] && pb[0] == b[0]);
    } else {
        let ta = a.subrange(1, a.len() as int);
        let tb = b.subrange(1, b.len() as int);
        assert(pa.subrange(1, k as int) =~= ta.subrange(0, k - 1));
        assert(pb.subrange(1, k as int) =~= tb.subrange(0, k - 1));
        assert(pa[0] == pb[0]);
        lemma_bytes_lt_is_be_lt(ta.subrange(0, k - 1), tb.subrange(0, k - 1));
        lemma_bytes_lt_is_be_lt(pa.subrange(1, k as int), pb.subrange(1, k as int));
        lemma_prefix_decides(ta, tb, (k - 1) as nat);
    }
}

} // verus!
