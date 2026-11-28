// SPDX-License-Identifier: AGPL-3.0-only
//! Model of the attribute-based access decision.
//!
//! Schema objects: `access_attribute`, `access_subject_attribute`, `access_resource_attribute`,
//! `access_policy`, `access_policy_action`, `access_policy_condition`, `access_policy_retirement`.
//! The loader in the migrator crate reads those tables into these structs and calls
//! `decide_exec`. The loader decides nothing.
//!
//! An attribute in a request is unknown, or a known list of values (the list may be empty).
//! A condition is TRUE, FALSE or NULL (unknown). All conditions of one policy are joined by AND.
//! A permit policy applies when it covers the request and every condition is TRUE.
//! A deny policy applies when it covers the request and no condition is FALSE: an unknown
//! condition counts against the subject. The decision is deny if any deny policy applies,
//! otherwise permit if any permit policy applies, otherwise deny.
use crate::tri::*;
use vstd::prelude::*;

verus! {

/// A value: an integer, or a text as an interned number.
#[derive(Clone, Copy)]
pub enum Val {
    Int(i64),
    Text(u64),
}

/// What the request says about one attribute.
pub enum Attr {
    Unknown,
    Known(Vec<Val>),
}

#[derive(Clone, Copy)]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Present,
    Absent,
}

#[derive(Clone, Copy)]
pub enum Right {
    Attr(usize),
    Value(Val),
    Nothing,
}

#[derive(Clone, Copy)]
pub struct Cond {
    pub left: usize,
    pub op: Op,
    pub right: Right,
}

#[derive(Clone, Copy)]
pub enum Effect {
    Permit,
    Deny,
}

pub struct Policy {
    pub id: u64,
    pub effect: Effect,
    pub all_actions: bool,
    pub actions: Vec<u64>,
    pub conds: Vec<Cond>,
    pub valid_from: Option<i64>,
    pub valid_until: Option<i64>,
    pub retired: bool,
}

/// One request. `attrs[i]` is attribute number i; an attribute past the end is unknown.
pub struct Request {
    pub action: u64,
    pub now: i64,
    pub attrs: Vec<Attr>,
}

// ---------------------------------------------------------------------------------------
// The rule, as a specification.
// ---------------------------------------------------------------------------------------
pub open spec fn attr(req: Request, i: usize) -> Option<Seq<Val>> {
    if (i as int) < req.attrs@.len() {
        match req.attrs@[i as int] {
            Attr::Unknown => None,
            Attr::Known(v) => Some(v@),
        }
    } else {
        None
    }
}

pub open spec fn right_vals(req: Request, r: Right) -> Option<Seq<Val>> {
    match r {
        Right::Attr(j) => attr(req, j),
        Right::Value(v) => Some(seq![v]),
        Right::Nothing => Some(Seq::empty()),
    }
}

pub open spec fn rel(op: Op, a: Val, b: Val) -> bool {
    match op {
        Op::Eq | Op::Ne => a == b,
        Op::Lt => match (a, b) {
            (Val::Int(x), Val::Int(y)) => x < y,
            _ => false,
        },
        Op::Le => match (a, b) {
            (Val::Int(x), Val::Int(y)) => x <= y,
            _ => false,
        },
        Op::Gt => match (a, b) {
            (Val::Int(x), Val::Int(y)) => x > y,
            _ => false,
        },
        Op::Ge => match (a, b) {
            (Val::Int(x), Val::Int(y)) => x >= y,
            _ => false,
        },
        _ => false,
    }
}

pub open spec fn any_pair(l: Seq<Val>, r: Seq<Val>, op: Op) -> bool {
    exists|i: int, j: int| 0 <= i < l.len() && 0 <= j < r.len() && #[trigger] rel(op, l[i], r[j])
}

pub open spec fn tri_of(b: bool) -> Tri {
    if b {
        Tri::True
    } else {
        Tri::False
    }
}

pub open spec fn cond_value(c: Cond, req: Request) -> Tri {
    match attr(req, c.left) {
        None => Tri::Null,
        Some(l) => match c.op {
            Op::Present => tri_of(l.len() > 0),
            Op::Absent => tri_of(l.len() == 0),
            _ => match right_vals(req, c.right) {
                None => Tri::Null,
                Some(r) => match c.op {
                    Op::Ne => not3(tri_of(any_pair(l, r, Op::Eq))),
                    _ => tri_of(any_pair(l, r, c.op)),
                },
            },
        },
    }
}

pub open spec fn in_force(p: Policy, now: i64) -> bool {
    &&& !p.retired
    &&& match p.valid_from {
        Some(f) => f <= now,
        None => true,
    }
    &&& match p.valid_until {
        Some(u) => now < u,
        None => true,
    }
}

pub open spec fn covers(p: Policy, req: Request) -> bool {
    in_force(p, req.now) && (p.all_actions || p.actions@.contains(req.action))
}

pub open spec fn is_permit(p: Policy) -> bool {
    p.effect == Effect::Permit
}

pub open spec fn applies(p: Policy, req: Request) -> bool {
    &&& covers(p, req)
    &&& if is_permit(p) {
        forall|k: int| 0 <= k < p.conds@.len() ==> cond_value(#[trigger] p.conds@[k], req) == Tri::True
    } else {
        forall|k: int| 0 <= k < p.conds@.len() ==> cond_value(#[trigger] p.conds@[k], req) != Tri::False
    }
}

pub open spec fn deny_applies(pols: Seq<Policy>, req: Request) -> bool {
    exists|i: int| 0 <= i < pols.len() && !is_permit(pols[i]) && #[trigger] applies(pols[i], req)
}

pub open spec fn permit_applies(pols: Seq<Policy>, req: Request) -> bool {
    exists|i: int| 0 <= i < pols.len() && is_permit(pols[i]) && #[trigger] applies(pols[i], req)
}

/// The decision: true is permit.
pub open spec fn permitted(pols: Seq<Policy>, req: Request) -> bool {
    !deny_applies(pols, req) && permit_applies(pols, req)
}

// ---------------------------------------------------------------------------------------
// Theorems.
// ---------------------------------------------------------------------------------------

/// 1. Default deny: with no applicable permit the decision is deny. With no policies it is deny.
pub proof fn theorem_default_deny(pols: Seq<Policy>, req: Request)
    ensures
        !permit_applies(pols, req) ==> !permitted(pols, req),
        pols.len() == 0 ==> !permitted(pols, req),
{
}

/// 2a. Deny overrides: one applicable deny gives deny whatever else is present.
pub proof fn theorem_deny_overrides(pols: Seq<Policy>, req: Request, i: int)
    requires
        0 <= i < pols.len(),
        !is_permit(pols[i]),
        applies(pols[i], req),
    ensures
        !permitted(pols, req),
{
}

/// 2b. The decision does not depend on the order of the policies, or on repeats.
pub proof fn theorem_order_does_not_matter(a: Seq<Policy>, b: Seq<Policy>, req: Request)
    requires
        forall|p: Policy| a.contains(p) <==> b.contains(p),
    ensures
        permitted(a, req) == permitted(b, req),
{
    assert(deny_applies(a, req) ==> deny_applies(b, req)) by {
        if deny_applies(a, req) {
            let i = choose|i: int| 0 <= i < a.len() && !is_permit(a[i]) && #[trigger] applies(a[i], req);
            assert(a.contains(a[i]));
            let j = choose|j: int| 0 <= j < b.len() && b[j] == a[i];
            assert(applies(b[j], req));
        }
    }
    assert(deny_applies(b, req) ==> deny_applies(a, req)) by {
        if deny_applies(b, req) {
            let i = choose|i: int| 0 <= i < b.len() && !is_permit(b[i]) && #[trigger] applies(b[i], req);
            assert(b.contains(b[i]));
            let j = choose|j: int| 0 <= j < a.len() && a[j] == b[i];
            assert(applies(a[j], req));
        }
    }
    assert(permit_applies(a, req) ==> permit_applies(b, req)) by {
        if permit_applies(a, req) {
            let i = choose|i: int| 0 <= i < a.len() && is_permit(a[i]) && #[trigger] applies(a[i], req);
            assert(a.contains(a[i]));
            let j = choose|j: int| 0 <= j < b.len() && b[j] == a[i];
            assert(applies(b[j], req));
        }
    }
    assert(permit_applies(b, req) ==> permit_applies(a, req)) by {
        if permit_applies(b, req) {
            let i = choose|i: int| 0 <= i < b.len() && is_permit(b[i]) && #[trigger] applies(b[i], req);
            assert(b.contains(b[i]));
            let j = choose|j: int| 0 <= j < a.len() && a[j] == b[i];
            assert(applies(a[j], req));
        }
    }
}

/// `fine` knows at least what `coarse` knows, with the same values: an unknown attribute of
/// `coarse` may be anything in `fine`.
pub open spec fn refines(coarse: Request, fine: Request) -> bool {
    &&& coarse.action == fine.action
    &&& coarse.now == fine.now
    &&& forall|i: usize| (#[trigger] attr(coarse, i)).is_some() ==> attr(fine, i) == attr(coarse, i)
}

proof fn lemma_known_condition_is_stable(c: Cond, coarse: Request, fine: Request)
    requires
        refines(coarse, fine),
        cond_value(c, coarse) != Tri::Null,
    ensures
        cond_value(c, fine) == cond_value(c, coarse),
{
    assert(attr(coarse, c.left).is_some());
    assert(attr(fine, c.left) == attr(coarse, c.left));
    match c.right {
        Right::Attr(j) => {
            match c.op {
                Op::Present | Op::Absent => {},
                _ => {
                    assert(attr(coarse, j).is_some());
                    assert(attr(fine, j) == attr(coarse, j));
                },
            }
        },
        _ => {},
    }
}

/// 3. Fail closed: a request that is permitted while some attributes are unknown is permitted
/// for every way of making them known. So hiding an attribute never grants access.
pub proof fn theorem_fail_closed(pols: Seq<Policy>, coarse: Request, fine: Request)
    requires
        refines(coarse, fine),
        permitted(pols, coarse),
    ensures
        permitted(pols, fine),
{
    let i = choose|i: int| 0 <= i < pols.len() && is_permit(pols[i]) && #[trigger] applies(pols[i], coarse);
    let p = pols[i];
    assert forall|k: int| 0 <= k < p.conds@.len() implies cond_value(#[trigger] p.conds@[k], fine) == Tri::True by {
        lemma_known_condition_is_stable(p.conds@[k], coarse, fine);
    }
    assert(applies(p, fine));
    assert(permit_applies(pols, fine));
    assert forall|j: int| 0 <= j < pols.len() && !is_permit(pols[j]) implies !#[trigger] applies(pols[j], fine) by {
        let d = pols[j];
        if covers(d, fine) {
            assert(covers(d, coarse));
            assert(!applies(d, coarse));
            let k = choose|k: int| 0 <= k < d.conds@.len() && cond_value(#[trigger] d.conds@[k], coarse) == Tri::False;
            lemma_known_condition_is_stable(d.conds@[k], coarse, fine);
        }
    }
}

/// 4a. Adding a deny policy never changes deny to permit.
pub proof fn theorem_add_deny_keeps_deny(pols: Seq<Policy>, req: Request, d: Policy)
    requires
        !is_permit(d),
        !permitted(pols, req),
    ensures
        !permitted(pols.push(d), req),
{
    let n = pols.push(d);
    if deny_applies(pols, req) {
        let i = choose|i: int| 0 <= i < pols.len() && !is_permit(pols[i]) && #[trigger] applies(pols[i], req);
        assert(n[i] == pols[i]);
        assert(applies(n[i], req));
    } else {
        assert(!permit_applies(pols, req));
        assert forall|i: int| 0 <= i < n.len() && is_permit(n[i]) implies !#[trigger] applies(n[i], req) by {
            assert(i < pols.len());
            assert(n[i] == pols[i]);
        }
    }
}

/// 4b. Adding a permit policy never changes permit to deny.
pub proof fn theorem_add_permit_keeps_permit(pols: Seq<Policy>, req: Request, p: Policy)
    requires
        is_permit(p),
        permitted(pols, req),
    ensures
        permitted(pols.push(p), req),
{
    let n = pols.push(p);
    let i = choose|i: int| 0 <= i < pols.len() && is_permit(pols[i]) && #[trigger] applies(pols[i], req);
    assert(n[i] == pols[i]);
    assert(applies(n[i], req));
    assert forall|j: int| 0 <= j < n.len() && !is_permit(n[j]) implies !#[trigger] applies(n[j], req) by {
        assert(j < pols.len());
        assert(n[j] == pols[j]);
    }
}

pub open spec fn retire(p: Policy) -> Policy {
    Policy { retired: true, ..p }
}

/// 4c. Retiring a permit policy never changes deny to permit.
pub proof fn theorem_retire_permit_keeps_deny(pols: Seq<Policy>, req: Request, i: int)
    requires
        0 <= i < pols.len(),
        is_permit(pols[i]),
        !permitted(pols, req),
    ensures
        !permitted(pols.update(i, retire(pols[i])), req),
{
    let n = pols.update(i, retire(pols[i]));
    assert(!applies(n[i], req));
    if deny_applies(pols, req) {
        let j = choose|j: int| 0 <= j < pols.len() && !is_permit(pols[j]) && #[trigger] applies(pols[j], req);
        assert(j != i);
        assert(n[j] == pols[j]);
        assert(applies(n[j], req));
    } else {
        assert forall|j: int| 0 <= j < n.len() && is_permit(n[j]) implies !#[trigger] applies(n[j], req) by {
            if j != i {
                assert(n[j] == pols[j]);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// The decision, as code that Verus proves equal to the specification.
// ---------------------------------------------------------------------------------------
#[derive(Clone, Copy)]
pub enum Reason {
    PermitPolicy,
    DenyPolicy,
    NoPolicy,
}

pub struct Outcome {
    pub permit: bool,
    pub reason: Reason,
    /// The index of the deciding policy, for `PermitPolicy` and `DenyPolicy`.
    pub policy: Option<usize>,
}

pub fn val_eq(a: &Val, b: &Val) -> (r: bool)
    ensures
        r == (*a == *b),
{
    match (a, b) {
        (Val::Int(x), Val::Int(y)) => *x == *y,
        (Val::Text(x), Val::Text(y)) => *x == *y,
        _ => false,
    }
}

pub fn rel_exec(op: Op, a: &Val, b: &Val) -> (r: bool)
    ensures
        r == rel(op, *a, *b),
{
    match op {
        Op::Eq | Op::Ne => val_eq(a, b),
        Op::Lt => match (a, b) {
            (Val::Int(x), Val::Int(y)) => *x < *y,
            _ => false,
        },
        Op::Le => match (a, b) {
            (Val::Int(x), Val::Int(y)) => *x <= *y,
            _ => false,
        },
        Op::Gt => match (a, b) {
            (Val::Int(x), Val::Int(y)) => *x > *y,
            _ => false,
        },
        Op::Ge => match (a, b) {
            (Val::Int(x), Val::Int(y)) => *x >= *y,
            _ => false,
        },
        _ => false,
    }
}

pub fn any_pair_exec(l: &Vec<Val>, r: &Vec<Val>, op: Op) -> (res: bool)
    ensures
        res == any_pair(l@, r@, op),
{
    let mut i: usize = 0;
    while i < l.len()
        invariant
            i <= l.len(),
            forall|i2: int, j2: int| 0 <= i2 < i && 0 <= j2 < r@.len() ==> !#[trigger] rel(op, l@[i2], r@[j2]),
        decreases l.len() - i,
    {
        let mut j: usize = 0;
        while j < r.len()
            invariant
                i < l.len(),
                j <= r.len(),
                forall|i2: int, j2: int| 0 <= i2 < i && 0 <= j2 < r@.len() ==> !#[trigger] rel(op, l@[i2], r@[j2]),
                forall|j2: int| 0 <= j2 < j ==> !#[trigger] rel(op, l@[i as int], r@[j2]),
            decreases r.len() - j,
        {
            if rel_exec(op, &l[i], &r[j]) {
                assert(rel(op, l@[i as int], r@[j as int]));
                return true;
            }
            j += 1;
        }
        i += 1;
    }
    false
}

fn attr_exec(req: &Request, i: usize) -> (r: Option<&Vec<Val>>)
    ensures
        r.is_some() == attr(*req, i).is_some(),
        r.is_some() ==> r.unwrap()@ == attr(*req, i).unwrap(),
{
    if i < req.attrs.len() {
        match &req.attrs[i] {
            Attr::Unknown => None,
            Attr::Known(v) => Some(v),
        }
    } else {
        None
    }
}

fn tri_of_exec(b: bool) -> (r: Tri)
    ensures
        r == tri_of(b),
{
    if b {
        Tri::True
    } else {
        Tri::False
    }
}

pub fn cond_value_exec(c: &Cond, req: &Request) -> (r: Tri)
    ensures
        r == cond_value(*c, *req),
{
    let l = match attr_exec(req, c.left) {
        None => {
            return Tri::Null;
        },
        Some(l) => l,
    };
    match c.op {
        Op::Present => {
            return tri_of_exec(l.len() > 0);
        },
        Op::Absent => {
            return tri_of_exec(l.len() == 0);
        },
        _ => {},
    }
    let one: Vec<Val>;
    let empty: Vec<Val> = Vec::new();
    let r: &Vec<Val> = match c.right {
        Right::Attr(j) => match attr_exec(req, j) {
            None => {
                return Tri::Null;
            },
            Some(r) => r,
        },
        Right::Value(v) => {
            one = vec![v];
            assert(one@ == seq![v]);
            &one
        },
        Right::Nothing => {
            assert(empty@ == Seq::<Val>::empty());
            &empty
        },
    };
    match c.op {
        Op::Ne => {
            let e = any_pair_exec(l, r, Op::Eq);
            if e {
                Tri::False
            } else {
                Tri::True
            }
        },
        _ => tri_of_exec(any_pair_exec(l, r, c.op)),
    }
}

fn contains_u64(v: &Vec<u64>, x: u64) -> (r: bool)
    ensures
        r == v@.contains(x),
{
    let mut i: usize = 0;
    while i < v.len()
        invariant
            i <= v.len(),
            forall|k: int| 0 <= k < i ==> v@[k] != x,
        decreases v.len() - i,
    {
        if v[i] == x {
            assert(v@[i as int] == x);
            return true;
        }
        i += 1;
    }
    false
}

pub fn covers_exec(p: &Policy, req: &Request) -> (r: bool)
    ensures
        r == covers(*p, *req),
{
    if p.retired {
        return false;
    }
    match p.valid_from {
        Some(f) => {
            if f > req.now {
                return false;
            }
        },
        None => {},
    }
    match p.valid_until {
        Some(u) => {
            if req.now >= u {
                return false;
            }
        },
        None => {},
    }
    p.all_actions || contains_u64(&p.actions, req.action)
}

pub fn is_permit_exec(p: &Policy) -> (r: bool)
    ensures
        r == is_permit(*p),
{
    match p.effect {
        Effect::Permit => true,
        Effect::Deny => false,
    }
}

pub fn applies_exec(p: &Policy, req: &Request) -> (r: bool)
    ensures
        r == applies(*p, *req),
{
    if !covers_exec(p, req) {
        return false;
    }
    let permit = is_permit_exec(p);
    let mut k: usize = 0;
    while k < p.conds.len()
        invariant
            k <= p.conds.len(),
            permit == is_permit(*p),
            permit ==> forall|k2: int| 0 <= k2 < k ==> cond_value(#[trigger] p.conds@[k2], *req) == Tri::True,
            !permit ==> forall|k2: int| 0 <= k2 < k ==> cond_value(#[trigger] p.conds@[k2], *req) != Tri::False,
        decreases p.conds.len() - k,
    {
        let v = cond_value_exec(&p.conds[k], req);
        if permit {
            match v {
                Tri::True => {},
                _ => {
                    return false;
                },
            }
        } else {
            match v {
                Tri::False => {
                    return false;
                },
                _ => {},
            }
        }
        k += 1;
    }
    true
}

/// The decision. Deny policies are examined first, then permit policies.
pub fn decide_exec(pols: &Vec<Policy>, req: &Request) -> (r: Outcome)
    ensures
        r.permit == permitted(pols@, *req),
        r.permit ==> r.reason == Reason::PermitPolicy,
        r.reason == Reason::DenyPolicy ==> !r.permit,
        r.reason == Reason::NoPolicy ==> !r.permit && !deny_applies(pols@, *req) && !permit_applies(pols@, *req),
        r.reason != Reason::NoPolicy ==> r.policy.is_some(),
        r.policy.is_some() ==> r.policy.unwrap() < pols@.len() && applies(pols@[r.policy.unwrap() as int], *req)
            && (is_permit(pols@[r.policy.unwrap() as int]) == r.permit),
{
    let mut i: usize = 0;
    while i < pols.len()
        invariant
            i <= pols.len(),
            forall|i2: int| 0 <= i2 < i && !is_permit(pols@[i2]) ==> !#[trigger] applies(pols@[i2], *req),
        decreases pols.len() - i,
    {
        if !is_permit_exec(&pols[i]) && applies_exec(&pols[i], req) {
            return Outcome { permit: false, reason: Reason::DenyPolicy, policy: Some(i) };
        }
        i += 1;
    }
    assert(!deny_applies(pols@, *req));
    let mut j: usize = 0;
    while j < pols.len()
        invariant
            j <= pols.len(),
            !deny_applies(pols@, *req),
            forall|j2: int| 0 <= j2 < j && is_permit(pols@[j2]) ==> !#[trigger] applies(pols@[j2], *req),
        decreases pols.len() - j,
    {
        if is_permit_exec(&pols[j]) && applies_exec(&pols[j], req) {
            return Outcome { permit: true, reason: Reason::PermitPolicy, policy: Some(j) };
        }
        j += 1;
    }
    Outcome { permit: false, reason: Reason::NoPolicy, policy: None }
}

// ---------------------------------------------------------------------------------------
// Witnesses: each one builds real policies and requests, calls `decide_exec`, and proves the
// answer. Attribute numbers: 0 platform_role, 1 steward_of_mosque, 2 resource mosque_id,
// 3 suspended, 4 channel, 5 token_scope, 6 required_scope. Texts: 100 'admin', 200 'mcp',
// 300 and 301 two scopes. Actions: 1 and 2.
// ---------------------------------------------------------------------------------------
fn known(v: Vec<Val>) -> (r: Attr)
    ensures
        r == Attr::Known(v),
{
    Attr::Known(v)
}

fn policy(effect: Effect, action: u64, conds: Vec<Cond>) -> (p: Policy)
    ensures
        p.effect == effect,
        !p.all_actions,
        p.actions@ == seq![action],
        p.conds@ == conds@,
        p.valid_from.is_none(),
        p.valid_until.is_none(),
        !p.retired,
{
    let actions = vec![action];
    Policy { id: 0, effect, all_actions: false, actions, conds, valid_from: None, valid_until: None, retired: false }
}

/// A role check is a special case: `platform_role eq 'admin'`.
pub fn witness_role_is_a_special_case() -> (r: (bool, bool))
    ensures
        r.0 && !r.1,
{
    let pols = vec![policy(Effect::Permit, 1, vec![Cond { left: 0, op: Op::Eq, right: Right::Value(Val::Text(100)) }])];
    let admin = Request { action: 1, now: 5, attrs: vec![known(vec![Val::Text(100)])] };
    let other = Request { action: 1, now: 5, attrs: vec![known(vec![Val::Text(101)])] };
    assert(pols@[0].actions@[0] == 1u64);
    assert(rel(Op::Eq, attr(admin, 0).unwrap()[0], seq![Val::Text(100)][0]));
    assert(cond_value(pols@[0].conds@[0], admin) == Tri::True);
    assert(applies(pols@[0], admin));
    let a = decide_exec(&pols, &admin);
    assert(cond_value(pols@[0].conds@[0], other) == Tri::False);
    let b = decide_exec(&pols, &other);
    (a.permit, b.permit)
}

/// A rule no role can express: steward of the resource's mosque. Same actor, mosque 1 is
/// permitted and mosque 2 is denied.
pub fn witness_steward_of_this_mosque() -> (r: (bool, bool))
    ensures
        r.0 && !r.1,
{
    let pols = vec![policy(Effect::Permit, 2, vec![Cond { left: 1, op: Op::Eq, right: Right::Attr(2) }])];
    let own = Request { action: 2, now: 5, attrs: vec![known(vec![]), known(vec![Val::Int(1)]), known(vec![Val::Int(1)])] };
    let other = Request { action: 2, now: 5, attrs: vec![known(vec![]), known(vec![Val::Int(1)]), known(vec![Val::Int(2)])] };
    assert(pols@[0].actions@[0] == 2u64);
    assert(rel(Op::Eq, attr(own, 1).unwrap()[0], attr(own, 2).unwrap()[0]));
    assert(cond_value(pols@[0].conds@[0], own) == Tri::True);
    assert(applies(pols@[0], own));
    let a = decide_exec(&pols, &own);
    assert(cond_value(pols@[0].conds@[0], other) == Tri::False);
    let b = decide_exec(&pols, &other);
    (a.permit, b.permit)
}

/// A suspended steward is denied although the steward policy applies. An empty known
/// `suspended` list does not trigger the suspension policy; an unknown one does.
pub fn witness_suspension() -> (r: (bool, bool, bool))
    ensures
        !r.0 && r.1 && !r.2,
{
    let pols = vec![
        policy(Effect::Permit, 2, vec![Cond { left: 1, op: Op::Eq, right: Right::Attr(2) }]),
        policy(Effect::Deny, 2, vec![Cond { left: 3, op: Op::Present, right: Right::Nothing }]),
    ];
    let suspended = Request {
        action: 2,
        now: 5,
        attrs: vec![known(vec![]), known(vec![Val::Int(1)]), known(vec![Val::Int(1)]), known(vec![Val::Int(1)])],
    };
    let clear = Request { action: 2, now: 5, attrs: vec![known(vec![]), known(vec![Val::Int(1)]), known(vec![Val::Int(1)]), known(vec![])] };
    let unknown = Request { action: 2, now: 5, attrs: vec![known(vec![]), known(vec![Val::Int(1)]), known(vec![Val::Int(1)]), Attr::Unknown] };
    assert(pols@[1].actions@[0] == 2u64);
    assert(cond_value(pols@[1].conds@[0], suspended) == Tri::True);
    assert(applies(pols@[1], suspended));
    let a = decide_exec(&pols, &suspended);
    assert(pols@[0].actions@[0] == 2u64);
    assert(rel(Op::Eq, attr(clear, 1).unwrap()[0], attr(clear, 2).unwrap()[0]));
    assert(cond_value(pols@[0].conds@[0], clear) == Tri::True);
    assert(applies(pols@[0], clear));
    assert(cond_value(pols@[1].conds@[0], clear) == Tri::False);
    let b = decide_exec(&pols, &clear);
    assert(cond_value(pols@[1].conds@[0], unknown) == Tri::Null);
    assert(applies(pols@[1], unknown));
    let c = decide_exec(&pols, &unknown);
    (a.permit, b.permit, c.permit)
}

/// On the MCP channel, a token whose scopes do not cover the action is denied although a
/// permit policy applies. With the right scope it is permitted.
pub fn witness_token_scope() -> (r: (bool, bool))
    ensures
        !r.0 && r.1,
{
    let pols = vec![
        policy(Effect::Permit, 1, vec![]),
        policy(Effect::Deny, 1, vec![
            Cond { left: 4, op: Op::Eq, right: Right::Value(Val::Text(200)) },
            Cond { left: 5, op: Op::Ne, right: Right::Attr(6) },
        ]),
    ];
    let wrong = Request {
        action: 1,
        now: 5,
        attrs: vec![
            known(vec![]),
            known(vec![]),
            known(vec![]),
            known(vec![]),
            known(vec![Val::Text(200)]),
            known(vec![Val::Text(300)]),
            known(vec![Val::Text(301)]),
        ],
    };
    let right = Request {
        action: 1,
        now: 5,
        attrs: vec![
            known(vec![]),
            known(vec![]),
            known(vec![]),
            known(vec![]),
            known(vec![Val::Text(200)]),
            known(vec![Val::Text(301)]),
            known(vec![Val::Text(301)]),
        ],
    };
    assert(pols@[1].actions@[0] == 1u64);
    assert(rel(Op::Eq, attr(wrong, 4).unwrap()[0], seq![Val::Text(200)][0]));
    assert(cond_value(pols@[1].conds@[0], wrong) == Tri::True);
    assert(cond_value(pols@[1].conds@[1], wrong) == Tri::True);
    assert(applies(pols@[1], wrong));
    let a = decide_exec(&pols, &wrong);
    assert(pols@[0].actions@[0] == 1u64);
    assert(applies(pols@[0], right));
    assert(rel(Op::Eq, attr(right, 5).unwrap()[0], attr(right, 6).unwrap()[0]));
    assert(cond_value(pols@[1].conds@[1], right) == Tri::False);
    let b = decide_exec(&pols, &right);
    (a.permit, b.permit)
}

/// With no policies the decision is deny.
pub fn witness_no_policy_denies() -> (r: bool)
    ensures
        !r,
{
    let pols: Vec<Policy> = Vec::new();
    let req = Request { action: 1, now: 5, attrs: Vec::new() };
    decide_exec(&pols, &req).permit
}

} // verus!
