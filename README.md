# Masjiduna v3 database design

A worldwide, multilingual, MCP-ready schema with attribute-based access control, SCXML
lifecycles, and additive-only migrations behind a Verus-verified core. SQLite adapter included;
RC/DC-tested.

Masjiduna is a directory of mosques with prayer times, Ramadan and Eid programs, stewardship by
mosque staff, and community reviews and events. This repository holds its database design, the
verified rules that guard it, and the tools that check both.

## What is here

| Path | What it is |
|---|---|
| `database-design.md` | The design: contexts, aggregates, conventions, access control, MCP, languages, limits, migrations, scale, lifecycles, layout, portability and open decisions. Read it first. |
| `adapters/sqlite/migrations/` | The schema: `0001_baseline.sql` and `0002_launch_access_policies.sql`. |
| `adapters/sqlite/projections.sql` | The search index, in its own database file. |
| `statecharts/` | One W3C SCXML file per status lifecycle, generated from the core. |
| `examples/later_features.sql` | Six later features added without changing an old table. |
| `legacy-map.md` | Where each table and column of the old application goes. |
| `core/` | The rules that Verus proves: the additive gate, the migration ledger, the access decision, the lifecycle machines and the coverage judge. |
| `ports/` | The traits between the core and an engine, and the flows written once against them. |
| `adapters/sqlite/` | The SQLite adapter (`rusqlite`): migrator, allow-list, schema reader, policy and lifecycle sources. |
| `verification/` | The RC/DC runner, the `verify` program, the W3C SCXML schema files and `RESULTS.md`. |

## Checked, by one run of `verify`

```text
VERUS_HOME=<folder that holds the verus binary> cargo run --release -p masjiduna_verify --bin verify
```

- Verus 0.2026.11.22.1ce6a59 with `--no-cheating`: 296 verified, 0 errors. No escape hatch in
  the core; every crate forbids unsafe code; 17 mutants of the core, every one refused.
- The core and the ports depend on no SQLite crate.
- 12 statecharts equal a fresh generation from the core, and 12 of 12 validate against the W3C
  SCXML 1.0 schema.
- On SQLite 3.54.1 (bundled with `rusqlite` 0.43.0), over 100 tables, 184 indexes and 99
  triggers: 418 decisions with 548 conditions, every condition meeting MC/DC and RC/DC (or proven
  unable to form the pair), from 1303 test rows; 66 unconditional triggers fired; 13 verified
  models agree with the engine; `INSERT OR REPLACE` refused on 40 tables; 13 lifecycles conform
  and 12 agree in all six places; no type rule broken.

`verification/RESULTS.md` has the details. `verification/README.md` says what each check
trusts and what it does not cover.

## Not checked

- Only SQLite was run. The core and the ports name no engine, but another engine needs its own
  adapter and its own run (`database-design.md`, section 17).
- The proofs cover the shape of a migration, not the rows it inserts.
- That the application calls the access decision for every command, with honest attributes.
- The open decisions in `database-design.md`, section 13, need the owner.

## Requirements to build

Rust (the toolchain that Verus names), Verus, and `xmllint`. The SQLite library is built from
source by `rusqlite`.
