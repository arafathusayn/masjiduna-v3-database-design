// SPDX-License-Identifier: AGPL-3.0-only
//! One status machine over data: a number of states, an initial state, and a list of moves
//! (from, event, to). Every status column of the schema is governed by one such machine. The
//! machines themselves are in `lifecycles.rs`; the database holds the same machines as rows of
//! `platform_lifecycle_state` and `platform_lifecycle_transition`.
//!
//! What is proven here:
//! - `well_formed_exec` decides `well_formed`: every index in range, no move to the same state,
//!   and no two moves with the same from and event (so a machine is deterministic).
//! - `allowed_exec`, `step_exec`, `is_final_exec` decide their specs.
//! - `reachable_exec` is sound and complete against "a path of moves from the initial state
//!   exists".
//! - A final state never changes under any sequence of attempted moves.
//! - Every state that a run from a reachable state ends in is reachable.
//! - `conforms_exec` is true exactly when every observed (from, to) answer of the engine equals
//!   the machine, and every (from, to) pair of the machine was observed.
//! - `insert_conforms_exec` is true exactly when an insert was observed in every state, and
//!   only the insert in the initial state was accepted.
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub struct Move {
    pub from: usize,
    pub event: usize,
    pub to: usize,
}

pub struct Machine {
    pub states: usize,
    pub initial: usize,
    pub moves: Vec<Move>,
}

/// The mathematical view of a machine.
pub ghost struct Spec {
    pub states: nat,
    pub initial: nat,
    pub moves: Seq<Move>,
}

impl Machine {
    pub open spec fn view(&self) -> Spec {
        Spec { states: self.states as nat, initial: self.initial as nat, moves: self.moves@ }
    }
}

pub open spec fn move_in_range(m: Spec, mv: Move) -> bool {
    (mv.from as nat) < m.states && (mv.to as nat) < m.states && mv.from != mv.to
}

pub open spec fn well_formed(m: Spec) -> bool {
    &&& m.initial < m.states
    &&& forall|i: int| 0 <= i < m.moves.len() ==> move_in_range(m, #[trigger] m.moves[i])
    &&& forall|i: int, j: int|
        0 <= i < m.moves.len() && 0 <= j < m.moves.len() && i != j ==> !(#[trigger] m.moves[i].from == #[trigger] m.moves[j].from
            && m.moves[i].event == m.moves[j].event)
}

pub open spec fn has_move(m: Spec, i: int, from: nat, to: nat) -> bool {
    0 <= i < m.moves.len() && m.moves[i].from as nat == from && m.moves[i].to as nat == to
}

pub open spec fn allowed(m: Spec, from: nat, to: nat) -> bool {
    exists|i: int| #[trigger] has_move(m, i, from, to)
}

/// The engine accepts an update of the status column from `from` to `to`: no change, or a move.
pub open spec fn accepts(m: Spec, from: nat, to: nat) -> bool {
    from == to || allowed(m, from, to)
}

pub open spec fn step(m: Spec, s: nat, to: nat) -> nat {
    if accepts(m, s, to) {
        to
    } else {
        s
    }
}

pub open spec fn run(m: Spec, s: nat, tos: Seq<nat>) -> nat
    decreases tos.len(),
{
    if tos.len() == 0 {
        s
    } else {
        run(m, step(m, s, tos[0]), tos.subrange(1, tos.len() as int))
    }
}

/// A state with no move to another state.
pub open spec fn is_final(m: Spec, s: nat) -> bool {
    forall|i: int| 0 <= i < m.moves.len() ==> (#[trigger] m.moves[i]).from as nat != s
}

pub open spec fn is_path(m: Spec, p: Seq<nat>) -> bool {
    &&& p.len() >= 1
    &&& forall|k: int| 0 <= k < p.len() - 1 ==> #[trigger] allowed(m, p[k], p[k + 1])
}

pub open spec fn path_to(m: Spec, p: Seq<nat>, s: nat) -> bool {
    is_path(m, p) && p[0] == m.initial && p.last() == s
}

pub open spec fn reachable(m: Spec, s: nat) -> bool {
    exists|p: Seq<nat>| #[trigger] path_to(m, p, s)
}

// ---------------------------------------------------------------------------------------
// Theorems.
// ---------------------------------------------------------------------------------------

/// A final state never changes, whatever moves are attempted.
pub proof fn theorem_final_is_permanent(m: Spec, s: nat, tos: Seq<nat>)
    requires
        is_final(m, s),
    ensures
        run(m, s, tos) == s,
    decreases tos.len(),
{
    if tos.len() > 0 {
        if allowed(m, s, tos[0]) {
            let i = choose|i: int| #[trigger] has_move(m, i, s, tos[0]);
            assert(m.moves[i].from as nat != s);
        }
        assert(step(m, s, tos[0]) == s);
        theorem_final_is_permanent(m, s, tos.subrange(1, tos.len() as int));
    }
}

proof fn lemma_step_keeps_reachable(m: Spec, s: nat, to: nat)
    requires
        reachable(m, s),
    ensures
        reachable(m, step(m, s, to)),
{
    if s != to && allowed(m, s, to) {
        let p = choose|p: Seq<nat>| #[trigger] path_to(m, p, s);
        let q = p.push(to);
        assert forall|k: int| 0 <= k < q.len() - 1 implies #[trigger] allowed(m, q[k], q[k + 1]) by {
            if k < p.len() - 1 {
                assert(q[k] == p[k] && q[k + 1] == p[k + 1]);
            } else {
                assert(q[k] == s && q[k + 1] == to);
            }
        }
        assert(path_to(m, q, to));
    }
}

/// Every state that a run from a reachable state ends in is reachable.
pub proof fn theorem_run_stays_reachable(m: Spec, s: nat, tos: Seq<nat>)
    requires
        reachable(m, s),
    ensures
        reachable(m, run(m, s, tos)),
    decreases tos.len(),
{
    if tos.len() > 0 {
        lemma_step_keeps_reachable(m, s, tos[0]);
        theorem_run_stays_reachable(m, step(m, s, tos[0]), tos.subrange(1, tos.len() as int));
    }
}

/// The initial state is reachable, so every run from a fresh row ends in a reachable state.
pub proof fn theorem_fresh_runs_are_reachable(m: Spec, tos: Seq<nat>)
    ensures
        reachable(m, run(m, m.initial, tos)),
{
    let p = seq![m.initial];
    assert(path_to(m, p, m.initial));
    theorem_run_stays_reachable(m, m.initial, tos);
}

/// A well-formed machine is deterministic: a state and an event name at most one move.
pub proof fn theorem_well_formed_is_deterministic(m: Spec, i: int, j: int)
    requires
        well_formed(m),
        0 <= i < m.moves.len(),
        0 <= j < m.moves.len(),
        m.moves[i].from == m.moves[j].from,
        m.moves[i].event == m.moves[j].event,
    ensures
        i == j,
{
}

// ---------------------------------------------------------------------------------------
// Decision functions.
// ---------------------------------------------------------------------------------------

pub fn well_formed_exec(m: &Machine) -> (r: bool)
    ensures
        r == well_formed(m@),
{
    if m.initial >= m.states {
        return false;
    }
    let n = m.moves.len();
    let mut i: usize = 0;
    while i < n
        invariant
            n == m.moves@.len(),
            i <= n,
            forall|k: int| 0 <= k < i ==> move_in_range(m@, #[trigger] m@.moves[k]),
            forall|a: int, b: int|
                0 <= a < i && 0 <= b < n && a != b ==> !(#[trigger] m@.moves[a].from == #[trigger] m@.moves[b].from
                    && m@.moves[a].event == m@.moves[b].event),
        decreases n - i,
    {
        let mv = m.moves[i];
        if mv.from >= m.states || mv.to >= m.states || mv.from == mv.to {
            assert(!move_in_range(m@, m@.moves[i as int]));
            return false;
        }
        let mut j: usize = 0;
        while j < n
            invariant
                n == m.moves@.len(),
                i < n,
                j <= n,
                mv == m@.moves[i as int],
                forall|b: int| 0 <= b < j && i != b ==> !(m@.moves[i as int].from == #[trigger] m@.moves[b].from
                    && m@.moves[i as int].event == m@.moves[b].event),
            decreases n - j,
        {
            if j != i && m.moves[j].from == mv.from && m.moves[j].event == mv.event {
                assert(m@.moves[i as int].from == m@.moves[j as int].from);
                return false;
            }
            j += 1;
        }
        i += 1;
    }
    true
}

pub fn allowed_exec(m: &Machine, from: usize, to: usize) -> (r: bool)
    ensures
        r == allowed(m@, from as nat, to as nat),
{
    let n = m.moves.len();
    let mut i: usize = 0;
    while i < n
        invariant
            n == m.moves@.len(),
            i <= n,
            forall|k: int| 0 <= k < i ==> !#[trigger] has_move(m@, k, from as nat, to as nat),
        decreases n - i,
    {
        if m.moves[i].from == from && m.moves[i].to == to {
            assert(has_move(m@, i as int, from as nat, to as nat));
            return true;
        }
        i += 1;
    }
    assert forall|k: int| !#[trigger] has_move(m@, k, from as nat, to as nat) by {
        if 0 <= k < n {
        }
    }
    false
}

pub fn accepts_exec(m: &Machine, from: usize, to: usize) -> (r: bool)
    ensures
        r == accepts(m@, from as nat, to as nat),
{
    from == to || allowed_exec(m, from, to)
}

pub fn step_exec(m: &Machine, s: usize, to: usize) -> (r: usize)
    ensures
        r as nat == step(m@, s as nat, to as nat),
{
    if accepts_exec(m, s, to) {
        to
    } else {
        s
    }
}

pub fn is_final_exec(m: &Machine, s: usize) -> (r: bool)
    ensures
        r == is_final(m@, s as nat),
{
    let n = m.moves.len();
    let mut i: usize = 0;
    while i < n
        invariant
            n == m.moves@.len(),
            i <= n,
            forall|k: int| 0 <= k < i ==> (#[trigger] m@.moves[k]).from as nat != s as nat,
        decreases n - i,
    {
        if m.moves[i].from == s {
            assert(m@.moves[i as int].from as nat == s as nat);
            return false;
        }
        i += 1;
    }
    true
}

// ---------------------------------------------------------------------------------------
// Reachability.
// ---------------------------------------------------------------------------------------

pub open spec fn count_true(s: Seq<bool>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else {
        count_true(s.drop_last()) + if s.last() {
            1nat
        } else {
            0nat
        }
    }
}

proof fn lemma_count_le(s: Seq<bool>)
    ensures
        count_true(s) <= s.len(),
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_count_le(s.drop_last());
    }
}

proof fn lemma_count_all_false(s: Seq<bool>)
    requires
        forall|k: int| 0 <= k < s.len() ==> !s[k],
    ensures
        count_true(s) == 0,
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_count_all_false(s.drop_last());
    }
}

proof fn lemma_count_set(s: Seq<bool>, i: int)
    requires
        0 <= i < s.len(),
        !s[i],
    ensures
        count_true(s.update(i, true)) == count_true(s) + 1,
    decreases s.len(),
{
    let u = s.update(i, true);
    if i == s.len() - 1 {
        assert(u.drop_last() =~= s.drop_last());
    } else {
        lemma_count_set(s.drop_last(), i);
        assert(u.drop_last() =~= s.drop_last().update(i, true));
    }
}

pub open spec fn closed(m: Spec, marks: Seq<bool>) -> bool {
    forall|k: int| 0 <= k < m.moves.len() ==> (marks[(#[trigger] m.moves[k]).from as int] ==> marks[m.moves[k].to as int])
}

proof fn lemma_closed_reaches(m: Spec, marks: Seq<bool>, p: Seq<nat>, k: int)
    requires
        well_formed(m),
        marks.len() == m.states,
        marks[m.initial as int],
        closed(m, marks),
        is_path(m, p),
        p[0] == m.initial,
        0 <= k < p.len(),
    ensures
        marks[p[k] as int],
    decreases k,
{
    if k > 0 {
        lemma_closed_reaches(m, marks, p, k - 1);
        let j = k - 1;
        assert(allowed(m, p[j], p[j + 1]));
        assert(p[j + 1] == p[k]);
        let i = choose|i: int| #[trigger] has_move(m, i, p[k - 1], p[k]);
        assert(move_in_range(m, m.moves[i]));
    }
}

/// For every state, whether a path of moves from the initial state reaches it.
pub fn reachable_exec(m: &Machine) -> (r: Vec<bool>)
    requires
        well_formed(m@),
    ensures
        r@.len() == m.states,
        forall|s: int| 0 <= s < m.states ==> r@[s] == reachable(m@, s as nat),
{
    let n = m.states;
    let mut marks: Vec<bool> = Vec::new();
    let mut i: usize = 0;
    while i < n
        invariant
            marks@.len() == i,
            i <= n,
            forall|k: int| 0 <= k < i ==> !marks@[k],
        decreases n - i,
    {
        marks.push(false);
        i += 1;
    }
    proof {
        lemma_count_all_false(marks@);
        lemma_count_set(marks@, m.initial as int);
        let p = seq![m.initial as nat];
        assert(path_to(m@, p, m.initial as nat));
    }
    marks.set(m.initial, true);
    let mut count: usize = 1;
    let mut changed = true;
    proof {
        lemma_count_le(marks@);
    }
    while changed
        invariant
            well_formed(m@),
            n == m.states,
            marks@.len() == n,
            count as nat == count_true(marks@),
            count <= n,
            marks@[m.initial as int],
            forall|s: int| 0 <= s < n && #[trigger] marks@[s] ==> reachable(m@, s as nat),
            !changed ==> closed(m@, marks@),
        decreases 2 * (n - count) + if changed {
            1int
        } else {
            0int
        },
    {
        changed = false;
        let len = m.moves.len();
        let mut j: usize = 0;
        let ghost start = count;
        while j < len
            invariant
                well_formed(m@),
                n == m.states,
                len == m.moves@.len(),
                j <= len,
                marks@.len() == n,
                count as nat == count_true(marks@),
                count <= n,
                count >= start,
                changed == (count > start),
                marks@[m.initial as int],
                forall|s: int| 0 <= s < n && #[trigger] marks@[s] ==> reachable(m@, s as nat),
                !changed ==> forall|k: int| 0 <= k < j ==> (marks@[(#[trigger] m@.moves[k]).from as int] ==> marks@[m@.moves[k].to as int]),
            decreases len - j,
        {
            let mv = m.moves[j];
            proof {
                assert(move_in_range(m@, m@.moves[j as int]));
            }
            if marks[mv.from] && !marks[mv.to] {
                proof {
                    assert(reachable(m@, mv.from as nat));
                    let p = choose|p: Seq<nat>| #[trigger] path_to(m@, p, mv.from as nat);
                    let q = p.push(mv.to as nat);
                    assert(has_move(m@, j as int, mv.from as nat, mv.to as nat));
                    assert forall|k: int| 0 <= k < q.len() - 1 implies #[trigger] allowed(m@, q[k], q[k + 1]) by {
                        if k < p.len() - 1 {
                            assert(q[k] == p[k] && q[k + 1] == p[k + 1]);
                        } else {
                            assert(q[k] == mv.from as nat && q[k + 1] == mv.to as nat);
                        }
                    }
                    assert(path_to(m@, q, mv.to as nat));
                    lemma_count_set(marks@, mv.to as int);
                    lemma_count_le(marks@.update(mv.to as int, true));
                }
                marks.set(mv.to, true);
                count = count + 1;
                changed = true;
            }
            j += 1;
        }
    }
    proof {
        assert forall|s: int| 0 <= s < n implies marks@[s] == reachable(m@, s as nat) by {
            if reachable(m@, s as nat) {
                let p = choose|p: Seq<nat>| #[trigger] path_to(m@, p, s as nat);
                lemma_closed_reaches(m@, marks@, p, p.len() - 1);
            }
        }
    }
    marks
}

// ---------------------------------------------------------------------------------------
// Conformance of the engine with a machine. The runner executes statements and records the
// answers; these functions give the verdict.
// ---------------------------------------------------------------------------------------

/// One attempted update of a fresh row in state `from` to `to`, and whether the engine accepted it.
#[derive(Clone, Copy)]
pub struct Obs {
    pub from: usize,
    pub to: usize,
    pub accepted: bool,
}

/// One attempted insert of a row in state `state`, and whether the engine accepted it.
#[derive(Clone, Copy)]
pub struct InsertObs {
    pub state: usize,
    pub accepted: bool,
}

pub open spec fn obs_right(m: Spec, o: Obs) -> bool {
    (o.from as nat) < m.states && (o.to as nat) < m.states && o.accepted == accepts(m, o.from as nat, o.to as nat)
}

pub open spec fn observed(obs: Seq<Obs>, k: int, f: nat, t: nat) -> bool {
    0 <= k < obs.len() && obs[k].from as nat == f && obs[k].to as nat == t
}

pub open spec fn pair_observed(obs: Seq<Obs>, f: nat, t: nat) -> bool {
    exists|k: int| #[trigger] observed(obs, k, f, t)
}

pub open spec fn conforms(m: Spec, obs: Seq<Obs>) -> bool {
    &&& forall|k: int| 0 <= k < obs.len() ==> obs_right(m, #[trigger] obs[k])
    &&& forall|f: nat, t: nat| f < m.states && t < m.states ==> #[trigger] pair_observed(obs, f, t)
}

pub fn conforms_exec(m: &Machine, obs: &Vec<Obs>) -> (r: bool)
    ensures
        r == conforms(m@, obs@),
{
    let len = obs.len();
    let mut k: usize = 0;
    while k < len
        invariant
            len == obs@.len(),
            k <= len,
            forall|q: int| 0 <= q < k ==> obs_right(m@, #[trigger] obs@[q]),
        decreases len - k,
    {
        let o = obs[k];
        if o.from >= m.states || o.to >= m.states || o.accepted != accepts_exec(m, o.from, o.to) {
            assert(!obs_right(m@, obs@[k as int]));
            return false;
        }
        k += 1;
    }
    let n = m.states;
    let mut f: usize = 0;
    while f < n
        invariant
            n == m.states,
            len == obs@.len(),
            f <= n,
            forall|q: int| 0 <= q < len ==> obs_right(m@, #[trigger] obs@[q]),
            forall|f2: nat, t2: nat| f2 < f && t2 < n ==> #[trigger] pair_observed(obs@, f2, t2),
        decreases n - f,
    {
        let mut t: usize = 0;
        while t < n
            invariant
                n == m.states,
                len == obs@.len(),
                f < n,
                t <= n,
                forall|q: int| 0 <= q < len ==> obs_right(m@, #[trigger] obs@[q]),
                forall|f2: nat, t2: nat| f2 < f && t2 < n ==> #[trigger] pair_observed(obs@, f2, t2),
                forall|t2: nat| t2 < t ==> #[trigger] pair_observed(obs@, f as nat, t2),
            decreases n - t,
        {
            let mut q: usize = 0;
            let mut found = false;
            while q < len && !found
                invariant
                    len == obs@.len(),
                    q <= len,
                    found ==> exists|q2: int| #[trigger] observed(obs@, q2, f as nat, t as nat),
                    !found ==> forall|q2: int| 0 <= q2 < q ==> !#[trigger] observed(obs@, q2, f as nat, t as nat),
                decreases len - q + if found {
                    0int
                } else {
                    1int
                },
            {
                if obs[q].from == f && obs[q].to == t {
                    assert(observed(obs@, q as int, f as nat, t as nat));
                    found = true;
                } else {
                    q += 1;
                }
            }
            if !found {
                assert forall|q2: int| !#[trigger] observed(obs@, q2, f as nat, t as nat) by {
                }
                assert(!pair_observed(obs@, f as nat, t as nat));
                assert(!conforms(m@, obs@));
                return false;
            }
            t += 1;
        }
        f += 1;
    }
    true
}

pub open spec fn insert_right(m: Spec, o: InsertObs) -> bool {
    (o.state as nat) < m.states && o.accepted == (o.state as nat == m.initial)
}

pub open spec fn insert_observed(obs: Seq<InsertObs>, k: int, s: nat) -> bool {
    0 <= k < obs.len() && obs[k].state as nat == s
}

pub open spec fn state_observed(obs: Seq<InsertObs>, s: nat) -> bool {
    exists|k: int| #[trigger] insert_observed(obs, k, s)
}

pub open spec fn insert_conforms(m: Spec, obs: Seq<InsertObs>) -> bool {
    &&& forall|k: int| 0 <= k < obs.len() ==> insert_right(m, #[trigger] obs[k])
    &&& forall|s: nat| s < m.states ==> #[trigger] state_observed(obs, s)
}

pub fn insert_conforms_exec(m: &Machine, obs: &Vec<InsertObs>) -> (r: bool)
    ensures
        r == insert_conforms(m@, obs@),
{
    let len = obs.len();
    let mut k: usize = 0;
    while k < len
        invariant
            len == obs@.len(),
            k <= len,
            forall|q: int| 0 <= q < k ==> insert_right(m@, #[trigger] obs@[q]),
        decreases len - k,
    {
        let o = obs[k];
        if o.state >= m.states || o.accepted != (o.state == m.initial) {
            assert(!insert_right(m@, obs@[k as int]));
            return false;
        }
        k += 1;
    }
    let n = m.states;
    let mut s: usize = 0;
    while s < n
        invariant
            n == m.states,
            len == obs@.len(),
            s <= n,
            forall|q: int| 0 <= q < len ==> insert_right(m@, #[trigger] obs@[q]),
            forall|s2: nat| s2 < s ==> #[trigger] state_observed(obs@, s2),
        decreases n - s,
    {
        let mut q: usize = 0;
        let mut found = false;
        while q < len && !found
            invariant
                len == obs@.len(),
                q <= len,
                found ==> exists|q2: int| #[trigger] insert_observed(obs@, q2, s as nat),
                !found ==> forall|q2: int| 0 <= q2 < q ==> !#[trigger] insert_observed(obs@, q2, s as nat),
            decreases len - q + if found {
                0int
            } else {
                1int
            },
        {
            if obs[q].state == s {
                assert(insert_observed(obs@, q as int, s as nat));
                found = true;
            } else {
                q += 1;
            }
        }
        if !found {
            assert forall|q2: int| !#[trigger] insert_observed(obs@, q2, s as nat) by {
            }
            assert(!state_observed(obs@, s as nat));
            assert(!insert_conforms(m@, obs@));
            return false;
        }
        s += 1;
    }
    true
}

} // verus!
