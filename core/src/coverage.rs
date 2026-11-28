// SPDX-License-Identifier: AGPL-3.0-only
//! The verified RC/DC judge.
//!
//! An observation is one test row: the value the engine gave each condition and what the
//! engine did with the row. For each condition the judge answers three questions:
//!
//!   affect  two observations differ only in this condition and the outcome differs (MC/DC)
//!   keep 1  two observations differ only in this condition and the outcome stays 1 (RC/DC)
//!   keep 0  two observations differ only in this condition and the outcome stays 0 (RC/DC)
//!
//! Each answer is Covered with the two rows, Infeasible when no assignment of values to the
//! conditions can form such a pair at all, or Uncovered. Nothing is ever skipped by hand.
use crate::tri::*;
use vstd::prelude::*;

verus! {

pub struct Obs {
    pub conds: Vec<Tri>,
    pub outcome: bool,
}

#[derive(Clone, Copy)]
pub enum PairKind {
    Affect,
    Keep0,
    Keep1,
}

pub open spec fn outcome_rel(pk: PairKind, a: bool, b: bool) -> bool {
    match pk {
        PairKind::Affect => a != b,
        PairKind::Keep0 => !a && !b,
        PairKind::Keep1 => a && b,
    }
}

pub fn outcome_rel_exec(pk: PairKind, a: bool, b: bool) -> (r: bool)
    ensures
        r == outcome_rel(pk, a, b),
{
    match pk {
        PairKind::Affect => a != b,
        PairKind::Keep0 => !a && !b,
        PairKind::Keep1 => a && b,
    }
}

/// `a` has condition `i` TRUE, `b` has it FALSE, and every other condition is the same.
pub open spec fn differ_only_at(a: Seq<Tri>, b: Seq<Tri>, i: int) -> bool {
    &&& a.len() == b.len()
    &&& 0 <= i < a.len()
    &&& a[i] == Tri::True
    &&& b[i] == Tri::False
    &&& forall|j: int| 0 <= j < a.len() && j != i ==> a[j] == b[j]
}

pub open spec fn is_pair(obs: Seq<Obs>, i: int, pk: PairKind, p: int, q: int) -> bool {
    &&& 0 <= p < obs.len()
    &&& 0 <= q < obs.len()
    &&& differ_only_at(obs[p].conds@, obs[q].conds@, i)
    &&& outcome_rel(pk, obs[p].outcome, obs[q].outcome)
}

pub fn differ_only_at_exec(a: &Vec<Tri>, b: &Vec<Tri>, i: usize) -> (r: bool)
    ensures
        r == differ_only_at(a@, b@, i as int),
{
    if a.len() != b.len() || i >= a.len() {
        return false;
    }
    if !tri_eq(a[i], Tri::True) || !tri_eq(b[i], Tri::False) {
        return false;
    }
    let mut j: usize = 0;
    while j < a.len()
        invariant
            a.len() == b.len(),
            i < a.len(),
            j <= a.len(),
            forall|k: int| 0 <= k < j && k != i ==> a@[k] == b@[k],
        decreases a.len() - j,
    {
        if j != i && !tri_eq(a[j], b[j]) {
            return false;
        }
        j += 1;
    }
    true
}

/// Finds a pair among the observations, or proves that the observations hold none.
pub fn find_pair(obs: &Vec<Obs>, i: usize, pk: PairKind) -> (r: Option<(usize, usize)>)
    ensures
        match r {
            Some((p, q)) => is_pair(obs@, i as int, pk, p as int, q as int),
            None => forall|p: int, q: int| !is_pair(obs@, i as int, pk, p, q),
        },
{
    let mut p: usize = 0;
    while p < obs.len()
        invariant
            p <= obs.len(),
            forall|p2: int, q2: int| 0 <= p2 < p ==> !is_pair(obs@, i as int, pk, p2, q2),
        decreases obs.len() - p,
    {
        let mut q: usize = 0;
        while q < obs.len()
            invariant
                p < obs.len(),
                q <= obs.len(),
                forall|p2: int, q2: int| 0 <= p2 < p ==> !is_pair(obs@, i as int, pk, p2, q2),
                forall|q2: int| 0 <= q2 < q ==> !is_pair(obs@, i as int, pk, p as int, q2),
            decreases obs.len() - q,
        {
            if differ_only_at_exec(&obs[p].conds, &obs[q].conds, i) && outcome_rel_exec(
                pk,
                obs[p].outcome,
                obs[q].outcome,
            ) {
                return Some((p, q));
            }
            q += 1;
        }
        p += 1;
    }
    None
}

/// Condition `i` cannot have value `vi` while condition `j` has value `vj`.
pub struct Forbid {
    pub i: usize,
    pub vi: Tri,
    pub j: usize,
    pub vj: Tri,
}

pub open spec fn hits(a: Seq<Tri>, f: Forbid) -> bool {
    &&& (f.i as int) < a.len()
    &&& (f.j as int) < a.len()
    &&& a[f.i as int] == f.vi
    &&& a[f.j as int] == f.vj
}

/// The assignment breaks none of the coupling rules.
pub open spec fn allowed(a: Seq<Tri>, forb: Seq<Forbid>) -> bool {
    forall|k: int| 0 <= k < forb.len() ==> !hits(a, #[trigger] forb[k])
}

pub fn allowed_exec(a: &Vec<Tri>, forb: &Vec<Forbid>) -> (r: bool)
    ensures
        r == allowed(a@, forb@),
{
    let mut k: usize = 0;
    while k < forb.len()
        invariant
            k <= forb.len(),
            forall|k2: int| 0 <= k2 < k ==> !hits(a@, #[trigger] forb@[k2]),
        decreases forb.len() - k,
    {
        let f = &forb[k];
        if f.i < a.len() && f.j < a.len() && tri_eq(a[f.i], f.vi) && tri_eq(a[f.j], f.vj) {
            assert(hits(a@, forb@[k as int]));
            return false;
        }
        k += 1;
    }
    true
}

/// The assignment `a`, with condition `i` set to TRUE and then to FALSE, forms a pair.
pub open spec fn possible_pair(
    e: Expr,
    kind: Kind,
    forb: Seq<Forbid>,
    n: nat,
    i: int,
    pk: PairKind,
    a: Seq<Tri>,
) -> bool {
    &&& a.len() == n
    &&& 0 <= i < n
    &&& allowed(a.update(i, Tri::True), forb)
    &&& allowed(a.update(i, Tri::False), forb)
    &&& outcome_rel(
        pk,
        accepts(kind, eval(e, a.update(i, Tri::True))),
        accepts(kind, eval(e, a.update(i, Tri::False))),
    )
}

/// Some assignment of TRUE, FALSE and NULL to the conditions forms a pair.
pub open spec fn feasible(e: Expr, kind: Kind, forb: Seq<Forbid>, n: nat, i: int, pk: PairKind) -> bool {
    exists|a: Seq<Tri>| possible_pair(e, kind, forb, n, i, pk, a)
}

/// Some assignment that starts with `prefix` forms a pair.
pub open spec fn extends_to_pair(
    e: Expr,
    kind: Kind,
    forb: Seq<Forbid>,
    n: nat,
    i: int,
    pk: PairKind,
    prefix: Seq<Tri>,
) -> bool {
    exists|a: Seq<Tri>| #[trigger] possible_pair(e, kind, forb, n, i, pk, a) && starts_with(a, prefix)
}

pub open spec fn starts_with(a: Seq<Tri>, prefix: Seq<Tri>) -> bool {
    prefix.len() <= a.len() && a.subrange(0, prefix.len() as int) == prefix
}

proof fn lemma_split(
    e: Expr,
    kind: Kind,
    forb: Seq<Forbid>,
    n: nat,
    i: int,
    pk: PairKind,
    prefix: Seq<Tri>,
)
    requires
        prefix.len() < n,
    ensures
        extends_to_pair(e, kind, forb, n, i, pk, prefix) == (extends_to_pair(
            e,
            kind,
            forb,
            n,
            i,
            pk,
            prefix.push(Tri::False),
        ) || extends_to_pair(e, kind, forb, n, i, pk, prefix.push(Tri::True)) || extends_to_pair(
            e,
            kind,
            forb,
            n,
            i,
            pk,
            prefix.push(Tri::Null),
        )),
{
    let m = prefix.len() as int;
    if extends_to_pair(e, kind, forb, n, i, pk, prefix) {
        let a = choose|a: Seq<Tri>|
            #[trigger] possible_pair(e, kind, forb, n, i, pk, a) && starts_with(a, prefix);
        let x = a[m];
        assert(a.subrange(0, m + 1) =~= a.subrange(0, m).push(x));
        assert(a.subrange(0, m + 1) == prefix.push(x));
        assert(prefix.push(x).len() == m + 1);
        match x {
            Tri::False => {
                assert(extends_to_pair(e, kind, forb, n, i, pk, prefix.push(Tri::False)));
            },
            Tri::True => {
                assert(extends_to_pair(e, kind, forb, n, i, pk, prefix.push(Tri::True)));
            },
            Tri::Null => {
                assert(extends_to_pair(e, kind, forb, n, i, pk, prefix.push(Tri::Null)));
            },
        }
    }
    lemma_shrink(e, kind, forb, n, i, pk, prefix, Tri::False);
    lemma_shrink(e, kind, forb, n, i, pk, prefix, Tri::True);
    lemma_shrink(e, kind, forb, n, i, pk, prefix, Tri::Null);
}

proof fn lemma_shrink(
    e: Expr,
    kind: Kind,
    forb: Seq<Forbid>,
    n: nat,
    i: int,
    pk: PairKind,
    prefix: Seq<Tri>,
    x: Tri,
)
    ensures
        extends_to_pair(e, kind, forb, n, i, pk, prefix.push(x)) ==> extends_to_pair(
            e,
            kind,
            forb,
            n,
            i,
            pk,
            prefix,
        ),
{
    let longer = prefix.push(x);
    if extends_to_pair(e, kind, forb, n, i, pk, longer) {
        let a = choose|a: Seq<Tri>|
            #[trigger] possible_pair(e, kind, forb, n, i, pk, a) && starts_with(a, longer);
        let m = prefix.len() as int;
        assert(a.subrange(0, m) =~= a.subrange(0, m + 1).subrange(0, m));
        assert(longer.subrange(0, m) =~= prefix);
        assert(a.subrange(0, m) == prefix);
    }
}

/// Tests one full assignment. It leaves `cur` as it found it.
fn test_full(
    e: &Expr,
    kind: Kind,
    forb: &Vec<Forbid>,
    i: usize,
    pk: PairKind,
    cur: &mut Vec<Tri>,
) -> (r: bool)
    requires
        i < old(cur)@.len(),
    ensures
        final(cur)@ == old(cur)@,
        r == possible_pair(*e, kind, forb@, old(cur)@.len(), i as int, pk, old(cur)@),
{
    let ghost orig = cur@;
    let saved = cur[i];
    cur.set(i, Tri::True);
    assert(cur@ =~= orig.update(i as int, Tri::True));
    let ok_true = allowed_exec(cur, forb);
    let out_true = accepts_exec(kind, eval_exec(e, cur));
    cur.set(i, Tri::False);
    assert(cur@ =~= orig.update(i as int, Tri::False));
    let ok_false = allowed_exec(cur, forb);
    let out_false = accepts_exec(kind, eval_exec(e, cur));
    cur.set(i, saved);
    assert(cur@ =~= old(cur)@);
    ok_true && ok_false && outcome_rel_exec(pk, out_true, out_false)
}

/// Searches every assignment that starts with `cur`.
fn search(
    e: &Expr,
    kind: Kind,
    forb: &Vec<Forbid>,
    n: usize,
    i: usize,
    pk: PairKind,
    cur: &mut Vec<Tri>,
) -> (r: bool)
    requires
        i < n,
        old(cur)@.len() <= n,
    ensures
        final(cur)@ == old(cur)@,
        r == extends_to_pair(*e, kind, forb@, n as nat, i as int, pk, old(cur)@),
    decreases n - old(cur)@.len(),
{
    if cur.len() == n {
        let r = test_full(e, kind, forb, i, pk, cur);
        proof {
            let c = cur@;
            assert(c.subrange(0, c.len() as int) =~= c);
            if extends_to_pair(*e, kind, forb@, n as nat, i as int, pk, c) {
                let a = choose|a: Seq<Tri>|
                    #[trigger] possible_pair(*e, kind, forb@, n as nat, i as int, pk, a) && starts_with(a, c);
                assert(a.subrange(0, a.len() as int) =~= a);
                assert(a == c);
            }
        }
        return r;
    }
    let ghost before = cur@;
    cur.push(Tri::False);
    let r_false = search(e, kind, forb, n, i, pk, cur);
    cur.pop();
    assert(cur@ =~= before);
    cur.push(Tri::True);
    let r_true = search(e, kind, forb, n, i, pk, cur);
    cur.pop();
    assert(cur@ =~= before);
    cur.push(Tri::Null);
    let r_null = search(e, kind, forb, n, i, pk, cur);
    cur.pop();
    assert(cur@ =~= before);
    proof {
        lemma_split(*e, kind, forb@, n as nat, i as int, pk, before);
    }
    r_false || r_true || r_null
}

/// Decides whether any assignment at all can form the pair.
pub fn feasible_exec(e: &Expr, kind: Kind, forb: &Vec<Forbid>, n: usize, i: usize, pk: PairKind) -> (r:
    bool)
    requires
        i < n,
    ensures
        r == feasible(*e, kind, forb@, n as nat, i as int, pk),
{
    let mut cur: Vec<Tri> = Vec::new();
    let r = search(e, kind, forb, n, i, pk, &mut cur);
    proof {
        let empty = Seq::<Tri>::empty();
        assert(cur@ =~= empty);
        if feasible(*e, kind, forb@, n as nat, i as int, pk) {
            let a = choose|a: Seq<Tri>| possible_pair(*e, kind, forb@, n as nat, i as int, pk, a);
            assert(a.subrange(0, 0) =~= empty);
            assert(extends_to_pair(*e, kind, forb@, n as nat, i as int, pk, empty));
        }
    }
    r
}

pub enum Verdict {
    /// The two observations with these numbers form the pair.
    Covered(usize, usize),
    /// No assignment of values to the conditions can form the pair.
    Infeasible,
    /// An assignment could form the pair, and no two observations do. This is a gap.
    Uncovered,
}

pub open spec fn verdict_holds(
    r: Verdict,
    e: Expr,
    kind: Kind,
    forb: Seq<Forbid>,
    n: nat,
    obs: Seq<Obs>,
    i: int,
    pk: PairKind,
) -> bool {
    match r {
        Verdict::Covered(p, q) => is_pair(obs, i, pk, p as int, q as int),
        Verdict::Infeasible => !feasible(e, kind, forb, n, i, pk) && forall|p: int, q: int|
            !is_pair(obs, i, pk, p, q),
        Verdict::Uncovered => feasible(e, kind, forb, n, i, pk) && forall|p: int, q: int|
            !is_pair(obs, i, pk, p, q),
    }
}

pub fn judge(
    e: &Expr,
    kind: Kind,
    forb: &Vec<Forbid>,
    n: usize,
    obs: &Vec<Obs>,
    i: usize,
    pk: PairKind,
) -> (r: Verdict)
    requires
        i < n,
    ensures
        verdict_holds(r, *e, kind, forb@, n as nat, obs@, i as int, pk),
{
    match find_pair(obs, i, pk) {
        Some((p, q)) => Verdict::Covered(p, q),
        None => {
            if feasible_exec(e, kind, forb, n, i, pk) {
                Verdict::Uncovered
            } else {
                Verdict::Infeasible
            }
        },
    }
}

/// The observation agrees with the declared structure and coupling rules of its decision.
pub open spec fn consistent(o: Obs, e: Expr, kind: Kind, forb: Seq<Forbid>, n: nat) -> bool {
    &&& o.conds@.len() == n
    &&& allowed(o.conds@, forb)
    &&& o.outcome == accepts(kind, eval(e, o.conds@))
}

pub fn consistent_exec(o: &Obs, e: &Expr, kind: Kind, forb: &Vec<Forbid>, n: usize) -> (r: bool)
    ensures
        r == consistent(*o, *e, kind, forb@, n as nat),
{
    o.conds.len() == n && allowed_exec(&o.conds, forb) && o.outcome == accepts_exec(
        kind,
        eval_exec(e, &o.conds),
    )
}

/// If the judge says Infeasible, no two consistent rows could ever have formed the pair.
pub proof fn lemma_infeasible_is_sound(
    e: Expr,
    kind: Kind,
    forb: Seq<Forbid>,
    n: nat,
    a: Obs,
    b: Obs,
    i: int,
    pk: PairKind,
)
    requires
        consistent(a, e, kind, forb, n),
        consistent(b, e, kind, forb, n),
        differ_only_at(a.conds@, b.conds@, i),
        outcome_rel(pk, a.outcome, b.outcome),
    ensures
        feasible(e, kind, forb, n, i, pk),
{
    let s = a.conds@;
    assert(s.update(i, Tri::True) =~= s);
    assert(s.update(i, Tri::False) =~= b.conds@);
    assert(possible_pair(e, kind, forb, n, i, pk, s));
}

/// Some observation gives condition `i` the value `want`.
pub open spec fn value_seen(obs: Seq<Obs>, i: int, want: Tri) -> bool {
    exists|p: int| 0 <= p < obs.len() && i < obs[p].conds@.len() && #[trigger] obs[p].conds@[i] == want
}

pub fn value_seen_exec(obs: &Vec<Obs>, i: usize, want: Tri) -> (r: bool)
    ensures
        r == value_seen(obs@, i as int, want),
{
    let mut p: usize = 0;
    while p < obs.len()
        invariant
            p <= obs.len(),
            forall|p2: int|
                0 <= p2 < p ==> !(i < obs@[p2].conds@.len() && #[trigger] obs@[p2].conds@[i as int]
                    == want),
        decreases obs.len() - p,
    {
        if i < obs[p].conds.len() && tri_eq(obs[p].conds[i], want) {
            return true;
        }
        p += 1;
    }
    false
}

/// Some observation has this outcome.
pub open spec fn outcome_seen(obs: Seq<Obs>, want: bool) -> bool {
    exists|p: int| 0 <= p < obs.len() && #[trigger] obs[p].outcome == want
}

pub fn outcome_seen_exec(obs: &Vec<Obs>, want: bool) -> (r: bool)
    ensures
        r == outcome_seen(obs@, want),
{
    let mut p: usize = 0;
    while p < obs.len()
        invariant
            p <= obs.len(),
            forall|p2: int| 0 <= p2 < p ==> #[trigger] obs@[p2].outcome != want,
        decreases obs.len() - p,
    {
        if obs[p].outcome == want {
            return true;
        }
        p += 1;
    }
    false
}

// ---------------------------------------------------------------------------------------
// The judge is not vacuous. These lemmas run it, in the prover, on the smallest decisions.
// ---------------------------------------------------------------------------------------
/// For `c0 OR c1`, condition 0 can keep the outcome 1: hold c1 TRUE.
pub proof fn witness_or_keep1_is_feasible()
    ensures
        feasible(
            Expr::Or(Box::new(Expr::Cond(0)), Box::new(Expr::Cond(1))),
            Kind::Check,
            Seq::<Forbid>::empty(),
            2,
            0,
            PairKind::Keep1,
        ),
{
    let e = Expr::Or(Box::new(Expr::Cond(0)), Box::new(Expr::Cond(1)));
    let a = seq![Tri::True, Tri::True];
    reveal_with_fuel(eval, 3);
    assert(a.update(0, Tri::True)[1] == Tri::True);
    assert(a.update(0, Tri::False)[1] == Tri::True);
    assert(eval(e, a.update(0, Tri::True)) == Tri::True);
    assert(eval(e, a.update(0, Tri::False)) == Tri::True);
    assert(possible_pair(e, Kind::Check, Seq::<Forbid>::empty(), 2, 0, PairKind::Keep1, a));
}

/// For a decision with one condition, no pair can keep the outcome: the judge must say so.
pub proof fn witness_single_condition_has_no_keep(pk: PairKind)
    requires
        pk is Keep0 || pk is Keep1,
    ensures
        !feasible(Expr::Cond(0), Kind::Check, Seq::<Forbid>::empty(), 1, 0, pk),
{
    let e = Expr::Cond(0);
    assert forall|a: Seq<Tri>|
        !possible_pair(e, Kind::Check, Seq::<Forbid>::empty(), 1, 0, pk, a) by {
        if a.len() == 1 {
            assert(eval(e, a.update(0, Tri::True)) == Tri::True);
            assert(eval(e, a.update(0, Tri::False)) == Tri::False);
        }
    }
}

} // verus!
