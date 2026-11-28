// SPDX-License-Identifier: AGPL-3.0-only
//! Model of the aggregate revision check (rewrite spec section 5.3).
//!
//! Schema objects: the `revision` column and its `*_revision_min` CHECK on every aggregate
//! root. A command runs `UPDATE ... SET revision = revision + 1 WHERE id = ? AND revision = ?`
//! and succeeds only when one row changed.
use vstd::prelude::*;

verus! {

/// One command against a stored revision. It returns the new revision and whether it won.
pub open spec fn command(stored: int, expected: int) -> (int, bool) {
    if expected == stored {
        (stored + 1, true)
    } else {
        (stored, false)
    }
}

/// Two commands that read the same revision cannot both win, in either order.
pub proof fn theorem_one_winner(stored: int, expected: int)
    ensures
        !(command(stored, expected).1 && command(command(stored, expected).0, expected).1),
{
}

/// The revision never goes down, and a win raises it by exactly one.
pub proof fn theorem_monotone(stored: int, expected: int)
    ensures
        command(stored, expected).0 >= stored,
        command(stored, expected).1 ==> command(stored, expected).0 == stored + 1,
        !command(stored, expected).1 ==> command(stored, expected).0 == stored,
{
}

pub open spec fn run(stored: int, expected: Seq<int>) -> int
    decreases expected.len(),
{
    if expected.len() == 0 {
        stored
    } else {
        run(command(stored, expected[0]).0, expected.subrange(1, expected.len() as int))
    }
}

pub open spec fn wins(stored: int, expected: Seq<int>) -> nat
    decreases expected.len(),
{
    if expected.len() == 0 {
        0
    } else {
        let step = command(stored, expected[0]);
        let rest = wins(step.0, expected.subrange(1, expected.len() as int));
        if step.1 {
            rest + 1
        } else {
            rest
        }
    }
}

/// After any sequence of commands the revision equals the start plus the number of wins.
/// So the CHECK `revision >= 1` can never fail, and a revision number is never used twice.
pub proof fn theorem_revision_counts_wins(stored: int, expected: Seq<int>)
    ensures
        run(stored, expected) == stored + wins(stored, expected),
        run(stored, expected) >= stored,
    decreases expected.len(),
{
    if expected.len() > 0 {
        theorem_revision_counts_wins(
            command(stored, expected[0]).0,
            expected.subrange(1, expected.len() as int),
        );
    }
}

/// The model's prediction for one command.
pub fn command_exec(stored: u64, expected: u64) -> (r: (u64, bool))
    requires
        stored < u64::MAX,
    ensures
        r.0 as int == command(stored as int, expected as int).0,
        r.1 == command(stored as int, expected as int).1,
{
    if expected == stored {
        (stored + 1, true)
    } else {
        (stored, false)
    }
}

/// The check is not vacuous: a matching command wins and a stale one loses.
pub proof fn witness_win_and_lose()
    ensures
        command(4, 4) == (5int, true),
        command(5, 4) == (5int, false),
{
}

} // verus!
