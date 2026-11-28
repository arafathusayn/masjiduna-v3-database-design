-- Masjiduna database design: migration 0001, the baseline schema
-- Engine: SQLite through the Rust crate rusqlite with its bundled build. Tested on SQLite 3.54.1.
-- Read database-design.md first. It explains every rule used here.
-- Only the migration runner of this adapter (adapters/sqlite, the migrate binary) may apply this
-- file or any later migration.
-- The runner admits a file only when the allow-list, the Verus-verified gate and the verified
-- ledger decision all admit it. The proofs cover Rust models, not this SQL text or SQLite.
--
-- Conventions
--   * Every table is STRICT.
--   * A table name starts with its owning bounded context.
--   * A table name that ends in _private holds data that public queries must never read.
--   * Instants are INTEGER Unix milliseconds. Local dates are TEXT 'YYYY-MM-DD'.
--   * The design is worldwide. No column defaults to one country, time zone, language or
--     currency. A mosque carries its own ISO country code and IANA time zone.
--   * Every language is a row of platform_locale (a BCP 47 tag and a text direction).
--     Text that people read has a translation table next to its owner: one row for each
--     language. Every lookup table that a person reads has a _label table. A lookup of
--     machine codes that no person reads (an MCP protocol version, an MCP input kind) has
--     none. Adding a language is one INSERT.
--   * Prayer times are INTEGER minutes 0..1439 plus a day offset of 0 or 1.
--   * Booleans are INTEGER 0 or 1.
--   * Every constraint has a name, so it can be replaced in place later.
--   * One CHECK states one rule. Two rules on one column are two constraints.
--   * A CHECK passes when its expression is NULL, so a rule on a nullable column does not
--     say "IS NULL OR" first. The coverage analysis showed that such a guard changes nothing.
--   * A limit is kept only when the rewrite spec, a standard or physics fixes it, or when it
--     catches a real mistake. Every other bound is wide. database-design.md lists each one.
--   * Uniqueness is always a named CREATE UNIQUE INDEX, never UNIQUE inside a table.
--   * Open value sets are lookup tables. Closed value sets are named CHECK constraints.
--   * Every foreign key is ON DELETE RESTRICT. There is no CASCADE in this schema.
--   * The columns of every foreign key lead the primary key or an index without a WHERE.
--     rcdc checks both rules on the built schema.
--   * No secret is stored in clear: no password, access token, refresh token or third-party
--     credential. A token is stored only as its SHA-256.
--   * Better Auth generates its own tables in the same file. Nothing here references them.
--     identity_actor.id equals the Better Auth user id for an actor of kind 'user'.
--
-- Connection settings are not part of this file. Each rusqlite connection must run:
--   PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;
--   PRAGMA busy_timeout = 5000;
-- A write transaction starts with BEGIN IMMEDIATE (TransactionBehavior::Immediate).

-- ====================================================================================
-- Context: platform (languages)
-- ====================================================================================

-- code is a BCP 47 language tag: 'en', 'bn', 'ar', 'pt-BR', 'zh-Hant'.
CREATE TABLE platform_locale (
  code          TEXT    PRIMARY KEY NOT NULL,
  label         TEXT    NOT NULL,
  native_label  TEXT    NOT NULL,
  direction     TEXT    NOT NULL DEFAULT 'ltr',
  retired_at    INTEGER,
  CONSTRAINT platform_locale_tag_start        CHECK (code GLOB '[a-z][a-z]*'),
  CONSTRAINT platform_locale_tag_chars        CHECK (code NOT GLOB '*[^A-Za-z0-9-]*'),
  CONSTRAINT platform_locale_direction_closed CHECK (direction IN ('ltr', 'rtl'))
) STRICT;

-- ====================================================================================
-- Context: platform (lifecycles)
-- ====================================================================================

-- Every status column is governed by one lifecycle. Its states and its moves are rows here, and
-- two triggers on the column look them up: a new row starts in the initial state, and an update
-- of the column must be a move of the lifecycle. A new state or move is an INSERT (and, for a
-- new state, a widened status CHECK on the column), never a changed trigger: the migration gate
-- refuses every change to a trigger on an existing table.
-- The same machines are in core/src/lifecycles.rs and statecharts/*.scxml. The runner checks
-- that the files, the core, these rows, the column's CHECK and its DEFAULT are equal.
-- Rows are permanent (for connections opened through the adapter): taking a move away would
-- break old writers. A final state is a state with no move out; it is not stored.
CREATE TABLE platform_lifecycle (
  code         TEXT    PRIMARY KEY NOT NULL,
  table_name   TEXT    NOT NULL,
  column_name  TEXT    NOT NULL,
  CONSTRAINT platform_lifecycle_code_start  CHECK (code GLOB '[a-z]*'),
  CONSTRAINT platform_lifecycle_code_chars  CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;
CREATE UNIQUE INDEX platform_lifecycle_column_uq ON platform_lifecycle (table_name, column_name);

-- label is the English fallback; platform_lifecycle_state_label holds every other language.
-- is_final marks a state that no move may ever leave: a transition from it is refused, so a
-- final state stays final however the machine grows. rcdc checks that the flag is set exactly
-- on the states that have no move out.
CREATE TABLE platform_lifecycle_state (
  id          INTEGER PRIMARY KEY,
  lifecycle   TEXT    NOT NULL REFERENCES platform_lifecycle (code) ON DELETE RESTRICT,
  state       TEXT    NOT NULL,
  is_initial  INTEGER NOT NULL DEFAULT 0,
  is_final    INTEGER NOT NULL DEFAULT 0,
  label       TEXT    NOT NULL,
  CONSTRAINT platform_lifecycle_state_state_start   CHECK (state GLOB '[a-z]*'),
  CONSTRAINT platform_lifecycle_state_state_chars   CHECK (state NOT GLOB '*[^a-z0-9_]*'),
  CONSTRAINT platform_lifecycle_state_initial_bool  CHECK (is_initial IN (0, 1)),
  CONSTRAINT platform_lifecycle_state_final_bool    CHECK (is_final IN (0, 1)),
  CONSTRAINT platform_lifecycle_state_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX platform_lifecycle_state_uq ON platform_lifecycle_state (lifecycle, state);
CREATE UNIQUE INDEX platform_lifecycle_state_one_initial_uq ON platform_lifecycle_state (lifecycle) WHERE is_initial = 1;

CREATE TABLE platform_lifecycle_state_label (
  id        INTEGER PRIMARY KEY,
  state_id  INTEGER NOT NULL REFERENCES platform_lifecycle_state (id) ON DELETE RESTRICT,
  locale    TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label     TEXT    NOT NULL,
  CONSTRAINT platform_lifecycle_state_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX platform_lifecycle_state_label_state_locale_uq ON platform_lifecycle_state_label (state_id, locale);
CREATE INDEX platform_lifecycle_state_label_locale_ix ON platform_lifecycle_state_label (locale);

-- One move: in state from_state, the event moves the row to to_state. Unique on
-- (lifecycle, from_state, event), so a machine is deterministic by construction.
CREATE TABLE platform_lifecycle_transition (
  id          INTEGER PRIMARY KEY,
  lifecycle   TEXT    NOT NULL REFERENCES platform_lifecycle (code) ON DELETE RESTRICT,
  from_state  TEXT    NOT NULL,
  event       TEXT    NOT NULL,
  to_state    TEXT    NOT NULL,
  FOREIGN KEY (lifecycle, from_state) REFERENCES platform_lifecycle_state (lifecycle, state) ON DELETE RESTRICT,
  FOREIGN KEY (lifecycle, to_state) REFERENCES platform_lifecycle_state (lifecycle, state) ON DELETE RESTRICT,
  CONSTRAINT platform_lifecycle_transition_event_start CHECK (event GLOB '[a-z]*'),
  CONSTRAINT platform_lifecycle_transition_event_chars CHECK (event NOT GLOB '*[^a-z0-9_]*'),
  CONSTRAINT platform_lifecycle_transition_moves       CHECK (from_state IS NOT to_state)
) STRICT;
CREATE UNIQUE INDEX platform_lifecycle_transition_uq ON platform_lifecycle_transition (lifecycle, from_state, event);
CREATE INDEX platform_lifecycle_transition_to_ix ON platform_lifecycle_transition (lifecycle, to_state);

-- ====================================================================================
-- Context: identity
-- ====================================================================================

CREATE TABLE identity_actor (
  id          TEXT    PRIMARY KEY NOT NULL,
  kind        TEXT    NOT NULL,
  created_at  INTEGER NOT NULL,
  erased_at   INTEGER,
  CONSTRAINT identity_actor_id_length    CHECK (length(id) BETWEEN 1 AND 255),
  CONSTRAINT identity_actor_kind_closed  CHECK (kind IN ('user', 'service')),
  CONSTRAINT identity_actor_created_ms   CHECK (created_at > 0),
  CONSTRAINT identity_actor_erased_ms    CHECK (erased_at >= created_at)
) STRICT;

CREATE TABLE identity_profile (
  actor_id      TEXT    PRIMARY KEY NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  display_name  TEXT,
  locale        TEXT    REFERENCES platform_locale (code) ON DELETE RESTRICT,
  revision      INTEGER NOT NULL DEFAULT 1,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  CONSTRAINT identity_profile_name_not_blank CHECK (length(trim(display_name)) > 0),
  CONSTRAINT identity_profile_revision_min   CHECK (revision >= 1),
  CONSTRAINT identity_profile_created_ms     CHECK (created_at > 0),
  CONSTRAINT identity_profile_updated_ms     CHECK (updated_at >= created_at)
) STRICT;
CREATE INDEX identity_profile_locale_ix ON identity_profile (locale);

CREATE TABLE identity_profile_private (
  actor_id         TEXT    PRIMARY KEY NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  whatsapp_number  TEXT,
  updated_at       INTEGER NOT NULL,
  CONSTRAINT identity_profile_private_whatsapp_prefix CHECK (whatsapp_number GLOB '+[1-9]*'),
  CONSTRAINT identity_profile_private_whatsapp_digits CHECK (substr(whatsapp_number, 2) NOT GLOB '*[^0-9]*'),
  CONSTRAINT identity_profile_private_whatsapp_length CHECK (length(whatsapp_number) <= 16),
  CONSTRAINT identity_profile_private_updated_ms CHECK (updated_at > 0)
) STRICT;

CREATE TABLE identity_notification_channel (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT identity_notification_channel_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT identity_notification_channel_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

CREATE TABLE identity_notification_preference (
  id          INTEGER PRIMARY KEY,
  actor_id    TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  channel     TEXT    NOT NULL REFERENCES identity_notification_channel (code) ON DELETE RESTRICT,
  enabled     INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  CONSTRAINT identity_notification_preference_enabled_bool CHECK (enabled IN (0, 1)),
  CONSTRAINT identity_notification_preference_updated_ms   CHECK (updated_at > 0)
) STRICT;
CREATE UNIQUE INDEX identity_notification_preference_actor_channel_uq
  ON identity_notification_preference (actor_id, channel);
CREATE INDEX identity_notification_preference_channel_ix
  ON identity_notification_preference (channel);

-- ====================================================================================
-- Context: directory (core)
-- ====================================================================================

CREATE TABLE directory_admin_level (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT directory_admin_level_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT directory_admin_level_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

CREATE TABLE directory_admin_area (
  id               TEXT    PRIMARY KEY NOT NULL,
  parent_id        TEXT    REFERENCES directory_admin_area (id) ON DELETE RESTRICT,
  level            TEXT    NOT NULL REFERENCES directory_admin_level (code) ON DELETE RESTRICT,
  country_code     TEXT    NOT NULL,
  name             TEXT    NOT NULL,
  local_type       TEXT,
  dataset_version  TEXT    NOT NULL,
  created_at       INTEGER NOT NULL,
  CONSTRAINT directory_admin_area_country_length CHECK (length(country_code) = 2),
  CONSTRAINT directory_admin_area_country_upper CHECK (country_code = upper(country_code)),
  CONSTRAINT directory_admin_area_name_not_blank CHECK (length(trim(name)) > 0),
  CONSTRAINT directory_admin_area_created_ms CHECK (created_at > 0)
) STRICT;
CREATE INDEX directory_admin_area_parent_ix ON directory_admin_area (parent_id);
CREATE INDEX directory_admin_area_level_ix  ON directory_admin_area (level, country_code, name);

-- The name of an area in another language. locale is a BCP 47 tag such as 'bn', 'ar' or 'en-GB'.
CREATE TABLE directory_admin_area_name (
  id       INTEGER PRIMARY KEY,
  area_id  TEXT    NOT NULL REFERENCES directory_admin_area (id) ON DELETE RESTRICT,
  locale   TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  name     TEXT    NOT NULL,
  CONSTRAINT directory_admin_area_name_name_not_blank CHECK (length(trim(name)) > 0)
) STRICT;
CREATE UNIQUE INDEX directory_admin_area_name_area_locale_uq ON directory_admin_area_name (area_id, locale);
CREATE INDEX directory_admin_area_name_locale_ix ON directory_admin_area_name (locale);

CREATE TABLE directory_mosque (
  id                  INTEGER PRIMARY KEY AUTOINCREMENT,
  name                TEXT    NOT NULL,
  address             TEXT,
  admin_area_id       TEXT    REFERENCES directory_admin_area (id) ON DELETE RESTRICT,
  legacy_city         TEXT,
  postal_code         TEXT,
  country_code        TEXT    NOT NULL,
  timezone            TEXT    NOT NULL,
  name_locale         TEXT    REFERENCES platform_locale (code) ON DELETE RESTRICT,
  lat                 REAL,
  lng                 REAL,
  facility_note       TEXT,
  status              TEXT    NOT NULL DEFAULT 'pending',
  submitted_by        TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  decided_by          TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  decided_at          INTEGER,
  content_updated_by  TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  content_updated_at  INTEGER NOT NULL,
  revision            INTEGER NOT NULL DEFAULT 1,
  created_at          INTEGER NOT NULL,
  updated_at          INTEGER NOT NULL,
  CONSTRAINT directory_mosque_name_not_blank  CHECK (length(trim(name)) > 0),
  CONSTRAINT directory_mosque_country_length     CHECK (length(country_code) = 2),
  CONSTRAINT directory_mosque_country_upper     CHECK (country_code = upper(country_code)),
  CONSTRAINT directory_mosque_timezone_not_blank CHECK (length(trim(timezone)) > 0),
  CONSTRAINT directory_mosque_lat_range       CHECK (lat BETWEEN -90 AND 90),
  CONSTRAINT directory_mosque_lng_range       CHECK (lng BETWEEN -180 AND 180),
  CONSTRAINT directory_mosque_coordinate_pair CHECK ((lat IS NULL) = (lng IS NULL)),
  CONSTRAINT directory_mosque_status_closed   CHECK (status IN ('pending', 'published', 'rejected', 'suppressed', 'removed')),
  CONSTRAINT directory_mosque_pending_undecided CHECK (status <> 'pending' OR decided_at IS NULL),
  CONSTRAINT directory_mosque_revision_min    CHECK (revision >= 1),
  CONSTRAINT directory_mosque_created_ms      CHECK (created_at > 0),
  CONSTRAINT directory_mosque_updated_ms      CHECK (updated_at >= created_at),
  CONSTRAINT directory_mosque_content_ms      CHECK (content_updated_at > 0)
) STRICT;
CREATE INDEX directory_mosque_public_area_ix   ON directory_mosque (status, admin_area_id, name, id);
CREATE INDEX directory_mosque_public_geo_ix    ON directory_mosque (status, lat, lng, id);
CREATE INDEX directory_mosque_admin_area_ix    ON directory_mosque (admin_area_id);
CREATE INDEX directory_mosque_submitted_by_ix  ON directory_mosque (submitted_by, created_at);
CREATE INDEX directory_mosque_name_locale_ix   ON directory_mosque (name_locale);
CREATE INDEX directory_mosque_pending_ix       ON directory_mosque (created_at, id) WHERE status = 'pending';
CREATE INDEX directory_mosque_stale_ix         ON directory_mosque (content_updated_at, id) WHERE status = 'published';
CREATE INDEX directory_mosque_content_updated_by_ix ON directory_mosque (content_updated_by);
CREATE INDEX directory_mosque_decided_by_ix ON directory_mosque (decided_by);

-- The name and address of a mosque in another language.
CREATE TABLE directory_mosque_translation (
  id         INTEGER PRIMARY KEY,
  mosque_id  INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  locale     TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  name       TEXT    NOT NULL,
  address    TEXT,
  updated_at INTEGER NOT NULL,
  CONSTRAINT directory_mosque_translation_name_not_blank CHECK (length(trim(name)) > 0),
  CONSTRAINT directory_mosque_translation_updated_ms     CHECK (updated_at > 0)
) STRICT;
CREATE UNIQUE INDEX directory_mosque_translation_mosque_locale_uq ON directory_mosque_translation (mosque_id, locale);
CREATE INDEX directory_mosque_translation_locale_ix ON directory_mosque_translation (locale);

CREATE TABLE directory_mosque_slug (
  slug          TEXT    PRIMARY KEY NOT NULL,
  mosque_id     INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  is_canonical  INTEGER NOT NULL DEFAULT 0,
  created_at    INTEGER NOT NULL,
  CONSTRAINT directory_mosque_slug_length CHECK (length(slug) BETWEEN 1 AND 255),
  CONSTRAINT directory_mosque_slug_lowercase CHECK (slug = lower(slug)),
  CONSTRAINT directory_mosque_slug_chars CHECK (slug NOT GLOB '*[ /?#]*'),
  CONSTRAINT directory_mosque_slug_canonical_bool CHECK (is_canonical IN (0, 1)),
  CONSTRAINT directory_mosque_slug_created_ms CHECK (created_at > 0)
) STRICT;
CREATE INDEX directory_mosque_slug_mosque_ix ON directory_mosque_slug (mosque_id);
CREATE UNIQUE INDEX directory_mosque_slug_one_canonical_uq
  ON directory_mosque_slug (mosque_id) WHERE is_canonical = 1;

CREATE TABLE directory_mosque_contact_private (
  mosque_id       INTEGER PRIMARY KEY NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  phone           TEXT,
  email           TEXT,
  volunteer_name  TEXT,
  updated_at      INTEGER NOT NULL,
  CONSTRAINT directory_mosque_contact_private_phone_length CHECK (length(phone) BETWEEN 1 AND 64),
  CONSTRAINT directory_mosque_contact_private_email_format CHECK (email GLOB '?*@?*'),
  CONSTRAINT directory_mosque_contact_private_updated_ms CHECK (updated_at > 0)
) STRICT;

CREATE TABLE directory_facility_kind (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT directory_facility_kind_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT directory_facility_kind_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

CREATE TABLE directory_mosque_facility (
  id         INTEGER PRIMARY KEY,
  mosque_id  INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  kind       TEXT    NOT NULL REFERENCES directory_facility_kind (code) ON DELETE RESTRICT,
  audience   TEXT,
  note       TEXT,
  CONSTRAINT directory_mosque_facility_audience_closed CHECK (audience IN ('male', 'female', 'both'))
) STRICT;
CREATE UNIQUE INDEX directory_mosque_facility_mosque_kind_uq ON directory_mosque_facility (mosque_id, kind);
CREATE INDEX directory_mosque_facility_kind_ix ON directory_mosque_facility (kind, mosque_id);

CREATE TABLE directory_staff_role (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT directory_staff_role_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT directory_staff_role_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

CREATE TABLE directory_mosque_staff (
  id          TEXT    PRIMARY KEY NOT NULL,
  mosque_id   INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  role        TEXT    NOT NULL REFERENCES directory_staff_role (code) ON DELETE RESTRICT,
  name        TEXT    NOT NULL,
  details     TEXT,
  position    INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  CONSTRAINT directory_mosque_staff_id_uuid        CHECK (length(id) = 36),
  CONSTRAINT directory_mosque_staff_name_not_blank CHECK (length(trim(name)) > 0),
  CONSTRAINT directory_mosque_staff_position_min   CHECK (position >= 0),
  CONSTRAINT directory_mosque_staff_created_ms     CHECK (created_at > 0),
  CONSTRAINT directory_mosque_staff_updated_ms     CHECK (updated_at >= created_at)
) STRICT;
CREATE INDEX directory_mosque_staff_mosque_ix ON directory_mosque_staff (mosque_id, position, id);
CREATE INDEX directory_mosque_staff_role_ix   ON directory_mosque_staff (role);

CREATE TABLE directory_mosque_staff_translation (
  id        INTEGER PRIMARY KEY,
  staff_id  TEXT    NOT NULL REFERENCES directory_mosque_staff (id) ON DELETE RESTRICT,
  locale    TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  name      TEXT    NOT NULL,
  details   TEXT,
  CONSTRAINT directory_mosque_staff_translation_name_not_blank CHECK (length(trim(name)) > 0)
) STRICT;
CREATE UNIQUE INDEX directory_mosque_staff_translation_staff_locale_uq ON directory_mosque_staff_translation (staff_id, locale);
CREATE INDEX directory_mosque_staff_translation_locale_ix ON directory_mosque_staff_translation (locale);

CREATE TABLE directory_staff_contact_private (
  staff_id    TEXT    PRIMARY KEY NOT NULL REFERENCES directory_mosque_staff (id) ON DELETE RESTRICT,
  phone       TEXT    NOT NULL,
  updated_at  INTEGER NOT NULL,
  CONSTRAINT directory_staff_contact_private_phone_length CHECK (length(phone) BETWEEN 1 AND 64),
  CONSTRAINT directory_staff_contact_private_updated_ms CHECK (updated_at > 0)
) STRICT;

-- ====================================================================================
-- Context: media (generic)
-- ====================================================================================

CREATE TABLE media_asset (
  id                    TEXT    PRIMARY KEY NOT NULL,
  state                 TEXT    NOT NULL DEFAULT 'pending',
  original_key          TEXT    NOT NULL,
  original_sha256       TEXT,
  original_bytes        INTEGER,
  mime                  TEXT,
  width                 INTEGER,
  height                INTEGER,
  placeholder_data_url  TEXT,
  offsite_verified_at   INTEGER,
  uploaded_by           TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  created_at            INTEGER NOT NULL,
  ready_at              INTEGER,
  expires_at            INTEGER,
  CONSTRAINT media_asset_id_uuid        CHECK (length(id) = 36),
  CONSTRAINT media_asset_state_closed   CHECK (state IN ('pending', 'processing', 'ready', 'failed')),
  CONSTRAINT media_asset_mime_closed    CHECK (mime IN ('image/jpeg', 'image/png', 'image/webp')),
  CONSTRAINT media_asset_sha256_length  CHECK (length(original_sha256) = 64),
  CONSTRAINT media_asset_sha256_hex     CHECK (original_sha256 NOT GLOB '*[^0-9a-f]*'),
  CONSTRAINT media_asset_bytes_limit    CHECK (original_bytes BETWEEN 1 AND 10485760),
  CONSTRAINT media_asset_width_limit    CHECK (width BETWEEN 1 AND 12000),
  CONSTRAINT media_asset_height_limit   CHECK (height BETWEEN 1 AND 12000),
  CONSTRAINT media_asset_ready_complete CHECK (state <> 'ready' OR (ready_at IS NOT NULL AND offsite_verified_at IS NOT NULL AND original_sha256 IS NOT NULL)),
  CONSTRAINT media_asset_created_ms     CHECK (created_at > 0)
) STRICT;
CREATE UNIQUE INDEX media_asset_original_key_uq ON media_asset (original_key);
CREATE INDEX media_asset_expiry_ix ON media_asset (expires_at) WHERE state = 'pending';
CREATE INDEX media_asset_uploaded_by_ix ON media_asset (uploaded_by, created_at);

CREATE TABLE media_variant (
  id          INTEGER PRIMARY KEY,
  asset_id    TEXT    NOT NULL REFERENCES media_asset (id) ON DELETE RESTRICT,
  width       INTEGER NOT NULL,
  format      TEXT    NOT NULL,
  object_key  TEXT    NOT NULL,
  sha256      TEXT    NOT NULL,
  bytes       INTEGER NOT NULL,
  CONSTRAINT media_variant_width_min     CHECK (width BETWEEN 1 AND 12000),
  CONSTRAINT media_variant_format_closed CHECK (format IN ('webp', 'jpeg', 'png')),
  CONSTRAINT media_variant_sha256_length CHECK (length(sha256) = 64),
  CONSTRAINT media_variant_sha256_hex    CHECK (sha256 NOT GLOB '*[^0-9a-f]*'),
  CONSTRAINT media_variant_bytes_min     CHECK (bytes > 0)
) STRICT;
CREATE UNIQUE INDEX media_variant_asset_width_format_uq ON media_variant (asset_id, width, format);

CREATE TABLE media_job (
  id                TEXT    PRIMARY KEY NOT NULL,
  asset_id          TEXT    NOT NULL REFERENCES media_asset (id) ON DELETE RESTRICT,
  status            TEXT    NOT NULL DEFAULT 'queued',
  attempts          INTEGER NOT NULL DEFAULT 0,
  lease_expires_at  INTEGER,
  next_attempt_at   INTEGER NOT NULL,
  bun_version       TEXT,
  settings          TEXT,
  last_error        TEXT,
  created_at        INTEGER NOT NULL,
  finished_at       INTEGER,
  CONSTRAINT media_job_id_uuid        CHECK (length(id) = 36),
  CONSTRAINT media_job_status_closed  CHECK (status IN ('queued', 'leased', 'done', 'failed')),
  CONSTRAINT media_job_attempts_min   CHECK (attempts >= 0),
  CONSTRAINT media_job_settings_json  CHECK (json_valid(settings)),
  CONSTRAINT media_job_created_ms     CHECK (created_at > 0)
) STRICT;
CREATE INDEX media_job_asset_ix ON media_job (asset_id);
CREATE INDEX media_job_claim_ix ON media_job (next_attempt_at, id) WHERE status IN ('queued', 'leased');

CREATE TABLE directory_mosque_media (
  id          INTEGER PRIMARY KEY,
  mosque_id   INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  asset_id    TEXT    NOT NULL REFERENCES media_asset (id) ON DELETE RESTRICT,
  position    INTEGER NOT NULL DEFAULT 0,
  status      TEXT    NOT NULL DEFAULT 'draft',
  created_at  INTEGER NOT NULL,
  CONSTRAINT directory_mosque_media_position_min  CHECK (position >= 0),
  CONSTRAINT directory_mosque_media_status_closed CHECK (status IN ('draft', 'published', 'removed')),
  CONSTRAINT directory_mosque_media_created_ms    CHECK (created_at > 0)
) STRICT;
CREATE UNIQUE INDEX directory_mosque_media_mosque_asset_uq ON directory_mosque_media (mosque_id, asset_id);
CREATE INDEX directory_mosque_media_public_ix ON directory_mosque_media (mosque_id, status, position, id);
CREATE INDEX directory_mosque_media_asset_ix  ON directory_mosque_media (asset_id);

-- ====================================================================================
-- Context: schedule (core)
-- ====================================================================================

CREATE TABLE schedule_time_kind (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT schedule_time_kind_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT schedule_time_kind_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

CREATE TABLE schedule_policy (
  id          TEXT    PRIMARY KEY NOT NULL,
  name        TEXT    NOT NULL,
  parameters  TEXT    NOT NULL,
  created_at  INTEGER NOT NULL,
  CONSTRAINT schedule_policy_parameters_json CHECK (json_valid(parameters)),
  CONSTRAINT schedule_policy_created_ms CHECK (created_at > 0)
) STRICT;

-- Aggregate root. One row per mosque. Every schedule command compares and bumps revision.
CREATE TABLE schedule_mosque_schedule (
  mosque_id   INTEGER PRIMARY KEY NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  revision    INTEGER NOT NULL DEFAULT 1,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  CONSTRAINT schedule_mosque_schedule_revision_min CHECK (revision >= 1),
  CONSTRAINT schedule_mosque_schedule_created_ms   CHECK (created_at > 0),
  CONSTRAINT schedule_mosque_schedule_updated_ms   CHECK (updated_at >= created_at)
) STRICT;

-- A slot is the schedule that starts on one local date. It points to its current revision.
CREATE TABLE schedule_slot (
  id                          TEXT    PRIMARY KEY NOT NULL,
  mosque_id                   INTEGER NOT NULL REFERENCES schedule_mosque_schedule (mosque_id) ON DELETE RESTRICT,
  effective_date              TEXT    NOT NULL,
  effective_date_is_estimate  INTEGER NOT NULL DEFAULT 0,
  end_date                    TEXT,
  status                      TEXT    NOT NULL DEFAULT 'active',
  current_revision_id         INTEGER NOT NULL REFERENCES schedule_revision (id) ON DELETE RESTRICT,
  created_at                  INTEGER NOT NULL,
  updated_at                  INTEGER NOT NULL,
  CONSTRAINT schedule_slot_id_uuid               CHECK (length(id) = 36),
  CONSTRAINT schedule_slot_effective_date_format CHECK (effective_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT schedule_slot_effective_date_valid CHECK (date(effective_date) IS effective_date),
  CONSTRAINT schedule_slot_end_date_format       CHECK (end_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT schedule_slot_end_date_valid       CHECK (date(end_date) IS end_date),
  CONSTRAINT schedule_slot_end_after_start       CHECK (end_date >= effective_date),
  CONSTRAINT schedule_slot_estimate_bool         CHECK (effective_date_is_estimate IN (0, 1)),
  CONSTRAINT schedule_slot_status_closed         CHECK (status IN ('active', 'cancelled')),
  CONSTRAINT schedule_slot_created_ms            CHECK (created_at > 0),
  CONSTRAINT schedule_slot_updated_ms            CHECK (updated_at >= created_at)
) STRICT;
CREATE UNIQUE INDEX schedule_slot_mosque_date_uq ON schedule_slot (mosque_id, effective_date);
CREATE INDEX schedule_slot_current_revision_ix ON schedule_slot (current_revision_id);

-- A revision is permanent. A correction or a cancellation adds a revision; it never edits one.
-- slot_id is checked at commit, so a command can insert the revision before its slot.
CREATE TABLE schedule_revision (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  slot_id          TEXT    NOT NULL REFERENCES schedule_slot (id) ON DELETE RESTRICT DEFERRABLE INITIALLY DEFERRED,
  kind             TEXT    NOT NULL DEFAULT 'times',
  predecessor_id   INTEGER REFERENCES schedule_revision (id) ON DELETE RESTRICT,
  end_date         TEXT,
  author_actor_id  TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  reason           TEXT,
  origin           TEXT    NOT NULL DEFAULT 'command',
  recorded_at      INTEGER,
  CONSTRAINT schedule_revision_kind_closed     CHECK (kind IN ('times', 'cancellation')),
  CONSTRAINT schedule_revision_origin_closed   CHECK (origin IN ('command', 'import')),
  CONSTRAINT schedule_revision_end_date_format CHECK (end_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT schedule_revision_end_date_valid CHECK (date(end_date) IS end_date),
  CONSTRAINT schedule_revision_recorded_known  CHECK (origin = 'import' OR recorded_at IS NOT NULL),
  CONSTRAINT schedule_revision_recorded_ms     CHECK (recorded_at > 0)
) STRICT;
CREATE INDEX schedule_revision_slot_ix        ON schedule_revision (slot_id, id);
CREATE INDEX schedule_revision_predecessor_ix ON schedule_revision (predecessor_id);
CREATE INDEX schedule_revision_author_actor_id_ix ON schedule_revision (author_actor_id);

-- One row per known time. A missing row means the time is not known (spec section 8.3).
-- ordinal allows a second jamaat of the same kind without a schema change.
CREATE TABLE schedule_revision_time (
  id           INTEGER PRIMARY KEY,
  revision_id  INTEGER NOT NULL REFERENCES schedule_revision (id) ON DELETE RESTRICT,
  kind         TEXT    NOT NULL REFERENCES schedule_time_kind (code) ON DELETE RESTRICT,
  ordinal      INTEGER NOT NULL DEFAULT 1,
  minute       INTEGER NOT NULL,
  day_offset   INTEGER NOT NULL DEFAULT 0,
  CONSTRAINT schedule_revision_time_ordinal_min   CHECK (ordinal >= 1),
  CONSTRAINT schedule_revision_time_minute_range  CHECK (minute BETWEEN 0 AND 1439),
  CONSTRAINT schedule_revision_time_day_offset    CHECK (day_offset IN (0, 1))
) STRICT;
CREATE UNIQUE INDEX schedule_revision_time_revision_kind_ordinal_uq
  ON schedule_revision_time (revision_id, kind, ordinal);
CREATE INDEX schedule_revision_time_kind_ix ON schedule_revision_time (kind);

-- Validation keeps a high-water mark for each mosque and one row for each date that failed.
-- It does not keep one row for each valid date. See database-design.md section 8.
CREATE TABLE schedule_validation_state (
  mosque_id          INTEGER PRIMARY KEY NOT NULL REFERENCES schedule_mosque_schedule (mosque_id) ON DELETE RESTRICT,
  policy_id          TEXT    NOT NULL REFERENCES schedule_policy (id) ON DELETE RESTRICT,
  validated_through  TEXT,
  last_validated_at  INTEGER,
  CONSTRAINT schedule_validation_state_through_format CHECK (validated_through GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT schedule_validation_state_through_valid CHECK (date(validated_through) IS validated_through)
) STRICT;
CREATE INDEX schedule_validation_state_policy_id_ix ON schedule_validation_state (policy_id);

CREATE TABLE schedule_validation_issue (
  id           INTEGER PRIMARY KEY,
  revision_id  INTEGER NOT NULL REFERENCES schedule_revision (id) ON DELETE RESTRICT,
  local_date   TEXT    NOT NULL,
  policy_id    TEXT    NOT NULL REFERENCES schedule_policy (id) ON DELETE RESTRICT,
  result       TEXT    NOT NULL,
  detail       TEXT,
  found_at     INTEGER NOT NULL,
  resolved_at  INTEGER,
  resolved_by  TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  CONSTRAINT schedule_validation_issue_date_format   CHECK (local_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT schedule_validation_issue_date_valid   CHECK (date(local_date) IS local_date),
  CONSTRAINT schedule_validation_issue_result_closed CHECK (result IN ('invalid', 'unknown')),
  CONSTRAINT schedule_validation_issue_found_ms      CHECK (found_at > 0)
) STRICT;
CREATE UNIQUE INDEX schedule_validation_issue_revision_date_policy_uq
  ON schedule_validation_issue (revision_id, local_date, policy_id);
CREATE INDEX schedule_validation_issue_open_ix ON schedule_validation_issue (found_at, id) WHERE resolved_at IS NULL;
CREATE INDEX schedule_validation_issue_resolved_by_ix ON schedule_validation_issue (resolved_by);
CREATE INDEX schedule_validation_issue_policy_id_ix ON schedule_validation_issue (policy_id);

-- A super admin can accept a failed validation for at most 14 days (spec section 8.3).
CREATE TABLE schedule_exception (
  id           TEXT    PRIMARY KEY NOT NULL,
  mosque_id    INTEGER NOT NULL REFERENCES schedule_mosque_schedule (mosque_id) ON DELETE RESTRICT,
  starts_on    TEXT    NOT NULL,
  ends_on      TEXT    NOT NULL,
  reason       TEXT    NOT NULL,
  approved_by  TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  approved_at  INTEGER NOT NULL,
  revoked_at   INTEGER,
  CONSTRAINT schedule_exception_id_uuid       CHECK (length(id) = 36),
  CONSTRAINT schedule_exception_starts_format CHECK (starts_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT schedule_exception_starts_valid CHECK (date(starts_on) IS starts_on),
  CONSTRAINT schedule_exception_ends_format   CHECK (ends_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT schedule_exception_ends_valid   CHECK (date(ends_on) IS ends_on),
  CONSTRAINT schedule_exception_ends_after_start CHECK (ends_on >= starts_on),
  CONSTRAINT schedule_exception_max_14_days   CHECK (julianday(ends_on) - julianday(starts_on) <= 13),
  CONSTRAINT schedule_exception_reason_not_blank CHECK (length(trim(reason)) > 0),
  CONSTRAINT schedule_exception_approved_ms   CHECK (approved_at > 0)
) STRICT;
CREATE INDEX schedule_exception_mosque_ix ON schedule_exception (mosque_id, starts_on);
CREATE INDEX schedule_exception_approved_by_ix ON schedule_exception (approved_by);

-- The activation job compares the effective schedule with this record (spec section 8.4).
CREATE TABLE schedule_publication (
  mosque_id           INTEGER PRIMARY KEY NOT NULL REFERENCES schedule_mosque_schedule (mosque_id) ON DELETE RESTRICT,
  published_identity  TEXT    NOT NULL,
  published_at        INTEGER NOT NULL,
  CONSTRAINT schedule_publication_published_ms CHECK (published_at > 0)
) STRICT;

-- ====================================================================================
-- Context: season (core)
-- ====================================================================================

CREATE TABLE season_program_kind (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT season_program_kind_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT season_program_kind_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

-- A season is the period of one program kind in one Hijri year. It replaces the three show_*
-- toggles. Dates differ by country, so a row may name a country. A row without a country is
-- the default for every country that has no row of its own.
CREATE TABLE season_season (
  id          TEXT    PRIMARY KEY NOT NULL,
  kind        TEXT    NOT NULL REFERENCES season_program_kind (code) ON DELETE RESTRICT,
  hijri_year  INTEGER NOT NULL,
  country_code TEXT,
  starts_on   TEXT,
  ends_on     TEXT,
  is_visible  INTEGER NOT NULL DEFAULT 0,
  updated_by  TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revision    INTEGER NOT NULL DEFAULT 1,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  CONSTRAINT season_season_id_uuid          CHECK (length(id) = 36),
  CONSTRAINT season_season_hijri_range      CHECK (hijri_year BETWEEN 1300 AND 1999),
  CONSTRAINT season_season_country_length   CHECK (length(country_code) = 2),
  CONSTRAINT season_season_country_upper    CHECK (country_code = upper(country_code)),
  CONSTRAINT season_season_starts_format    CHECK (starts_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT season_season_starts_valid    CHECK (date(starts_on) IS starts_on),
  CONSTRAINT season_season_ends_format      CHECK (ends_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT season_season_ends_valid      CHECK (date(ends_on) IS ends_on),
  CONSTRAINT season_season_ends_after_start CHECK (ends_on >= starts_on),
  CONSTRAINT season_season_visible_bool     CHECK (is_visible IN (0, 1)),
  CONSTRAINT season_season_revision_min     CHECK (revision >= 1),
  CONSTRAINT season_season_created_ms       CHECK (created_at > 0),
  CONSTRAINT season_season_updated_ms       CHECK (updated_at >= created_at)
) STRICT;
CREATE UNIQUE INDEX season_season_default_uq
  ON season_season (kind, hijri_year) WHERE country_code IS NULL;
CREATE UNIQUE INDEX season_season_country_uq
  ON season_season (kind, hijri_year, country_code) WHERE country_code IS NOT NULL;
CREATE INDEX season_season_updated_by_ix ON season_season (updated_by);
CREATE INDEX season_season_kind_ix ON season_season (kind);

-- A program is one mosque's plan for one season. An imported program has no year until review.
CREATE TABLE season_program (
  id            TEXT    PRIMARY KEY NOT NULL,
  mosque_id     INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  kind          TEXT    NOT NULL REFERENCES season_program_kind (code) ON DELETE RESTRICT,
  hijri_year    INTEGER,
  starts_on     TEXT,
  ends_on       TEXT,
  status        TEXT    NOT NULL DEFAULT 'unconfirmed',
  confirmed_by  TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  confirmed_at  INTEGER,
  revision      INTEGER NOT NULL DEFAULT 1,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  CONSTRAINT season_program_id_uuid          CHECK (length(id) = 36),
  CONSTRAINT season_program_hijri_range      CHECK (hijri_year BETWEEN 1300 AND 1999),
  CONSTRAINT season_program_starts_format    CHECK (starts_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT season_program_starts_valid    CHECK (date(starts_on) IS starts_on),
  CONSTRAINT season_program_ends_format      CHECK (ends_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT season_program_ends_valid      CHECK (date(ends_on) IS ends_on),
  CONSTRAINT season_program_ends_after_start CHECK (ends_on >= starts_on),
  CONSTRAINT season_program_status_closed    CHECK (status IN ('unconfirmed', 'confirmed', 'withdrawn')),
  CONSTRAINT season_program_confirmed_complete CHECK (status <> 'confirmed' OR (hijri_year IS NOT NULL AND starts_on IS NOT NULL AND confirmed_at IS NOT NULL)),
  CONSTRAINT season_program_revision_min     CHECK (revision >= 1),
  CONSTRAINT season_program_created_ms       CHECK (created_at > 0),
  CONSTRAINT season_program_updated_ms       CHECK (updated_at >= created_at)
) STRICT;
CREATE UNIQUE INDEX season_program_known_year_uq
  ON season_program (mosque_id, kind, hijri_year) WHERE hijri_year IS NOT NULL;
CREATE UNIQUE INDEX season_program_unknown_year_uq
  ON season_program (mosque_id, kind) WHERE hijri_year IS NULL;
CREATE INDEX season_program_kind_ix ON season_program (kind, hijri_year, status);
CREATE INDEX season_program_confirmed_by_ix ON season_program (confirmed_by);
CREATE INDEX season_program_mosque_id_ix ON season_program (mosque_id);

CREATE TABLE season_session_kind (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT season_session_kind_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT season_session_kind_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

CREATE TABLE season_program_session (
  id            TEXT    PRIMARY KEY NOT NULL,
  program_id    TEXT    NOT NULL REFERENCES season_program (id) ON DELETE RESTRICT,
  kind          TEXT    NOT NULL REFERENCES season_session_kind (code) ON DELETE RESTRICT,
  ordinal       INTEGER NOT NULL DEFAULT 1,
  minute        INTEGER,
  day_offset    INTEGER NOT NULL DEFAULT 0,
  location      TEXT,
  rakats        INTEGER,
  khatam_night  INTEGER,
  start_night   INTEGER,
  note          TEXT,
  CONSTRAINT season_program_session_id_uuid       CHECK (length(id) = 36),
  CONSTRAINT season_program_session_ordinal_min   CHECK (ordinal >= 1),
  CONSTRAINT season_program_session_minute_range  CHECK (minute BETWEEN 0 AND 1439),
  CONSTRAINT season_program_session_day_offset    CHECK (day_offset IN (0, 1)),
  CONSTRAINT season_program_session_rakats_min    CHECK (rakats BETWEEN 1 AND 100),
  CONSTRAINT season_program_session_khatam_range  CHECK (khatam_night BETWEEN 1 AND 30),
  CONSTRAINT season_program_session_start_range   CHECK (start_night BETWEEN 1 AND 30)
) STRICT;
CREATE UNIQUE INDEX season_program_session_program_kind_ordinal_uq
  ON season_program_session (program_id, kind, ordinal);
CREATE INDEX season_program_session_kind_ix ON season_program_session (kind);

CREATE TABLE season_session_person (
  id          INTEGER PRIMARY KEY,
  session_id  TEXT    NOT NULL REFERENCES season_program_session (id) ON DELETE RESTRICT,
  ordinal     INTEGER NOT NULL DEFAULT 1,
  name        TEXT    NOT NULL,
  details     TEXT,
  CONSTRAINT season_session_person_ordinal_min    CHECK (ordinal >= 1),
  CONSTRAINT season_session_person_name_not_blank CHECK (length(trim(name)) > 0)
) STRICT;
CREATE UNIQUE INDEX season_session_person_session_ordinal_uq ON season_session_person (session_id, ordinal);

-- ====================================================================================
-- Context: stewardship (supporting)
-- ====================================================================================

CREATE TABLE stewardship_request (
  id             TEXT    PRIMARY KEY NOT NULL,
  mosque_id      INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  actor_id       TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  reason         TEXT    NOT NULL,
  involvement    TEXT,
  status         TEXT    NOT NULL DEFAULT 'pending',
  decided_by     TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  decided_at     INTEGER,
  decision_note  TEXT,
  revision       INTEGER NOT NULL DEFAULT 1,
  created_at     INTEGER NOT NULL,
  updated_at     INTEGER NOT NULL,
  CONSTRAINT stewardship_request_id_uuid          CHECK (length(id) = 36),
  CONSTRAINT stewardship_request_reason_not_blank CHECK (length(trim(reason)) > 0),
  CONSTRAINT stewardship_request_status_closed    CHECK (status IN ('pending', 'approved', 'rejected', 'withdrawn')),
  CONSTRAINT stewardship_request_pending_undecided CHECK (status <> 'pending' OR decided_at IS NULL),
  CONSTRAINT stewardship_request_revision_min     CHECK (revision >= 1),
  CONSTRAINT stewardship_request_created_ms       CHECK (created_at > 0),
  CONSTRAINT stewardship_request_updated_ms       CHECK (updated_at >= created_at)
) STRICT;
CREATE UNIQUE INDEX stewardship_request_one_pending_uq
  ON stewardship_request (actor_id, mosque_id) WHERE status = 'pending';
CREATE INDEX stewardship_request_actor_ix   ON stewardship_request (actor_id, created_at);
CREATE INDEX stewardship_request_mosque_ix  ON stewardship_request (mosque_id, created_at);
CREATE INDEX stewardship_request_pending_ix ON stewardship_request (created_at, id) WHERE status = 'pending';
CREATE INDEX stewardship_request_decided_by_ix ON stewardship_request (decided_by);

-- A grant is never deleted. Removal sets revoked_at, so the history stays.
CREATE TABLE stewardship_grant (
  id          TEXT    PRIMARY KEY NOT NULL,
  actor_id    TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  mosque_id   INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  request_id  TEXT    REFERENCES stewardship_request (id) ON DELETE RESTRICT,
  granted_by  TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  granted_at  INTEGER,
  revoked_by  TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revoked_at  INTEGER,
  CONSTRAINT stewardship_grant_id_uuid       CHECK (length(id) = 36),
  CONSTRAINT stewardship_grant_granted_ms    CHECK (granted_at > 0),
  CONSTRAINT stewardship_grant_revoked_after CHECK (revoked_at >= granted_at)
) STRICT;
CREATE UNIQUE INDEX stewardship_grant_one_active_uq
  ON stewardship_grant (actor_id, mosque_id) WHERE revoked_at IS NULL;
CREATE INDEX stewardship_grant_mosque_active_ix ON stewardship_grant (mosque_id, actor_id) WHERE revoked_at IS NULL;
CREATE INDEX stewardship_grant_actor_ix   ON stewardship_grant (actor_id);
CREATE INDEX stewardship_grant_mosque_ix  ON stewardship_grant (mosque_id);
CREATE INDEX stewardship_grant_request_ix ON stewardship_grant (request_id);
CREATE INDEX stewardship_grant_revoked_by_ix ON stewardship_grant (revoked_by);
CREATE INDEX stewardship_grant_granted_by_ix ON stewardship_grant (granted_by);

-- ====================================================================================
-- Context: community (supporting)
-- ====================================================================================

CREATE TABLE community_follow (
  id          INTEGER PRIMARY KEY,
  actor_id    TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  mosque_id   INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  created_at  INTEGER NOT NULL,
  CONSTRAINT community_follow_created_ms CHECK (created_at > 0)
) STRICT;
CREATE UNIQUE INDEX community_follow_actor_mosque_uq ON community_follow (actor_id, mosque_id);
CREATE INDEX community_follow_mosque_actor_ix ON community_follow (mosque_id, actor_id);

CREATE TABLE community_review (
  id                   TEXT    PRIMARY KEY NOT NULL,
  mosque_id            INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  actor_id             TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  benefited_by_jamaat  INTEGER NOT NULL,
  comment              TEXT,
  comment_locale       TEXT    REFERENCES platform_locale (code) ON DELETE RESTRICT,
  status               TEXT    NOT NULL DEFAULT 'pending',
  decided_by           TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  decided_at           INTEGER,
  revision             INTEGER NOT NULL DEFAULT 1,
  created_at           INTEGER NOT NULL,
  updated_at           INTEGER NOT NULL,
  CONSTRAINT community_review_id_uuid        CHECK (length(id) = 36),
  CONSTRAINT community_review_benefited_bool CHECK (benefited_by_jamaat IN (0, 1)),
  CONSTRAINT community_review_status_closed  CHECK (status IN ('pending', 'published', 'rejected', 'removed')),
  CONSTRAINT community_review_revision_min   CHECK (revision >= 1),
  CONSTRAINT community_review_created_ms     CHECK (created_at > 0),
  CONSTRAINT community_review_updated_ms     CHECK (updated_at >= created_at)
) STRICT;
CREATE UNIQUE INDEX community_review_actor_mosque_uq ON community_review (actor_id, mosque_id);
CREATE INDEX community_review_public_ix  ON community_review (mosque_id, status, created_at DESC, id);
CREATE INDEX community_review_pending_ix ON community_review (created_at, id) WHERE status = 'pending';
CREATE INDEX community_review_comment_locale_ix ON community_review (comment_locale);
CREATE INDEX community_review_decided_by_ix ON community_review (decided_by);

CREATE TABLE community_event (
  id           TEXT    PRIMARY KEY NOT NULL,
  mosque_id    INTEGER NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  title        TEXT    NOT NULL,
  description  TEXT,
  locale       TEXT    REFERENCES platform_locale (code) ON DELETE RESTRICT,
  starts_at    INTEGER NOT NULL,
  ends_at      INTEGER,
  status       TEXT    NOT NULL DEFAULT 'published',
  created_by   TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revision     INTEGER NOT NULL DEFAULT 1,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL,
  CONSTRAINT community_event_id_uuid         CHECK (length(id) = 36),
  CONSTRAINT community_event_title_not_blank CHECK (length(trim(title)) > 0),
  CONSTRAINT community_event_starts_ms       CHECK (starts_at > 0),
  CONSTRAINT community_event_ends_after      CHECK (ends_at >= starts_at),
  CONSTRAINT community_event_status_closed   CHECK (status IN ('published', 'cancelled', 'removed')),
  CONSTRAINT community_event_revision_min    CHECK (revision >= 1),
  CONSTRAINT community_event_created_ms      CHECK (created_at > 0),
  CONSTRAINT community_event_updated_ms      CHECK (updated_at >= created_at)
) STRICT;
CREATE INDEX community_event_mosque_ix   ON community_event (mosque_id, status, starts_at, id);
CREATE INDEX community_event_upcoming_ix ON community_event (status, starts_at, id);
CREATE INDEX community_event_locale_ix   ON community_event (locale);
CREATE INDEX community_event_created_by_ix ON community_event (created_by);

CREATE TABLE community_event_translation (
  id           INTEGER PRIMARY KEY,
  event_id     TEXT    NOT NULL REFERENCES community_event (id) ON DELETE RESTRICT,
  locale       TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  title        TEXT    NOT NULL,
  description  TEXT,
  CONSTRAINT community_event_translation_title_not_blank CHECK (length(trim(title)) > 0)
) STRICT;
CREATE UNIQUE INDEX community_event_translation_event_locale_uq ON community_event_translation (event_id, locale);
CREATE INDEX community_event_translation_locale_ix ON community_event_translation (locale);

-- ====================================================================================
-- Context: platform (generic)
-- ====================================================================================

-- Permanent. Written in the same transaction as the change (spec section 6).
-- It holds no profile content, so erasing an account never needs to change it.
CREATE TABLE platform_audit_log (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  occurred_at    INTEGER NOT NULL,
  actor_id       TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  channel        TEXT    NOT NULL,
  client_id      TEXT    REFERENCES mcp_client (client_id) ON DELETE RESTRICT,
  action         TEXT    NOT NULL,
  resource_type  TEXT    NOT NULL,
  resource_id    TEXT    NOT NULL,
  old_revision   INTEGER,
  new_revision   INTEGER,
  request_id     TEXT    NOT NULL,
  CONSTRAINT platform_audit_log_occurred_ms    CHECK (occurred_at > 0),
  CONSTRAINT platform_audit_log_channel_closed CHECK (channel IN ('web', 'mobile', 'mcp', 'system', 'import')),
  CONSTRAINT platform_audit_log_mcp_client     CHECK (channel <> 'mcp' OR client_id IS NOT NULL),
  CONSTRAINT platform_audit_log_action_format  CHECK (action GLOB '[a-z]*.[a-z]*')
) STRICT;
CREATE INDEX platform_audit_log_resource_ix ON platform_audit_log (resource_type, resource_id, id);
CREATE INDEX platform_audit_log_actor_ix    ON platform_audit_log (actor_id, id);
CREATE INDEX platform_audit_log_request_ix  ON platform_audit_log (request_id);
CREATE INDEX platform_audit_log_client_ix   ON platform_audit_log (client_id);

CREATE TABLE platform_domain_event (
  position         INTEGER PRIMARY KEY AUTOINCREMENT,
  id               TEXT    NOT NULL,
  aggregate_type   TEXT    NOT NULL,
  aggregate_id     TEXT    NOT NULL,
  sequence         INTEGER NOT NULL,
  type             TEXT    NOT NULL,
  payload_version  INTEGER NOT NULL DEFAULT 1,
  payload          TEXT    NOT NULL,
  occurred_at      INTEGER NOT NULL,
  CONSTRAINT platform_domain_event_id_uuid        CHECK (length(id) = 36),
  CONSTRAINT platform_domain_event_sequence_min   CHECK (sequence >= 1),
  CONSTRAINT platform_domain_event_type_format    CHECK (type GLOB '[a-z]*.[a-z]*'),
  CONSTRAINT platform_domain_event_version_min    CHECK (payload_version >= 1),
  CONSTRAINT platform_domain_event_payload_json   CHECK (json_valid(payload)),
  CONSTRAINT platform_domain_event_occurred_ms    CHECK (occurred_at > 0)
) STRICT;
CREATE UNIQUE INDEX platform_domain_event_id_uq ON platform_domain_event (id);
CREATE UNIQUE INDEX platform_domain_event_aggregate_sequence_uq
  ON platform_domain_event (aggregate_type, aggregate_id, sequence);

CREATE TABLE platform_event_consumer (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT platform_event_consumer_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT platform_event_consumer_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

CREATE TABLE platform_event_delivery (
  id                INTEGER PRIMARY KEY,
  event_position    INTEGER NOT NULL REFERENCES platform_domain_event (position) ON DELETE RESTRICT,
  consumer          TEXT    NOT NULL REFERENCES platform_event_consumer (code) ON DELETE RESTRICT,
  status            TEXT    NOT NULL DEFAULT 'pending',
  attempts          INTEGER NOT NULL DEFAULT 0,
  lease_expires_at  INTEGER,
  next_attempt_at   INTEGER NOT NULL,
  last_error        TEXT,
  updated_at        INTEGER NOT NULL,
  CONSTRAINT platform_event_delivery_status_closed CHECK (status IN ('pending', 'leased', 'done', 'dead')),
  CONSTRAINT platform_event_delivery_attempts_min  CHECK (attempts >= 0),
  CONSTRAINT platform_event_delivery_updated_ms    CHECK (updated_at > 0)
) STRICT;
CREATE UNIQUE INDEX platform_event_delivery_event_consumer_uq ON platform_event_delivery (event_position, consumer);
CREATE INDEX platform_event_delivery_claim_ix ON platform_event_delivery (consumer, next_attempt_at, id) WHERE status IN ('pending', 'leased');
CREATE INDEX platform_event_delivery_dead_ix  ON platform_event_delivery (consumer, id) WHERE status = 'dead';
CREATE INDEX platform_event_delivery_done_ix  ON platform_event_delivery (updated_at) WHERE status = 'done';
CREATE INDEX platform_event_delivery_consumer_ix ON platform_event_delivery (consumer);

CREATE TABLE platform_consumer_position (
  id              INTEGER PRIMARY KEY,
  consumer        TEXT    NOT NULL REFERENCES platform_event_consumer (code) ON DELETE RESTRICT,
  aggregate_type  TEXT    NOT NULL,
  aggregate_id    TEXT    NOT NULL,
  last_sequence   INTEGER NOT NULL,
  CONSTRAINT platform_consumer_position_sequence_min CHECK (last_sequence >= 0)
) STRICT;
CREATE UNIQUE INDEX platform_consumer_position_consumer_aggregate_uq
  ON platform_consumer_position (consumer, aggregate_type, aggregate_id);

CREATE TABLE platform_idempotency_record (
  id               INTEGER PRIMARY KEY,
  actor_id         TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  operation        TEXT    NOT NULL,
  key              TEXT    NOT NULL,
  request_hash     TEXT    NOT NULL,
  response_status  INTEGER NOT NULL,
  response_body    TEXT,
  created_at       INTEGER NOT NULL,
  expires_at       INTEGER NOT NULL,
  CONSTRAINT platform_idempotency_record_key_length CHECK (length(key) BETWEEN 1 AND 255),
  CONSTRAINT platform_idempotency_record_status_http CHECK (response_status BETWEEN 100 AND 599),
  CONSTRAINT platform_idempotency_record_created_ms CHECK (created_at > 0),
  CONSTRAINT platform_idempotency_record_expires_after CHECK (expires_at > created_at)
) STRICT;
CREATE UNIQUE INDEX platform_idempotency_record_actor_operation_key_uq
  ON platform_idempotency_record (actor_id, operation, key);
CREATE INDEX platform_idempotency_record_expiry_ix ON platform_idempotency_record (expires_at);

-- One row for each database history. A restore inserts a new epoch (spec section 11.3).
CREATE TABLE platform_feed_epoch (
  epoch       TEXT    PRIMARY KEY NOT NULL,
  started_at  INTEGER NOT NULL,
  reason      TEXT    NOT NULL,
  CONSTRAINT platform_feed_epoch_started_ms CHECK (started_at > 0)
) STRICT;

CREATE TABLE platform_public_change (
  seq              INTEGER PRIMARY KEY AUTOINCREMENT,
  epoch            TEXT    NOT NULL REFERENCES platform_feed_epoch (epoch) ON DELETE RESTRICT,
  resource_type    TEXT    NOT NULL,
  resource_id      TEXT    NOT NULL,
  public_revision  INTEGER NOT NULL,
  operation        TEXT    NOT NULL,
  routes_current   TEXT    NOT NULL DEFAULT '[]',
  routes_previous  TEXT    NOT NULL DEFAULT '[]',
  activation_key   TEXT,
  created_at       INTEGER NOT NULL,
  CONSTRAINT platform_public_change_operation_closed CHECK (operation IN ('upsert', 'remove')),
  CONSTRAINT platform_public_change_routes_current_json  CHECK (json_valid(routes_current)),
  CONSTRAINT platform_public_change_routes_previous_json CHECK (json_valid(routes_previous)),
  CONSTRAINT platform_public_change_created_ms CHECK (created_at > 0)
) STRICT;
CREATE UNIQUE INDEX platform_public_change_activation_key_uq
  ON platform_public_change (activation_key) WHERE activation_key IS NOT NULL;
CREATE INDEX platform_public_change_created_ix ON platform_public_change (created_at);
CREATE INDEX platform_public_change_epoch_ix   ON platform_public_change (epoch);

-- Migration support (the anti-corruption layer for the legacy Supabase data).
CREATE TABLE platform_legacy_id_map (
  id            INTEGER PRIMARY KEY,
  source_table  TEXT    NOT NULL,
  source_id     TEXT    NOT NULL,
  target_table  TEXT    NOT NULL,
  target_id     TEXT    NOT NULL,
  created_at    INTEGER NOT NULL,
  CONSTRAINT platform_legacy_id_map_created_ms CHECK (created_at > 0)
) STRICT;
CREATE UNIQUE INDEX platform_legacy_id_map_source_target_uq
  ON platform_legacy_id_map (source_table, source_id, target_table);
CREATE INDEX platform_legacy_id_map_target_ix ON platform_legacy_id_map (target_table, target_id);

CREATE TABLE platform_etl_quarantine (
  id            INTEGER PRIMARY KEY,
  source_table  TEXT    NOT NULL,
  source_id     TEXT,
  reason        TEXT    NOT NULL,
  payload       TEXT    NOT NULL,
  created_at    INTEGER NOT NULL,
  resolved_at   INTEGER,
  resolution    TEXT,
  CONSTRAINT platform_etl_quarantine_payload_json CHECK (json_valid(payload)),
  CONSTRAINT platform_etl_quarantine_created_ms   CHECK (created_at > 0)
) STRICT;
CREATE INDEX platform_etl_quarantine_open_ix ON platform_etl_quarantine (source_table, id) WHERE resolved_at IS NULL;

-- The migration runner writes one row for each migration it applied. Rows are permanent.
-- checksum is the SHA-256 of the migration file, so a changed old file is detected.
CREATE TABLE platform_schema_migration (
  version     INTEGER PRIMARY KEY,
  name        TEXT    NOT NULL,
  checksum    TEXT    NOT NULL,
  applied_at  INTEGER NOT NULL,
  CONSTRAINT platform_schema_migration_version_min     CHECK (version >= 1),
  CONSTRAINT platform_schema_migration_name_not_blank  CHECK (length(trim(name)) > 0),
  CONSTRAINT platform_schema_migration_checksum_length CHECK (length(checksum) = 64),
  CONSTRAINT platform_schema_migration_checksum_hex    CHECK (checksum NOT GLOB '*[^0-9a-f]*'),
  CONSTRAINT platform_schema_migration_applied_ms      CHECK (applied_at > 0)
) STRICT;

-- The additive-only policy keeps unused columns. This table records which ones are unused.
CREATE TABLE platform_schema_deprecation (
  id             INTEGER PRIMARY KEY,
  table_name     TEXT    NOT NULL,
  column_name    TEXT,
  deprecated_at  INTEGER NOT NULL,
  reason         TEXT    NOT NULL,
  replaced_by    TEXT,
  CONSTRAINT platform_schema_deprecation_deprecated_ms CHECK (deprecated_at > 0)
) STRICT;


-- ====================================================================================
-- Context: access (attribute-based access control)
-- ====================================================================================
-- A decision takes a subject (the actor), a resource, an action and the environment.
-- Each is described by attributes. A policy permits or denies a set of actions when all its
-- conditions hold. A role is one subject attribute (platform_role), so role-based access is a
-- special case. database-design.md explains the decision rule and where each attribute comes
-- from. The decision itself is the Verus-verified decide_exec in core/src/abac.rs.

-- What kinds of thing can be protected. One row for each aggregate, plus 'platform'.
CREATE TABLE access_resource_type (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT access_resource_type_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT access_resource_type_code_chars CHECK (code NOT GLOB '*[^a-z0-9_.]*')
) STRICT;

-- One action for each command and each protected read.
CREATE TABLE access_action (
  code           TEXT    PRIMARY KEY NOT NULL,
  resource_type  TEXT    NOT NULL REFERENCES access_resource_type (code) ON DELETE RESTRICT,
  label          TEXT    NOT NULL,
  retired_at     INTEGER,
  account_required INTEGER,
  CONSTRAINT access_action_account_required_bool CHECK (account_required IN (0, 1)),
  CONSTRAINT access_action_code_start  CHECK (code GLOB '[a-z]*'),
  CONSTRAINT access_action_code_chars  CHECK (code NOT GLOB '*[^a-z0-9_.]*'),
  CONSTRAINT access_action_code_dotted CHECK (code GLOB '*.*.*')
) STRICT;
CREATE INDEX access_action_resource_type_ix ON access_action (resource_type);

-- holder: whose attribute it is. value_type: the type of every value.
-- source: 'assigned' = rows of access_subject_attribute or access_resource_attribute;
--         'derived'  = read from domain tables by a query that database-design.md lists;
--         'supplied' = given by the application for each request (from authentication or the
--                      transport, never from the request body).
CREATE TABLE access_attribute (
  code        TEXT    PRIMARY KEY NOT NULL,
  holder      TEXT    NOT NULL,
  value_type  TEXT    NOT NULL,
  source      TEXT    NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT access_attribute_code_start        CHECK (code GLOB '[a-z]*'),
  CONSTRAINT access_attribute_code_chars        CHECK (code NOT GLOB '*[^a-z0-9_]*'),
  CONSTRAINT access_attribute_holder_closed     CHECK (holder IN ('subject', 'resource', 'action', 'environment')),
  CONSTRAINT access_attribute_value_type_closed CHECK (value_type IN ('text', 'integer')),
  CONSTRAINT access_attribute_source_closed     CHECK (source IN ('assigned', 'derived', 'supplied'))
) STRICT;

-- One row gives one actor one value of one assigned subject attribute. Never deleted.
-- Only revoked_at and revoked_by may change. The type of value is checked by the trigger
-- access_subject_attribute_type_check against the attribute's value_type. A CHECK on typeof(value)
-- was removed: RC/DC showed that the trigger always refuses a wrong type first, so it decided nothing.
CREATE TABLE access_subject_attribute (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  actor_id     TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  attribute    TEXT    NOT NULL REFERENCES access_attribute (code) ON DELETE RESTRICT,
  value        ANY     NOT NULL,
  valid_from   INTEGER,
  valid_until  INTEGER,
  granted_by   TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  granted_at   INTEGER NOT NULL,
  revoked_by   TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revoked_at   INTEGER,
  reason       TEXT    NOT NULL,
  CONSTRAINT access_subject_attribute_valid_from_ms   CHECK (valid_from > 0),
  CONSTRAINT access_subject_attribute_valid_window    CHECK (valid_until > valid_from),
  CONSTRAINT access_subject_attribute_granted_ms      CHECK (granted_at > 0),
  CONSTRAINT access_subject_attribute_revoked_after   CHECK (revoked_at >= granted_at),
  CONSTRAINT access_subject_attribute_revoked_by_pair CHECK ((revoked_at IS NULL) = (revoked_by IS NULL)),
  CONSTRAINT access_subject_attribute_reason_not_blank CHECK (length(trim(reason)) > 0)
) STRICT;
CREATE UNIQUE INDEX access_subject_attribute_one_active_uq
  ON access_subject_attribute (actor_id, attribute, value) WHERE revoked_at IS NULL;
CREATE INDEX access_subject_attribute_actor_ix      ON access_subject_attribute (actor_id, attribute);
CREATE INDEX access_subject_attribute_attribute_ix  ON access_subject_attribute (attribute);
CREATE INDEX access_subject_attribute_granted_by_ix ON access_subject_attribute (granted_by);
CREATE INDEX access_subject_attribute_revoked_by_ix ON access_subject_attribute (revoked_by);

-- The same for a resource, for attributes that no domain column holds.
CREATE TABLE access_resource_attribute (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  resource_type  TEXT    NOT NULL REFERENCES access_resource_type (code) ON DELETE RESTRICT,
  resource_id    TEXT    NOT NULL,
  attribute      TEXT    NOT NULL REFERENCES access_attribute (code) ON DELETE RESTRICT,
  value          ANY     NOT NULL,
  valid_from     INTEGER,
  valid_until    INTEGER,
  granted_by     TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  granted_at     INTEGER NOT NULL,
  revoked_by     TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revoked_at     INTEGER,
  reason         TEXT    NOT NULL,
  CONSTRAINT access_resource_attribute_resource_id_length CHECK (length(resource_id) BETWEEN 1 AND 255),
  CONSTRAINT access_resource_attribute_valid_from_ms   CHECK (valid_from > 0),
  CONSTRAINT access_resource_attribute_valid_window    CHECK (valid_until > valid_from),
  CONSTRAINT access_resource_attribute_granted_ms      CHECK (granted_at > 0),
  CONSTRAINT access_resource_attribute_revoked_after   CHECK (revoked_at >= granted_at),
  CONSTRAINT access_resource_attribute_revoked_by_pair CHECK ((revoked_at IS NULL) = (revoked_by IS NULL)),
  CONSTRAINT access_resource_attribute_reason_not_blank CHECK (length(trim(reason)) > 0)
) STRICT;
CREATE UNIQUE INDEX access_resource_attribute_one_active_uq
  ON access_resource_attribute (resource_type, resource_id, attribute, value) WHERE revoked_at IS NULL;
CREATE INDEX access_resource_attribute_resource_ix   ON access_resource_attribute (resource_type, resource_id, attribute);
CREATE INDEX access_resource_attribute_attribute_ix  ON access_resource_attribute (attribute);
CREATE INDEX access_resource_attribute_granted_by_ix ON access_resource_attribute (granted_by);
CREATE INDEX access_resource_attribute_revoked_by_ix ON access_resource_attribute (revoked_by);

-- A policy row is permanent. To change a policy, insert a new version and retire the old one.
-- created_by is NULL for a policy that a migration inserted.
CREATE TABLE access_policy (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  code           TEXT    NOT NULL,
  version        INTEGER NOT NULL,
  effect         TEXT    NOT NULL,
  all_actions    INTEGER NOT NULL DEFAULT 0,
  description    TEXT    NOT NULL,
  valid_from     INTEGER,
  valid_until    INTEGER,
  supersedes_id  INTEGER REFERENCES access_policy (id) ON DELETE RESTRICT,
  created_by     TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  created_at     INTEGER NOT NULL,
  CONSTRAINT access_policy_code_start          CHECK (code GLOB '[a-z]*'),
  CONSTRAINT access_policy_code_chars          CHECK (code NOT GLOB '*[^a-z0-9_.]*'),
  CONSTRAINT access_policy_version_min         CHECK (version >= 1),
  CONSTRAINT access_policy_effect_closed       CHECK (effect IN ('permit', 'deny')),
  CONSTRAINT access_policy_all_actions_bool    CHECK (all_actions IN (0, 1)),
  CONSTRAINT access_policy_description_not_blank CHECK (length(trim(description)) > 0),
  CONSTRAINT access_policy_valid_from_ms       CHECK (valid_from > 0),
  CONSTRAINT access_policy_valid_window        CHECK (valid_until > valid_from),
  CONSTRAINT access_policy_created_ms          CHECK (created_at > 0)
) STRICT;
CREATE UNIQUE INDEX access_policy_code_version_uq ON access_policy (code, version);
CREATE INDEX access_policy_supersedes_ix ON access_policy (supersedes_id);
CREATE INDEX access_policy_created_by_ix ON access_policy (created_by);

-- The actions a policy covers, when all_actions is 0. Permanent.
CREATE TABLE access_policy_action (
  id         INTEGER PRIMARY KEY,
  policy_id  INTEGER NOT NULL REFERENCES access_policy (id) ON DELETE RESTRICT,
  action     TEXT    NOT NULL REFERENCES access_action (code) ON DELETE RESTRICT
) STRICT;
CREATE UNIQUE INDEX access_policy_action_policy_action_uq ON access_policy_action (policy_id, action);
CREATE INDEX access_policy_action_action_ix ON access_policy_action (action);

-- The conditions of a policy, joined by AND. OR is written as several policies. Permanent.
-- The right side is another attribute, or a value, or nothing for 'present' and 'absent':
-- exactly one of the three holds. RC/DC showed that two separate CHECKs for this rule refuse each
-- other's test rows, so the rule is one CHECK.
CREATE TABLE access_policy_condition (
  id               INTEGER PRIMARY KEY,
  policy_id        INTEGER NOT NULL REFERENCES access_policy (id) ON DELETE RESTRICT,
  position         INTEGER NOT NULL,
  left_attribute   TEXT    NOT NULL REFERENCES access_attribute (code) ON DELETE RESTRICT,
  operator         TEXT    NOT NULL,
  right_attribute  TEXT    REFERENCES access_attribute (code) ON DELETE RESTRICT,
  right_value      ANY,
  CONSTRAINT access_policy_condition_position_min     CHECK (position >= 0),
  CONSTRAINT access_policy_condition_operator_closed  CHECK (operator IN ('eq', 'ne', 'lt', 'le', 'gt', 'ge', 'present', 'absent')),
  CONSTRAINT access_policy_condition_right_shape      CHECK ((operator IN ('present', 'absent')) + (right_attribute IS NOT NULL) + (right_value IS NOT NULL) = 1)
) STRICT;
CREATE UNIQUE INDEX access_policy_condition_policy_position_uq ON access_policy_condition (policy_id, position);
CREATE INDEX access_policy_condition_left_ix  ON access_policy_condition (left_attribute);
CREATE INDEX access_policy_condition_right_ix ON access_policy_condition (right_attribute);

-- Retiring a policy is a row here. Append-only.
CREATE TABLE access_policy_retirement (
  policy_id   INTEGER PRIMARY KEY REFERENCES access_policy (id) ON DELETE RESTRICT,
  retired_at  INTEGER NOT NULL,
  retired_by  TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  reason      TEXT    NOT NULL,
  CONSTRAINT access_policy_retirement_retired_ms      CHECK (retired_at > 0),
  CONSTRAINT access_policy_retirement_reason_not_blank CHECK (length(trim(reason)) > 0)
) STRICT;
CREATE INDEX access_policy_retirement_retired_by_ix ON access_policy_retirement (retired_by);

-- One row for each decision worth keeping. Append-only; old rows leave by the retention rule
-- in database-design.md. actor_id is NULL for a guest. The decision is permit exactly when the
-- reason is 'permit_policy', so it is not stored twice.
CREATE TABLE access_decision_log (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  occurred_at    INTEGER NOT NULL,
  actor_id       TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  action         TEXT    NOT NULL REFERENCES access_action (code) ON DELETE RESTRICT,
  resource_type  TEXT    NOT NULL REFERENCES access_resource_type (code) ON DELETE RESTRICT,
  resource_id    TEXT,
  reason         TEXT    NOT NULL,
  policy_id      INTEGER REFERENCES access_policy (id) ON DELETE RESTRICT,
  request_id     TEXT    NOT NULL,
  CONSTRAINT access_decision_log_occurred_ms     CHECK (occurred_at > 0),
  CONSTRAINT access_decision_log_reason_closed   CHECK (reason IN ('permit_policy', 'deny_policy', 'no_policy')),
  CONSTRAINT access_decision_log_policy_named    CHECK ((reason IS 'no_policy') = (policy_id IS NULL))
) STRICT;
CREATE INDEX access_decision_log_actor_ix         ON access_decision_log (actor_id, id);
CREATE INDEX access_decision_log_action_ix        ON access_decision_log (action);
CREATE INDEX access_decision_log_resource_type_ix ON access_decision_log (resource_type, resource_id);
CREATE INDEX access_decision_log_policy_ix        ON access_decision_log (policy_id);
CREATE INDEX access_decision_log_occurred_ix      ON access_decision_log (occurred_at);

-- ====================================================================================
-- Context: mcp (Model Context Protocol)
-- ====================================================================================
-- Read against the specification pages on 2026-11-28 (versions 2026-07-28 and 2025-11-25).
-- database-design.md maps each protocol item to the table that stores it.

-- Protocol versions this server accepts. A machine code that no person reads: no _label.
CREATE TABLE mcp_protocol_version (
  code        TEXT    PRIMARY KEY NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT mcp_protocol_version_code_format CHECK (code GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]')
) STRICT;

-- One row for each client identity the server has seen. client_id can be a URL (a Client ID
-- Metadata Document). Never deleted; a client is blocked with blocked_at.
CREATE TABLE mcp_client (
  id                   INTEGER PRIMARY KEY AUTOINCREMENT,
  client_id            TEXT    NOT NULL,
  registration         TEXT    NOT NULL,
  name                 TEXT,
  metadata_url         TEXT,
  metadata_json        TEXT,
  metadata_fetched_at  INTEGER,
  first_seen_at        INTEGER NOT NULL,
  blocked_at           INTEGER,
  blocked_reason       TEXT,
  CONSTRAINT mcp_client_client_id_length   CHECK (length(client_id) BETWEEN 1 AND 2048),
  CONSTRAINT mcp_client_registration_closed CHECK (registration IN ('metadata_document', 'pre_registered', 'dynamic')),
  CONSTRAINT mcp_client_name_not_blank     CHECK (length(trim(name)) > 0),
  CONSTRAINT mcp_client_metadata_json      CHECK (json_valid(metadata_json)),
  CONSTRAINT mcp_client_fetched_ms         CHECK (metadata_fetched_at > 0),
  CONSTRAINT mcp_client_first_seen_ms      CHECK (first_seen_at > 0),
  CONSTRAINT mcp_client_blocked_after      CHECK (blocked_at >= first_seen_at)
) STRICT;
CREATE UNIQUE INDEX mcp_client_client_id_uq ON mcp_client (client_id);

-- A scope, as a consent screen shows it, and the actions it covers.
CREATE TABLE mcp_scope (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT mcp_scope_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT mcp_scope_code_chars CHECK (code NOT GLOB '*[^a-z0-9_.:]*')
) STRICT;

CREATE TABLE mcp_scope_action (
  id          INTEGER PRIMARY KEY,
  scope       TEXT    NOT NULL REFERENCES mcp_scope (code) ON DELETE RESTRICT,
  action      TEXT    NOT NULL REFERENCES access_action (code) ON DELETE RESTRICT,
  retired_at  INTEGER
) STRICT;
CREATE UNIQUE INDEX mcp_scope_action_scope_action_uq ON mcp_scope_action (scope, action);
CREATE INDEX mcp_scope_action_action_ix ON mcp_scope_action (action);

-- The consent of one actor to one client, for one resource (the token audience). Never
-- deleted; only revoked_at and revoked_by may change.
CREATE TABLE mcp_grant (
  id          TEXT    PRIMARY KEY NOT NULL,
  client      INTEGER NOT NULL REFERENCES mcp_client (id) ON DELETE RESTRICT,
  actor_id    TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  resource    TEXT    NOT NULL,
  granted_at  INTEGER NOT NULL,
  revoked_by  TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revoked_at  INTEGER,
  CONSTRAINT mcp_grant_id_uuid           CHECK (length(id) = 36),
  CONSTRAINT mcp_grant_resource_length   CHECK (length(resource) BETWEEN 1 AND 2048),
  CONSTRAINT mcp_grant_granted_ms        CHECK (granted_at > 0),
  CONSTRAINT mcp_grant_revoked_after     CHECK (revoked_at >= granted_at)
) STRICT;
CREATE UNIQUE INDEX mcp_grant_one_active_uq ON mcp_grant (client, actor_id, resource) WHERE revoked_at IS NULL;
CREATE INDEX mcp_grant_client_ix     ON mcp_grant (client);
CREATE INDEX mcp_grant_actor_ix      ON mcp_grant (actor_id);
CREATE INDEX mcp_grant_revoked_by_ix ON mcp_grant (revoked_by);

-- The scopes of a grant. A change of scopes is a new grant. Permanent.
CREATE TABLE mcp_grant_scope (
  id        INTEGER PRIMARY KEY,
  grant_id  TEXT    NOT NULL REFERENCES mcp_grant (id) ON DELETE RESTRICT,
  scope     TEXT    NOT NULL REFERENCES mcp_scope (code) ON DELETE RESTRICT
) STRICT;
CREATE UNIQUE INDEX mcp_grant_scope_grant_scope_uq ON mcp_grant_scope (grant_id, scope);
CREATE INDEX mcp_grant_scope_scope_ix ON mcp_grant_scope (scope);

-- Only if this server issues OAuth tokens itself (an open decision). Never the token: only its
-- SHA-256.
CREATE TABLE mcp_token (
  id             TEXT    PRIMARY KEY NOT NULL,
  grant_id       TEXT    NOT NULL REFERENCES mcp_grant (id) ON DELETE RESTRICT,
  kind           TEXT    NOT NULL,
  token_sha256   TEXT    NOT NULL,
  issued_at      INTEGER NOT NULL,
  expires_at     INTEGER NOT NULL,
  revoked_at     INTEGER,
  rotated_from   TEXT    REFERENCES mcp_token (id) ON DELETE RESTRICT,
  CONSTRAINT mcp_token_id_uuid         CHECK (length(id) = 36),
  CONSTRAINT mcp_token_kind_closed     CHECK (kind IN ('access', 'refresh')),
  CONSTRAINT mcp_token_sha256_length   CHECK (length(token_sha256) = 64),
  CONSTRAINT mcp_token_sha256_hex      CHECK (token_sha256 NOT GLOB '*[^0-9a-f]*'),
  CONSTRAINT mcp_token_issued_ms       CHECK (issued_at > 0),
  CONSTRAINT mcp_token_expires_after   CHECK (expires_at > issued_at),
  CONSTRAINT mcp_token_revoked_after   CHECK (revoked_at >= issued_at)
) STRICT;
CREATE UNIQUE INDEX mcp_token_sha256_uq ON mcp_token (token_sha256);
CREATE INDEX mcp_token_grant_ix        ON mcp_token (grant_id);
CREATE INDEX mcp_token_rotated_from_ix ON mcp_token (rotated_from);

-- What the server offers: tools, resources and prompts. Every primitive names the access
-- action that decides who may use it, so a tool call is decided by the same policies as the web.
CREATE TABLE mcp_primitive (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  kind        TEXT    NOT NULL,
  name        TEXT    NOT NULL,
  action      TEXT    NOT NULL REFERENCES access_action (code) ON DELETE RESTRICT,
  retired_at  INTEGER,
  CONSTRAINT mcp_primitive_kind_closed  CHECK (kind IN ('tool', 'resource', 'prompt')),
  CONSTRAINT mcp_primitive_name_length  CHECK (length(name) BETWEEN 1 AND 255)
) STRICT;
CREATE UNIQUE INDEX mcp_primitive_kind_name_uq ON mcp_primitive (kind, name);
CREATE INDEX mcp_primitive_action_ix ON mcp_primitive (action);

CREATE TABLE mcp_primitive_translation (
  id            INTEGER PRIMARY KEY,
  primitive_id  INTEGER NOT NULL REFERENCES mcp_primitive (id) ON DELETE RESTRICT,
  locale        TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  title         TEXT    NOT NULL,
  description   TEXT,
  CONSTRAINT mcp_primitive_translation_title_not_blank CHECK (length(trim(title)) > 0)
) STRICT;
CREATE UNIQUE INDEX mcp_primitive_translation_primitive_locale_uq ON mcp_primitive_translation (primitive_id, locale);
CREATE INDEX mcp_primitive_translation_locale_ix ON mcp_primitive_translation (locale);

-- Kinds of input request a server can return inside InputRequiredResult. A machine code: no _label.
CREATE TABLE mcp_input_kind (
  code        TEXT    PRIMARY KEY NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT mcp_input_kind_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT mcp_input_kind_code_chars CHECK (code NOT GLOB '*[^a-z0-9_/]*')
) STRICT;

-- One row for each request worth keeping. Append-only; old rows leave by the retention rule.
-- client is NULL on the anonymous public endpoint.
CREATE TABLE mcp_call (
  id                INTEGER PRIMARY KEY AUTOINCREMENT,
  occurred_at       INTEGER NOT NULL,
  client            INTEGER REFERENCES mcp_client (id) ON DELETE RESTRICT,
  actor_id          TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  grant_id          TEXT    REFERENCES mcp_grant (id) ON DELETE RESTRICT,
  protocol_version  TEXT    NOT NULL REFERENCES mcp_protocol_version (code) ON DELETE RESTRICT,
  method            TEXT    NOT NULL,
  primitive_id      INTEGER REFERENCES mcp_primitive (id) ON DELETE RESTRICT,
  jsonrpc_id        TEXT,
  outcome           TEXT    NOT NULL,
  error_code        INTEGER,
  audit_log_id      INTEGER REFERENCES platform_audit_log (id) ON DELETE RESTRICT,
  task_id           TEXT    REFERENCES mcp_task (id) ON DELETE RESTRICT,
  CONSTRAINT mcp_call_occurred_ms    CHECK (occurred_at > 0),
  CONSTRAINT mcp_call_method_start   CHECK (method GLOB '[a-z]*'),
  CONSTRAINT mcp_call_method_chars   CHECK (method NOT GLOB '*[^A-Za-z0-9_/]*'),
  CONSTRAINT mcp_call_outcome_closed CHECK (outcome IN ('result', 'error', 'input_required', 'task'))
) STRICT;
CREATE INDEX mcp_call_client_ix    ON mcp_call (client, id);
CREATE INDEX mcp_call_actor_ix     ON mcp_call (actor_id, id);
CREATE INDEX mcp_call_grant_ix     ON mcp_call (grant_id);
CREATE INDEX mcp_call_version_ix   ON mcp_call (protocol_version);
CREATE INDEX mcp_call_primitive_ix ON mcp_call (primitive_id);
CREATE INDEX mcp_call_audit_ix     ON mcp_call (audit_log_id);
CREATE INDEX mcp_call_task_ix      ON mcp_call (task_id);
CREATE INDEX mcp_call_occurred_ix  ON mcp_call (occurred_at);

-- One row for each input the server asked for and waits on (Elicitation). It is bound to one
-- client and one actor, taken from the authorization credentials. input_key is the key of the
-- request in the inputRequests map. origin_sha256 is the SHA-256 of the original method and
-- arguments, so a retry is matched to its request. A request that left 'pending' never changes
-- status again. response_content is stored only when a command needs it.
CREATE TABLE mcp_input_request (
  id                TEXT    PRIMARY KEY NOT NULL,
  call_id           INTEGER NOT NULL REFERENCES mcp_call (id) ON DELETE RESTRICT,
  task_id           TEXT    REFERENCES mcp_task (id) ON DELETE RESTRICT,
  client            INTEGER NOT NULL REFERENCES mcp_client (id) ON DELETE RESTRICT,
  actor_id          TEXT    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  input_key         TEXT    NOT NULL,
  kind              TEXT    NOT NULL REFERENCES mcp_input_kind (code) ON DELETE RESTRICT,
  mode              TEXT    NOT NULL,
  locale            TEXT    REFERENCES platform_locale (code) ON DELETE RESTRICT,
  message           TEXT    NOT NULL,
  requested_schema  TEXT,
  url               TEXT,
  origin_sha256     TEXT    NOT NULL,
  status            TEXT    NOT NULL DEFAULT 'pending',
  response_content  TEXT,
  created_at        INTEGER NOT NULL,
  expires_at        INTEGER NOT NULL,
  responded_at      INTEGER,
  url_opened_by     TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  CONSTRAINT mcp_input_request_id_uuid           CHECK (length(id) = 36),
  CONSTRAINT mcp_input_request_key_length        CHECK (length(input_key) BETWEEN 1 AND 255),
  CONSTRAINT mcp_input_request_mode_closed       CHECK (mode IN ('form', 'url')),
  CONSTRAINT mcp_input_request_message_not_blank CHECK (length(trim(message)) > 0),
  CONSTRAINT mcp_input_request_schema_json       CHECK (json_valid(requested_schema)),
  CONSTRAINT mcp_input_request_form_has_schema   CHECK ((mode IS 'form') = (requested_schema IS NOT NULL)),
  CONSTRAINT mcp_input_request_url_has_url       CHECK ((mode IS 'url') = (url IS NOT NULL)),
  CONSTRAINT mcp_input_request_url_scheme        CHECK (url GLOB 'http*://*'),
  CONSTRAINT mcp_input_request_origin_length     CHECK (length(origin_sha256) = 64),
  CONSTRAINT mcp_input_request_origin_sha256_hex CHECK (origin_sha256 NOT GLOB '*[^0-9a-f]*'),
  CONSTRAINT mcp_input_request_status_closed     CHECK (status IN ('pending', 'accepted', 'declined', 'cancelled', 'expired')),
  CONSTRAINT mcp_input_request_response_json     CHECK (json_valid(response_content)),
  CONSTRAINT mcp_input_request_created_ms        CHECK (created_at > 0),
  CONSTRAINT mcp_input_request_expires_after     CHECK (expires_at > created_at),
  CONSTRAINT mcp_input_request_responded_after   CHECK (responded_at >= created_at),
  CONSTRAINT mcp_input_request_pending_unanswered CHECK (status <> 'pending' OR responded_at IS NULL),
  CONSTRAINT mcp_input_request_opened_by_actor   CHECK (url_opened_by = actor_id)
) STRICT;
CREATE UNIQUE INDEX mcp_input_request_call_key_uq ON mcp_input_request (call_id, input_key);
CREATE INDEX mcp_input_request_task_ix      ON mcp_input_request (task_id);
CREATE INDEX mcp_input_request_client_ix    ON mcp_input_request (client);
CREATE INDEX mcp_input_request_actor_ix     ON mcp_input_request (actor_id, status);
CREATE INDEX mcp_input_request_kind_ix      ON mcp_input_request (kind);
CREATE INDEX mcp_input_request_locale_ix    ON mcp_input_request (locale);
CREATE INDEX mcp_input_request_opened_by_ix ON mcp_input_request (url_opened_by);
CREATE INDEX mcp_input_request_expiry_ix    ON mcp_input_request (expires_at) WHERE status = 'pending';

-- A task (the Tasks extension, io.modelcontextprotocol/tasks). It is stored before the response
-- that names it is sent. A task in a final state never changes status again.
CREATE TABLE mcp_task (
  id                TEXT    PRIMARY KEY NOT NULL,
  client            INTEGER NOT NULL REFERENCES mcp_client (id) ON DELETE RESTRICT,
  actor_id          TEXT    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  grant_id          TEXT    REFERENCES mcp_grant (id) ON DELETE RESTRICT,
  call_id           INTEGER NOT NULL REFERENCES mcp_call (id) ON DELETE RESTRICT,
  status            TEXT    NOT NULL DEFAULT 'working',
  status_message    TEXT,
  ttl_ms            INTEGER,
  poll_interval_ms  INTEGER,
  result_json       TEXT,
  error_code        INTEGER,
  error_message     TEXT,
  revision          INTEGER NOT NULL DEFAULT 1,
  created_at        INTEGER NOT NULL,
  updated_at        INTEGER NOT NULL,
  expires_at        INTEGER,
  CONSTRAINT mcp_task_id_length     CHECK (length(id) BETWEEN 1 AND 255),
  CONSTRAINT mcp_task_status_closed CHECK (status IN ('working', 'input_required', 'completed', 'failed', 'cancelled')),
  CONSTRAINT mcp_task_ttl_min       CHECK (ttl_ms >= 1),
  CONSTRAINT mcp_task_poll_min      CHECK (poll_interval_ms >= 1),
  CONSTRAINT mcp_task_result_json   CHECK (json_valid(result_json)),
  CONSTRAINT mcp_task_revision_min  CHECK (revision >= 1),
  CONSTRAINT mcp_task_created_ms    CHECK (created_at > 0),
  CONSTRAINT mcp_task_updated_ms    CHECK (updated_at >= created_at),
  CONSTRAINT mcp_task_expires_after CHECK (expires_at > created_at)
) STRICT;
CREATE INDEX mcp_task_client_ix  ON mcp_task (client);
CREATE INDEX mcp_task_actor_ix   ON mcp_task (actor_id, status);
CREATE INDEX mcp_task_grant_ix   ON mcp_task (grant_id);
CREATE INDEX mcp_task_call_ix    ON mcp_task (call_id);
CREATE INDEX mcp_task_expiry_ix  ON mcp_task (expires_at);

-- Labels in every language for the lookups of these two contexts.
CREATE TABLE access_resource_type_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES access_resource_type (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT access_resource_type_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX access_resource_type_label_code_locale_uq ON access_resource_type_label (code, locale);
CREATE INDEX access_resource_type_label_locale_ix ON access_resource_type_label (locale);

CREATE TABLE access_action_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES access_action (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT access_action_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX access_action_label_code_locale_uq ON access_action_label (code, locale);
CREATE INDEX access_action_label_locale_ix ON access_action_label (locale);

CREATE TABLE access_attribute_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES access_attribute (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT access_attribute_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX access_attribute_label_code_locale_uq ON access_attribute_label (code, locale);
CREATE INDEX access_attribute_label_locale_ix ON access_attribute_label (locale);

CREATE TABLE mcp_scope_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES mcp_scope (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT mcp_scope_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX mcp_scope_label_code_locale_uq ON mcp_scope_label (code, locale);
CREATE INDEX mcp_scope_label_locale_ix ON mcp_scope_label (locale);

-- Triggers of the access and mcp contexts.
CREATE TRIGGER access_resource_type_no_delete BEFORE DELETE ON access_resource_type
BEGIN SELECT RAISE(ABORT, 'access_resource_type rows are never deleted; set retired_at'); END;
CREATE TRIGGER access_action_no_delete BEFORE DELETE ON access_action
BEGIN SELECT RAISE(ABORT, 'access_action rows are never deleted; set retired_at'); END;
CREATE TRIGGER access_attribute_no_delete BEFORE DELETE ON access_attribute
BEGIN SELECT RAISE(ABORT, 'access_attribute rows are never deleted; set retired_at'); END;

-- The definition of an attribute or an action never changes after insert. The type and kind
-- triggers of the attribute tables check a value against its attribute only at insert, so a
-- changed value_type or holder would leave stored values that no longer match.
-- Only label and retired_at may change.
CREATE TRIGGER access_attribute_fixed BEFORE UPDATE OF code, holder, value_type, source ON access_attribute
BEGIN SELECT RAISE(ABORT, 'only label and retired_at of access_attribute may change'); END;

CREATE TRIGGER access_action_fixed BEFORE UPDATE OF code, resource_type, account_required ON access_action
BEGIN SELECT RAISE(ABORT, 'only label and retired_at of access_action may change'); END;

CREATE TRIGGER access_subject_attribute_no_delete BEFORE DELETE ON access_subject_attribute
BEGIN SELECT RAISE(ABORT, 'access_subject_attribute rows are never deleted; set revoked_at'); END;
CREATE TRIGGER access_subject_attribute_fixed
BEFORE UPDATE OF actor_id, attribute, value, valid_from, valid_until, granted_by, granted_at, reason ON access_subject_attribute
BEGIN SELECT RAISE(ABORT, 'only revoked_at and revoked_by of access_subject_attribute may change'); END;
CREATE TRIGGER access_subject_attribute_kind_check BEFORE INSERT ON access_subject_attribute
WHEN (SELECT holder || '/' || source FROM access_attribute WHERE code = NEW.attribute) IS NOT 'subject/assigned'
BEGIN SELECT RAISE(ABORT, 'access_subject_attribute holds assigned subject attributes only'); END;
CREATE TRIGGER access_subject_attribute_type_check BEFORE INSERT ON access_subject_attribute
WHEN (SELECT value_type FROM access_attribute WHERE code = NEW.attribute) IS NOT typeof(NEW.value)
BEGIN SELECT RAISE(ABORT, 'the value does not have the type of the attribute'); END;

CREATE TRIGGER access_resource_attribute_no_delete BEFORE DELETE ON access_resource_attribute
BEGIN SELECT RAISE(ABORT, 'access_resource_attribute rows are never deleted; set revoked_at'); END;
CREATE TRIGGER access_resource_attribute_fixed
BEFORE UPDATE OF resource_type, resource_id, attribute, value, valid_from, valid_until, granted_by, granted_at, reason ON access_resource_attribute
BEGIN SELECT RAISE(ABORT, 'only revoked_at and revoked_by of access_resource_attribute may change'); END;
CREATE TRIGGER access_resource_attribute_kind_check BEFORE INSERT ON access_resource_attribute
WHEN (SELECT holder || '/' || source FROM access_attribute WHERE code = NEW.attribute) IS NOT 'resource/assigned'
BEGIN SELECT RAISE(ABORT, 'access_resource_attribute holds assigned resource attributes only'); END;
CREATE TRIGGER access_resource_attribute_type_check BEFORE INSERT ON access_resource_attribute
WHEN (SELECT value_type FROM access_attribute WHERE code = NEW.attribute) IS NOT typeof(NEW.value)
BEGIN SELECT RAISE(ABORT, 'the value does not have the type of the attribute'); END;

CREATE TRIGGER access_policy_no_update BEFORE UPDATE ON access_policy
BEGIN SELECT RAISE(ABORT, 'access_policy is permanent; insert a new version'); END;
CREATE TRIGGER access_policy_no_delete BEFORE DELETE ON access_policy
BEGIN SELECT RAISE(ABORT, 'access_policy is permanent; insert a new version'); END;
CREATE TRIGGER access_policy_action_no_update BEFORE UPDATE ON access_policy_action
BEGIN SELECT RAISE(ABORT, 'access_policy_action is permanent'); END;
CREATE TRIGGER access_policy_action_no_delete BEFORE DELETE ON access_policy_action
BEGIN SELECT RAISE(ABORT, 'access_policy_action is permanent'); END;
-- right_value is ANY: it compares with the left attribute, so it has that attribute's type.
-- access_attribute.value_type is fixed after insert, so the type cannot change under the row.
-- A CHECK on typeof(right_value) was removed: with foreign keys on, the left attribute exists,
-- and this trigger refuses every wrong type before a CHECK runs, so the CHECK decided nothing.
CREATE TRIGGER access_policy_condition_type_check BEFORE INSERT ON access_policy_condition
WHEN (SELECT count(*) FROM access_attribute AS a WHERE a.code = NEW.left_attribute
      AND NEW.right_value IS NOT NULL AND a.value_type IS NOT typeof(NEW.right_value)) = 1
BEGIN SELECT RAISE(ABORT, 'right_value does not have the type of the left attribute'); END;
CREATE TRIGGER access_policy_condition_no_update BEFORE UPDATE ON access_policy_condition
BEGIN SELECT RAISE(ABORT, 'access_policy_condition is permanent'); END;
CREATE TRIGGER access_policy_condition_no_delete BEFORE DELETE ON access_policy_condition
BEGIN SELECT RAISE(ABORT, 'access_policy_condition is permanent'); END;
CREATE TRIGGER access_policy_retirement_no_update BEFORE UPDATE ON access_policy_retirement
BEGIN SELECT RAISE(ABORT, 'access_policy_retirement is permanent'); END;
CREATE TRIGGER access_policy_retirement_no_delete BEFORE DELETE ON access_policy_retirement
BEGIN SELECT RAISE(ABORT, 'access_policy_retirement is permanent'); END;
CREATE TRIGGER access_decision_log_no_update BEFORE UPDATE ON access_decision_log
BEGIN SELECT RAISE(ABORT, 'access_decision_log is append-only'); END;

CREATE TRIGGER mcp_protocol_version_no_delete BEFORE DELETE ON mcp_protocol_version
BEGIN SELECT RAISE(ABORT, 'mcp_protocol_version rows are never deleted; set retired_at'); END;
CREATE TRIGGER mcp_client_no_delete BEFORE DELETE ON mcp_client
BEGIN SELECT RAISE(ABORT, 'mcp_client rows are never deleted; set blocked_at'); END;
CREATE TRIGGER mcp_scope_no_delete BEFORE DELETE ON mcp_scope
BEGIN SELECT RAISE(ABORT, 'mcp_scope rows are never deleted; set retired_at'); END;
CREATE TRIGGER mcp_scope_action_no_delete BEFORE DELETE ON mcp_scope_action
BEGIN SELECT RAISE(ABORT, 'mcp_scope_action rows are never deleted; set retired_at'); END;
CREATE TRIGGER mcp_grant_no_delete BEFORE DELETE ON mcp_grant
BEGIN SELECT RAISE(ABORT, 'mcp_grant rows are never deleted; set revoked_at'); END;
CREATE TRIGGER mcp_grant_fixed BEFORE UPDATE OF id, client, actor_id, resource, granted_at ON mcp_grant
BEGIN SELECT RAISE(ABORT, 'only revoked_at and revoked_by of mcp_grant may change'); END;
CREATE TRIGGER mcp_grant_scope_no_update BEFORE UPDATE ON mcp_grant_scope
BEGIN SELECT RAISE(ABORT, 'mcp_grant_scope is permanent; a change of scopes is a new grant'); END;
CREATE TRIGGER mcp_grant_scope_no_delete BEFORE DELETE ON mcp_grant_scope
BEGIN SELECT RAISE(ABORT, 'mcp_grant_scope is permanent; a change of scopes is a new grant'); END;
CREATE TRIGGER mcp_token_fixed BEFORE UPDATE OF id, grant_id, kind, token_sha256, issued_at, expires_at, rotated_from ON mcp_token
BEGIN SELECT RAISE(ABORT, 'only revoked_at of mcp_token may change'); END;
CREATE TRIGGER mcp_primitive_no_delete BEFORE DELETE ON mcp_primitive
BEGIN SELECT RAISE(ABORT, 'mcp_primitive rows are never deleted; set retired_at'); END;
CREATE TRIGGER mcp_primitive_fixed BEFORE UPDATE OF kind, name, action ON mcp_primitive
BEGIN SELECT RAISE(ABORT, 'a primitive keeps its kind, name and action; retire it and add a new one'); END;
CREATE TRIGGER mcp_input_kind_no_delete BEFORE DELETE ON mcp_input_kind
BEGIN SELECT RAISE(ABORT, 'mcp_input_kind rows are never deleted; set retired_at'); END;
CREATE TRIGGER mcp_call_no_update BEFORE UPDATE ON mcp_call
BEGIN SELECT RAISE(ABORT, 'mcp_call is append-only'); END;
CREATE TRIGGER mcp_input_request_bound BEFORE UPDATE OF id, call_id, client, actor_id, input_key, kind, mode, origin_sha256 ON mcp_input_request
BEGIN SELECT RAISE(ABORT, 'an input request stays bound to its call, client, actor and origin'); END;
CREATE TRIGGER mcp_task_bound BEFORE UPDATE OF id, client, actor_id, grant_id, call_id ON mcp_task
BEGIN SELECT RAISE(ABORT, 'a task stays bound to its client, actor, grant and call'); END;


-- ====================================================================================
-- Lifecycle triggers. The lifecycle rows are permanent. Each status column has two triggers
-- that look its lifecycle up. A status that is not a state of the lifecycle passes both
-- triggers, and the column's status CHECK refuses it: the CHECK says which values exist, the
-- triggers say which moves exist.
-- ====================================================================================

CREATE TRIGGER platform_lifecycle_no_update BEFORE UPDATE ON platform_lifecycle
BEGIN SELECT RAISE(ABORT, 'platform_lifecycle rows are permanent'); END;
CREATE TRIGGER platform_lifecycle_no_delete BEFORE DELETE ON platform_lifecycle
BEGIN SELECT RAISE(ABORT, 'platform_lifecycle rows are permanent'); END;

CREATE TRIGGER platform_lifecycle_state_no_update BEFORE UPDATE ON platform_lifecycle_state
BEGIN SELECT RAISE(ABORT, 'platform_lifecycle_state rows are permanent'); END;
CREATE TRIGGER platform_lifecycle_state_no_delete BEFORE DELETE ON platform_lifecycle_state
BEGIN SELECT RAISE(ABORT, 'platform_lifecycle_state rows are permanent'); END;

CREATE TRIGGER platform_lifecycle_transition_no_update BEFORE UPDATE ON platform_lifecycle_transition
BEGIN SELECT RAISE(ABORT, 'platform_lifecycle_transition rows are permanent'); END;
CREATE TRIGGER platform_lifecycle_transition_no_delete BEFORE DELETE ON platform_lifecycle_transition
BEGIN SELECT RAISE(ABORT, 'platform_lifecycle_transition rows are permanent'); END;

-- No move leaves a final state, now or after any later INSERT.
CREATE TRIGGER platform_lifecycle_transition_from_final BEFORE INSERT ON platform_lifecycle_transition
WHEN (SELECT is_final FROM platform_lifecycle_state WHERE lifecycle = NEW.lifecycle AND state = NEW.from_state) = 1
BEGIN SELECT RAISE(ABORT, 'platform_lifecycle_transition: no move leaves a final state'); END;

CREATE TRIGGER directory_mosque_status_start BEFORE INSERT ON directory_mosque
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'directory_mosque' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'directory_mosque.status: a new row starts in the initial state'); END;
CREATE TRIGGER directory_mosque_status_move BEFORE UPDATE OF status ON directory_mosque
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'directory_mosque' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'directory_mosque' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'directory_mosque.status: this move is not in the lifecycle'); END;

CREATE TRIGGER media_asset_state_start BEFORE INSERT ON media_asset
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'media_asset' AND state = NEW.state) = 0
BEGIN SELECT RAISE(ABORT, 'media_asset.state: a new row starts in the initial state'); END;
CREATE TRIGGER media_asset_state_move BEFORE UPDATE OF state ON media_asset
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'media_asset' AND s.state = NEW.state
      AND s.state IS NOT OLD.state AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'media_asset' AND t.from_state = OLD.state AND t.to_state = NEW.state)) = 1
BEGIN SELECT RAISE(ABORT, 'media_asset.state: this move is not in the lifecycle'); END;

CREATE TRIGGER media_job_status_start BEFORE INSERT ON media_job
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'media_job' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'media_job.status: a new row starts in the initial state'); END;
CREATE TRIGGER media_job_status_move BEFORE UPDATE OF status ON media_job
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'media_job' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'media_job' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'media_job.status: this move is not in the lifecycle'); END;

CREATE TRIGGER directory_mosque_media_status_start BEFORE INSERT ON directory_mosque_media
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'directory_mosque_media' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'directory_mosque_media.status: a new row starts in the initial state'); END;
CREATE TRIGGER directory_mosque_media_status_move BEFORE UPDATE OF status ON directory_mosque_media
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'directory_mosque_media' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'directory_mosque_media' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'directory_mosque_media.status: this move is not in the lifecycle'); END;

CREATE TRIGGER schedule_slot_status_start BEFORE INSERT ON schedule_slot
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'schedule_slot' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'schedule_slot.status: a new row starts in the initial state'); END;
CREATE TRIGGER schedule_slot_status_move BEFORE UPDATE OF status ON schedule_slot
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'schedule_slot' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'schedule_slot' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'schedule_slot.status: this move is not in the lifecycle'); END;

CREATE TRIGGER season_program_status_start BEFORE INSERT ON season_program
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'season_program' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'season_program.status: a new row starts in the initial state'); END;
CREATE TRIGGER season_program_status_move BEFORE UPDATE OF status ON season_program
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'season_program' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'season_program' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'season_program.status: this move is not in the lifecycle'); END;

CREATE TRIGGER stewardship_request_status_start BEFORE INSERT ON stewardship_request
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'stewardship_request' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'stewardship_request.status: a new row starts in the initial state'); END;
CREATE TRIGGER stewardship_request_status_move BEFORE UPDATE OF status ON stewardship_request
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'stewardship_request' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'stewardship_request' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'stewardship_request.status: this move is not in the lifecycle'); END;

CREATE TRIGGER community_review_status_start BEFORE INSERT ON community_review
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'community_review' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'community_review.status: a new row starts in the initial state'); END;
CREATE TRIGGER community_review_status_move BEFORE UPDATE OF status ON community_review
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'community_review' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'community_review' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'community_review.status: this move is not in the lifecycle'); END;

CREATE TRIGGER community_event_status_start BEFORE INSERT ON community_event
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'community_event' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'community_event.status: a new row starts in the initial state'); END;
CREATE TRIGGER community_event_status_move BEFORE UPDATE OF status ON community_event
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'community_event' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'community_event' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'community_event.status: this move is not in the lifecycle'); END;

CREATE TRIGGER platform_event_delivery_status_start BEFORE INSERT ON platform_event_delivery
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'platform_event_delivery' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'platform_event_delivery.status: a new row starts in the initial state'); END;
CREATE TRIGGER platform_event_delivery_status_move BEFORE UPDATE OF status ON platform_event_delivery
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'platform_event_delivery' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'platform_event_delivery' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'platform_event_delivery.status: this move is not in the lifecycle'); END;

CREATE TRIGGER mcp_input_request_status_start BEFORE INSERT ON mcp_input_request
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'mcp_input_request' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'mcp_input_request.status: a new row starts in the initial state'); END;
CREATE TRIGGER mcp_input_request_status_move BEFORE UPDATE OF status ON mcp_input_request
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'mcp_input_request' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'mcp_input_request' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'mcp_input_request.status: this move is not in the lifecycle'); END;

CREATE TRIGGER mcp_task_status_start BEFORE INSERT ON mcp_task
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'mcp_task' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'mcp_task.status: a new row starts in the initial state'); END;
CREATE TRIGGER mcp_task_status_move BEFORE UPDATE OF status ON mcp_task
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'mcp_task' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'mcp_task' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'mcp_task.status: this move is not in the lifecycle'); END;

-- ====================================================================================
-- Lookup labels in every language. The label column of a lookup table is the English fallback.
-- ====================================================================================

CREATE TABLE identity_notification_channel_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES identity_notification_channel (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT identity_notification_channel_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX identity_notification_channel_label_code_locale_uq ON identity_notification_channel_label (code, locale);
CREATE INDEX identity_notification_channel_label_locale_ix ON identity_notification_channel_label (locale);

CREATE TABLE directory_admin_level_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES directory_admin_level (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT directory_admin_level_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX directory_admin_level_label_code_locale_uq ON directory_admin_level_label (code, locale);
CREATE INDEX directory_admin_level_label_locale_ix ON directory_admin_level_label (locale);

CREATE TABLE directory_facility_kind_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES directory_facility_kind (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT directory_facility_kind_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX directory_facility_kind_label_code_locale_uq ON directory_facility_kind_label (code, locale);
CREATE INDEX directory_facility_kind_label_locale_ix ON directory_facility_kind_label (locale);

CREATE TABLE directory_staff_role_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES directory_staff_role (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT directory_staff_role_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX directory_staff_role_label_code_locale_uq ON directory_staff_role_label (code, locale);
CREATE INDEX directory_staff_role_label_locale_ix ON directory_staff_role_label (locale);

CREATE TABLE schedule_time_kind_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES schedule_time_kind (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT schedule_time_kind_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX schedule_time_kind_label_code_locale_uq ON schedule_time_kind_label (code, locale);
CREATE INDEX schedule_time_kind_label_locale_ix ON schedule_time_kind_label (locale);

CREATE TABLE season_program_kind_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES season_program_kind (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT season_program_kind_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX season_program_kind_label_code_locale_uq ON season_program_kind_label (code, locale);
CREATE INDEX season_program_kind_label_locale_ix ON season_program_kind_label (locale);

CREATE TABLE season_session_kind_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES season_session_kind (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT season_session_kind_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX season_session_kind_label_code_locale_uq ON season_session_kind_label (code, locale);
CREATE INDEX season_session_kind_label_locale_ix ON season_session_kind_label (locale);

CREATE TABLE platform_event_consumer_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES platform_event_consumer (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT platform_event_consumer_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX platform_event_consumer_label_code_locale_uq ON platform_event_consumer_label (code, locale);
CREATE INDEX platform_event_consumer_label_locale_ix ON platform_event_consumer_label (locale);

-- ====================================================================================
-- Rules kept in triggers. A trigger can be replaced later without touching its table.
-- ====================================================================================

-- Roots are never hard-deleted. Removal is a status, so identifiers are never reused.
CREATE TRIGGER directory_mosque_no_delete BEFORE DELETE ON directory_mosque
BEGIN SELECT RAISE(ABORT, 'directory_mosque rows are never deleted; set status to removed'); END;

CREATE TRIGGER identity_actor_no_delete BEFORE DELETE ON identity_actor
BEGIN SELECT RAISE(ABORT, 'identity_actor rows are never deleted; set erased_at'); END;

CREATE TRIGGER schedule_mosque_schedule_no_delete BEFORE DELETE ON schedule_mosque_schedule
BEGIN SELECT RAISE(ABORT, 'schedule_mosque_schedule rows are never deleted'); END;

CREATE TRIGGER stewardship_grant_no_delete BEFORE DELETE ON stewardship_grant
BEGIN SELECT RAISE(ABORT, 'stewardship_grant rows are never deleted; set revoked_at'); END;

-- Permanent records: no update and no delete.
CREATE TRIGGER schedule_revision_no_update BEFORE UPDATE ON schedule_revision
BEGIN SELECT RAISE(ABORT, 'schedule_revision is permanent; add a new revision'); END;
CREATE TRIGGER schedule_revision_no_delete BEFORE DELETE ON schedule_revision
BEGIN SELECT RAISE(ABORT, 'schedule_revision is permanent'); END;

CREATE TRIGGER schedule_revision_time_no_update BEFORE UPDATE ON schedule_revision_time
BEGIN SELECT RAISE(ABORT, 'schedule_revision_time is permanent; add a new revision'); END;
CREATE TRIGGER schedule_revision_time_no_delete BEFORE DELETE ON schedule_revision_time
BEGIN SELECT RAISE(ABORT, 'schedule_revision_time is permanent'); END;

CREATE TRIGGER schedule_policy_no_update BEFORE UPDATE ON schedule_policy
BEGIN SELECT RAISE(ABORT, 'schedule_policy is permanent; add a new policy'); END;
CREATE TRIGGER schedule_policy_no_delete BEFORE DELETE ON schedule_policy
BEGIN SELECT RAISE(ABORT, 'schedule_policy is permanent'); END;

CREATE TRIGGER platform_audit_log_no_update BEFORE UPDATE ON platform_audit_log
BEGIN SELECT RAISE(ABORT, 'platform_audit_log is permanent'); END;
CREATE TRIGGER platform_audit_log_no_delete BEFORE DELETE ON platform_audit_log
BEGIN SELECT RAISE(ABORT, 'platform_audit_log is permanent'); END;

CREATE TRIGGER platform_domain_event_no_update BEFORE UPDATE ON platform_domain_event
BEGIN SELECT RAISE(ABORT, 'platform_domain_event is permanent'); END;
CREATE TRIGGER platform_domain_event_no_delete BEFORE DELETE ON platform_domain_event
BEGIN SELECT RAISE(ABORT, 'platform_domain_event is permanent'); END;

CREATE TRIGGER platform_feed_epoch_no_update BEFORE UPDATE ON platform_feed_epoch
BEGIN SELECT RAISE(ABORT, 'platform_feed_epoch is permanent'); END;
CREATE TRIGGER platform_feed_epoch_no_delete BEFORE DELETE ON platform_feed_epoch
BEGIN SELECT RAISE(ABORT, 'platform_feed_epoch is permanent'); END;

CREATE TRIGGER platform_schema_migration_no_update BEFORE UPDATE ON platform_schema_migration
BEGIN SELECT RAISE(ABORT, 'platform_schema_migration is permanent'); END;
CREATE TRIGGER platform_schema_migration_no_delete BEFORE DELETE ON platform_schema_migration
BEGIN SELECT RAISE(ABORT, 'platform_schema_migration is permanent'); END;

-- Lookup values are never deleted and never renamed. Retire a value with retired_at.
CREATE TRIGGER identity_notification_channel_no_delete BEFORE DELETE ON identity_notification_channel
BEGIN SELECT RAISE(ABORT, 'lookup values are never deleted; set retired_at'); END;
CREATE TRIGGER directory_admin_level_no_delete BEFORE DELETE ON directory_admin_level
BEGIN SELECT RAISE(ABORT, 'lookup values are never deleted; set retired_at'); END;
CREATE TRIGGER directory_facility_kind_no_delete BEFORE DELETE ON directory_facility_kind
BEGIN SELECT RAISE(ABORT, 'lookup values are never deleted; set retired_at'); END;
CREATE TRIGGER directory_staff_role_no_delete BEFORE DELETE ON directory_staff_role
BEGIN SELECT RAISE(ABORT, 'lookup values are never deleted; set retired_at'); END;
CREATE TRIGGER schedule_time_kind_no_delete BEFORE DELETE ON schedule_time_kind
BEGIN SELECT RAISE(ABORT, 'lookup values are never deleted; set retired_at'); END;
CREATE TRIGGER season_program_kind_no_delete BEFORE DELETE ON season_program_kind
BEGIN SELECT RAISE(ABORT, 'lookup values are never deleted; set retired_at'); END;
CREATE TRIGGER season_session_kind_no_delete BEFORE DELETE ON season_session_kind
BEGIN SELECT RAISE(ABORT, 'lookup values are never deleted; set retired_at'); END;
CREATE TRIGGER platform_event_consumer_no_delete BEFORE DELETE ON platform_event_consumer
BEGIN SELECT RAISE(ABORT, 'lookup values are never deleted; set retired_at'); END;
CREATE TRIGGER platform_locale_no_delete BEFORE DELETE ON platform_locale
BEGIN SELECT RAISE(ABORT, 'lookup values are never deleted; set retired_at'); END;

-- A revision must belong to the slot that points to it.
CREATE TRIGGER schedule_slot_revision_belongs_insert BEFORE INSERT ON schedule_slot
WHEN (SELECT slot_id FROM schedule_revision WHERE id = NEW.current_revision_id) IS NOT NEW.id
BEGIN SELECT RAISE(ABORT, 'current_revision_id must be a revision of this slot'); END;

CREATE TRIGGER schedule_slot_revision_belongs BEFORE UPDATE OF current_revision_id ON schedule_slot
WHEN (SELECT slot_id FROM schedule_revision WHERE id = NEW.current_revision_id) IS NOT NEW.id
BEGIN SELECT RAISE(ABORT, 'current_revision_id must be a revision of this slot'); END;

-- ====================================================================================
-- Lookup values for launch. Adding a value later is one INSERT and no schema change.
-- ====================================================================================

INSERT INTO platform_locale (code, label, native_label, direction) VALUES
  ('en', 'English', 'English', 'ltr'),
  ('ar', 'Arabic', 'العربية', 'rtl'),
  ('bn', 'Bangla', 'বাংলা', 'ltr'),
  ('fa', 'Persian', 'فارسی', 'rtl'),
  ('fr', 'French', 'Français', 'ltr'),
  ('hi', 'Hindi', 'हिन्दी', 'ltr'),
  ('id', 'Indonesian', 'Bahasa Indonesia', 'ltr'),
  ('ms', 'Malay', 'Bahasa Melayu', 'ltr'),
  ('tr', 'Turkish', 'Türkçe', 'ltr'),
  ('ur', 'Urdu', 'اردو', 'rtl');

INSERT INTO identity_notification_channel (code, label) VALUES
  ('email', 'Email'), ('whatsapp', 'WhatsApp');

INSERT INTO directory_admin_level (code, label) VALUES
  ('admin1', 'First-level area (state, province, division)'),
  ('admin2', 'Second-level area (district, county)'),
  ('admin3', 'Third-level area (sub-district, municipality)'),
  ('admin4', 'Fourth-level area'),
  ('locality', 'City, town or village');

INSERT INTO directory_facility_kind (code, label) VALUES
  ('female_prayer_area', 'Prayer area for women'),
  ('tajweed_classes', 'Tajweed classes'),
  ('toilet', 'Toilet'),
  ('wudhu', 'Wudhu area');

INSERT INTO directory_staff_role (code, label) VALUES
  ('imam', 'Imam'), ('muazzin', 'Muazzin'), ('khatib', 'Khatib'), ('jummah_khatib', 'Jummah khatib');

INSERT INTO schedule_time_kind (code, label) VALUES
  ('fajr', 'Fajr'), ('dhuhr', 'Dhuhr'), ('asr', 'Asr'), ('maghrib', 'Maghrib'), ('isha', 'Isha'),
  ('jummah', 'Jummah'),
  ('jummah_talk', 'Jummah talk in the local language'),
  ('jummah_khutbah', 'Jummah khutbah');

INSERT INTO season_program_kind (code, label) VALUES
  ('ramadan', 'Ramadan'), ('eid_fitr', 'Eid ul-Fitr'), ('eid_adha', 'Eid ul-Adha');

INSERT INTO season_session_kind (code, label) VALUES
  ('taraweeh', 'Taraweeh'), ('qiyamul_layl', 'Qiyamul layl'), ('eid_jamaat', 'Eid jamaat');

INSERT INTO platform_event_consumer (code, label) VALUES
  ('search', 'Search index');

-- Access control: resource types (the aggregates, plus platform), actions and attributes.
-- Every action is traced to the rewrite spec. The launch policies are in migration 0002.
INSERT INTO access_resource_type (code, label) VALUES
  ('platform', 'Platform'),
  ('identity.profile', 'Profile'),
  ('directory.mosque', 'Mosque'),
  ('schedule.mosque_schedule', 'Mosque schedule'),
  ('season.season', 'Season'),
  ('season.program', 'Seasonal program'),
  ('stewardship.grant', 'Stewardship grant'),
  ('stewardship.request', 'Stewardship request'),
  ('community.follow', 'Follow'),
  ('community.review', 'Review'),
  ('community.event', 'Event'),
  ('media.asset', 'Media asset');

-- account_required: 0 for an action that needs no account, 1 for one that does. A NULL is
-- unknown, and the deny of suspended actors (policy 9 of 0002) then applies to it.
INSERT INTO access_action (code, resource_type, label, account_required) VALUES
  -- Spec 7.2, "Read published public data".
  ('directory.mosque.read_public', 'directory.mosque', 'Read published public data', 0),
  -- Spec 7.2, "Change a profile".
  ('identity.profile.update', 'identity.profile', 'Change a profile', 1),
  -- Spec 7.2, "Follow a mosque"; following and unfollowing.
  ('community.follow.create', 'community.follow', 'Follow a mosque', 1),
  ('community.follow.delete', 'community.follow', 'Stop following a mosque', 1),
  -- Spec 7.2, "Create or edit a review".
  ('community.review.create', 'community.review', 'Create a review', 1),
  ('community.review.update', 'community.review', 'Edit a review', 1),
  -- Spec 7.2, "Create a pending mosque" and "Edit an owned pending mosque".
  ('directory.mosque.create', 'directory.mosque', 'Create a pending mosque', 1),
  ('directory.mosque.update_pending', 'directory.mosque', 'Edit a pending mosque', 1),
  -- Spec 7.2, "Upload draft media". The resource is the mosque the media belongs to.
  ('media.asset.upload_draft', 'directory.mosque', 'Upload draft media', 1),
  -- Spec 7.2, "Edit an approved mosque or schedule".
  ('directory.mosque.update', 'directory.mosque', 'Edit an approved mosque', 1),
  ('schedule.mosque_schedule.update', 'directory.mosque', 'Edit a mosque schedule', 1),
  -- Spec 7.2, "Read private mosque contacts"; spec 7.2 also keeps staff telephone numbers private.
  ('directory.mosque.read_private_contact', 'directory.mosque', 'Read private mosque contacts', 1),
  -- Spec 7.2, "Approve a mosque or review".
  ('directory.mosque.approve', 'directory.mosque', 'Approve a mosque', 1),
  ('community.review.approve', 'community.review', 'Approve a review', 1),
  -- Spec 7.2, "Grant or remove stewardship"; spec 8.1, approving a request creates the grant.
  ('stewardship.grant.create', 'stewardship.grant', 'Grant stewardship', 1),
  ('stewardship.grant.revoke', 'stewardship.grant', 'Remove stewardship', 1),
  -- Spec 7.2, "Change season settings".
  ('season.season.update', 'season.season', 'Change season settings', 1),
  -- Spec 7.1 and 8.1 name stewardship requests; the 7.2 matrix does not permit them.
  ('stewardship.request.create', 'stewardship.request', 'Request stewardship', 1),
  -- Spec 14 names steward editing of events; the 7.2 matrix does not permit it.
  ('community.event.create', 'community.event', 'Create an event', 1),
  ('community.event.update', 'community.event', 'Edit an event', 1);

INSERT INTO access_attribute (code, holder, value_type, source, label) VALUES
  ('actor_id',          'subject',     'text',    'supplied', 'Actor'),
  ('actor_kind',        'subject',     'text',    'derived',  'Kind of actor'),
  ('platform_role',     'subject',     'text',    'assigned', 'Platform role'),
  ('steward_of_mosque', 'subject',     'integer', 'derived',  'Steward of mosque'),
  ('suspended',         'subject',     'integer', 'assigned', 'Suspended'),
  ('verified',          'subject',     'integer', 'supplied', 'Verified account'),
  ('mosque_id',         'resource',    'integer', 'derived',  'Mosque'),
  ('owner_actor_id',    'resource',    'text',    'derived',  'Owner'),
  ('country_code',      'resource',    'text',    'derived',  'Country'),
  ('status',            'resource',    'text',    'derived',  'Status'),
  ('required_scope',    'action',      'text',    'derived',  'Required scope'),
  ('account_required',  'action',      'integer', 'derived',  'Account required'),
  ('channel',           'environment', 'text',    'supplied', 'Channel'),
  ('now_ms',            'environment', 'integer', 'supplied', 'Time'),
  ('token_scope',       'environment', 'text',    'supplied', 'Token scope'),
  ('client_id',         'environment', 'text',    'supplied', 'MCP client');

-- MCP: the protocol versions read on 2026-11-28, the first input kind, and the scopes of the
-- initial tools of spec 13.4 (public search, mosque details, schedules, events, follows, profile).
INSERT INTO mcp_protocol_version (code) VALUES ('2026-07-28'), ('2025-11-25');
INSERT INTO mcp_input_kind (code) VALUES ('elicitation/create');
INSERT INTO mcp_scope (code, label) VALUES
  ('directory:read', 'Read public mosque data'),
  ('community:follow', 'Follow and unfollow mosques'),
  ('identity:profile', 'Change your profile');
INSERT INTO mcp_scope_action (scope, action) VALUES
  ('directory:read', 'directory.mosque.read_public'),
  ('community:follow', 'community.follow.create'),
  ('community:follow', 'community.follow.delete'),
  ('identity:profile', 'identity.profile.update');

-- Lifecycles: one for each status column. Index 0 of each list in core/src/lifecycles.rs is
-- the initial state. The source of each machine is listed in database-design.md.
INSERT INTO platform_lifecycle (code, table_name, column_name) VALUES
  ('directory_mosque', 'directory_mosque', 'status'),
  ('media_asset', 'media_asset', 'state'),
  ('media_job', 'media_job', 'status'),
  ('directory_mosque_media', 'directory_mosque_media', 'status'),
  ('schedule_slot', 'schedule_slot', 'status'),
  ('season_program', 'season_program', 'status'),
  ('stewardship_request', 'stewardship_request', 'status'),
  ('community_review', 'community_review', 'status'),
  ('community_event', 'community_event', 'status'),
  ('platform_event_delivery', 'platform_event_delivery', 'status'),
  ('mcp_input_request', 'mcp_input_request', 'status'),
  ('mcp_task', 'mcp_task', 'status');
INSERT INTO platform_lifecycle_state (id, lifecycle, state, is_initial, is_final, label) VALUES
  (1, 'directory_mosque', 'pending', 1, 0, 'Pending'),
  (2, 'directory_mosque', 'published', 0, 0, 'Published'),
  (3, 'directory_mosque', 'rejected', 0, 1, 'Rejected'),
  (4, 'directory_mosque', 'suppressed', 0, 0, 'Suppressed'),
  (5, 'directory_mosque', 'removed', 0, 1, 'Removed'),
  (6, 'media_asset', 'pending', 1, 0, 'Pending'),
  (7, 'media_asset', 'processing', 0, 0, 'Processing'),
  (8, 'media_asset', 'ready', 0, 1, 'Ready'),
  (9, 'media_asset', 'failed', 0, 1, 'Failed'),
  (10, 'media_job', 'queued', 1, 0, 'Queued'),
  (11, 'media_job', 'leased', 0, 0, 'Leased'),
  (12, 'media_job', 'done', 0, 1, 'Done'),
  (13, 'media_job', 'failed', 0, 1, 'Failed'),
  (14, 'directory_mosque_media', 'draft', 1, 0, 'Draft'),
  (15, 'directory_mosque_media', 'published', 0, 0, 'Published'),
  (16, 'directory_mosque_media', 'removed', 0, 1, 'Removed'),
  (17, 'schedule_slot', 'active', 1, 0, 'Active'),
  (18, 'schedule_slot', 'cancelled', 0, 1, 'Cancelled'),
  (19, 'season_program', 'unconfirmed', 1, 0, 'Unconfirmed'),
  (20, 'season_program', 'confirmed', 0, 0, 'Confirmed'),
  (21, 'season_program', 'withdrawn', 0, 1, 'Withdrawn'),
  (22, 'stewardship_request', 'pending', 1, 0, 'Pending'),
  (23, 'stewardship_request', 'approved', 0, 1, 'Approved'),
  (24, 'stewardship_request', 'rejected', 0, 1, 'Rejected'),
  (25, 'stewardship_request', 'withdrawn', 0, 1, 'Withdrawn'),
  (26, 'community_review', 'pending', 1, 0, 'Pending'),
  (27, 'community_review', 'published', 0, 0, 'Published'),
  (28, 'community_review', 'rejected', 0, 1, 'Rejected'),
  (29, 'community_review', 'removed', 0, 1, 'Removed'),
  (30, 'community_event', 'published', 1, 0, 'Published'),
  (31, 'community_event', 'cancelled', 0, 0, 'Cancelled'),
  (32, 'community_event', 'removed', 0, 1, 'Removed'),
  (33, 'platform_event_delivery', 'pending', 1, 0, 'Pending'),
  (34, 'platform_event_delivery', 'leased', 0, 0, 'Leased'),
  (35, 'platform_event_delivery', 'done', 0, 1, 'Done'),
  (36, 'platform_event_delivery', 'dead', 0, 0, 'Dead'),
  (37, 'mcp_input_request', 'pending', 1, 0, 'Pending'),
  (38, 'mcp_input_request', 'accepted', 0, 1, 'Accepted'),
  (39, 'mcp_input_request', 'declined', 0, 1, 'Declined'),
  (40, 'mcp_input_request', 'cancelled', 0, 1, 'Cancelled'),
  (41, 'mcp_input_request', 'expired', 0, 1, 'Expired'),
  (42, 'mcp_task', 'working', 1, 0, 'Working'),
  (43, 'mcp_task', 'input_required', 0, 0, 'Input required'),
  (44, 'mcp_task', 'completed', 0, 1, 'Completed'),
  (45, 'mcp_task', 'failed', 0, 1, 'Failed'),
  (46, 'mcp_task', 'cancelled', 0, 1, 'Cancelled');
INSERT INTO platform_lifecycle_transition (lifecycle, from_state, event, to_state) VALUES
  ('directory_mosque', 'pending', 'approve', 'published'),
  ('directory_mosque', 'pending', 'reject', 'rejected'),
  ('directory_mosque', 'published', 'suppress', 'suppressed'),
  ('directory_mosque', 'suppressed', 'restore', 'published'),
  ('directory_mosque', 'published', 'remove', 'removed'),
  ('directory_mosque', 'suppressed', 'remove', 'removed'),
  ('media_asset', 'pending', 'start', 'processing'),
  ('media_asset', 'processing', 'finish', 'ready'),
  ('media_asset', 'processing', 'fail', 'failed'),
  ('media_asset', 'pending', 'expire', 'failed'),
  ('media_job', 'queued', 'lease', 'leased'),
  ('media_job', 'leased', 'finish', 'done'),
  ('media_job', 'leased', 'release', 'queued'),
  ('media_job', 'leased', 'fail', 'failed'),
  ('directory_mosque_media', 'draft', 'publish', 'published'),
  ('directory_mosque_media', 'draft', 'remove', 'removed'),
  ('directory_mosque_media', 'published', 'remove', 'removed'),
  ('schedule_slot', 'active', 'cancel', 'cancelled'),
  ('season_program', 'unconfirmed', 'confirm', 'confirmed'),
  ('season_program', 'unconfirmed', 'withdraw', 'withdrawn'),
  ('season_program', 'confirmed', 'withdraw', 'withdrawn'),
  ('stewardship_request', 'pending', 'approve', 'approved'),
  ('stewardship_request', 'pending', 'reject', 'rejected'),
  ('stewardship_request', 'pending', 'withdraw', 'withdrawn'),
  ('community_review', 'pending', 'approve', 'published'),
  ('community_review', 'pending', 'reject', 'rejected'),
  ('community_review', 'published', 'edit', 'pending'),
  ('community_review', 'published', 'remove', 'removed'),
  ('community_review', 'pending', 'remove', 'removed'),
  ('community_event', 'published', 'cancel', 'cancelled'),
  ('community_event', 'published', 'remove', 'removed'),
  ('community_event', 'cancelled', 'remove', 'removed'),
  ('platform_event_delivery', 'pending', 'lease', 'leased'),
  ('platform_event_delivery', 'leased', 'deliver', 'done'),
  ('platform_event_delivery', 'leased', 'retry', 'pending'),
  ('platform_event_delivery', 'leased', 'dead_letter', 'dead'),
  ('platform_event_delivery', 'dead', 'repeat', 'pending'),
  ('mcp_input_request', 'pending', 'accept', 'accepted'),
  ('mcp_input_request', 'pending', 'decline', 'declined'),
  ('mcp_input_request', 'pending', 'cancel', 'cancelled'),
  ('mcp_input_request', 'pending', 'expire', 'expired'),
  ('mcp_task', 'working', 'need_input', 'input_required'),
  ('mcp_task', 'input_required', 'resume', 'working'),
  ('mcp_task', 'working', 'complete', 'completed'),
  ('mcp_task', 'working', 'fail', 'failed'),
  ('mcp_task', 'working', 'cancel', 'cancelled'),
  ('mcp_task', 'input_required', 'fail', 'failed'),
  ('mcp_task', 'input_required', 'cancel', 'cancelled');
