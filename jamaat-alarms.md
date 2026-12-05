# Jamaat alarms: can the design ring at the right moment, every time?

This file answers one question about the design in `database-design.md`: can a person get an
alarm before a jamaat, at the right moment, every time? It starts with the rules a correct
alarm keeps, written before any table was looked at for this purpose. The later sections test
the schema against those rules.

Every claim below carries one of three labels:

- **proved**: Verus proves it of a model in `core/src` with `--no-cheating`;
- **tested**: rows were run on the real engine (the bundled SQLite of `rusqlite`), or compared
  with an independent time zone library;
- **outside**: it depends on something no schema controls (the phone's operating system, a push
  service, a person). The schema can only make it likely.

## 1. The rules

A **jamaat occurrence** is one mosque, one prayer kind, one ordinal (the first or the second
jamaat) and one local date. Its **local time** is the minute of the time row on that date, plus
one day when the row's day offset is 1. Its **instant** is that local time read in the mosque's
time zone. An **alarm** is a request by one listener (a phone, or a person) to be told a fixed
number of minutes (the **lead**) before the instant of a chosen occurrence.

| # | Rule | Source |
|---|---|---|
| R1 | The times of a local date D come from the **effective slot** of D: among the mosque's slots that are not cancelled and start on or before D, the one with the latest start date. If that slot has ended before D, D has no times; an older slot is not used again. | spec 8.2 |
| R2 | Within the effective slot, the times are those of the slot's **current revision**. A correction adds a revision and moves the pointer; it never edits times. | spec 8.2, `schedule.rs` |
| R3 | An alarm follows only the **published** schedule: the effective schedule that the activation job last published. A schedule that is saved but not yet published rings nothing. | spec 8.4 |
| R4 | **No stale ring.** An alarm rings only if, when it rings, the occurrence it was made from still has the same instant under R1 to R3. A replaced time never rings. | the question |
| R5 | **Exactly once.** Each occurrence gives each listener who asked for it at most one ring, and gives exactly one if the occurrence still exists when its alarm time comes and the listener can be reached. Its key is the occurrence (mosque, kind, ordinal, local date) and the lead; the revision is not part of the key, so a corrected time replaces the ring and does not add a second one. | the question |
| R6 | **No time, no ring.** If the current revision has no row for a kind and ordinal, that occurrence does not exist. Nothing substitutes a calculated start time. | spec 8.3 |
| R7 | A **second jamaat** (ordinal 2) is its own occurrence, with its own ring. | `schedule_revision_time.ordinal` |
| R8 | **After midnight.** A row with day offset 1 belongs to date D's slot, and its local time is on D + 1. The slot that is effective on D + 1 does not decide it. | spec 8.3 |
| R9 | **Clock changes.** A local time has exactly one instant. A local time that occurs twice is the first occurrence; a local time that does not occur (it falls in a gap) is read with the UTC offset before the gap, so it lands after the gap. Never zero rings, never two. | RFC 5545 §3.3.5 |
| R10 | **A known zone.** The mosque's time zone is a name in the IANA tz database, and every side computes instants from the same tz database version, or knows that it does not. | spec 8.1 (each mosque stores its timezone) |
| R11 | **Change before the old ring.** When a published change moves or removes an occurrence, either every listener learns it before the old alarm time, or the old alarm is withdrawn where it lives. When neither can be shown, the failure is known and counted, not silent. | the question |
| R12 | **Never late.** An alarm whose alarm time has passed rings only before the occurrence's instant; after the instant it does not ring at all. | the question: an alarm after the jamaat is a wrong alarm |
| R13 | **Cancellation.** A cancelled slot is not effective (R1). The previous slot then applies under its own end date. | spec 8.2; what counts as cancelled is O2 |

## 2. Where the sources are silent

These are not rules. The spec and the design say nothing, so the owner decides. Each one
changes what rings.

| # | Question | What the schema has | Why it matters |
|---|---|---|---|
| O1 | Which end date ends a slot: `schedule_slot.end_date` or the current revision's `end_date`? | Both columns exist and nothing ties them together. | R1 needs one end date. If they disagree, two readers ring different days. The slot's column keeps no history, so a change of it alone cannot be rebuilt for a notice; the revision's can. |
| O2 | Is a slot cancelled by `schedule_slot.status = 'cancelled'`, by a current revision of kind `cancellation`, or by both? | Both exist and nothing ties them together. | Same as O1, for R13. |
| O3 | On a Friday, do Dhuhr rows still ring when the revision has Jummah rows? On a day that is not Friday, do Jummah rows ring at all? | `jummah` is a time kind like the others; no weekday is stored. | Without a rule, a Friday gives a Dhuhr ring and a Jummah ring, or a Jummah ring every day. |
| O4 | Does `effective_date_is_estimate` change what rings? (An estimated date is waiting for a moon sighting.) | A flag with no rule attached. | If an estimated slot rings, a correction of its date is a change under R11. |
| O5 | Does a date that failed validation (spec 8.3, "unconfirmed") still ring? | `schedule_validation_issue` rows. | The spec says the last reported time is shown "clearly"; whether it rings is not said. |
| O6 | What is `published_identity`? | `TEXT NOT NULL`, no format (the test fixture stores `'x'`). | R3 needs to know which revisions were published. A text that cannot be read back cannot answer that. |
| O7 | Is one ring per **person** required, or one ring per **device**? | Nothing. | One person with a phone and a tablet gets two rings if each device rings its own alarm. |

## 3. Who owns what

The `reminder` context is a bounded context of its own. Its rules are in the verified core
(`core/src/zone.rs`, `core/src/reminder.rs`), its ports in `ports/src/reminder.rs`, and SQLite
only in `adapters/sqlite/src/reminder.rs`. It holds foreign keys into `platform` and `directory`
only (section 10 of the design), and reads schedules as plain values.

| Piece | Owner | When | Why |
|---|---|---|---|
| The alarm itself | the phone | on time | A server that sent one push per person per jamaat would send about 5 a day per follower (section 4). The phone already has the schedule: a schedule response holds the timezone, the revision and the known future slots (spec 12.1). |
| What to ring | the verified plan (`plan_exec`), run on the phone and on the server | on every sync and on every notice | One planner on both sides. The phone replaces all its alarms with the new plan, so an old alarm cannot survive a replan. |
| Learning about a change | the server | on change | A notice per **mosque**, on one push topic per mosque, with the verified deadline (`notice_deadline_exec`). Nothing per person is stored. |
| Local time to instant | the verified `resolve_exec`, over the periods of one tz version | both | The server keeps the periods in `platform_time_zone_period` with their `tz_version`; each notice records the version it used (R10). |

What the platforms allow, from their documents (fetched 2026-12-05):

- **Android.** "Neither setAndAllowWhileIdle() nor setExactAndAllowWhileIdle() can fire alarms
  more than once per nine minutes, per app", while "Alarms set with setAlarmClock() continue to
  fire normally" (developer.android.com, Doze and App Standby). `SCHEDULE_EXACT_ALARM` "is not
  pre-granted to fresh installs of apps targeting Android 13 (API level 33) and higher"
  (developer.android.com, schedule alarms). Google Play allows `USE_EXACT_ALARM` only for "an
  alarm or timer app" or "a calendar app" (Play policy 16558241); whether a prayer-time app
  qualifies is Google's call, not ours.
- **iOS.** The cap of 64 pending local notifications comes only from Apple's archived
  programming guide, which no longer serves that text; the current `UNUserNotificationCenter`
  pages state no limit. **Unconfirmed.** The plan takes its range (`first_day`, `last_day`) from
  the caller, so the phone can fit any cap. "Time Sensitive" notifications can break through
  Focus; "critical" alerts need an approved entitlement.
- **Silent pushes are hints.** Apple: "the system doesn't guarantee their delivery… don't try
  to send more than two or three per hour". So a notice must be a visible notification when its
  deadline is near.
- **FCM.** "The default quota of 600k messages per minute"; topics: an app instance may join
  "no more than 2000 topics", and "concurrent message fanouts per project" are limited to
  "1,000" (firebase.google.com, quotas and topic messaging).
- **Web Push** (RFC 8030): `Urgency` takes "very-low", "low", "normal" or "high", and "A push
  message with a topic replaces any outstanding push message with an identical topic". A
  browser cannot schedule a notification itself, so a web-only listener needs a server send per
  alarm. That is not built (open decision O8 below).
- **WhatsApp** (Meta Cloud API, rate file effective 2026-10-01): a utility message to Bangladesh
  costs USD 0.0037, so five a day is about USD 0.55 per person a month, and new accounts reach
  only 250 people a day at first. Not a channel for alarms; possibly for change notices.

| # | Question | Why it matters |
|---|---|---|
| O8 | Are web-only listeners (no app) in scope? | A browser cannot schedule an alarm; it would need one server push per person per jamaat, the load section 4 rules out for everyone. |
| O9 | The longest lead a phone may choose (`MAX_LEAD_S`, now 60 minutes) and the longest plan it may hold (`MAX_PLAN_DAYS`, now 60 days). | The server computes every deadline with exactly these. A phone with a longer lead or range can hear a stale alarm even when its notice is on time (section 5.5), so the ports refuse longer ones. Both are interim. |

Until the owner settles O1 and O2, the SQLite adapter reads a slot as cancelled when its status is `cancelled` or its current revision is of kind `cancellation`, and reads its end from `schedule_slot.end_date`; `slot_disagreements` counts the slots on which the other reading differs.

## 4. How much work, and where

**If the server owned the alarm.** Section 10 of the design expects about 330,000 mosques and
"tens of millions" of follows at most. Take 10 million follows with five jamaats each: 50
million pushes a day, and as many outbox rows written by one SQLite writer. Bangladesh is one
zone and many mosques keep round jamaat times, so the pushes bunch into a few minutes. How many
share the busiest minute is not known: that needs the jamaat times of real mosques, which only
the production database has. As a bound: if 5 % of those follows share one minute, that minute
needs 500,000 pushes; at 10 %, 1 million; at 20 %, 2 million. FCM's default quota is 600,000
messages a minute. So server-owned alarms are ruled out at this size, which is why the phone
owns the alarm.

**With the phone owning the alarm.** The server's work is one notice per schedule change. At
section 10's rate of one change a week per mosque, that is about 47,000 notices a day, one topic
message each, and one `reminder_notice` row each (about 17 million rows a year until a retention
job prunes them; the period is the owner's, section 13). The busiest day is one on which every
mosque changes at once (a new timetable for Ramadan); 330,000 topic messages are within FCM's
limit of 1,000 concurrent fan-outs when they are sent over the day (my arithmetic, not a figure
from FCM; FCM states the limit, not a rate).

**Measured** (`rcdc --capacity`, bundled SQLite 3.54.1, a file database with the design's
settings: WAL, FULL synchronization), on one machine (Apple silicon, 48 GB). The database is
kept, untracked, at `verification/capacity/cap-full.db`; its README says how to build another:

| | Value |
|---|---|
| Data | 330,000 mosques, **one year** of weekly slots: 17,160,000 slots, 17,160,000 revisions, 102,960,000 time rows; 10,000,000 follows; 599 zones |
| File size | 15.93 GiB (three years would be about three times that) |
| Fill time | 838 s |
| Slots of a mosque | `SEARCH s USING INDEX schedule_slot_mosque_date_uq (mosque_id=?)`, then the revision by `schedule_revision_id_uq` |
| Times of a revision | `SEARCH ... USING INDEX schedule_revision_time_revision_kind_ordinal_uq (revision_id=?)` |
| Periods of a zone | `SEARCH ... USING INDEX platform_time_zone_period_zone_ix (zone=?)`, at most a few hundred rows |
| Followers of a mosque | `SEARCH community_follow USING COVERING INDEX community_follow_mosque_actor_ix (mosque_id=?)` |
| One notice (load, two plans, deadline), 1,000 random mosques | mean 0.33 ms, p50 0.29 ms, p99 0.58 ms, max 0.66 ms |

The timed notice used 14-day plans; it was run before the plan range became 60 days
(`MAX_PLAN_DAYS`), so a notice now plans about four times as many days. Every read is an index
search, so three years of slots add at most a level to each B-tree. With a single table of one
zone and no statistics, the planner scanned `platform_time_zone_period`; with every zone loaded
and `ANALYZE` run, it uses the index, as section 10 already notes for the pending queues. The
plan per mosque was 84 alarms over 14 days: six a day, because every synthetic revision has a
Jummah row and nothing ties Jummah to Friday (O3).

## 5. The evidence

The proofs (step 2), the mutants (step 3) and the engine checks of 5.2 and 5.3 run in `verify`
(step 8), as does the pass or fail of the replay in 5.5. The replay's table and
the capacity run of section 4 do not.

### 5.1 Proved by Verus (`--no-cheating`)

| Model | What is proved | Rules |
|---|---|---|
| `zone::resolve_exec` | The result shows the local time and no earlier instant does (a repeat is its first occurrence), or the local time occurs nowhere, lies in a gap, and the result uses the offset before the gap. Each local time has exactly one result (`lemma_resolves_unique`). | R9 |
| `zone::zone_ok_exec` | Returns exactly `wf`, the precondition of `resolve_exec`; the loader and the adapter both call it. | R10 |
| `reminder::effective_exec` | The slot returned is the latest applicable one and has not ended; None means no slot is effective (an ended latest slot does not bring back an older one). At most one slot is effective on a day. | R1, R13 |
| `reminder::plan_exec` | **Sound:** every alarm's occurrence exists in the effective slot's current revision, its instant is exactly the resolved local time (day offset included), its alarm time is the lead before it, and the instant is ahead of now. **At most once:** no two alarms share (day, kind, ordinal). **At least once:** every occurrence in range that is wanted and still ahead has its alarm. | R1, R2, R5 to R9, R12 |
| `reminder::notice_deadline_exec` | The deadline is the alarm time of an old alarm that the change moved or removed, and no such alarm is earlier; None means the change moved nothing. | R11 |
| `reminder::slots_ok_exec`, `times_ok_exec` | Return exactly the preconditions of the plan (the schema's unique indexes and time checks). | R5 |

Fourteen mutants change one piece of this code each (the gap takes the offset after, a repeat
takes the later instant, a cancelled slot counts, the earliest slot wins, the end date is off
by one, the day offset is dropped, an old revision rings, an alarm rings after the jamaat, the
deadline takes the latest, a change ignores the instant, and three that weaken the checkers).
Each one fails to verify.

### 5.2 Tested on the engine: scenarios

Each scenario writes schedules through SQL, plans through the ports (the SQLite sources, the
verified plan) and compares with instants worked out by hand from the zone's offsets.

| Scenario | Rules | Expected, worked by hand | Result |
|---|---|---|---|
| A day in Dhaka (UTC+6), five jamaats, lead 15 min | R1 R2 R9 | Fajr 05:00 is 2026-03-09T23:00Z, Isha 19:45 is 13:45Z; every alarm 15 min before | agree |
| Same-day correction of Isha 19:45 to 20:00 | R2 R4 R5 R11 | Isha at 14:00Z on both days, no alarm at 13:45Z, same number of alarms, 2 changed, deadline the old alarm (13:30Z) | agree |
| Second Fajr jamaat, only Fajr wanted | R5 R7 | Fajr 1 at 23:00Z and Fajr 2 at 23:45Z, nothing else | agree |
| Isha 00:30 with day offset 1, London summer | R8 | 2026-06-20T23:30Z (next local day, BST) | agree |
| Isha 01:30 with day offset 1 into London's spring gap | R8 R9 | 2026-03-29T01:30Z (read as GMT) | agree |
| Slot B (10th to 11th) after slot A (from the 1st) | R1 | A's time on the 9th, B's on the 10th and 11th, nothing on the 12th | agree |
| A cancelled slot | R1 R13 | the previous slot's time | agree |
| A revision without Asr | R6 | no Asr alarm | agree |
| New York, 02:30 in the gap and 01:30 twice | R9 | 07:30Z (EST) and 05:30Z (EDT) | agree |
| Lord Howe, half-hour change | R9 | 02:15 gap is 15:45Z the day before; 01:45 twice is 14:45Z | agree |
| Chatham (UTC+12:45 and +13:45) | R9 | 03:00 gap is 14:15Z; 03:00 twice is 13:15Z | agree |
| Now at the instant, and 5 min before it | R12 | no alarm, and one alarm | agree |
| `WINDOW_SQL` (SQL alone) against the plan, for every mosque above and both clock changes of each zone | R1 R2 R8 R9 R13 | the same occurrences and instants | agree |
| The consumer, after a correction is committed: the plan before is rebuilt from stored rows (the earlier revision) | R11 | the same deadline and count as plans taken before the write | agree |
| The consumer, after a cancellation by status and a cancellation revision | R11 R13 | deadline 60 min before the cancelled Fajr (05:30, 23:30Z) | agree |
| The consumer runs again for the same event, six hours later | R11 | the stored notice, the same deadline | agree |
| The consumer, after a new slot | R1 R11 | deadline 60 min before the first replaced Fajr (05:10 on the 12th) | agree |
| The consumer, after Isha 00:30 (day offset 1, London summer) is corrected at 00:10 local the next day | R8 R11 | the range starts yesterday; deadline 22:30Z, already past, so the notice counts as late | agree |
| `day_number` and `date_text` (not verified) against SQLite's `date()` and `unixepoch()`, every day 1900 to 2100 | R1 R8 | 73,414 days | agree |
| Who must hear: `FOLLOWERS_SQL` | R11 | both followers; the plan uses `community_follow_mosque_actor_ix` | agree |
| A mosque in "Asia/Dhka"; a notice sent after its deadline; a notice with changes but no deadline | R10 R11 | listed by `mosques_with_unknown_zone`; counted late; refused by `reminder_notice_deadline_known` | agree |
| The schema accepts a slot whose end date differs from its revision's | R1 R13 | accepted, and `slot_disagreements` counts it | agree: **this is a hole** (O1, O2) |

### 5.3 Tested: every zone, the clock-change matrix, the property

Run on tzdata **2026f**, the database embedded by `jiff-tzdb` 1.0.0 and pinned by `Cargo.lock`, so
every machine (a developer's, CI, the server) reads the same data. It has not yet run on Linux;
CI will be the first.

- **Every zone.** 599 zones read by `jiff` 1.1.0, checked by the verified `zone_ok_exec`, stored:
  599 stored, **0 refused**. So the assumption in `wf` that local start times never go down
  holds for every zone in the database.
- **Matrix.** UTC, Asia/Dhaka (every change, including its 2009 daylight saving time),
  Europe/London, America/New_York, Australia/Lord_Howe and Pacific/Chatham: 13 local times
  around each clock change from 2000 to 2040, read by the verified `resolve_exec`, by
  `RESOLVE_SQL` on the stored rows, and by `jiff`'s own `compatible` reading: **4,355 readings,
  all three agree**.
- **Property.** proptest, fixed seed, 20,000 local times from 1900 to 2100 across all 599 zones:
  **all three agree**.

### 5.4 The tz data itself is not verified

`jiff` reads the tz database and writes the stored rows, so agreeing with `jiff` checks the
reading, not the data. The rows themselves come from an unverified library: what is proved is
only that a stored zone meets the conditions of `zone.rs` (`zone_ok_exec`), not that its offsets
are the IANA database's. That is open.

### 5.5 Synthetic replay

**Not the legacy history.** The legacy history (`prayer_time_history`, kept since February 2026)
lives only in the production database, which was not read. It also cannot answer "how far ahead
do admins change times": the old app applied every change at once, and kept only the old values.

So the replay makes 200 edits per delay, shaped like the legacy app's (a time moves by up to 25
minutes and applies at once, to every day). A phone keeps the plan of its last sync (lead 15
min), the server takes the deadline from plans with the longest lead (`MAX_LEAD_S`, 60 min), and
the phone learns the change after a delay:

| Delay before the phone learns | Notices late (deadline already past) | Stale rings, notice by its deadline | Stale rings, notice late |
|---|---|---|---|
| 0 | 8 of 200 | 0 | 0 |
| 1 min | 7 | 0 | 0 |
| 15 min | 12 | 0 | 2 |
| 1 h | 18 | 0 | 10 |
| 6 h | 59 | 0 | 50 |

A notice that meets its deadline gave no stale ring in any case, and late notices do give them,
so the check can fail. The other way round, a phone with a 60-minute lead against a server
deadline taken with 15 minutes, gave 3 stale rings in 200 edits **with every notice on time**:
the deadline protects only phones inside the server's lead and range, which is why the ports
refuse longer ones (O9). Even with no delay, 7 to 8 edits in 200 come within the longest lead of
the jamaat. No delivery beats those; the notice still tells the person.

## 6. How an alarm can be wrong, missing, doubled or late

| Failure | Cause | Guard | Status |
|---|---|---|---|
| Rings at a replaced time | The phone has not learned the change | Notice per mosque with the verified deadline; visible when near; the phone replans on every app start and every notice | **outside**: delivery. Measured in 5.5 |
| Rings an hour off at a clock change | Wrong gap or repeat rule | `resolve_exec` (RFC 5545) | proved; tested on 599 zones (the tz data itself is not verified, 5.4) |
| Every alarm of a mosque is wrong | A misspelt zone (`directory_mosque.timezone` is only checked for blank) | `mosques_with_unknown_zone`; the command checks the name. A rule on the old column is refused by the gate | tested. A report, not a constraint |
| Phone and server disagree on an instant | Different tz versions (countries change rules at short notice; Bangladesh started daylight saving time in 2009 at short notice) | `tz_version` on every period and notice | **outside**: the phone uses its operating system's tz data |
| Two rings for one jamaat | The same occurrence twice in a plan | `keys_unique` | proved |
| Two rings for one person | A phone and a tablet each ring | none | open (O7) |
| No ring | An occurrence dropped from the plan | "at least once" of `plan_exec` | proved for the snapshot |
| No ring | The phone's plan ran out (not opened for longer than its range, or a pending cap) | The last scheduled notification asks the person to open the app | **outside** |
| Late ring | Android Doze: one exact idle alarm per 9 minutes per app; exact alarms not granted | The plan never includes a past jamaat (R12); `setAlarmClock` where allowed | proved for the plan; **outside** for the OS |
| An ended slot comes back | Wrong "effective" rule | `effective_exec` | proved; tested |
| A cancelled slot rings | Two cancellation forms, not tied together | The adapter reads either as cancelled | tested; **hole** (O2) |
| Wrong last day of a slot | Two end dates, not tied together | The adapter reads the slot's | tested; **hole** (O1) |
| Jummah rings every day, or both Dhuhr and Jummah on Friday | No weekday rule | none | open (O3). Seen in section 4: 6 alarms a day per mosque |
| An estimated start date moves | Moon sighting | A correction is a change, so a notice | open whether it rings (O4) |
| An unconfirmed date rings | Validation failed | none | open (O5) |
| A saved but not yet public schedule rings | Nothing records which revisions were published | Every committed revision is in the public response (spec 12.1) | **unproven** (O6) |
| The phone's clock is wrong | Device setting | Spec 12.1 warns above 5 minutes | **outside** |
| An edit within the lead of the jamaat | The person already heard the old alarm | The notice still goes out | inherent: 7 to 8 in 200 synthetic edits |
| A notice is lost | Push failure, dead letter | `platform_event_delivery` retries; `reminder_notice.sent_at` NULL counts as late | tested |
| Instants after 2100 | Periods are stored up to 2101-01-01 | stated limit | limit |

## 7. The additive migration (a proposal)

`examples/jamaat_reminders.sql` is a **proposal, not part of the launch schema**. The spec keeps
general notifications out of launch, and the open decisions above could still change these
tables, which the additive-only rule would then never let anyone reshape. The owner chose
(2026-12-05) to keep it next to `examples/later_features.sql` until then. `rcdc` applies it after
that file, through the migrator's four checks (the verified ledger, the allow-list, the verified
gate on a dry run with the dictionary check, the real run with the foreign key check), and runs
every check of this document on that database. To adopt it, it is copied into `migrations/` as
the next number. It adds:

- `platform_time_zone`: the IANA names a mosque may use and their tz version (R10).
- `platform_time_zone_period`: the offsets of each zone, one row per span, with history
  (`since`, `until`) so a new tz version closes the old rows; the bounds of the verified model are
  CHECKs (R9).
- `reminder_notice`: one row per schedule change event the reminder consumer handled: the days
  compared, how many alarms moved, the verified deadline, the tz version, and when it was sent
  (R11). A change that moved alarms must carry its deadline.
- Rows: the event types `schedule.revised` and `schedule.cancelled` (the baseline seeded none),
  the consumer `reminder`, and the dictionary rows of the three tables.

**No personal table.** The alarm rules stay on the phone, and notices go to a push topic per
mosque. So there is nothing to erase or keep at home under section 18: the three tables are about
zones and mosques. `platform_time_zone*` is `same_everywhere`; `reminder_notice` is `local` to the
mosque's cell. (Joining a push topic tells the push service which mosque a phone follows; that is
outside the schema and belongs in the privacy notice.)

**No new statechart.** The notice outbox is `platform_event_delivery`, whose statechart
(`statecharts/platform_event_delivery.scxml`) already covers lease, retry and dead letter, and
which the model-based test walks. A newer notice for the same mosque replaces an older one at the
push service (APNs collapse id, FCM collapse key, Web Push `Topic`), and the phone always fetches
the current schedule rather than trusting a notice's payload, so the order of notices cannot
leave it on an older schedule.

**The consumer step** is `adapters/sqlite/src/reminder.rs`, `handle_event`: for one
`schedule.revised` or `schedule.cancelled` event it rebuilds the mosque's schedule before the
change from stored rows (the event names the slot and its previous revision; revisions are
permanent), plans before and after at the event's `occurred_at` (so a consumer that runs late
cannot move the deadline), over the mosque's local yesterday (an Isha with day offset 1 rings
today) and `MAX_PLAN_DAYS` days from today, with `MAX_LEAD_S`, takes the verified deadline and
writes the `reminder_notice` row. A retry returns the stored row. The plan after reads the current
rows, so when two changes of a mosque come close together the first notice is judged against the
second's result too. Sending the push and setting `sent_at` is the caller's.

**Not changed:** no old table, column, CHECK or trigger, and the launch migrations
(`0001`, `0002`) are as they were.

## 8. Verdict

**Before this change, the design could not do it.** It stored the times and the zone name, but
nothing turned a local time into an instant (SQLite has no tz database), the zone name could be
anything not blank, nothing said which slot applies on a date, and no event or consumer existed to
tell anyone about a change.

**With this change:**

- **Works, proved and tested:** given the schedule a phone holds, the plan rings each wanted
  jamaat exactly once, at the right instant through every clock change in all 599 zones, never at
  a missing or replaced time of that schedule, and never after the jamaat. For a committed
  change, the consumer step (`handle_event`) rebuilds the plan before it from stored rows, takes
  the verified deadline, and records it, so late notices can be counted.
- **Not built:** the schedule commands that write `schedule.revised` and `schedule.cancelled`
  (they belong to the application), the push sending that sets `sent_at`, and the phone app.
- **Missing, the owner's to decide:** O1 and O2 (the schema accepts two disagreeing end dates and
  two disagreeing cancellations), O3 (Jummah and Friday), O4 (estimated dates), O5 (unconfirmed
  dates), O6 (what `published_identity` means), O7 (one ring per person or per device), O8 (web
  only listeners), O9 (the longest lead and range).
- **Unproven, and cannot be proved here:** that a phone rings when its plan says, that a notice
  reaches the phone before its deadline, and that the phone's tz data matches the server's. Those
  belong to the operating systems and the push services.

**Not done:**

- a test on a real iPhone and a real Android phone (Doze, exact alarm permission, the pending
  cap);
- a pilot at one Bangladeshi mosque comparing alarm times with the jamaat that took place;
- a replay of the real legacy history (production access was not granted);
- a rerun by the reviewing session.
