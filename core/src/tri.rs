// SPDX-License-Identifier: AGPL-3.0-only
//! SQL three-valued logic and the shape of a decision.
//!
//! A decision is a CHECK expression, the WHERE of a partial index, or the WHEN of a trigger.
//! A condition is a leaf of that expression: it holds no AND, OR or NOT.
use vstd::prelude::*;

verus! {

/// The value of an SQL boolean expression.
#[derive(Clone, Copy)]
pub enum Tri {
    False,
    True,
    Null,
}

pub open spec fn not3(a: Tri) -> Tri {
    match a {
        Tri::True => Tri::False,
        Tri::False => Tri::True,
        Tri::Null => Tri::Null,
    }
}

pub open spec fn and3(a: Tri, b: Tri) -> Tri {
    if a == Tri::False || b == Tri::False {
        Tri::False
    } else if a == Tri::True && b == Tri::True {
        Tri::True
    } else {
        Tri::Null
    }
}

pub open spec fn or3(a: Tri, b: Tri) -> Tri {
    if a == Tri::True || b == Tri::True {
        Tri::True
    } else if a == Tri::False && b == Tri::False {
        Tri::False
    } else {
        Tri::Null
    }
}

/// SQL `(a) = (b)` on two boolean values.
pub open spec fn same3(a: Tri, b: Tri) -> Tri {
    if a == Tri::Null || b == Tri::Null {
        Tri::Null
    } else if a == b {
        Tri::True
    } else {
        Tri::False
    }
}

pub fn tri_eq(a: Tri, b: Tri) -> (r: bool)
    ensures
        r == (a == b),
{
    match a {
        Tri::False => match b {
            Tri::False => true,
            _ => false,
        },
        Tri::True => match b {
            Tri::True => true,
            _ => false,
        },
        Tri::Null => match b {
            Tri::Null => true,
            _ => false,
        },
    }
}

pub fn not3_exec(a: Tri) -> (r: Tri)
    ensures
        r == not3(a),
{
    match a {
        Tri::True => Tri::False,
        Tri::False => Tri::True,
        Tri::Null => Tri::Null,
    }
}

pub fn and3_exec(a: Tri, b: Tri) -> (r: Tri)
    ensures
        r == and3(a, b),
{
    if tri_eq(a, Tri::False) || tri_eq(b, Tri::False) {
        Tri::False
    } else if tri_eq(a, Tri::True) && tri_eq(b, Tri::True) {
        Tri::True
    } else {
        Tri::Null
    }
}

pub fn or3_exec(a: Tri, b: Tri) -> (r: Tri)
    ensures
        r == or3(a, b),
{
    if tri_eq(a, Tri::True) || tri_eq(b, Tri::True) {
        Tri::True
    } else if tri_eq(a, Tri::False) && tri_eq(b, Tri::False) {
        Tri::False
    } else {
        Tri::Null
    }
}

pub fn same3_exec(a: Tri, b: Tri) -> (r: Tri)
    ensures
        r == same3(a, b),
{
    if tri_eq(a, Tri::Null) || tri_eq(b, Tri::Null) {
        Tri::Null
    } else if tri_eq(a, b) {
        Tri::True
    } else {
        Tri::False
    }
}

/// How the engine turns the value of a decision into an outcome.
#[derive(Clone, Copy)]
pub enum Kind {
    /// A CHECK constraint: the row is accepted unless the value is FALSE.
    Check,
    /// A partial-index WHERE or a trigger WHEN: it applies only when the value is TRUE.
    Filter,
}

pub open spec fn accepts(kind: Kind, t: Tri) -> bool {
    match kind {
        Kind::Check => t != Tri::False,
        Kind::Filter => t == Tri::True,
    }
}

pub fn accepts_exec(kind: Kind, t: Tri) -> (r: bool)
    ensures
        r == accepts(kind, t),
{
    match kind {
        Kind::Check => !tri_eq(t, Tri::False),
        Kind::Filter => tri_eq(t, Tri::True),
    }
}

/// The boolean structure of a decision over its numbered conditions.
pub enum Expr {
    Cond(usize),
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Same(Box<Expr>, Box<Expr>),
}

/// Every condition number in the expression is below `n`.
pub open spec fn well_formed(e: Expr, n: nat) -> bool
    decreases e,
{
    match e {
        Expr::Cond(i) => (i as nat) < n,
        Expr::Not(a) => well_formed(*a, n),
        Expr::And(a, b) => well_formed(*a, n) && well_formed(*b, n),
        Expr::Or(a, b) => well_formed(*a, n) && well_formed(*b, n),
        Expr::Same(a, b) => well_formed(*a, n) && well_formed(*b, n),
    }
}

pub open spec fn eval(e: Expr, v: Seq<Tri>) -> Tri
    decreases e,
{
    match e {
        Expr::Cond(i) => if (i as int) < v.len() {
            v[i as int]
        } else {
            Tri::Null
        },
        Expr::Not(a) => not3(eval(*a, v)),
        Expr::And(a, b) => and3(eval(*a, v), eval(*b, v)),
        Expr::Or(a, b) => or3(eval(*a, v), eval(*b, v)),
        Expr::Same(a, b) => same3(eval(*a, v), eval(*b, v)),
    }
}

pub fn well_formed_exec(e: &Expr, n: usize) -> (r: bool)
    ensures
        r == well_formed(*e, n as nat),
    decreases *e,
{
    match e {
        Expr::Cond(i) => *i < n,
        Expr::Not(a) => well_formed_exec(a, n),
        Expr::And(a, b) => well_formed_exec(a, n) && well_formed_exec(b, n),
        Expr::Or(a, b) => well_formed_exec(a, n) && well_formed_exec(b, n),
        Expr::Same(a, b) => well_formed_exec(a, n) && well_formed_exec(b, n),
    }
}

pub fn eval_exec(e: &Expr, v: &Vec<Tri>) -> (r: Tri)
    ensures
        r == eval(*e, v@),
    decreases *e,
{
    match e {
        Expr::Cond(i) => if *i < v.len() {
            v[*i]
        } else {
            Tri::Null
        },
        Expr::Not(a) => not3_exec(eval_exec(a, v)),
        Expr::And(a, b) => and3_exec(eval_exec(a, v), eval_exec(b, v)),
        Expr::Or(a, b) => or3_exec(eval_exec(a, v), eval_exec(b, v)),
        Expr::Same(a, b) => same3_exec(eval_exec(a, v), eval_exec(b, v)),
    }
}

} // verus!
