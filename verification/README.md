# Verification

One program runs every check, in order, and stops at the first failure:

```text
VERUS_HOME=<folder that holds the verus binary> cargo run --release -p masjiduna_verify --bin verify
```

Run it from the folder that holds `Cargo.toml`. It needs Verus, a Rust toolchain that Verus
accepts, and `xmllint`. There is no option that skips a step. `RESULTS.md` is written by its last
step.

## Steps

1. **Scan.** The core (`core/src`) must not contain `assume`, `admit`, `axiom`, `unsafe`,
   `uninterp`, `assume_specification`, `exec_allows_no_decreases_clause`, `assume_termination`,
   `rlimit`, `verifier::external`, `verus::trusted`, `--no-verify` or `--no-lifetime`. Every
   crate root must hold `#![forbid(unsafe_code)]`. Every item of the core must sit inside
   `verus! { }`, so no unverified Rust hides in the core.
2. **Verus** on the core with `--no-cheating`. It must report 0 errors.
3. **Mutation checks.** Each mutant changes one piece of the core's code (for example, the
   ledger plan skips the checksum, or the lifecycle judge skips a pair it did not observe) and
   must fail to verify. A mutant that verifies means a proof does not pin that code down.
4. **Dependencies.** `cargo tree` of the core and of the ports must not name `rusqlite` or
   `libsqlite3-sys`.
5. **Build** of the whole workspace, release, with warnings as errors.
6. **Statecharts.** A fresh generation from the core must equal each committed file in
   `statecharts/` byte for byte, and `xmllint --nonet` must validate every file against the W3C
   SCXML 1.0 schema in `w3c-scxml/`.
7. **`migrate --check`** builds a fresh database from `adapters/sqlite/migrations/` through the
   whole migration flow.
8. **`rcdc`** builds the database, adds `examples/later_features.sql` as the next version, and
   runs every test on the engine (below).

## What `rcdc` does

- **RC/DC over every decision of the schema.** A decision is a CHECK, a partial index WHERE or a
  trigger WHEN, read from `sqlite_schema` of the built database. The runner's own parser splits
  each into its leaf conditions.
  For each condition, rows are run on SQLite to show: a pair where only that condition changes
  and the outcome changes (MC/DC), and a pair where only that condition changes and the outcome
  stays 1, and one where it stays 0 (the extra pairs of RC/DC). The verdict comes from the
  verified judge `core/src/coverage.rs`. The judge answers "impossible" only when no assignment
  of values to the conditions can form the pair at all, and Verus proves that of the judge; no
  pair is marked impossible by hand. That is why most RC/DC pairs are impossible: most decisions
  here have one condition (one CHECK states one rule), and changing the only condition always
  changes the outcome.
- **Unconditional triggers** (no WHEN) are each fired once with a real DELETE or UPDATE on a
  real row, and must refuse with their own message.
- **Models.** Each verified model is run on the same inputs as SQLite and must agree: the
  additive gate and the allow-list (migration cases that include drops, renames, `PRAGMA`,
  `INSERT OR REPLACE` and a trigger that deletes), the ledger, the access decision on the launch policies, revisions,
  partial unique indexes and coupled columns.
- **REPLACE.** Every table that keeps its rows is tried with `INSERT OR REPLACE` over a kept row
  and must refuse. A contrast run without `recursive_triggers` must show the row replaced, so the
  test is known to be able to fail.
- **Fixed columns.** Every column that a trigger fixes after insert is tried with an UPDATE.
- **Lifecycles.** For each machine: every state entered, every transition taken, every n × n
  pair tried as an UPDATE, and an INSERT tried in every state, judged by the verified
  `conforms_exec` and `insert_conforms_exec`. Then the six places of each lifecycle are compared
  (`database-design.md`, section 15).
- **Type rules** over the built schema (`database-design.md`, section 15).

## What "100% coverage" means

- **Decisions:** every condition of every CHECK, partial index WHERE and trigger WHEN of the
  built schema meets MC/DC and RC/DC on the engine, or a Verus lemma proves that a pair cannot
  exist.
- **Lifecycles:** every state, every transition, every pair of states and an insert in every
  state, on the engine.

It does not mean line coverage of the Rust, and it does not mean path coverage: two machines have
loops, so their paths are infinite.

## What is trusted

A check is only as good as what it trusts. These are not verified here:

- Verus itself, its SMT solver (Z3), `vstd` and the Rust compiler.
- SQLite (the build bundled with `rusqlite`) and `rusqlite`.
- `xmllint` (libxml2) and the W3C schema files, copied unchanged.
- The adapter code outside the core: the SQL splitter, the allow-list, the schema reader that
  turns `sqlite_schema` into the core's `Table` values, the connection opener, and the SQL reads
  of the policy and lifecycle sources. The gate is verified; that it is fed the true schema rests
  on the schema reader, which the models of step 8 test but do not prove.
- The `rcdc` runner and the `verify` program, which are ordinary Rust. The verdicts come from
  verified functions; the rows they judge come from the runner.
- The scan of step 1 matches text. A new escape hatch that Verus adds under another name would
  not be caught.
- That the application calls the access decision for every command, gives it honest attributes,
  and opens every connection through the adapter.

## What the proofs do not cover

The verified gate proves that a migration only adds to the shape of the schema: no table, column
or rule is dropped, renamed, narrowed or changed. It does not judge the rows that a migration
inserts. A migration can insert a wrong policy, and the gate admits it. The launch policies in
`0002_launch_access_policies.sql` are reviewed by people.

## RC/DC

Reinforced condition/decision coverage was defined by S. A. Vilkomir and J. P. Bowen,
"Reinforced Condition/Decision Coverage (RC/DC): A New Criterion for Software Testing", ZB 2002,
Lecture Notes in Computer Science 2272, Springer. It adds to MC/DC that each condition must also
be shown to vary while the decision keeps its value, once for each value.

Caveats of using it on a schema:

- SQL conditions have three values. A CHECK passes when its expression is NULL. The judge works
  with TRUE, FALSE and NULL as three values; `RESULTS.md` reports how many conditions were also
  seen as NULL, and a nullable column that was never NULL in a test row is a failure.
- What counts as one condition is decided by the runner's parser, which is not verified.
- The coverage is over the schema as built by the migrations, on one engine. It says nothing
  about another engine.
