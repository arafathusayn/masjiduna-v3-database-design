# Masjiduna v3 database design

The database design of Masjiduna, with the rules that guard it and the tools that check both.

Masjiduna is a directory of mosques with prayer times, Ramadan and Eid programs, and community reviews and events. Mosque staff keep their own mosque's data up to date.

## What the design gives you

- **Worldwide and many languages.** No default country, time zone or language ([section 7](database-design.md#7-worldwide-and-languages)).
- **One database per region.** Each region's database is a *cell*, and a mosque lives in the cell of its place ([18.2](database-design.md#182-one-database-per-region)).
- **Regions are rows.** A new region or a moved country changes no existing table ([18.7](database-design.md#187-adding-regions-and-moving-places)).
- **Who may do what.** Access rules are rows, decided on attributes of the person and the action ([section 5](database-design.md#5-access-control-abac)).
- **Ready for AI clients.** MCP (Model Context Protocol, how AI clients call tools) has its own tables ([section 6](database-design.md#6-mcp)).
- **Changes that only add.** A migration may add tables, columns and rows, never drop or rename ([section 9](database-design.md#9-migrations)).
- **Erasure of a person.** A fixed order removes the person and keeps other people's rows ([18.5](database-design.md#185-erasure)).

<!-- BEGIN generated diagrams: `rcdc --diagrams` writes this part; do not edit it -->

**The crates.**

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  masjiduna_core["masjiduna_core<br>proven by Verus, 17 Rust files"]:::purple
  masjiduna_ports["masjiduna_ports<br>traits and flows, 5 Rust files"]:::blue
  masjiduna_rcdc["masjiduna_rcdc<br>checks, 11 Rust files"]:::grey
  masjiduna_sqlite["masjiduna_sqlite<br>the SQLite adapter, 12 Rust files"]:::yellow
  masjiduna_verify["masjiduna_verify<br>checks, 3 Rust files"]:::grey
  masjiduna_core --> vstd
  masjiduna_ports --> masjiduna_core
  masjiduna_sqlite --> masjiduna_core & masjiduna_ports & rusqlite & sha2
  masjiduna_rcdc --> masjiduna_core & masjiduna_ports & rusqlite & masjiduna_sqlite
  masjiduna_verify --> masjiduna_core & sha2
  rusqlite["rusqlite"]:::indigo
  sha2["sha2"]:::indigo
  vstd["vstd"]:::indigo
  classDef purple fill:#f3e8ff,stroke:#9333ea,color:#581c87
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef grey fill:#f1f5f9,stroke:#64748b,color:#0f172a
  classDef indigo fill:#e0e7ff,stroke:#4f46e5,color:#312e81,stroke-dasharray: 5 5
  linkStyle default stroke:#64748b,color:#f8fafc
```

An arrow points to a crate that a crate uses. Purple is proven, blue the traits, yellow the SQLite adapter, grey the checks, and dashed boxes are outside crates.

**The schema's contexts.**

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  access["access<br>15 tables"]:::green
  community["community<br>4 tables"]:::green
  directory["directory<br>17 tables"]:::green
  identity["identity<br>10 tables, 6 home-only"]:::blue
  mcp["mcp<br>15 tables, 6 home-only"]:::blue
  media["media<br>3 tables"]:::green
  platform["platform<br>25 tables"]:::purple
  privacy["privacy<br>24 tables, 4 home-only"]:::blue
  schedule["schedule<br>12 tables"]:::green
  season["season<br>8 tables"]:::green
  stewardship["stewardship<br>3 tables"]:::green
  community --> directory
  directory --> media
  identity --> privacy
  mcp --> access
  platform --> mcp & privacy
  schedule --> directory
  season --> directory
  stewardship --> directory
  classDef purple fill:#f3e8ff,stroke:#9333ea,color:#581c87
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

An arrow points to a context whose rows another context refers to. Blue holds people's own data, kept only in their home cell. Otherwise most tables live: in each cell for its own region (green), the same in every cell (purple). Most contexts refer to identity and platform. Those arrows are left out.

<!-- END generated diagrams -->

## Where to start reading

| Read | What it is |
|---|---|
| [`database-design.md`](database-design.md) | The design, section by section. Start here. |
| [`adapters/sqlite/migrations/`](adapters/sqlite/migrations/) | The schema, as two SQL files. |
| [`examples/later_features.sql`](examples/later_features.sql) | Seven later changes made without changing an old table. |
| [`core/`](core/) | The rules that Verus proves. |
| [`verification/README.md`](verification/README.md) | What each check does and what it trusts. |
| [`legacy-map.md`](legacy-map.md) | Where each old table and column goes. |

## How it is checked

One command runs every check and stops at the first failure:
```text
VERUS_HOME=<folder that holds the verus binary> cargo run --release -p masjiduna_verify --bin verify
```

Verus is a tool that proves Rust code meets its specification.
RC/DC is a test criterion that shows each condition of each rule matters.

| Check | Result | What it means |
|---|---|---|
| Verus proofs | 406 verified, 0 errors, no escape hatch | Every proof of the 17 core files holds, and none is skipped. |
| Mutants | 43 of 43 refused | Each deliberate bug in the core breaks a proof. |
| Rules on SQLite | 675 decisions, 894 conditions, from 2061 test rows | Every condition meets RC/DC, or the pair is proven impossible. |
| Model comparisons | 20 of 20 agree | SQLite does what the proven model says. |
| Triggers with no condition | 101 fired | Each one refuses with its own message. |
| Overwrite by `INSERT OR REPLACE` | 60 tables refuse | A kept row cannot be replaced. |
| Lifecycles | 16 run, 15 agree in all six places | Every state and move is tried on SQLite. |
| Statecharts | 15 of 15 valid | They match the core and the W3C schema. |
| README diagrams | equal a fresh generation | The diagrams above are drawn from the code, not by hand. |
| Type and key rules | 0 problems | 136 tables in the migrations, 140 with the example file. |
| Licence | 52 files with the licence line | The licence notices are in place. |

## What is not checked

- A proof covers the Rust model of a rule.
- The SQL of the rule is tested against that model, not proven.
- Every check ran on SQLite only, so another database needs its own adapter and tests ([section 17](database-design.md#17-portability)).
- The proofs cover the shape of a migration, not the rows it inserts.
- Nothing checks that the application asks the access rules, with honest attributes.
- Nothing decides whether a deployment meets a data protection law.
- Nobody but a person can say whether each column is classified correctly.

## Build it yourself

- Verus release [`0.2026.11.22.1ce6a59`](https://github.com/verus-lang/verus/releases/tag/release/0.2026.11.22.1ce6a59). Unzip it and set `VERUS_HOME` to its folder.
- The file used here: `verus-0.2026.11.22.1ce6a59-arm64-macos.zip`, SHA-256 `8efd216b6d104bfa4fe946373fe7d260ad0db613c2c71d074744f1c91eda1e4d`.
- The Rust toolchain `1.100.0`, which this Verus release names, and `xmllint`. SQLite is built from source by `rusqlite`.

## Status

- This is a design. It is applied to no real database.
- The open decisions belong to the owner ([section 13](database-design.md#13-open-decisions)).
- Moving data between cells and routing at sign-in are not built ([18.7](database-design.md#187-adding-regions-and-moving-places)).

## Licence

Copyright (C) 2026 arafathusayn.
Licensed under the GNU Affero General Public License, version 3 only (`AGPL-3.0-only`). See [`LICENSE`](LICENSE). This covers the generated statecharts too.
[`verification/w3c-scxml/`](verification/w3c-scxml/) is excluded: it holds W3C's schema files under W3C's own licence.
