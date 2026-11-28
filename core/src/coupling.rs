// SPDX-License-Identifier: AGPL-3.0-only
//! Coupling rules for BETWEEN and IN, with the proof that each rule is sound.
//!
//! `x BETWEEN lo AND hi` is two conditions, `x >= lo` and `x <= hi`. They are not independent:
//! both cannot be FALSE, and one is NULL exactly when the other is. `x IN (a, b)` is the
//! conditions `x = a` and `x = b`: both cannot be TRUE, and they are NULL together.
//!
//! The judge treats these combinations as impossible. This module proves that no value of `x`
//! can produce them, for any ordering that is total and transitive. The runner asks the engine
//! to confirm `lo <= hi` and that the IN members differ before it uses a rule.
use crate::coverage::*;
use crate::tri::*;
use vstd::prelude::*;

verus! {

pub open spec fn is_total<T>(le: spec_fn(T, T) -> bool) -> bool {
    forall|a: T, b: T| #[trigger] le(a, b) || le(b, a)
}

pub open spec fn is_transitive<T>(le: spec_fn(T, T) -> bool) -> bool {
    forall|a: T, b: T, c: T| #[trigger] le(a, b) && #[trigger] le(b, c) ==> le(a, c)
}

/// SQL `x >= lo` when `x` may be NULL and `lo` is a constant.
pub open spec fn ge3<T>(le: spec_fn(T, T) -> bool, x: Option<T>, lo: T) -> Tri {
    match x {
        None => Tri::Null,
        Some(v) => if le(lo, v) {
            Tri::True
        } else {
            Tri::False
        },
    }
}

/// SQL `x <= hi` when `x` may be NULL and `hi` is a constant.
pub open spec fn le3<T>(le: spec_fn(T, T) -> bool, x: Option<T>, hi: T) -> Tri {
    match x {
        None => Tri::Null,
        Some(v) => if le(v, hi) {
            Tri::True
        } else {
            Tri::False
        },
    }
}

/// SQL `x = c` when `x` may be NULL and `c` is a constant.
pub open spec fn eq3<T>(x: Option<T>, c: T) -> Tri {
    match x {
        None => Tri::Null,
        Some(v) => if v == c {
            Tri::True
        } else {
            Tri::False
        },
    }
}

/// The rules for the two conditions of one BETWEEN.
pub open spec fn between_rules(lo_cond: usize, hi_cond: usize) -> Seq<Forbid> {
    seq![
        Forbid { i: lo_cond, vi: Tri::False, j: hi_cond, vj: Tri::False },
        Forbid { i: lo_cond, vi: Tri::Null, j: hi_cond, vj: Tri::True },
        Forbid { i: lo_cond, vi: Tri::Null, j: hi_cond, vj: Tri::False },
        Forbid { i: lo_cond, vi: Tri::True, j: hi_cond, vj: Tri::Null },
        Forbid { i: lo_cond, vi: Tri::False, j: hi_cond, vj: Tri::Null },
    ]
}

/// The rules for two members of one IN list.
pub open spec fn in_rules(a_cond: usize, b_cond: usize) -> Seq<Forbid> {
    seq![
        Forbid { i: a_cond, vi: Tri::True, j: b_cond, vj: Tri::True },
        Forbid { i: a_cond, vi: Tri::Null, j: b_cond, vj: Tri::True },
        Forbid { i: a_cond, vi: Tri::Null, j: b_cond, vj: Tri::False },
        Forbid { i: a_cond, vi: Tri::True, j: b_cond, vj: Tri::Null },
        Forbid { i: a_cond, vi: Tri::False, j: b_cond, vj: Tri::Null },
    ]
}

pub fn push_between_rules(forb: &mut Vec<Forbid>, lo_cond: usize, hi_cond: usize)
    ensures
        final(forb)@ == old(forb)@ + between_rules(lo_cond, hi_cond),
{
    let ghost before = forb@;
    forb.push(Forbid { i: lo_cond, vi: Tri::False, j: hi_cond, vj: Tri::False });
    forb.push(Forbid { i: lo_cond, vi: Tri::Null, j: hi_cond, vj: Tri::True });
    forb.push(Forbid { i: lo_cond, vi: Tri::Null, j: hi_cond, vj: Tri::False });
    forb.push(Forbid { i: lo_cond, vi: Tri::True, j: hi_cond, vj: Tri::Null });
    forb.push(Forbid { i: lo_cond, vi: Tri::False, j: hi_cond, vj: Tri::Null });
    assert(forb@ =~= before + between_rules(lo_cond, hi_cond));
}

pub fn push_in_rules(forb: &mut Vec<Forbid>, a_cond: usize, b_cond: usize)
    ensures
        final(forb)@ == old(forb)@ + in_rules(a_cond, b_cond),
{
    let ghost before = forb@;
    forb.push(Forbid { i: a_cond, vi: Tri::True, j: b_cond, vj: Tri::True });
    forb.push(Forbid { i: a_cond, vi: Tri::Null, j: b_cond, vj: Tri::True });
    forb.push(Forbid { i: a_cond, vi: Tri::Null, j: b_cond, vj: Tri::False });
    forb.push(Forbid { i: a_cond, vi: Tri::True, j: b_cond, vj: Tri::Null });
    forb.push(Forbid { i: a_cond, vi: Tri::False, j: b_cond, vj: Tri::Null });
    assert(forb@ =~= before + in_rules(a_cond, b_cond));
}

/// No value of `x`, NULL included, breaks a BETWEEN rule when `lo <= hi`.
pub proof fn lemma_between_rules_are_sound<T>(
    le: spec_fn(T, T) -> bool,
    x: Option<T>,
    lo: T,
    hi: T,
    conds: Seq<Tri>,
    lo_cond: usize,
    hi_cond: usize,
)
    requires
        is_total(le),
        is_transitive(le),
        le(lo, hi),
        (lo_cond as int) < conds.len(),
        (hi_cond as int) < conds.len(),
        conds[lo_cond as int] == ge3(le, x, lo),
        conds[hi_cond as int] == le3(le, x, hi),
    ensures
        allowed(conds, between_rules(lo_cond, hi_cond)),
{
    let rules = between_rules(lo_cond, hi_cond);
    match x {
        None => {},
        Some(v) => {
            if !le(lo, v) && !le(v, hi) {
                // Totality gives v <= lo. With lo <= hi, transitivity gives v <= hi.
                assert(le(lo, v) || le(v, lo));
                assert(le(v, lo) && le(lo, hi) ==> le(v, hi));
            }
        },
    }
    assert forall|k: int| 0 <= k < rules.len() implies !hits(conds, #[trigger] rules[k]) by {}
}

/// No value of `x`, NULL included, breaks an IN rule when the two members differ.
pub proof fn lemma_in_rules_are_sound<T>(
    x: Option<T>,
    a: T,
    b: T,
    conds: Seq<Tri>,
    a_cond: usize,
    b_cond: usize,
)
    requires
        a != b,
        (a_cond as int) < conds.len(),
        (b_cond as int) < conds.len(),
        conds[a_cond as int] == eq3(x, a),
        conds[b_cond as int] == eq3(x, b),
    ensures
        allowed(conds, in_rules(a_cond, b_cond)),
{
    let rules = in_rules(a_cond, b_cond);
    assert forall|k: int| 0 <= k < rules.len() implies !hits(conds, #[trigger] rules[k]) by {}
}

/// SQL `x IS NULL`. It is TRUE or FALSE, and never NULL.
pub open spec fn is_null3<T>(x: Option<T>) -> Tri {
    if x is None {
        Tri::True
    } else {
        Tri::False
    }
}

/// The rule for a condition of the form `x IS NULL` or `x IS NOT NULL`: it is never NULL.
pub open spec fn never_null_rule(cond: usize) -> Seq<Forbid> {
    seq![Forbid { i: cond, vi: Tri::Null, j: cond, vj: Tri::Null }]
}

pub fn push_never_null_rule(forb: &mut Vec<Forbid>, cond: usize)
    ensures
        final(forb)@ == old(forb)@ + never_null_rule(cond),
{
    let ghost before = forb@;
    forb.push(Forbid { i: cond, vi: Tri::Null, j: cond, vj: Tri::Null });
    assert(forb@ =~= before + never_null_rule(cond));
}

/// No value of `x` makes `x IS NULL` or `x IS NOT NULL` evaluate to NULL.
pub proof fn lemma_null_test_is_never_null<T>(x: Option<T>, conds: Seq<Tri>, cond: usize)
    requires
        (cond as int) < conds.len(),
        conds[cond as int] == is_null3(x) || conds[cond as int] == not3(is_null3(x)),
    ensures
        allowed(conds, never_null_rule(cond)),
{
    let rules = never_null_rule(cond);
    assert forall|k: int| 0 <= k < rules.len() implies !hits(conds, #[trigger] rules[k]) by {}
}

/// The premise `lo <= hi` is needed: with `lo > hi` a value can make both conditions FALSE.
pub proof fn witness_between_needs_ordered_bounds()
    ensures
        !allowed(
            seq![ge3(|a: int, b: int| a <= b, Some(5int), 9int), le3(|a: int, b: int| a <= b, Some(5int), 1int)],
            between_rules(0, 1),
        ),
{
    let le = |a: int, b: int| a <= b;
    let conds = seq![ge3(le, Some(5int), 9int), le3(le, Some(5int), 1int)];
    assert(conds[0] == Tri::False);
    assert(conds[1] == Tri::False);
    assert(hits(conds, between_rules(0, 1)[0]));
}

} // verus!
