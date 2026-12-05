# Verification

One program runs every check, in order, and stops at the first failure:

```text
VERUS_HOME=<folder that holds the verus binary> cargo run --release -p masjiduna_verify --bin verify
```

Run it from the folder that holds `Cargo.toml`. It needs Verus, a Rust toolchain that Verus
accepts, and `xmllint`. There is no option that skips a step. `RESULTS.md` is written by its last
step.

The Verus release used is `0.2026.11.22.1ce6a59`. The file used here was
`verus-0.2026.11.22.1ce6a59-arm64-macos.zip`, SHA-256
`8efd216b6d104bfa4fe946373fe7d260ad0db613c2c71d074744f1c91eda1e4d`.
On GitHub, `.github/workflows/verify.yml` runs the same command on every push to main and
every pull request, with `verus-0.2026.11.22.1ce6a59-x86-linux.zip`, SHA-256
`c955d5958877f4f907cce80aa996d4239a481984829d82e325938c7bf242b0db` (computed from the
downloaded file; it equals the digest the release page lists), Rust 1.100.0 by `rustup`,
`xmllint` from `libxml2-utils`, and `actions/checkout` v7.0.1 pinned to commit
`3d3c42e5aac5ba805825da76410c181273ba90b1`. After the run, the job fails if any committed
file changed.

**Files.** The repository holds SQL, Rust and Markdown, the generated SCXML statecharts, the
W3C schema files, and `LICENSE`. The one other file is that workflow, which only prepares the
machine; every check is in Rust.

## Figures of the last full run

`RESULTS.md` has the figures of step 8. The other steps printed:

| Step | Result |
|---|---|
| 1. Scan | 19 core files, no escape hatch, every crate root forbids unsafe code |
| 1. Licence | `LICENSE` is the AGPL version 3 text, 5 manifests say `AGPL-3.0-only`, 59 Rust and SQL files start with the SPDX line |
| 2. Verus | 442 verified, 0 errors |
| 3. Mutation checks | 57 mutants, every one refused |
| 6. Statecharts | 15 files equal a fresh generation, 15 of 15 validate against the W3C schema |
| 8. Models (also in `RESULTS.md`) | 46 compared, 0 failed (20 schema models and 26 jamaat alarm checks); 104 unconditional triggers fired; REPLACE refused on 62 tables; 16 lifecycles on the engine, 15 agree in all six places |
| 9. README diagrams | equal a fresh generation |

## The jamaat alarm checks

Step 8 applies the proposal `examples/jamaat_reminders.sql` after `examples/later_features.sql`
and runs the checks of `jamaat-alarms.md` on it (`verification/rcdc/src/alarms.rs`): every
zone of the tz database embedded by `jiff-tzdb` (pinned by `Cargo.lock`) through the verified
loader; the clock-change matrix and a proptest property, each reading local times three ways
(the verified `resolve_exec`, SQL on the stored rows, `jiff`); `day_number` and `date_text`
against the engine's calendar; the scenarios, the consumer step and a synthetic replay. One
thing is outside `verify`:

- `rcdc --capacity <migrations-dir> <new-db-file> <mosques> <slots-per-mosque> <follows>` fills
  a file database with synthetic schedules and prints the query plans and the time of the notice
  flow (section 4). It is slow and machine-dependent.

## Steps

1. **Scan.** The core (`core/src`) must not contain `assume`, `admit`, `axiom`, `unsafe`,
   `uninterp`, `assume_specification`, `exec_allows_no_decreases_clause`, `assume_termination`,
   `rlimit`, `verifier::external`, `verus::trusted`, `--no-verify` or `--no-lifetime`. Every
   crate root must hold `#![forbid(unsafe_code)]`. Every item of the core must sit inside
   `verus! { }`, so no unverified Rust hides in the core. `LICENSE` must have the SHA-256 of the
   AGPL version 3 text, every manifest must say `AGPL-3.0-only`, and every hand-written Rust
   and SQL file must start with its SPDX line.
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
9. **README diagrams.** `rcdc --diagrams` generates the README's diagrams again: the crates
   from the workspace manifests, and from the built database the schema's contexts and one
   entity-relationship diagram for each context (keys, foreign keys and their cardinality). The README
   must hold exactly that text. `--write` puts it there.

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
  `INSERT OR REPLACE` and a trigger that deletes), the verified data dictionary check in the
  migrator (a column or table with no row, and rows that break a rule), the ledger, the access
  decision on the launch policies (with the cross-cell scenarios: a guest read abroad, a stub, an
  MCP guest, a home-cell token and role, and a stub blocked until its good standing is
  confirmed, and again once it lapses), revisions,
  partial unique indexes and coupled columns.
- **Regions.** Mosque residency, for every row of `platform_region`: a cell for each region, a
  country of each accepted in its own cell and refused in every other, a subdivision that falls
  back to its country, a subdivision given to another region, a place with no row, and a
  database with no cell row; each answer is compared with the verified resolver
  (`region::resolve_exec`). A remap is refused in a cell that holds mosques of the place; every `home_only` table with a home actor, a stub, an actor with no residency and a
  database with no cell row; the erasure plan of the dictionary on one actor filled into every
  table, then a scan for zero, permanent row counts unchanged, a second run that changes nothing,
  and a backup taken first (`VACUUM INTO`), restored and replayed from the ledger; two cells side
  by side, with the verified fleet rule on both ledgers, a stub refusing the person's home rows,
  the presence walk erasing the stub, and the wrong order (a stub with no presence row) shown to
  leave the person in the other cell, so the test is known to be able to fail.
- **Copy of a cell.** Every table is filled, then every row is inserted into a newly provisioned
  cell through that cell's own checks (a row in a later state walks its lifecycle moves), and
  the two cells are compared row for row. Every move, split or merge of cells is such a copy.
- **Bystanders of an erasure.** Another actor owns a row in every table; the erased actor sits in
  every agent and reference column and submitted, decided and last edited the mosque those rows
  hang from. After the erasure every such row exists with only those columns moved to the erased
  actor. On this cell and on the one-actor cell, the verified model's decisions (`goes_exec`,
  `revoked_exec`) for every row are compared with the engine. Both tests fail on the earlier
  erasure plan that treated every actor column as the subject's, so they are known to be able to
  fail.
- **REPLACE.** Every table that keeps its rows is tried with `INSERT OR REPLACE` over a kept row
  and must refuse. A contrast run without `recursive_triggers` must show the row replaced, so the
  test is known to be able to fail.
- **Fixed columns.** Every column that a trigger fixes after insert is tried with an UPDATE.
- **Lifecycles.** For each machine: every state entered, every transition taken, every n × n
  pair tried as an UPDATE, and an INSERT tried in every state, judged by the verified
  `conforms_exec` and `insert_conforms_exec`. Then the six places of each lifecycle are compared
  (`database-design.md`, section 15).
- **Type rules** over the built schema (`database-design.md`, section 15), and the foreign key
  rules: every foreign key is ON DELETE RESTRICT, its columns lead the primary key or an index
  without a WHERE (`database-design.md`, section 4), and a foreign key column has the type of
  the column it names. Region rules: an INTEGER key is allowed only when nothing references it
  and it never leaves the cell; a law-owned value is a row of its lookup, never a CHECK list; a
  `same_everywhere` table names no actor but the seeded ones. `RESULTS.md` lists the published
  columns that hold personal or sensitive data.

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
  of the policy and lifecycle sources, the dictionary reader and the erasure plan
  (`adapters/sqlite/src/dictionary.rs`, `erasure.rs`). The gate and the dictionary check are
  verified; that they are fed the true schema and the true dictionary rests on the readers, which
  the models of step 8 test but do not prove. The erasure order is verified; that the SQL of the
  plan follows it is tested on the engine, not proven.
- That each column of the data dictionary is classified correctly. People must read it.
- The `rcdc` runner and the `verify` program, which are ordinary Rust. The verdicts come from
  verified functions; the rows they judge come from the runner.
- The parser's reading of a decision is checked against the engine only on the rows that ran.
- The coupling lemmas assume that the engine's comparison is a total order.
- The scan of step 1 matches text. A new escape hatch that Verus adds under another name would
  not be caught.
- That the application calls the access decision for every command, gives it honest attributes,
  and opens every connection through the adapter.

## What the proofs do not cover

The verified gate proves that a migration only adds to the shape of the schema: no table, column
or rule is dropped, renamed, narrowed or changed. It does not judge the rows that a migration
inserts. A migration can insert a wrong policy, and the gate admits it. The launch policies in
`0002_launch_access_policies.sql` are reviewed by people.

The presence model proves properties of a home cell and any number of other cells, and the
erasure model of one actor. That the
application walks every presence row, in every cell, is outside them. No test here judges
whether a deployment meets a data protection law.

## RC/DC

**Source.** S. A. Vilkomir and J. P. Bowen, "Reinforced Condition/Decision Coverage (RC/DC): A
New Criterion for Software Testing", ZB 2002, Lecture Notes in Computer Science 2272, Springer,
pages 291 to 308.

**Provenance.** The text of the paper could not be fetched: Springer, ResearchGate, Semantic
Scholar and the archive copies all refused. The definition used here comes from a search summary
of the paper: RC/DC adds to MC/DC that each condition is shown to independently keep the
decision's outcome, once for the outcome 0 and once for the outcome 1. Read the paper before
relying on this project's reading of it.

**This project's own reading**, not taken from the paper:

- Conditions have three values: TRUE, FALSE and NULL.
- The outcome of a CHECK is "the row is accepted", and a CHECK accepts a row when its expression
  is NULL. The outcome of a partial index WHERE is "the row is in the index", and of a trigger
  WHEN "the trigger fired".
- A pair is a unique-cause pair: the two rows differ only in the one condition, which is TRUE in
  one row and FALSE in the other.
- `BETWEEN` is two conditions, and `IN (...)` is one condition for each member. The rules that
  tie such conditions together (for example, `x = 'a'` and `x = 'b'` are never both TRUE) are
  coupling rules, proven in the core.
- A pair that no assignment of values to the conditions can form is reported as impossible, and
  only the verified judge may say so.
- What counts as one condition is decided by the runner's parser.

**What RC/DC found here.** `IS NULL OR` guards in CHECKs were dead: a CHECK already accepts a
NULL, so the guard never changed an outcome, and they were removed. It also showed how few keep
pairs are possible, because most CHECKs hold one condition.
