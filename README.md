# Masjiduna v3 database design

A worldwide, multilingual, MCP-ready schema with attribute-based access control, SCXML
lifecycles, and additive-only migrations behind a Verus-verified core. One database per region,
UUIDv7 identifiers, a data dictionary that the migrator checks, and a verified erasure order.
SQLite adapter included; RC/DC-tested.

Masjiduna is a directory of mosques with prayer times, Ramadan and Eid programs, stewardship by
mosque staff, and community reviews and events. This repository holds its database design, the
verified rules that guard it, and the tools that check both.

## What is here

| Path | What it is |
|---|---|
| `database-design.md` | The design: contexts, aggregates, conventions, access control, MCP, languages, limits, migrations, scale, lifecycles, layout, portability, open decisions, and regions and data protection (section 18). Read it first. |
| `adapters/sqlite/migrations/` | The schema: `0001_baseline.sql` and `0002_launch_access_policies.sql`. |
| `adapters/sqlite/projections.sql` | The search index, in its own database file. |
| `statecharts/` | One W3C SCXML file per status lifecycle, generated from the core. |
| `examples/later_features.sql` | Six later features added without changing an old table. |
| `legacy-map.md` | Where each table and column of the old application goes. |
| `core/` | The rules that Verus proves: the additive gate, the migration ledger and the fleet rule, the access decision, the lifecycle machines, the coverage judge, UUIDv7 order, the data dictionary rules, the erasure order and the presence protocol between cells. |
| `ports/` | The traits between the core and an engine, and the flows written once against them. |
| `adapters/sqlite/` | The SQLite adapter (`rusqlite`): migrator, allow-list, schema and dictionary readers, policy and lifecycle sources, and the erasure plan. |
| `verification/` | The RC/DC runner, the `verify` program, the W3C SCXML schema files and `RESULTS.md`. |

## Checked, by one run of `verify`

```text
VERUS_HOME=<folder that holds the verus binary> cargo run --release -p masjiduna_verify --bin verify
```

- Verus 0.2026.11.22.1ce6a59 with `--no-cheating`: 393 verified, 0 errors. No escape hatch in
  the 16 core files; every crate forbids unsafe code; 39 mutants of the core, every one refused.
- The core and the ports depend on no SQLite crate.
- 15 statecharts equal a fresh generation from the core, and 15 of 15 validate against the W3C
  SCXML 1.0 schema.
- On SQLite 3.54.1 (bundled with `rusqlite` 0.43.0), over 140 tables, 256 indexes and 177
  triggers: 668 decisions with 884 conditions, every condition meeting MC/DC and RC/DC (or proven
  unable to form the pair), from 2032 test rows; 101 unconditional triggers fired; 18 models
  agree with the engine (among them the dictionary check in the migrator, every home-only table,
  the erasure of one actor in every table with a backup restored and replayed, the bystanders of
  an erasure, and two cells);
  `INSERT OR REPLACE` tried on 60 tables; fixed columns tried on 27 tables; 16 lifecycles run on
  the engine and 15 agree in all six places; no type rule or foreign key rule broken.

`verification/RESULTS.md` has the details. `verification/README.md` says what each check
trusts and what it does not cover.

## Not checked

- A proof covers the Rust model of a rule, not the SQL that states the rule or SQLite running
  it. The SQL is tested against the model on the engine (RC/DC and the model comparisons); it is
  not proven.
- Every check ran on SQLite, and on no other database. The verified core and the ports do not
  depend on any database, so the design can move to another one. That database would still need
  its own adapter, tested the same way, before anything is known about it
  (`database-design.md`, section 17).
- The proofs cover the shape of a migration, not the rows it inserts.
- That the application calls the access decision for every command, with honest attributes.
- The open decisions in `database-design.md`, section 13, need the owner.
- Whether any deployment meets a data protection law. That is a legal finding; section 18 says
  what the schema supports and what stays with the application, the operators and a lawyer.
- Whether each column of the data dictionary is classified correctly. People must read it.

## Requirements to build

- Verus release `0.2026.11.22.1ce6a59` (commit `1ce6a59bd72713cf486a7660097fe5ac57519617`), from
  `https://github.com/verus-lang/verus/releases/tag/release/0.2026.11.22.1ce6a59`. The file
  used here was `verus-0.2026.11.22.1ce6a59-arm64-macos.zip`, SHA-256
  `8efd216b6d104bfa4fe946373fe7d260ad0db613c2c71d074744f1c91eda1e4d`. Unzip it and set
  `VERUS_HOME` to the folder that holds the `verus` binary.
- The Rust toolchain that this Verus release names: `1.100.0`.
- `xmllint` (libxml2).
- The SQLite library is built from source by `rusqlite`.

## Licence

Copyright (C) 2026 arafathusayn.
Licensed under the GNU Affero General Public License, version 3 only (`AGPL-3.0-only`). See [`LICENSE`](LICENSE). This covers the generated statecharts too.
[`verification/w3c-scxml/`](verification/w3c-scxml/) is excluded: it holds W3C's schema files under W3C's own licence.
