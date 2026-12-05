# Masjiduna v3 database design

This document explains the schema in `adapters/sqlite/migrations/` and the verified core in
`core/`. Every fact is stated once. Every claim of verification names what ran; the numbers are
in `verification/RESULTS.md` and the README, from one run of the `verify` program.

## 1. Scope and requirements

The owner gave these requirements, in these words:

1. "We need infinite scalability for any kind of features for years of new features coming soon"
2. "We need Domain-driven Design"
3. "We need to make database design in a way that we never have to drop any column or make any breaking changes to the database tables ever in the future. It will only be extensible, extensible infinitely."
4. "Apply reinforced condition/decision coverage (RC/DC) and strict formal verification on our database design. You may use Rust with Verus for verification."
5. "We need zero-unverified and escape-hatch-free and cheating-free code."
6. "Don't add any unreasonable limits without any benefits. Keep the limits generous."
7. "Make the database design suitable for all countries and regions. It's a worldwide project."
8. "We need to support localization and multiple languages in the database design from day one."
9. "make it suitable for use by rusqlite, support safe and verified db migrations. All the database migrations must be formally verified before they can make into the database."
10. "Use Verus for Rust formal verification"
11. "Support a robust ACL using ABAC, not mere RBAC. make it future-proof."
12. "DB design should be MCP-ready from day one: https://modelcontextprotocol.io/specification. In near future, we need Elicitation and other new features of MCP: https://modelcontextprotocol.io/specification/draft/client/elicitation. So make it future proof for MCP"

Later the owner added:

13. "The database design has to be strongly type-sound, type-safe, following finite state machine and statecharts using W3 SCXML standards so that we can do model-based testing for 100% code coverage"
14. "We need domain driven design, implementation agnostic hexagonal architecture"
15. "We should not be married to SQLite"

What each requirement became, and its limit:

- 1: no engine gives unlimited scale, and this design does not claim it. Section 10 gives the
  numbers and the route to split a context out.
- 3 and 9: the migrator admits only additive changes, judged by Verus-verified code (section 9).
  The proof covers the shape of the schema. It does not judge the rows that a migration inserts.
- 4, 5 and 10: section 14 and `verification/README.md`.
- 13: every status column is governed by a lifecycle that is data, an SCXML file and a verified
  machine (section 15). "100% coverage" has the exact meaning given there; path coverage of a
  machine with a loop is infinite and is not claimed.
- 14 and 15: section 16 and section 17. Every check ran on SQLite, and on no other database.

## 2. Context map

Eleven bounded contexts own the tables; the table name starts with the context. `search` is a
projection in its own database file (`adapters/sqlite/projections.sql`).

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  identity["identity<br>actors and profiles"]:::blue
  access["access<br>attributes and policies"]:::purple
  mcp["mcp<br>clients, grants, calls"]:::purple
  directory["directory<br>mosques"]:::yellow
  media["media<br>uploads"]:::yellow
  schedule["schedule<br>prayer times"]:::yellow
  season["season<br>Ramadan programs"]:::yellow
  stewardship["stewardship<br>requests and grants"]:::green
  community["community<br>follows, reviews, events"]:::green
  reminder["reminder<br>jamaat alarms<br>(proposal)"]:::green
  platform["platform<br>languages, lifecycles,<br>events, ledger"]:::grey
  search["search<br>projection"]:::indigo
  access -->|"decides for"| directory
  mcp -->|"asks"| access
  identity -->|"is the subject of"| access
  stewardship -->|"grants a steward of"| directory
  directory -->|"owns"| schedule
  directory -->|"owns"| season
  directory -->|"shows"| media
  community -->|"points at"| directory
  reminder -->|"plans from"| schedule
  directory -.->|"rebuilt from"| search
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef purple fill:#f3e8ff,stroke:#9333ea,color:#581c87
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  classDef grey fill:#f1f5f9,stroke:#64748b,color:#0f172a
  classDef indigo fill:#e0e7ff,stroke:#4f46e5,color:#312e81,stroke-dasharray: 5 5
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the people, purple decides who may do what, yellow is the mosque and what it owns, green
is what people do with mosques, grey is shared plumbing, and the dashed box is a copy for search.

`platform` is used by every context: languages, the lifecycle tables, the domain events and their
delivery, the audit log, idempotency records, the public change feed, the legacy id map and the
migration ledger.

## 3. Aggregates

An aggregate is changed only through its root. A root with a `revision` column takes an
optimistic write: the command sends the revision it read, and the write wins only when it is
still current (the verified model `revision.rs`).

| Root | Tables inside it | `revision` | Referenced by |
|---|---|---|---|
| `identity_actor` | `identity_profile` (revision), `identity_profile_private`, `identity_notification_preference` | on the profile | every table with an actor column |
| `directory_mosque` | `directory_mosque_translation`, `directory_mosque_slug`, `directory_mosque_contact_private`, `directory_mosque_facility`, `directory_mosque_staff` and its translation and contact, `directory_mosque_media` | yes | schedule, season, stewardship, community, media links |
| `schedule_mosque_schedule` | `schedule_slot`, `schedule_revision`, `schedule_revision_time`, `schedule_validation_state`, `schedule_validation_issue`, `schedule_exception`, `schedule_publication` | yes | the slot's `current_revision_id` points into its own revisions |
| `season_season` | none | yes | `season_program` |
| `season_program` | `season_program_session`, `season_session_person` | yes | none |
| `stewardship_request` | none | yes | `stewardship_grant` is created in the same transaction as the approval |
| `community_review`, `community_event` | the event's translation | yes | none |
| `media_asset` | `media_variant`, `media_job` | no | `directory_mosque_media` |
| `access_policy` | `access_policy_action`, `access_policy_condition`, `access_policy_retirement` | no: a policy never changes; a new version is a new row | `access_decision_log` |
| `mcp_grant` | `mcp_grant_scope`, `mcp_token` | no | `mcp_input_request`, `mcp_task` |

## 4. Conventions

Each convention is in the header of `0001_baseline.sql`. The reasons:

- **Every table is STRICT.** A column holds only its declared type. The gate also refuses a
  table that is not STRICT.
- **A table name starts with its context**, so ownership is visible in every query.
- **`_private` tables** hold contact data that public queries must never read. The search
  projection reads none of them.
- **Instants are INTEGER Unix milliseconds; local dates are TEXT `YYYY-MM-DD`.** An instant has
  no time zone; a local date is the date as the mosque sees it.
- **Worldwide.** No column defaults to a country, a time zone, a language or a currency.
- **Every language is a row of `platform_locale`**, with a text direction. Text that people read
  has a translation table next to its owner. Every lookup that a person reads has a `_label`
  table. Adding a language is one INSERT.
- **Prayer times are minutes 0 to 1439 and a day offset of 0 or 1**, so a time after midnight
  belongs to the right day.
- **Booleans are INTEGER 0 or 1**, each with an `IN (0, 1)` CHECK.
- **Every constraint has a name**, so a later migration can widen it in place.
- **One CHECK states one rule.** RC/DC produced this rule: two rules in one CHECK hide which one
  refused a row, and two CHECKs that refuse each other's test rows were merged into one rule.
- **No `IS NULL OR` guard.** A CHECK passes when its expression is NULL. RC/DC showed that such a
  guard never changes an outcome, so it is dead code.
- **Uniqueness is a named `CREATE UNIQUE INDEX`**, never `UNIQUE` inside a table, so every unique
  rule is an object the gate can see.
- **Open value sets are lookup tables; closed sets are named CHECKs.** A value set owned by an
  outside protocol (MCP versions, input kinds) is a lookup table, because it will grow.
- **Every foreign key is `ON DELETE RESTRICT`.** Nothing cascades. `rcdc` checks this on the
  built schema.
- **The columns of every foreign key are the leading columns of the primary key or of an index
  without a WHERE**, so a RESTRICT check never scans. `rcdc` checks this on the built schema; a
  partial index does not count, because it does not hold every row.
- **No secret in clear.** No password, access token, refresh token or third-party credential.
  A token is stored only as its SHA-256.
- **Better Auth tables are separate.** Nothing here references them. `identity_actor.id` is our
  own UUIDv7; the provider's user id is kept in `identity_actor_login`, a home-only row that is
  deleted on erasure.
- **Identifiers are UUIDv7 in a 16-byte BLOB**, with three named CHECKs each (section 18).
- **Connection settings** (`foreign_keys`, `recursive_triggers`, `synchronous = FULL`, WAL,
  `busy_timeout = 5000`) are set by the adapter's one connection opener
  (`adapters/sqlite/src/connection.rs`). "Permanent", "append-only" and "final" in this document
  always mean: for connections opened through the adapter. Without `recursive_triggers`,
  `INSERT OR REPLACE` deletes a kept row without firing its trigger; the runner shows this
  (section 14). A person with the file and another tool can also drop a trigger. No SQLite schema
  stops that.

## 5. Access control (ABAC)

**Subjects, resources, actions, attributes.** A subject is an actor. A resource has a type in
`access_resource_type`. An action is a row of `access_action` (`directory.mosque.update`) with
its resource type. An attribute is a row of `access_attribute` with a holder (subject, resource,
action, environment), a value type (text or integer) and a source:

| Source | Where the value comes from |
|---|---|
| assigned | rows of `access_subject_attribute` or `access_resource_attribute`, in force when not revoked and inside `valid_from` and `valid_until` |
| derived | a query over domain tables (below) |
| supplied | the application, for each request (from authentication or the transport) |

The derived attributes and their queries (in `adapters/sqlite/src/access.rs`):

- `steward_of_mosque`: `SELECT mosque_id FROM stewardship_grant WHERE actor_id = ? AND revoked_at IS NULL`.
- `required_scope`: `SELECT scope FROM mcp_scope_action WHERE action = ? AND retired_at IS NULL`.
- `account_required`: `SELECT account_required FROM access_action WHERE code = ?`. A NULL
  leaves the attribute unknown.
- `actor_kind`, `mosque_id`, `owner_actor_id`, `country_code`, `status`: read from the row the
  request is about (`identity_actor.kind`, and the resource's own columns).

**Policies.** A policy has an effect (permit or deny), the actions it covers (or all actions),
conditions, and a validity window. A condition compares a left attribute with another attribute,
with a value, or tests presence: `eq`, `ne`, `lt`, `le`, `gt`, `ge`, `present`, `absent`.

**The decision rule.** Conditions are three-valued: an attribute the request does not know is
UNKNOWN. A permit applies when every condition is TRUE. A deny applies unless some condition is
FALSE, so an unknown fact never lifts a deny (fail closed). Any applying deny wins. Without an
applying permit the answer is deny.

**A role is a special case.** `platform_role eq 'super_admin'` is one condition. A rule that no
role can express is just as short: `steward_of_mosque eq mosque_id` permits mosque 1 and denies
mosque 2 for the same actor.

**Change without a schema change.** A new attribute, action or policy is an INSERT. A policy is
never updated: a new version is a new row, and the old one gets a row in
`access_policy_retirement`. The definition of an attribute (`code`, `holder`, `value_type`,
`source`) and of an action (`code`, `resource_type`, `account_required`) is fixed after insert
by a trigger, because the type and kind triggers check stored values only when they are inserted.

**What the theorems say** (`core/src/abac.rs`; `decide_exec` is proven equal to the rule):
no policy means deny; a deny that applies wins over any permit; the order of the policies does
not matter; replacing an unknown attribute by any known value never turns a deny into a permit;
adding a deny never turns a deny into a permit; adding a permit never turns a permit into a deny;
retiring a permit never turns a deny into a permit.

**What stays the application's job.** It must call the decision for every command and every
protected read, through `masjiduna_ports::access::decide`. It must supply honest attributes. A
list query needs its own filter: the decision is per resource. No proof covers these.

The launch policies are in `0002_launch_access_policies.sql`, each traced to the rewrite spec.
They need the owner's confirmation (section 13).

**Defaults that fail closed.** The deny of suspended actors (policy 9) covers every action, with
two conditions: `suspended present` and `account_required eq 1`. Only an action that says
`account_required = 0` (today only the public read) is outside it. An action added later with no
value is unknown, so the deny applies to it without any change to the policy; the runner checks
this with two new actions. The MCP scope deny (policy 10) also covers every action.

## 6. MCP

Pages read on 2026-11-28: the specification at `https://modelcontextprotocol.io/specification`
(protocol versions `2026-07-28`, the stateless one, and `2025-11-25`, the one with `initialize`),
the draft Elicitation page, the authorization page, and the Tasks extension
(`io.modelcontextprotocol/tasks`).

| Protocol item | Stored in |
|---|---|
| Client identity (Client ID Metadata Document, pre-registration, or the deprecated dynamic registration) | `mcp_client` (`client_id`, `registration`) |
| Protocol version (`MCP-Protocol-Version`, `_meta` key) | `mcp_protocol_version` (lookup), `mcp_call.protocol_version` |
| Capabilities and client info in `_meta` | nothing stored: they come with each request, and the stateless version keeps no session |
| Tools, resources, prompts | `mcp_primitive` (kind, name, the access action it needs) and `mcp_primitive_translation` |
| Authorization: OAuth 2.1, audience per RFC 8707, scopes | `mcp_grant` (client, actor, resource), `mcp_grant_scope`, `mcp_scope` and `mcp_scope_action` |
| Tokens | `mcp_token`: only the SHA-256 of a token, its kind, expiry and rotation |
| `403 insufficient_scope` | the decision: the launch deny policy `mcp.token_scope` |
| Elicitation (`elicitation/create`, form and url mode, accept, decline, cancel) | `mcp_input_request` (kind from `mcp_input_kind`, mode, message, requested schema or url, status) |
| Tasks (working, input_required, completed, failed, cancelled; `taskId`, `ttlMs`, `pollIntervalMs`) | `mcp_task`, stored before the response |
| Calls | `mcp_call`: method, protocol version, outcome, time |

**The storage rules of the Elicitation page.** A request is bound to its client and its actor
(columns fixed after insert by `mcp_input_request_bound`). `origin_sha256` is the SHA-256 of the
original method and arguments, so a retry is matched to its request. Form mode must not ask for
secrets: the requested schema is stored, and `response_content` is stored only when a command
needs it. URL mode: the URL is stored and a CHECK requires an `http` or `https` scheme; that it
holds no personal data, is not pre-authenticated, and is opened by the same person is the
application's job. Credentials of a third party are never sent to the client and never stored.

**What a change costs.** A new protocol version: one INSERT into `mcp_protocol_version`. A new
input kind: one INSERT into `mcp_input_kind`. A new primitive: INSERTs into `mcp_primitive` and
its translation. A new state of a task or of an input request: a widened CHECK and INSERTs into
the lifecycle tables. A new extension: new tables.

**Left out on purpose.** Skills over MCP and MCP Apps (`io.modelcontextprotocol/ui`) are
extensions that no feature needs yet; each would be new tables. Sessions of the old version are
not stored.

## 7. Worldwide and languages

- Each mosque has its own `country_code` (ISO 3166, two letters) and `timezone` (IANA), with no
  default.
- `platform_locale` holds BCP 47 tags and a direction (`ltr`, `rtl`).
- Translation tables sit next to their owners (mosque, staff, event, MCP primitive); lookups
  that people read have `_label` tables; the lifecycle states have
  `platform_lifecycle_state_label`.
- Seasons are per country, with a default row for countries without their own.
- Search: the FTS5 tokenizer keeps combining marks inside a word (Bangla, Hindi, Arabic). Languages
  written without spaces (Chinese, Japanese, Thai) need the trigram tokenizer; the projection is
  rebuilt for them.

## 8. Limits

Every bound in the schema, and where it comes from:

| Bound | Column | Source |
|---|---|---|
| 1 to 10,485,760 bytes | `media_asset.original_bytes` | rewrite spec 10.2 (10 MiB) |
| 1 to 12,000 pixels | media width and height | rewrite spec 10.2 |
| 0 to 1439 | prayer and session minutes | rewrite spec 8.3 (minutes of a day) |
| day offset 0 or 1 | `schedule_revision_time`, `season_program_session` | rewrite spec 8.3 |
| at most 14 days | `schedule_exception`: a super admin accepts a failed validation | rewrite spec 8.3 |
| 16 characters | `identity_profile_private.whatsapp_number` | E.164 |
| 2 letters | country codes | ISO 3166-1 alpha-2 |
| 100 to 599 | `platform_idempotency_record.response_status` | HTTP status codes |
| 64 hex characters | every SHA-256 column | SHA-256 |
| 16 bytes, version 7, variant `10` | every identifier column | RFC 9562 |
| -90 to 90, -180 to 180 | latitude, longitude | geography |
| nights 1 to 30 | `season_program_session` khatam and start night | a Hijri month |
| 1300 to 1999 | Hijri years | a guard: it stops a Gregorian year typed by mistake |
| 1 to 2048 | MCP `client_id`, grant `resource` | URL length that clients and servers accept |
| 1 to 255 | `mcp_input_request.input_key`, `mcp_primitive.name` | judgement call |
| 1 to 64 | phone numbers | judgement call: room for extensions and formatting |
| 1 to 255 | slug, idempotency key | judgement call |
| 1 to 100 | rakats | judgement call |
| offsets within 1,048,576 s; instants within 17,592,186,044,416,000 ms; whole seconds | `platform_time_zone_period` (proposal) | the bounds of the verified model (`zone.rs`), which keep its sums inside 64 bits; real offsets are within 26 hours |
| periods stored to 2101-01-01 | `platform_time_zone_period` (proposal) | a horizon: plans and notices are exact before it (`jamaat-alarms.md`) |
| lead at most 60 minutes, plan at most 60 days | `ports::reminder` (`MAX_LEAD_S`, `MAX_PLAN_DAYS`), not the schema | the server's deadlines are taken with these, so a phone beyond them is not protected; interim, open decision O9 of `jamaat-alarms.md` |

Every text that a person types is only required to be not blank.

**Validation rows are bounded too.** Validation keeps a high-water mark for each mosque
(`schedule_validation_state`) and one row for each date that failed
(`schedule_validation_issue`). It does not keep one row for each valid date, which would be one
row per mosque per day forever.

## 9. Migrations

**Policy: additive only.** A migration may add a table, a nullable column (or a NOT NULL column
with a default), a non-unique index, a view, a trigger on a new table, rows, and a wider closed set.
It may close current rows of a table with history (`UPDATE t SET until = <integer> WHERE ... AND
until IS NULL`, nothing else; the runner checks that `t` has `since`, `until`, a `_fixed`
trigger over every other column, and residency `same_everywhere`, so rows about people are never
closed by a migration). It may never drop, rename or narrow anything.

**Four checks, all required.** In `masjiduna_ports::migration::migrate`, written once against
the ports:

1. The verified ledger decision `plan_exec`: the files are numbered 1, 2, 3 without a gap, and
   every ledger row matches its file's version and SHA-256. Otherwise nothing runs.
2. The adapter's allow-list: only the statement forms above; no other `UPDATE`, no `DELETE`, `PRAGMA`,
   `ATTACH`, `INSERT OR`, `ON CONFLICT`, `WITH`, virtual table, `IF NOT EXISTS`, `sqlite_` name
   or write into the ledger; a trigger body may only `SELECT`.
3. A dry run on an empty copy of the schema, judged by the verified gate `admitted_exec`.
4. The real run inside `BEGIN IMMEDIATE`, the ledger row, the gate again on the schema inside the
   transaction, and the foreign-key check, then COMMIT. Any failure is a ROLLBACK.

There is no flag that skips a check.

**Why a new CHECK, unique index or trigger on an old table is refused.** It is not always
harmless: `CHECK (c IS NOT NULL)` on a new nullable column passes on an empty table and then
breaks every old INSERT that leaves `c` out. The route that needs no override is a new side table
keyed by the owner row, with its own rules (example 6 in `examples/later_features.sql`).

**What the gate cannot see.**
- An old reader can meet a new member of a widened closed set.
- The rows a migration INSERTs are not judged by any proof. For example, the launch policies of
  `0002` are judged by people, not by the gate.
- A rule is compared as text after normalising tokens, so two spellings of the same rule count as
  different, and the gate refuses the change.

## 10. Scale

SQLite has one writer at a time and runs on one host. Estimates for about 330,000 mosques over
three years:

- Mosques and their child rows: 330,000 roots, about 3 million child rows.
- Schedules: one slot per mosque per changed date. At one change a week, 330,000 × 52 × 3 is
  about 51 million slots, with a revision and about six time rows each: about 360 million rows.
  This is the largest table group; it grows without bound and is kept, because history is a
  product feature.
- Follows and reviews: bounded by users; tens of millions at most.
- Tables that grow without bound unless a job prunes them: idempotency records, the public
  change feed, delivered events, the access decision log and MCP calls. Their tables allow
  DELETE for that reason. The retention periods are the owner's to set (section 13); the
  schema enforces none.

"Infinite scalability" is not something any engine gives. The design keeps the contexts apart.
Read from the built schema with `pragma_foreign_key_list`, the foreign keys between contexts
point into `identity`, `platform` and `directory`, plus `directory` to `media` (mosque photos),
`mcp` to `access` (grants and decisions) and `platform` to `mcp` (the client of an audit row).
Schedule, season, stewardship and community point at nothing but those, so any of them can move
to its own store later, keeping the mosque id as a plain value.

**The pending queues need statistics or a named index.** Seen on the bundled SQLite 3.54.1:
`SELECT id FROM directory_mosque WHERE status = 'pending' ORDER BY created_at LIMIT 50` uses
`directory_mosque_public_geo_ix` (status, lat, lng, id) and a temporary b-tree for the ORDER BY,
both on an empty database and with 20,000 rows of which 500 are pending, as long as `ANALYZE` has
not run. After `ANALYZE` it uses `directory_mosque_pending_ix` (created_at, id, partial on
`status = 'pending'`) as a covering index, with no sort. With `INDEXED BY
directory_mosque_pending_ix` it uses that index in every case. The review and stewardship queues
use their pending index without help. So the application's mosque queue query names the index
with `INDEXED BY` (which also fails loudly if the index is ever missing), and the application
runs `PRAGMA optimize` on a schedule so the planner has statistics.

## 11. Events, feeds and projections

- **Domain events.** A command that changes an aggregate writes its rows and one row of
  `platform_domain_event` in the same transaction. Events are permanent.
- **Delivery.** Each consumer (`platform_event_consumer`) gets one `platform_event_delivery` row
  for each event. A worker leases it, delivers it, and retries or dead-letters it, by the lifecycle
  in section 15. `platform_consumer_position` keeps, for each consumer and aggregate, the last
  sequence it handled.
- **Public change feed.** `platform_public_change` lists what changed in public data, so a
  client can sync. `platform_feed_epoch` has one row for each database history: a restore
  inserts a new epoch, and a client on an old epoch syncs from scratch.
- **Idempotency.** `platform_idempotency_record` stores the key, a hash of the request, the
  response status and body, and an expiry, so a retried command returns the first answer.
- **Audit.** `platform_audit_log` is permanent and written in the same transaction as the change.
  It holds no profile content, so erasing an account never needs to change it.
- **Jamaat alarms (a proposal, `examples/jamaat_reminders.sql`, not in the launch schema).** The
  schedule context writes `schedule.revised` and `schedule.cancelled`
  with each change; the `reminder` consumer plans the mosque's alarms before and after, keeps the
  verified deadline in `reminder_notice`, and sends one notice to the mosque's push topic. The
  alarms themselves are planned and rung on the phone. `jamaat-alarms.md` has the rules, the
  evidence and what stays outside the schema.
- **Search.** `adapters/sqlite/projections.sql` builds an FTS5 index in its own file
  (`search.db`). It is rebuilt from the directory tables, reads no `_private` table, and decides
  nothing. Because it is a separate file, the migrator and its gate never see it.

## 12. Legacy data

`legacy-map.md` maps every old table and column to its new place: 12 old tables and 119
columns. Four columns are not migrated: sessions and passwords stay with the auth provider. 21
columns are marked "unclear" and are open decisions (section 13). `platform_legacy_id_map` pairs
each old id with its new id during the import. `platform_etl_quarantine` holds a row that cannot
be converted, so the import never drops a row silently.

## 13. Open decisions

Each item needs the owner. None is settled by this design.

1. **Departures from the rewrite spec.** Each needs the owner's recorded decision under spec
   section 1:
   - the engine: `rusqlite` with its bundled SQLite instead of Bun and Drizzle (spec 5.1),
     from requirement 9;
   - additive-only migrations remove the "contract" step of spec 17.1: nothing is ever
     dropped, so an unused column stays and is listed in `platform_schema_deprecation`;
   - attribute-based access control (section 5) in place of the spec's fixed roles; the roles
     of spec 7.1 become one attribute, `platform_role`;
   - MCP state (clients, grants, token hashes, calls, input requests, tasks) is kept in this
     database instead of in the Better Auth provider of spec 13.3;
   - schedule revisions have no state column: a revision is permanent, and the slot points at
     its current revision;
   - validation keeps a high-water mark and one row per failed date, not one row per valid
     date (section 8);
   - worldwide scope: no default country, time zone, language or currency;
   - `busy_timeout` is 5,000 ms instead of the spec's 1,000 ms;
   - every status column follows a lifecycle stored as data, with a new row always starting in
     the initial state (items 2 and 3).
2. **Proposed lifecycles.** The machines of `directory_mosque.status`, `media_job.status`,
   `directory_mosque_media.status` and `community_event.status` are proposals; the spec does not
   give their moves. Section 15 marks the source of each machine.
3. **A new row starts in the initial state.** Every status column refuses an INSERT in any other
   state. An import of old rows in a later state must therefore walk the moves (the runner does
   this), or the rule must be relaxed by a new migration for the import.
4. **What "permanent" means.** It holds for connections opened through the adapter (section 4).
   Without `recursive_triggers`, `INSERT OR REPLACE` deletes a kept row without firing its
   trigger. A person with the file and another tool can do anything. The tables whose erasure
   action is `delete_row` (section 18) allow DELETE on purpose; on them REPLACE is the same as
   DELETE then INSERT, so no second guard was added.
5. **The final states.** 23 states have no move out and are flagged `is_final`. State rows
   are permanent and no move may ever leave a final state, so once the baseline is applied to
   a real database none of these can ever gain a move. Several are product calls:
   - `directory_mosque.status`: rejected, removed (no resubmit, no restore);
   - `media_asset.state`: ready, failed;
   - `media_job.status`: done, failed (no retry of the same job; a retry is a new job);
   - `directory_mosque_media.status`: removed;
   - `schedule_slot.status`: cancelled;
   - `season_program.status`: withdrawn;
   - `stewardship_request.status`: approved, rejected, withdrawn;
   - `community_review.status`: rejected, removed;
   - `community_event.status`: removed;
   - `platform_event_delivery.status`: done;
   - `mcp_input_request.status`: accepted, declined, cancelled, expired;
   - `mcp_task.status`: completed, failed, cancelled.

   The list can still change, by editing the baseline, until the first real apply.
6. **The launch policies** in `0002_launch_access_policies.sql`. Each is traced to the spec,
   except policy 12 (`stub.standing`, item 11), which is not from the spec and needs the owner's
   confirmation. No proof judges rows; people must read them.
7. **OAuth tokens.** Only the SHA-256 of an access or refresh token is stored. Whether the
   server issues its own tokens or only checks tokens of an outside authorization server decides
   whether `mcp_token` is used at all.
8. **Retention.** The periods for idempotency records, the public feed, delivered events, the
   access decision log and MCP calls.
9. **Gate strictness.** The gate refuses every new CHECK, unique index or trigger on an old
   table, even a harmless one. The way around is a side table (section 9). A looser gate would
   need a proof that the new rule holds for every old row, which needs the rows.
10. **The unclear legacy columns** in `legacy-map.md`: the user name fields and profile image,
   the old notifications, the prayer time history, and two columns of the old mosques and
   profiles.
11. **Regions** (section 18).
   - **The country map is the reviewer's default, not the owner's choice.** Every ISO 3166-1
     code has a region: BD to `bd`; the 27 EU member states and Iceland, Liechtenstein and
     Norway to `eu`; the other 218 to `world`. Open for the owner and a lawyer: the United
     Kingdom (where its mosques belong), Switzerland, the parts of EU states that have their own
     code (for example Åland, French Guiana, Guadeloupe, Martinique, Mayotte, Réunion and
     Saint-Martin, all `world` today), and Kosovo (`XK`, a user-assigned code, not in the list).
     Check the split before launch.
   - **A mapping changes freely only until a cell holds rows of it.** After that a cell refuses
     any change to the map, an INSERT or a closing, after which a mosque it holds would no longer
     resolve to its region (`platform_region_country_keeps_held_insert` and `_until`). Moving
     those rows is not built (18.7).
   - **Subdivisions.** Whether the application records the subdivision of every mosque from
     launch. A split by subdivision reaches only mosques whose subdivision is saved (18.7).
   - Whether the map rule should also refuse a split while this cell holds mosques of that
     country with no subdivision saved. Not built.
   - What decides a person's home region (declared residence, citizenship, or where they are);
     how sign-in finds the home cell; whether a platform role holds in one cell or in all (today
     a role given at home does not reach a stub).
   - **A suspension abroad.** Policy 12 (`stub.standing`) blocks a stub until the home cell
     confirms the person: it denies an action that needs an account to an actor whose home
     region is not this cell's and who has no current `good_standing`. The home cell writes that
     attribute when it confirms the person, with a `valid_until`. A suspension at home is
     therefore seen abroad at the latest when the standing lapses, and at once when the
     application carries it along the presence rows. The lifetime is the owner's to set; the
     cost is one confirmation on first use abroad and one before each expiry.
12. **For a lawyer.** Whether the Act of 2026, its regulations or the National Data Management
   Act, 2026 require a copy in Bangladesh for any class of data held here; the basis for each
   stub transfer; the legal class of each column (our working assignment today); whether staff
   names in the public directory need the staff member's consent; children's data.
13. **Decided by the owner, with their price recorded.** Follows live in the mosque's cell (a
   sensitive row abroad for each follow of a mosque abroad); identifiers are 16-byte BLOBs; the
   actor id is version 7 (the creation time stays in the tombstone's id); one shared MCP entry
   (a client can see the home region of the person who authorised it); after erasure the person
   is released, not kept as an unknown identifier.
14. **Retention and erasure technique.** The retention period of each table, by default and for
   each jurisdiction whose law differs (`privacy_retention` has no values yet); erasure by ledger replay, as built, or by per-actor keys; what to keep
   after erasure and on what ground.
15. **Jamaat alarms.** Whether to adopt the proposal `examples/jamaat_reminders.sql`, and open
   decisions O1 to O9 of `jamaat-alarms.md`: which end date and which
   cancellation of a slot count (the schema accepts two that disagree), Jummah and Friday,
   estimated start dates, unconfirmed dates, the meaning of `published_identity`, one ring per
   person or per device, and web-only listeners.

## 14. Verification

`verification/README.md` gives the method, what each tool trusts and the caveats. In short:

- **Verus** proves the core (`core/`): the additive gate, the ledger plan, the access decision,
  the generic lifecycle machine and its conformance judge, the coverage judge, and the models of
  revisions, ids, schedules, coupled columns and partial unique indexes. It runs with
  `--no-cheating`, and a scan refuses every escape hatch. Each mutant changes one piece of the
  core and must fail to verify.
- **RC/DC on the engine.** `rcdc` reads every CHECK, partial index WHERE and trigger WHEN from
  the built schema, splits each into conditions, and runs rows on SQLite to show that each
  condition changes the outcome (MC/DC) and that each condition can vary while the outcome stays
  the same (RC/DC). The verified judge in `core/src/coverage.rs` gives the verdict. A pair that
  SQLite cannot reach is proven so by Verus, not marked by hand.
- **Models.** Each verified model is compared with SQLite on the same inputs: the gate, the
  ledger, the access decision, revisions, partial unique indexes, coupled columns.
- **Lifecycles**: section 15.
- **REPLACE and fixed columns.** Every table that keeps its rows is tried with `INSERT OR
  REPLACE`, and every column fixed after insert is tried with an UPDATE.
- **Regions** (section 18): the dictionary check in the migrator, every home-only table with a
  home actor, a stub, no residency and no cell row, mosque residency, the erasure plan on one
  actor in every table with a backup restored and replayed, two cells with the fleet rule and
  the presence walk, and the cross-cell access scenarios.

## 15. Lifecycles and statecharts

Every status column has a lifecycle, and each lifecycle exists in six places that must agree.
`rcdc` checks that they do:

1. the Rust enum and machine in `core/src/lifecycles.rs`, verified by Verus;
2. the SCXML file in `statecharts/`, generated from the core by the `statecharts` program;
3. the rows of `platform_lifecycle`, `platform_lifecycle_state` and
   `platform_lifecycle_transition`;
4. the CHECK list of the column;
5. the column's DEFAULT, which is the initial state;
6. the parse of every state code back into the enum.

**The rules on the engine.** For each status column, two triggers look the machine up in the
lifecycle tables:

- `{table}_{column}_start` (BEFORE INSERT) refuses a new row in a known state that is not the
  initial one;
- `{table}_{column}_move` (BEFORE UPDATE OF the column) refuses a move from one known state to
  another that is not a row of `platform_lifecycle_transition`.

A state that is not known passes both and is refused by the column's CHECK.

**Final states stay final.** A state is final when no move leaves it. The state row also carries
`is_final`, and the trigger `platform_lifecycle_transition_from_final` refuses any new move out
of a state flagged final, so one INSERT cannot reopen `mcp_task.completed`. `rcdc` checks, for
every lifecycle, that the flag is set exactly on the states with no move out, and tries a new
move out of every state: refused exactly for the final ones.

**Lifecycle rows change only through migrations.** The lifecycle tables are append-only, so a
machine can grow (new states and moves by INSERT) and never lose a move. The application must
never write them; a new state or move is a migration that a person reviews, and the gate does not
judge its rows (section 9). SQLite cannot stop a connection of the application from inserting a
move between two states that are not final; the trigger above only keeps final states final.

**The SCXML subset.** `<scxml>`, `<state>`, `<final>` and `<transition event target>`: no data
model, no executable content, no parallel or history states. `verify` validates every file
against the W3C SCXML 1.0 schema with `xmllint --nonet` and the schema files copied into
`verification/w3c-scxml/`. `rcdc` reads the files with its own small reader, which shares no code
with the generator.

**What "100% coverage" means here.** For every lifecycle, on SQLite:

- every state is entered (by the shortest path of moves from the initial state);
- every transition is taken;
- every pair of states (n × n, including a state to itself) is tried as an UPDATE;
- an INSERT is tried in every state.

The verified `conforms_exec` and `insert_conforms_exec` judge the observed outcomes against the
machine: an UPDATE must succeed exactly when the pair is a move or the same state, and an INSERT
exactly in the initial state. Path coverage is not claimed: `community_review` and
`platform_event_delivery` have loops, so their paths are infinite.

**The type rules**, checked by `rcdc` over the built schema: every table is STRICT; an `ANY`
column has a trigger that checks `typeof`; every `status` or `state` column has a lifecycle;
every flag column has an `IN (0, 1)` CHECK; every JSON column has a `json_valid` CHECK. In Rust,
each state is an enum and the identifiers that cross a port have their own types
(`masjiduna_ports::ids`).

#### `directory_mosque.status` (proposal)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  pending["pending"]:::blue
  published["published"]:::yellow
  rejected["rejected"]:::green
  suppressed["suppressed"]:::yellow
  removed["removed"]:::green
  pending -->|"approve"| published
  pending -->|"reject"| rejected
  published -->|"suppress"| suppressed
  published -->|"remove"| removed
  suppressed -->|"restore"| published
  suppressed -->|"remove"| removed
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `media_asset.state` (states from spec; moves proposal)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  pending["pending"]:::blue
  processing["processing"]:::yellow
  ready["ready"]:::green
  failed["failed"]:::green
  pending -->|"start"| processing
  pending -->|"expire"| failed
  processing -->|"finish"| ready
  processing -->|"fail"| failed
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `media_job.status` (proposal)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  queued["queued"]:::blue
  leased["leased"]:::yellow
  done["done"]:::green
  failed["failed"]:::green
  queued -->|"lease"| leased
  leased -->|"finish"| done
  leased -->|"release"| queued
  leased -->|"fail"| failed
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `directory_mosque_media.status` (proposal)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  draft["draft"]:::blue
  published["published"]:::yellow
  removed["removed"]:::green
  draft -->|"publish"| published
  draft -->|"remove"| removed
  published -->|"remove"| removed
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `schedule_slot.status` (spec)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  active["active"]:::blue
  cancelled["cancelled"]:::green
  active -->|"cancel"| cancelled
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `season_program.status` (confirm from spec; withdraw proposal)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  unconfirmed["unconfirmed"]:::blue
  confirmed["confirmed"]:::yellow
  withdrawn["withdrawn"]:::green
  unconfirmed -->|"confirm"| confirmed
  unconfirmed -->|"withdraw"| withdrawn
  confirmed -->|"withdraw"| withdrawn
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `stewardship_request.status` (approve from spec; reject and withdraw proposal)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  pending["pending"]:::blue
  approved["approved"]:::green
  rejected["rejected"]:::green
  withdrawn["withdrawn"]:::green
  pending -->|"approve"| approved
  pending -->|"reject"| rejected
  pending -->|"withdraw"| withdrawn
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `community_review.status` (approve and edit from spec; reject and remove proposal)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  pending["pending"]:::blue
  published["published"]:::yellow
  rejected["rejected"]:::green
  removed["removed"]:::green
  pending -->|"approve"| published
  pending -->|"reject"| rejected
  pending -->|"remove"| removed
  published -->|"edit"| pending
  published -->|"remove"| removed
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `community_event.status` (proposal)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  published["published"]:::blue
  cancelled["cancelled"]:::yellow
  removed["removed"]:::green
  published -->|"cancel"| cancelled
  published -->|"remove"| removed
  cancelled -->|"remove"| removed
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `platform_event_delivery.status` (spec)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  pending["pending"]:::blue
  leased["leased"]:::yellow
  done["done"]:::green
  dead["dead"]:::yellow
  pending -->|"lease"| leased
  leased -->|"deliver"| done
  leased -->|"retry"| pending
  leased -->|"dead_letter"| dead
  dead -->|"repeat"| pending
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `mcp_input_request.status` (MCP elicitation actions; expire proposal)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  pending["pending"]:::blue
  accepted["accepted"]:::green
  declined["declined"]:::green
  cancelled["cancelled"]:::green
  expired["expired"]:::green
  pending -->|"accept"| accepted
  pending -->|"decline"| declined
  pending -->|"cancel"| cancelled
  pending -->|"expire"| expired
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.

#### `mcp_task.status` (MCP tasks extension states; moves proposal)

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  working["working"]:::blue
  input_required["input_required"]:::yellow
  completed["completed"]:::green
  failed["failed"]:::green
  cancelled["cancelled"]:::green
  working -->|"need_input"| input_required
  working -->|"complete"| completed
  working -->|"fail"| failed
  working -->|"cancel"| cancelled
  input_required -->|"resume"| working
  input_required -->|"fail"| failed
  input_required -->|"cancel"| cancelled
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the state a new row starts in, yellow is a state with a move out, green is a final state.


## 16. Hexagonal layout

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  core["core<br>verified rules, no I/O"]:::green
  ports["ports<br>traits and the flows<br>written once"]:::blue
  sqlite["adapters/sqlite<br>rusqlite, SQL, migrations"]:::yellow
  rcdc["verification/rcdc"]:::purple
  verify["verification/verify"]:::purple
  ports -->|"uses"| core
  sqlite -->|"implements"| ports
  sqlite -->|"uses"| core
  rcdc -->|"tests"| sqlite
  verify -->|"runs"| rcdc
  verify -->|"checks"| core
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef purple fill:#f3e8ff,stroke:#9333ea,color:#581c87
  linkStyle default stroke:#64748b,color:#f8fafc
```

Green is the verified core, blue is the ports, yellow is the only part that knows SQLite, purple
is the checking tools. Every arrow points inward, toward the core.

| Crate | Folder | Holds | May depend on |
|---|---|---|---|
| `masjiduna_core` | `core/` | every rule that Verus proves, all inside `verus! { }` | `vstd` only |
| `masjiduna_ports` | `ports/` | the traits (schema catalogue, migration ledger, migration engine, policy source, lifecycle source, schedule source, zone source, clock), the typed ids, the migration flow, the alarm plan and notice deadline flows, and the request builder of the access decision | the core |
| `masjiduna_sqlite` | `adapters/sqlite/` | the migrations, the allow-list, the schema reader, the connection opener, and the SQLite implementation of every port | core, ports, `rusqlite`, `sha2`, `jiff` (reads the tz database for the zone loader) |
| `masjiduna_rcdc` | `verification/rcdc/` | the RC/DC runner and the model comparisons | all of the above |
| `masjiduna_verify` | `verification/verify/` | the `verify` and `statecharts` programs | the core |

`verify` runs `cargo tree` on the core and on the ports and fails if `rusqlite` or
`libsqlite3-sys` appears.

## 17. Portability

"Not married to SQLite" means this, and only this: the core and the ports do not depend on any
database, and the migration flow and the access decision are written once against the ports. A
second engine needs its own adapter: its schema SQL, a reader of its catalogue for the gate, its
text check in place of the allow-list, its triggers, and its own RC/DC run. **Every check ran on
SQLite, and on no other database.** The table below is a guide for that work; none of it was
tried.

| SQLite construct used | PostgreSQL equivalent (not run) |
|---|---|
| `STRICT` tables | column types are always enforced |
| `INTEGER PRIMARY KEY` as the rowid | `bigint GENERATED ALWAYS AS IDENTITY` |
| `CHECK (... GLOB ...)` | `CHECK (... ~ '...')` or `LIKE` |
| `typeof()` in a trigger | `pg_typeof()`; or no `ANY` columns at all |
| `json_valid()` | a `jsonb` column |
| `julianday()` | `date` arithmetic |
| partial unique index (`WHERE`) | partial unique index, same syntax |
| BEFORE trigger with `WHEN` and `RAISE(ABORT, ...)` | BEFORE trigger function with `RAISE EXCEPTION` |
| `recursive_triggers` for REPLACE | not needed: PostgreSQL has no `INSERT OR REPLACE`; `ON CONFLICT DO UPDATE` fires UPDATE triggers |
| `PRAGMA foreign_keys` | always on |
| `PRAGMA foreign_key_check` | not needed: keys are checked on each statement, or at commit when deferred |
| `sqlite_schema` and `pragma_table_info` for the gate | `information_schema` and `pg_catalog` |
| `BEGIN IMMEDIATE` | `BEGIN` with `LOCK TABLE platform_schema_migration` |
| FTS5 in a separate file | `tsvector` with a GIN index, or a separate search service |
| WAL and `synchronous = FULL` | server settings |

## 18. Regions and data protection

### 18.1 What this section claims, and what it does not

This design does not make any deployment lawful under the Bangladesh Personal Data Protection
Act, 2026, the GDPR or any other law. Whether a deployment meets a law is a legal finding, and
no test here makes it. This section says what the schema supports, what the core proves, and
what stays with the application, the operators and a lawyer.

- No proof judges whether a column was classified correctly. People must read the data
  dictionary (18.4).
- No single database can enforce a rule that spans cells, such as "one home cell for each
  actor". Where such a rule is stated, the application keeps it.
- The Act of 2026 has no English text yet. Every quotation of it in this repository is our
  translation. The regulations under it, and the National Data Management Act, 2026, were not
  read.
- Religious belief is sensitive data under the Act of 2026 (section 2). The GDPR text was not
  fetched for this work, so its Article 9 is not quoted or relied on here. Every row linked to an
  actor is treated as sensitive: a follow, a review, a stewardship request, a program.

### 18.2 One database per region

A **cell** is one database for one region. Each cell is seeded with the same migrations and
provisioned once with its region (`migrate <db> <dir> --region <code>`), which writes the one
row of `platform_cell`. Bangladesh (`bd`) is the first region; `eu` is seeded as the second.
Every other country maps to `world`. Countries map to regions in `platform_region_country`:
one current row for each ISO 3166-1 code (249, from the iso-codes data of the Debian project,
read 2026-11-28 and checked against the Wikipedia list the same day; the EU list from the EU's
own site and the EEA from the European Parliament's fact sheet, the same day). A row may also
name a **subdivision** (the part of an ISO 3166-2 code after the hyphen); it wins over the
country's row for the mosques in that subdivision, so one country can be split across cells.
A subdivision with no row of its own is checked for shape only, and goes with its country.

- **A mosque lives in the cell of its place, and only there.** `directory_mosque` refuses an
  insert, and a change of country or subdivision, when the most specific current row for its
  place (the subdivision's, else the country's) does not name this cell's region. The core
  proves that, with one current row for each key, no place is accepted by two regions
  (`region.rs`); the runner compares that resolver with the triggers for every region. A change
  to the map is refused too when a mosque this cell holds would no longer resolve here; the core
  proves that checking the mosques of the changed country is enough. The
  shape of a country code (two capital letters) is not a CHECK on `directory_mosque` any more:
  the region trigger decides first, and a country is valid only as a key of
  `platform_region_country`, whose own CHECKs hold the shape.
- **A person has one home cell.** Their account, profile, contacts, consents, privacy requests
  and MCP grants live there and nowhere else (`home_only` tables, each with a `_home` trigger
  that refuses a row for an actor whose current residency is not this cell's region).
- **A stub is a transfer.** When a person acts on a mosque of another cell (follows it, reviews
  it, stewards it, authorises a client for it), that cell holds a **stub**: an actor row and a
  residency row that names the home region, and nothing else about the person. Rows about the
  person are then written in the other cell, and they are sensitive because they show religious
  practice. The design does this on purpose, because the owner decided that a mosque's data
  lives only in the mosque's cell. Each stub needs a recorded basis: the home cell writes an
  `identity_actor_presence` row (region, first time, mechanism) **before** the stub exists, and a
  mechanism that needs a consent is refused without one. Whether the basis is good in law is a
  lawyer's finding.
- **Follows live in the mosque's cell** (the owner's choice). The price, in plain words: every
  follow of a mosque abroad stores a sensitive row about the person in another region.
- **A read abroad goes as a guest.** A public read of another cell leaves no row about the
  person there. Any write, and any read that needs to know who asks, needs a stub with a
  presence row first.
- **Identifiers are UUIDv7 (RFC 9562), stored as 16-byte BLOBs**, so a row keeps its id when it
  is copied between cells. That two cells never mint the same id rests on the 74 random bits of
  each UUIDv7 (with the millisecond in front): a collision is very unlikely, which is a
  probability, not a proof, and the primary keys refuse one if it happens. Each id column has three named
  CHECKs: 16 bytes, version 7, variant `10`. The adapter gives the lower-case canonical text at
  every edge. The actor id is version 7 too (the owner's choice): the account's creation time
  stays inside the tombstone's id. An INTEGER key is allowed only where nothing references it and
  it never leaves the cell; `schedule_revision` keeps `seq` for order, every reference uses its
  `id`, and a copy between cells keeps the order by inserting in `seq` order.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  P["Person, home in bd"]:::blue
  F["MCP front door<br>(stores nothing)"]:::yellow
  subgraph BD["Cell bd"]
    H["Account, profile, consents,<br>grants, token hashes,<br>presence rows"]:::green
  end
  subgraph EU["Cell eu"]
    S["Stub: actor id and<br>home region only"]:::amber
    M["Mosque of eu,<br>its follows and reviews"]:::green
  end
  P -->|"sign in, writes"| H
  P -.->|"public read as a guest"| M
  H -->|"1. presence row first"| S
  S -->|"2. then rows abroad"| M
  F -->|"check token at home"| H
  F -->|"actor id, client, scopes"| M
  H -->|"erasure walks the presence rows"| S
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef amber fill:#fef3c7,stroke:#d97706,color:#78350f
  linkStyle default stroke:#64748b,color:#f8fafc
```

Blue is the person, green is data kept in the cell that owns it, amber is the stub (the
transfer), yellow is the shared MCP entry, which keeps nothing; the dashed line leaves no row.

### 18.3 MCP across cells

One shared MCP entry, a **stateless front door**: one address, one resource identity, one
metadata document, one list of tools (the same in every cell, because the MCP lookups are
`same_everywhere`). It stores nothing and has no table here. A grant is the person's
authorisation, so `mcp_grant`, `mcp_grant_scope`, `mcp_token`, `mcp_input_request` and `mcp_task`
are `home_only`. The token says which region issued it; how is the open decision on token
issuing (section 13). A client can therefore see the home region of the person who authorised
it. On a call, the front door checks the token at home and sends the work to the resource's cell
with the actor id, the client and the scopes; that cell decides access as for any request
(policy 10 still applies, also to a guest on the `mcp` channel) and writes its own audit row
with the stub. `mcp_call` is written in the home cell, or, with no actor, in the cell that
served it. `mcp_client` is `local`; blocking a client in every cell is an operator's job. The
resource's cell trusts what the front door tells it, as it trusts honest attributes.

### 18.4 The data dictionary

Every table and every column has a current row in `platform_data_table` and
`platform_data_dictionary` (both keep history: a change closes the old row with `until` and adds
a new one). A table states its residency (`home_only`, `local`, `same_everywhere`, `cell_log`),
its one erasure action, its content owner and its purpose. A column states a category (`none`,
`pseudonym`, `attached`, `personal`, `sensitive`, `secret_hash`), whose data it is (`none`,
`actor`, `non_actor`, `any`), a legal class, whether it is published, and for an id that may be
an actor's its **role** in an erasure (`actor_role`):

- `owner`: the row is the person's own (a profile, a follow, a review, a consent, a grant held);
- `agent`: the person acted on a row that is someone else's or the mosque's (`granted_by`,
  `decided_by`, `submitted_by`, the author of a schedule revision, the actor of an audit row);
- `reference`: an id that may be an actor's, with no foreign key (`resource_id`, `aggregate_id`);
- `part_of`: a foreign key to a row of the same owner (a token to its grant, a note to its
  attribute row, a request's text to the request). Erasure follows no other foreign key.

- **The legal class is our working assignment.** Under section 29 of the Act the Government
  classifies data, and its schedule was not read. A published personal column has class
  `public` and keeps its category; `RESULTS.md` lists those columns.
- **The migrator checks the dictionary.** After the dry run and again before commit, the
  verified `residency::check_exec` reads the catalogue and the current dictionary rows and
  refuses the file if a table or column has no row, or a row breaks a rule: an actor foreign key
  that is not a pseudonym; a published column whose class is not public; personal data in a
  permanent table; `attached` data in a permanent table whose actor columns cannot all be
  released; a fixed actor column with no release path (an agent or a reference needs one even in a
  `delete_row` table, because the rows it sits in are someone else's and are kept); an actor id
  with no role, or a role on the wrong kind of column; a `part_of` key whose parent has no owner;
  an actor's personal, sensitive or secret value in a table that is not `delete_row` with an owner
  (so the erasure of its owner reaches it, and a table of people who are not actors, such as a
  mosque's staff, is never touched by an actor's erasure); a `home_only` table without its home
  trigger. A new column therefore ships with its dictionary row in the same file.
- **Values that a law owns** (lawful bases, purposes, refusal grounds, request kinds, transfer
  mechanisms, jurisdictions with their response days, legal classes) are rows of lookup tables,
  never a CHECK list or trigger text, because the law is still moving.
- **Free text** (`subject` `any`) can name anyone. Nothing finds a person inside free text; an
  erasure request must name the rows. An edit leaves no older copy: no history, revision or
  event table copies those texts. `last_error` columns are free text of this kind, erased by
  setting them to NULL.
- **People who are not actors** (staff names, program speakers) are data subjects too, living or
  dead, as the Act defines them. They are found by `subject_row_id` in a privacy request.

### 18.5 Erasure

The verified model (`core/src/erasure.rs`) fixes the order, and the adapter
(`adapters/sqlite/src/erasure.rs`) derives each step from the dictionary, not from a list in
code. A row is the subject's own when an `owner` column holds the subject, or a `part_of` key
leads to a row that is.

1. **revoke** the subject's own active rows (grants and attributes held, MCP grants) and
   withdraw its pending requests. A grant or role the subject gave someone else stays active, and
   a suspension the subject set on someone else stays in force;
2. **delete** the subject's own content: the rows of `delete_row` tables that are the subject's
   own. A row the subject only decided, granted or edited (a review it moderated, the staff of a
   mosque it submitted) is not the subject's and is kept;
3. **mark**: set `identity_actor.erased_at` once (a trigger refuses a second value) and write
   one row of `privacy_erasure_ledger`;
4. **release**: every remaining owner, agent and reference column that holds the person is
   re-pointed to the one seeded erased actor (a TEXT id from the legacy system is set to NULL). A
   `_release` trigger allows exactly that change, only when the old actor has `erased_at` set, and
   nothing else in the row changes. An old id from the legacy system is found through
   `platform_legacy_id_map`.

What remains is the tombstone (`identity_actor`: id, kind, `erased_at`) and the ledger row. The
core proves, of the model:

- after the steps no row names the person, and the person is marked and in the ledger;
- a row of a `delete_row` table that is the person's own is gone;
- a row that is not the person's own is kept, its active flag and its owner are unchanged, and
  it differs from before only in the actor columns that held the person, which now hold the
  erased actor;
- permanent rows are kept; release adds no active row owned by the erased actor;
- two runs equal one; a stopped run is finished by running again; restoring a backup and
  replaying the ledger gives a cell in which no erased person is named.

**What the proof does not cover.** The model has the `delete_row` and release actions only. A
`set_null` table and free text of anyone (subject `any`) are not modelled: nothing finds a person
inside free text, so an erasure request names those rows and the application clears them. That
the SQL of the plan follows the model is tested on SQLite, not proven: one actor in every table
(erasure, a scan for zero, permanent row counts unchanged, a backup taken first with `VACUUM
INTO`, restored and replayed); and a bystander cell, where another person owns a row in every
table, the erased person sits in every agent and reference column, and submitted, decided and
last edited the mosque those rows hang from. After the erasure every such row is kept with only
those columns moved. On both cells the verified model's decision for each row (gone or kept,
revoked or not) is compared with what the engine did.

**Across cells**, revocation and release run in the home cell and then in every cell that the
presence rows name. The protocol model, over any number of other cells, proves that this
reaches every stub when the presence row for that cell is written first, and shows that a stub
written before its presence row is missed. The
runner runs two cells and shows both: the walk erases the stub, and the wrong order leaves the
person in the other cell.

### 18.6 What stays outside the schema

| What | Who |
|---|---|
| Routing a request to the right cell, and a person to the home cell at sign-in (a regional address, or a global locator of salted hashes, which is itself a transfer) | application |
| Fan-out reads across cells and merging their results | application |
| Trust between cells for a sign-in made at home | application |
| Carrying a suspension and an erasure to every stub along the presence rows (until then a suspension is seen abroad when the stub's good standing lapses, policy 12) | application |
| Showing a reviewer's name by asking the home cell (the mosque's cell keeps no copy of a name) | application |
| The sign-in provider's own tables in each cell | application |
| Erasing files in storage, projections, caches and backups (the ledger replay covers restored backups of this database) | operator |
| Hosting each cell inside its region | operator |
| Blocking an MCP client in every cell | operator |
| Contracts for transfers, and the basis of each stub | lawyer |
| Notices and consent wording | lawyer |
| Breach notification to the authority | operator, lawyer |
| A data protection officer | operator |
| The retention values, by default and for each jurisdiction (`privacy_retention` holds them; no value is chosen here) | lawyer |
| Moving a place between regions with its rows, splitting or merging cells, a person changing home (18.7) | not built |
| Children's data (the Act defines a child as under 18) | lawyer |

### 18.7 Adding regions and moving places

Regions and the country map are rows, so these setups need **no change to an existing table**.
The runner tests each one.

| Setup | How | Tested by |
|---|---|---|
| A new region | a row of `platform_region`, rows of `platform_region_country`, a new cell provisioned with it | `examples/later_features.sql` (part 7) |
| A place given to another region | the closing of its current row (`UPDATE ... SET until`, the one UPDATE the allow-list accepts, only on a table with history) and a new row | the same file |
| One country split across cells | a row for the subdivision | the same file, and the mosque residency test |
| Retention that differs by law | a `privacy_retention` row for the jurisdiction | a migration case |
| Any number of cells | the residency tests loop over every row of `platform_region`; a type rule finds no region code in any trigger or CHECK | the runner |
| A copy of a cell into a new file | every row re-inserted through the target's own checks | the copy test: 0 rows refused, every table equal |

**A remap takes two versions** when both regions already have cells. Version 1 closes the place's
row: every cell then refuses new mosques there. Version 2 opens the new row. Between them the
operator runs the fleet check (`ledger::fleet_at_least_exec`, verified: every cell has applied
version 1). Without it, a cell still on the old version and a cell on the new one would both
accept the place. For a region that the same file creates, one version is enough, if its first
cell is provisioned only after the fleet check passes.

**A cell keeps its mosques.** A cell refuses any change to the map, an INSERT or a closing,
after which a mosque it holds would no longer resolve to its region. A change that leaves them
where they are is accepted, such as closing a subdivision's row when the country's row names the
same region. The core proves that checking the mosques of the changed country keeps every
mosque (`theorem_change_keeps_other_countries`); the runner compares the triggers with
`held_of_country_exec` on SQLite.

**A split reaches only mosques with a saved subdivision.** The column is optional and checked
for shape only, so a code that does not exist is accepted. A mosque with no subdivision follows
its country's row. Filling it in later is accepted while this cell still serves the place.
Once that subdivision belongs to another region the change is refused, and the mosque can only
move by the copy, which is not built. So a split must come after the subdivision of the
country's mosques is filled in. The column stays nullable: not every country has subdivisions
that matter, and old rows may lack them.

**Not built.** The copy is tested, but the procedures that use it are not: moving a place's
rows to another cell, splitting or merging cells, a person changing home, and routing at
sign-in.
