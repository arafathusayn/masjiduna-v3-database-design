-- SPDX-License-Identifier: AGPL-3.0-only
-- Proposal only. It is not part of the launch schema and it is not in migrations/: the spec
-- keeps general notifications out of launch, and open decisions O1 to O9 of jamaat-alarms.md
-- could still change these tables, which the additive-only rule would then never let us
-- reshape. `rcdc` applies it after examples/later_features.sql, through the migrator's four
-- checks, and runs every check of jamaat-alarms.md on it. To adopt it, the owner copies it into
-- migrations/ as the next number.
--
-- What jamaat alarms need from the server (jamaat-alarms.md). Additive only: three new tables
-- and rows.
--
-- The phone owns the alarm: it plans the alarms of the mosques it follows from the public
-- schedule response (spec 12.1: timezone, revision, known future slots) with the verified plan
-- of core/src/reminder.rs, and lets its operating system ring them. The server owns the change:
-- when a published schedule moves or removes an occurrence, it tells the phones of that mosque
-- once, through one push topic per mosque, and records whether it did so before the earliest
-- alarm that the change made wrong. So the server keeps no row per person per jamaat, and this
-- file adds no table about a person.

-- R10: the IANA names a mosque may use, read from one version of the tz database.
CREATE TABLE platform_time_zone (
  name        TEXT    PRIMARY KEY NOT NULL,
  tz_version  TEXT    NOT NULL,
  created_at  INTEGER NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT platform_time_zone_name_not_blank   CHECK (length(trim(name)) > 0),
  CONSTRAINT platform_time_zone_name_chars       CHECK (name NOT GLOB '*[^A-Za-z0-9/_+-]*'),
  CONSTRAINT platform_time_zone_version_format   CHECK (tz_version GLOB '[0-9][0-9][0-9][0-9][a-z]*'),
  CONSTRAINT platform_time_zone_created_ms       CHECK (created_at > 0),
  CONSTRAINT platform_time_zone_retired_after    CHECK (retired_at >= created_at)
) STRICT;

-- R9 and R10: one row per span of one UTC offset of a zone (core/src/zone.rs). starts_at and
-- ends_at are Unix milliseconds; NULL starts_at is the span before the first transition, NULL
-- ends_at the span after the last. The loader writes the rows of one tz version for a zone in
-- one transaction, and before that closes the zone's current rows (until). A row never changes
-- otherwise. The bounds are those of the verified model: a zone whose rows break them, or whose
-- periods break its other conditions (zone.rs, wf), is refused by the loader and not stored.
CREATE TABLE platform_time_zone_period (
  id          INTEGER PRIMARY KEY,
  zone        TEXT    NOT NULL REFERENCES platform_time_zone (name) ON DELETE RESTRICT,
  tz_version  TEXT    NOT NULL,
  starts_at   INTEGER,
  ends_at     INTEGER,
  offset_s    INTEGER NOT NULL,
  since       INTEGER NOT NULL,
  until       INTEGER,
  CONSTRAINT platform_time_zone_period_version_format CHECK (tz_version GLOB '[0-9][0-9][0-9][0-9][a-z]*'),
  CONSTRAINT platform_time_zone_period_starts_whole_s CHECK (starts_at % 1000 = 0),
  CONSTRAINT platform_time_zone_period_ends_whole_s   CHECK (ends_at % 1000 = 0),
  CONSTRAINT platform_time_zone_period_starts_range   CHECK (starts_at BETWEEN -17592186044416000 AND 17592186044416000),
  CONSTRAINT platform_time_zone_period_ends_range     CHECK (ends_at BETWEEN -17592186044416000 AND 17592186044416000),
  CONSTRAINT platform_time_zone_period_ends_after     CHECK (ends_at > starts_at),
  CONSTRAINT platform_time_zone_period_offset_range   CHECK (offset_s BETWEEN -1048576 AND 1048576),
  CONSTRAINT platform_time_zone_period_since_ms       CHECK (since > 0),
  CONSTRAINT platform_time_zone_period_until_after    CHECK (until > since)
) STRICT;
CREATE UNIQUE INDEX platform_time_zone_period_current_uq ON platform_time_zone_period (zone, starts_at) WHERE until IS NULL;
CREATE UNIQUE INDEX platform_time_zone_period_first_uq ON platform_time_zone_period (zone) WHERE starts_at IS NULL AND until IS NULL;
CREATE INDEX platform_time_zone_period_zone_ix ON platform_time_zone_period (zone, since);

CREATE TRIGGER platform_time_zone_no_delete BEFORE DELETE ON platform_time_zone
BEGIN SELECT RAISE(ABORT, 'platform_time_zone rows are never deleted; set retired_at'); END;
CREATE TRIGGER platform_time_zone_period_no_delete BEFORE DELETE ON platform_time_zone_period
BEGIN SELECT RAISE(ABORT, 'platform_time_zone_period rows are never deleted; set until'); END;
CREATE TRIGGER platform_time_zone_period_fixed BEFORE UPDATE OF id, zone, tz_version, starts_at, ends_at, offset_s, since ON platform_time_zone_period
BEGIN SELECT RAISE(ABORT, 'only until of platform_time_zone_period may change'); END;

-- R10 on the old table: directory_mosque.timezone is only checked to be not blank, and the gate
-- refuses a new rule on an old table (section 9). The command that writes a mosque checks the
-- name against platform_time_zone, and the adapter's `mosques_with_unknown_zone` lists every
-- mosque that the check would refuse, so a row written before it, or by an import, is found.

-- R11: one row for each schedule change event the reminder consumer handled. The consumer
-- plans the mosque's alarms for [first_day, last_day] before and after the change, with every
-- kind and the longest lead a phone may choose, and keeps the verified deadline
-- (reminder.rs, notice_deadline_exec): the earliest alarm time that the change made wrong.
-- A notice is late when it was handed to the push service after that time, or not at all.
CREATE TABLE reminder_notice (
  event_position  INTEGER PRIMARY KEY NOT NULL REFERENCES platform_domain_event (position) ON DELETE RESTRICT,
  mosque_id       BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  first_day       TEXT    NOT NULL,
  last_day        TEXT    NOT NULL,
  changed         INTEGER NOT NULL,
  deadline_at     INTEGER,
  tz_version      TEXT    NOT NULL,
  sent_at         INTEGER,
  created_at      INTEGER NOT NULL,
  CONSTRAINT reminder_notice_first_format    CHECK (first_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT reminder_notice_first_valid     CHECK (date(first_day) IS first_day),
  CONSTRAINT reminder_notice_last_format     CHECK (last_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT reminder_notice_last_valid      CHECK (date(last_day) IS last_day),
  CONSTRAINT reminder_notice_last_after      CHECK (last_day >= first_day),
  CONSTRAINT reminder_notice_changed_min     CHECK (changed >= 0),
  CONSTRAINT reminder_notice_deadline_known  CHECK (changed = 0 OR deadline_at IS NOT NULL),
  CONSTRAINT reminder_notice_version_format  CHECK (tz_version GLOB '[0-9][0-9][0-9][0-9][a-z]*'),
  CONSTRAINT reminder_notice_sent_ms         CHECK (sent_at > 0),
  CONSTRAINT reminder_notice_created_ms      CHECK (created_at > 0)
) STRICT;
CREATE INDEX reminder_notice_mosque_ix ON reminder_notice (mosque_id, event_position);
CREATE INDEX reminder_notice_deadline_ix ON reminder_notice (deadline_at) WHERE deadline_at IS NOT NULL;

-- The events the schedule context writes with each change (section 11), and the consumer that
-- reads them. The baseline seeds no event type.
INSERT INTO platform_event_type (code, label) VALUES
  ('schedule.revised', 'A schedule slot was added, or its current revision moved'),
  ('schedule.cancelled', 'A schedule slot was cancelled');
INSERT INTO platform_event_consumer (code, label) VALUES
  ('reminder', 'Jamaat reminder notices');

-- The data dictionary (section 18.4). None of these tables holds data about a person.
INSERT INTO platform_data_table (table_name, residency, erasure, content_owner, purpose, since) VALUES
  ('platform_time_zone', 'same_everywhere', 'keep', 'platform', NULL, 1796428800000),
  ('platform_time_zone_period', 'same_everywhere', 'keep', 'platform', NULL, 1796428800000),
  ('reminder_notice', 'local', 'keep', 'platform', 'notifications', 1796428800000);
INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, is_published, actor_role, note, since) VALUES
  ('platform_time_zone', 'name', 'none', 'none', 'public', 1, NULL, NULL, 1796428800000),
  ('platform_time_zone', 'tz_version', 'none', 'none', 'public', 1, NULL, NULL, 1796428800000),
  ('platform_time_zone', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('platform_time_zone', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('platform_time_zone_period', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('platform_time_zone_period', 'zone', 'none', 'none', 'public', 1, NULL, NULL, 1796428800000),
  ('platform_time_zone_period', 'tz_version', 'none', 'none', 'public', 1, NULL, NULL, 1796428800000),
  ('platform_time_zone_period', 'starts_at', 'none', 'none', 'public', 1, NULL, NULL, 1796428800000),
  ('platform_time_zone_period', 'ends_at', 'none', 'none', 'public', 1, NULL, NULL, 1796428800000),
  ('platform_time_zone_period', 'offset_s', 'none', 'none', 'public', 1, NULL, NULL, 1796428800000),
  ('platform_time_zone_period', 'since', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('platform_time_zone_period', 'until', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('reminder_notice', 'event_position', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('reminder_notice', 'mosque_id', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('reminder_notice', 'first_day', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('reminder_notice', 'last_day', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('reminder_notice', 'changed', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('reminder_notice', 'deadline_at', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('reminder_notice', 'tz_version', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('reminder_notice', 'sent_at', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000),
  ('reminder_notice', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1796428800000);
