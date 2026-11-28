-- SPDX-License-Identifier: AGPL-3.0-only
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
--   * Every row identity of ours is a UUID version 7 (RFC 9562) stored as a 16-byte BLOB, with
--     three CHECKs: 16 bytes, version 7, variant 10. INTEGER keys remain only for per-cell
--     sequences that nothing outside the cell names, and lookups keep their text codes.
--   * One database per region (a cell). Every cell runs these same files. platform_cell says
--     which region this file is; the migration runner writes it, never a migration.
--   * Better Auth generates its own tables in the same file. Nothing here references them.
--     The provider's user id lives in identity_actor_login, a deletable home-only row; the
--     actor id is ours, so the permanent rows never hold the provider's id.
--   * After erasure no row names the person: own content is deleted, and in a permanent row
--     an actor column is re-pointed (released) to the seeded erased actor.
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
  id          BLOB    PRIMARY KEY NOT NULL,
  kind        TEXT    NOT NULL,
  erased_at   INTEGER,
  CONSTRAINT identity_actor_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT identity_actor_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT identity_actor_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT identity_actor_kind_closed  CHECK (kind IN ('user', 'service', 'system', 'erased')),
  CONSTRAINT identity_actor_erased_ms    CHECK (erased_at > 0)
) STRICT;

-- The tombstone is the id, the kind and erased_at; nothing else about a person stays in this
-- table. Two seeded actors exist in every cell with the same ids: the system actor (seeded rows
-- point at it) and the erased actor (a released column points at it). Neither has a residency
-- row, so no home-only row can name them.

-- When the account was made. Home only, deleted at erasure.
CREATE TABLE identity_actor_account (
  actor_id    BLOB    PRIMARY KEY NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  created_at  INTEGER NOT NULL,
  CONSTRAINT identity_actor_account_created_ms CHECK (created_at > 0)
) STRICT;

-- The sign-in provider's id for an actor. Home only, deleted at erasure.
CREATE TABLE identity_actor_login (
  actor_id    BLOB    PRIMARY KEY NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  provider    TEXT    NOT NULL,
  subject     TEXT    NOT NULL,
  created_at  INTEGER NOT NULL,
  CONSTRAINT identity_actor_login_provider_start CHECK (provider GLOB '[a-z]*'),
  CONSTRAINT identity_actor_login_provider_chars CHECK (provider NOT GLOB '*[^a-z0-9_]*'),
  CONSTRAINT identity_actor_login_subject_length CHECK (length(subject) BETWEEN 1 AND 255),
  CONSTRAINT identity_actor_login_created_ms     CHECK (created_at > 0)
) STRICT;
CREATE UNIQUE INDEX identity_actor_login_provider_subject_uq ON identity_actor_login (provider, subject);

CREATE TABLE identity_profile (
  actor_id      BLOB    PRIMARY KEY NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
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
  actor_id         BLOB    PRIMARY KEY NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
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
  actor_id    BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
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
  id                  BLOB    PRIMARY KEY NOT NULL,
  name                TEXT    NOT NULL,
  address             TEXT,
  admin_area_id       TEXT    REFERENCES directory_admin_area (id) ON DELETE RESTRICT,
  legacy_city         TEXT,
  postal_code         TEXT,
  country_code        TEXT    NOT NULL,
  subdivision         TEXT,
  timezone            TEXT    NOT NULL,
  name_locale         TEXT    REFERENCES platform_locale (code) ON DELETE RESTRICT,
  lat                 REAL,
  lng                 REAL,
  facility_note       TEXT,
  status              TEXT    NOT NULL DEFAULT 'pending',
  submitted_by        BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  decided_by          BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  decided_at          INTEGER,
  content_updated_by  BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  content_updated_at  INTEGER NOT NULL,
  revision            INTEGER NOT NULL DEFAULT 1,
  created_at          INTEGER NOT NULL,
  updated_at          INTEGER NOT NULL,
  CONSTRAINT directory_mosque_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT directory_mosque_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT directory_mosque_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT directory_mosque_subdivision_length CHECK (length(subdivision) BETWEEN 1 AND 3),
  CONSTRAINT directory_mosque_subdivision_chars  CHECK (subdivision NOT GLOB '*[^A-Z0-9]*'),
  CONSTRAINT directory_mosque_name_not_blank  CHECK (length(trim(name)) > 0),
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
  mosque_id  BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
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
  mosque_id     BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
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
  mosque_id       BLOB    PRIMARY KEY NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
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
  mosque_id  BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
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
  id          BLOB    PRIMARY KEY NOT NULL,
  mosque_id   BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  role        TEXT    NOT NULL REFERENCES directory_staff_role (code) ON DELETE RESTRICT,
  name        TEXT    NOT NULL,
  details     TEXT,
  position    INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  CONSTRAINT directory_mosque_staff_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT directory_mosque_staff_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT directory_mosque_staff_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT directory_mosque_staff_name_not_blank CHECK (length(trim(name)) > 0),
  CONSTRAINT directory_mosque_staff_position_min   CHECK (position >= 0),
  CONSTRAINT directory_mosque_staff_created_ms     CHECK (created_at > 0),
  CONSTRAINT directory_mosque_staff_updated_ms     CHECK (updated_at >= created_at)
) STRICT;
CREATE INDEX directory_mosque_staff_mosque_ix ON directory_mosque_staff (mosque_id, position, id);
CREATE INDEX directory_mosque_staff_role_ix   ON directory_mosque_staff (role);

CREATE TABLE directory_mosque_staff_translation (
  id        INTEGER PRIMARY KEY,
  staff_id  BLOB    NOT NULL REFERENCES directory_mosque_staff (id) ON DELETE RESTRICT,
  locale    TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  name      TEXT    NOT NULL,
  details   TEXT,
  CONSTRAINT directory_mosque_staff_translation_name_not_blank CHECK (length(trim(name)) > 0)
) STRICT;
CREATE UNIQUE INDEX directory_mosque_staff_translation_staff_locale_uq ON directory_mosque_staff_translation (staff_id, locale);
CREATE INDEX directory_mosque_staff_translation_locale_ix ON directory_mosque_staff_translation (locale);

CREATE TABLE directory_staff_contact_private (
  staff_id    BLOB    PRIMARY KEY NOT NULL REFERENCES directory_mosque_staff (id) ON DELETE RESTRICT,
  phone       TEXT    NOT NULL,
  updated_at  INTEGER NOT NULL,
  CONSTRAINT directory_staff_contact_private_phone_length CHECK (length(phone) BETWEEN 1 AND 64),
  CONSTRAINT directory_staff_contact_private_updated_ms CHECK (updated_at > 0)
) STRICT;

-- ====================================================================================
-- Context: media (generic)
-- ====================================================================================

CREATE TABLE media_asset (
  id                    BLOB    PRIMARY KEY NOT NULL,
  state                 TEXT    NOT NULL DEFAULT 'pending',
  original_key          TEXT    NOT NULL,
  original_sha256       TEXT,
  original_bytes        INTEGER,
  mime                  TEXT,
  width                 INTEGER,
  height                INTEGER,
  placeholder_data_url  TEXT,
  offsite_verified_at   INTEGER,
  uploaded_by           BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  created_at            INTEGER NOT NULL,
  ready_at              INTEGER,
  expires_at            INTEGER,
  CONSTRAINT media_asset_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT media_asset_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT media_asset_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  asset_id    BLOB    NOT NULL REFERENCES media_asset (id) ON DELETE RESTRICT,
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
  id                BLOB    PRIMARY KEY NOT NULL,
  asset_id          BLOB    NOT NULL REFERENCES media_asset (id) ON DELETE RESTRICT,
  status            TEXT    NOT NULL DEFAULT 'queued',
  attempts          INTEGER NOT NULL DEFAULT 0,
  lease_expires_at  INTEGER,
  next_attempt_at   INTEGER NOT NULL,
  bun_version       TEXT,
  settings          TEXT,
  last_error        TEXT,
  created_at        INTEGER NOT NULL,
  finished_at       INTEGER,
  CONSTRAINT media_job_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT media_job_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT media_job_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT media_job_status_closed  CHECK (status IN ('queued', 'leased', 'done', 'failed')),
  CONSTRAINT media_job_attempts_min   CHECK (attempts >= 0),
  CONSTRAINT media_job_settings_json  CHECK (json_valid(settings)),
  CONSTRAINT media_job_created_ms     CHECK (created_at > 0)
) STRICT;
CREATE INDEX media_job_asset_ix ON media_job (asset_id);
CREATE INDEX media_job_claim_ix ON media_job (next_attempt_at, id) WHERE status IN ('queued', 'leased');

CREATE TABLE directory_mosque_media (
  id          BLOB    PRIMARY KEY NOT NULL,
  mosque_id   BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  asset_id    BLOB    NOT NULL REFERENCES media_asset (id) ON DELETE RESTRICT,
  position    INTEGER NOT NULL DEFAULT 0,
  status      TEXT    NOT NULL DEFAULT 'draft',
  created_at  INTEGER NOT NULL,
  CONSTRAINT directory_mosque_media_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT directory_mosque_media_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT directory_mosque_media_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  mosque_id   BLOB    PRIMARY KEY NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  revision    INTEGER NOT NULL DEFAULT 1,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  CONSTRAINT schedule_mosque_schedule_revision_min CHECK (revision >= 1),
  CONSTRAINT schedule_mosque_schedule_created_ms   CHECK (created_at > 0),
  CONSTRAINT schedule_mosque_schedule_updated_ms   CHECK (updated_at >= created_at)
) STRICT;

-- A slot is the schedule that starts on one local date. It points to its current revision.
CREATE TABLE schedule_slot (
  id                          BLOB    PRIMARY KEY NOT NULL,
  mosque_id                   BLOB    NOT NULL REFERENCES schedule_mosque_schedule (mosque_id) ON DELETE RESTRICT,
  effective_date              TEXT    NOT NULL,
  effective_date_is_estimate  INTEGER NOT NULL DEFAULT 0,
  end_date                    TEXT,
  status                      TEXT    NOT NULL DEFAULT 'active',
  current_revision_id         BLOB    NOT NULL REFERENCES schedule_revision (id) ON DELETE RESTRICT,
  created_at                  INTEGER NOT NULL,
  updated_at                  INTEGER NOT NULL,
  CONSTRAINT schedule_slot_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT schedule_slot_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT schedule_slot_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  seq              INTEGER PRIMARY KEY AUTOINCREMENT,
  id               BLOB    NOT NULL,
  slot_id          BLOB    NOT NULL REFERENCES schedule_slot (id) ON DELETE RESTRICT DEFERRABLE INITIALLY DEFERRED,
  kind             TEXT    NOT NULL DEFAULT 'times',
  predecessor_id   BLOB    REFERENCES schedule_revision (id) ON DELETE RESTRICT,
  end_date         TEXT,
  author_actor_id  BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  origin           TEXT    NOT NULL DEFAULT 'command',
  recorded_at      INTEGER,
  CONSTRAINT schedule_revision_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT schedule_revision_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT schedule_revision_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT schedule_revision_kind_closed     CHECK (kind IN ('times', 'cancellation')),
  CONSTRAINT schedule_revision_origin_closed   CHECK (origin IN ('command', 'import')),
  CONSTRAINT schedule_revision_end_date_format CHECK (end_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT schedule_revision_end_date_valid CHECK (date(end_date) IS end_date),
  CONSTRAINT schedule_revision_recorded_known  CHECK (origin = 'import' OR recorded_at IS NOT NULL),
  CONSTRAINT schedule_revision_recorded_ms     CHECK (recorded_at > 0)
) STRICT;
CREATE UNIQUE INDEX schedule_revision_id_uq   ON schedule_revision (id);
CREATE INDEX schedule_revision_slot_ix        ON schedule_revision (slot_id, seq);
CREATE INDEX schedule_revision_predecessor_ix ON schedule_revision (predecessor_id);
CREATE INDEX schedule_revision_author_actor_id_ix ON schedule_revision (author_actor_id);

-- One row per known time. A missing row means the time is not known (spec section 8.3).
-- ordinal allows a second jamaat of the same kind without a schema change.
-- The author's free-text reason for a revision. Deletable, so erasure can remove it; the
-- revision itself is permanent.
CREATE TABLE schedule_revision_note (
  revision_id  BLOB    PRIMARY KEY NOT NULL REFERENCES schedule_revision (id) ON DELETE RESTRICT,
  reason       TEXT    NOT NULL,
  CONSTRAINT schedule_revision_note_reason_not_blank CHECK (length(trim(reason)) > 0)
) STRICT;

CREATE TABLE schedule_revision_time (
  id           INTEGER PRIMARY KEY,
  revision_id  BLOB    NOT NULL REFERENCES schedule_revision (id) ON DELETE RESTRICT,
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
  mosque_id          BLOB    PRIMARY KEY NOT NULL REFERENCES schedule_mosque_schedule (mosque_id) ON DELETE RESTRICT,
  policy_id          TEXT    NOT NULL REFERENCES schedule_policy (id) ON DELETE RESTRICT,
  validated_through  TEXT,
  last_validated_at  INTEGER,
  CONSTRAINT schedule_validation_state_through_format CHECK (validated_through GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  CONSTRAINT schedule_validation_state_through_valid CHECK (date(validated_through) IS validated_through)
) STRICT;
CREATE INDEX schedule_validation_state_policy_id_ix ON schedule_validation_state (policy_id);

CREATE TABLE schedule_validation_issue (
  id           INTEGER PRIMARY KEY,
  revision_id  BLOB    NOT NULL REFERENCES schedule_revision (id) ON DELETE RESTRICT,
  local_date   TEXT    NOT NULL,
  policy_id    TEXT    NOT NULL REFERENCES schedule_policy (id) ON DELETE RESTRICT,
  result       TEXT    NOT NULL,
  detail       TEXT,
  found_at     INTEGER NOT NULL,
  resolved_at  INTEGER,
  resolved_by  BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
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
  id           BLOB    PRIMARY KEY NOT NULL,
  mosque_id    BLOB    NOT NULL REFERENCES schedule_mosque_schedule (mosque_id) ON DELETE RESTRICT,
  starts_on    TEXT    NOT NULL,
  ends_on      TEXT    NOT NULL,
  reason       TEXT    NOT NULL,
  approved_by  BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  approved_at  INTEGER NOT NULL,
  revoked_at   INTEGER,
  CONSTRAINT schedule_exception_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT schedule_exception_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT schedule_exception_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  mosque_id           BLOB    PRIMARY KEY NOT NULL REFERENCES schedule_mosque_schedule (mosque_id) ON DELETE RESTRICT,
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
  id          BLOB    PRIMARY KEY NOT NULL,
  kind        TEXT    NOT NULL REFERENCES season_program_kind (code) ON DELETE RESTRICT,
  hijri_year  INTEGER NOT NULL,
  country_code TEXT,
  starts_on   TEXT,
  ends_on     TEXT,
  is_visible  INTEGER NOT NULL DEFAULT 0,
  updated_by  BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revision    INTEGER NOT NULL DEFAULT 1,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  CONSTRAINT season_season_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT season_season_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT season_season_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  id            BLOB    PRIMARY KEY NOT NULL,
  mosque_id     BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  kind          TEXT    NOT NULL REFERENCES season_program_kind (code) ON DELETE RESTRICT,
  hijri_year    INTEGER,
  starts_on     TEXT,
  ends_on       TEXT,
  status        TEXT    NOT NULL DEFAULT 'unconfirmed',
  confirmed_by  BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  confirmed_at  INTEGER,
  revision      INTEGER NOT NULL DEFAULT 1,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  CONSTRAINT season_program_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT season_program_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT season_program_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  id            BLOB    PRIMARY KEY NOT NULL,
  program_id    BLOB    NOT NULL REFERENCES season_program (id) ON DELETE RESTRICT,
  kind          TEXT    NOT NULL REFERENCES season_session_kind (code) ON DELETE RESTRICT,
  ordinal       INTEGER NOT NULL DEFAULT 1,
  minute        INTEGER,
  day_offset    INTEGER NOT NULL DEFAULT 0,
  location      TEXT,
  rakats        INTEGER,
  khatam_night  INTEGER,
  start_night   INTEGER,
  note          TEXT,
  CONSTRAINT season_program_session_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT season_program_session_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT season_program_session_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  session_id  BLOB    NOT NULL REFERENCES season_program_session (id) ON DELETE RESTRICT,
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
  id             BLOB    PRIMARY KEY NOT NULL,
  mosque_id      BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  actor_id       BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  status         TEXT    NOT NULL DEFAULT 'pending',
  decided_by     BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  decided_at     INTEGER,
  revision       INTEGER NOT NULL DEFAULT 1,
  created_at     INTEGER NOT NULL,
  updated_at     INTEGER NOT NULL,
  CONSTRAINT stewardship_request_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT stewardship_request_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT stewardship_request_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
-- What the person wrote with a request, and the reviewer's note. Deletable: a grant points
-- at the request, so the request row stays, but these texts go at erasure.
CREATE TABLE stewardship_request_text (
  request_id     BLOB    PRIMARY KEY NOT NULL REFERENCES stewardship_request (id) ON DELETE RESTRICT,
  reason         TEXT    NOT NULL,
  involvement    TEXT,
  decision_note  TEXT,
  CONSTRAINT stewardship_request_text_reason_not_blank CHECK (length(trim(reason)) > 0)
) STRICT;

CREATE TABLE stewardship_grant (
  id          BLOB    PRIMARY KEY NOT NULL,
  actor_id    BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  mosque_id   BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  request_id  BLOB    REFERENCES stewardship_request (id) ON DELETE RESTRICT,
  granted_by  BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  granted_at  INTEGER,
  revoked_by  BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revoked_at  INTEGER,
  CONSTRAINT stewardship_grant_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT stewardship_grant_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT stewardship_grant_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  id          BLOB    PRIMARY KEY NOT NULL,
  actor_id    BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  mosque_id   BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  created_at  INTEGER NOT NULL,
  CONSTRAINT community_follow_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT community_follow_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT community_follow_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT community_follow_created_ms CHECK (created_at > 0)
) STRICT;
CREATE UNIQUE INDEX community_follow_actor_mosque_uq ON community_follow (actor_id, mosque_id);
CREATE INDEX community_follow_mosque_actor_ix ON community_follow (mosque_id, actor_id);

CREATE TABLE community_review (
  id                   BLOB    PRIMARY KEY NOT NULL,
  mosque_id            BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  actor_id             BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  benefited_by_jamaat  INTEGER NOT NULL,
  comment              TEXT,
  comment_locale       TEXT    REFERENCES platform_locale (code) ON DELETE RESTRICT,
  status               TEXT    NOT NULL DEFAULT 'pending',
  decided_by           BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  decided_at           INTEGER,
  revision             INTEGER NOT NULL DEFAULT 1,
  created_at           INTEGER NOT NULL,
  updated_at           INTEGER NOT NULL,
  CONSTRAINT community_review_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT community_review_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT community_review_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  id           BLOB    PRIMARY KEY NOT NULL,
  mosque_id    BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  title        TEXT    NOT NULL,
  description  TEXT,
  locale       TEXT    REFERENCES platform_locale (code) ON DELETE RESTRICT,
  starts_at    INTEGER NOT NULL,
  ends_at      INTEGER,
  status       TEXT    NOT NULL DEFAULT 'published',
  created_by   BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revision     INTEGER NOT NULL DEFAULT 1,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL,
  CONSTRAINT community_event_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT community_event_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT community_event_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  event_id     BLOB    NOT NULL REFERENCES community_event (id) ON DELETE RESTRICT,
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
  id             BLOB    PRIMARY KEY NOT NULL,
  occurred_at    INTEGER NOT NULL,
  actor_id       BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  channel        TEXT    NOT NULL,
  client_id      TEXT    REFERENCES mcp_client (client_id) ON DELETE RESTRICT,
  action         TEXT    NOT NULL,
  resource_type  TEXT    NOT NULL,
  resource_id    BLOB    NOT NULL,
  old_revision   INTEGER,
  new_revision   INTEGER,
  request_id     BLOB    NOT NULL,
  CONSTRAINT platform_audit_log_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT platform_audit_log_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT platform_audit_log_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT platform_audit_log_resource_id_uuid_length  CHECK (length(resource_id) = 16),
  CONSTRAINT platform_audit_log_resource_id_uuid_version CHECK (hex(substr(resource_id, 7, 1)) GLOB '7?'),
  CONSTRAINT platform_audit_log_resource_id_uuid_variant CHECK (hex(substr(resource_id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT platform_audit_log_request_id_uuid_length  CHECK (length(request_id) = 16),
  CONSTRAINT platform_audit_log_request_id_uuid_version CHECK (hex(substr(request_id, 7, 1)) GLOB '7?'),
  CONSTRAINT platform_audit_log_request_id_uuid_variant CHECK (hex(substr(request_id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT platform_audit_log_occurred_ms    CHECK (occurred_at > 0),
  CONSTRAINT platform_audit_log_channel_closed CHECK (channel IN ('web', 'mobile', 'mcp', 'system', 'import')),
  CONSTRAINT platform_audit_log_mcp_client     CHECK (channel <> 'mcp' OR client_id IS NOT NULL),
  CONSTRAINT platform_audit_log_action_format  CHECK (action GLOB '[a-z]*.[a-z]*')
) STRICT;
CREATE INDEX platform_audit_log_resource_ix ON platform_audit_log (resource_type, resource_id, id);
CREATE INDEX platform_audit_log_actor_ix    ON platform_audit_log (actor_id, id);
CREATE INDEX platform_audit_log_request_ix  ON platform_audit_log (request_id);
CREATE INDEX platform_audit_log_client_ix   ON platform_audit_log (client_id);

-- Every event type is a row. A payload holds identifiers and public values only; personal
-- values are read from the source row when an event is delivered. The schema cannot read a
-- JSON payload, so that rule is the application's; a type that is not registered is refused.
CREATE TABLE platform_event_type (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT platform_event_type_code_format CHECK (code GLOB '[a-z]*.[a-z]*'),
  CONSTRAINT platform_event_type_code_chars  CHECK (code NOT GLOB '*[^a-z0-9_.]*')
) STRICT;


CREATE TABLE platform_domain_event (
  position         INTEGER PRIMARY KEY AUTOINCREMENT,
  id               BLOB    NOT NULL,
  aggregate_type   TEXT    NOT NULL,
  aggregate_id     BLOB    NOT NULL,
  sequence         INTEGER NOT NULL,
  type             TEXT    NOT NULL REFERENCES platform_event_type (code) ON DELETE RESTRICT,
  payload_version  INTEGER NOT NULL DEFAULT 1,
  payload          TEXT    NOT NULL,
  occurred_at      INTEGER NOT NULL,
  CONSTRAINT platform_domain_event_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT platform_domain_event_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT platform_domain_event_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT platform_domain_event_aggregate_id_uuid_length  CHECK (length(aggregate_id) = 16),
  CONSTRAINT platform_domain_event_aggregate_id_uuid_version CHECK (hex(substr(aggregate_id, 7, 1)) GLOB '7?'),
  CONSTRAINT platform_domain_event_aggregate_id_uuid_variant CHECK (hex(substr(aggregate_id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT platform_domain_event_sequence_min   CHECK (sequence >= 1),
  CONSTRAINT platform_domain_event_type_format    CHECK (type GLOB '[a-z]*.[a-z]*'),
  CONSTRAINT platform_domain_event_version_min    CHECK (payload_version >= 1),
  CONSTRAINT platform_domain_event_payload_json   CHECK (json_valid(payload)),
  CONSTRAINT platform_domain_event_occurred_ms    CHECK (occurred_at > 0)
) STRICT;
CREATE INDEX platform_domain_event_type_ix ON platform_domain_event (type);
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
  aggregate_id    BLOB    NOT NULL,
  last_sequence   INTEGER NOT NULL,
  CONSTRAINT platform_consumer_position_aggregate_id_uuid_length  CHECK (length(aggregate_id) = 16),
  CONSTRAINT platform_consumer_position_aggregate_id_uuid_version CHECK (hex(substr(aggregate_id, 7, 1)) GLOB '7?'),
  CONSTRAINT platform_consumer_position_aggregate_id_uuid_variant CHECK (hex(substr(aggregate_id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT platform_consumer_position_sequence_min CHECK (last_sequence >= 0)
) STRICT;
CREATE UNIQUE INDEX platform_consumer_position_consumer_aggregate_uq
  ON platform_consumer_position (consumer, aggregate_type, aggregate_id);

CREATE TABLE platform_idempotency_record (
  id               INTEGER PRIMARY KEY,
  actor_id         BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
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
  resource_id      BLOB    NOT NULL,
  public_revision  INTEGER NOT NULL,
  operation        TEXT    NOT NULL,
  routes_current   TEXT    NOT NULL DEFAULT '[]',
  routes_previous  TEXT    NOT NULL DEFAULT '[]',
  activation_key   TEXT,
  created_at       INTEGER NOT NULL,
  CONSTRAINT platform_public_change_resource_id_uuid_length  CHECK (length(resource_id) = 16),
  CONSTRAINT platform_public_change_resource_id_uuid_version CHECK (hex(substr(resource_id, 7, 1)) GLOB '7?'),
  CONSTRAINT platform_public_change_resource_id_uuid_variant CHECK (hex(substr(resource_id, 9, 1)) GLOB '[89AB]?'),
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
  target_id     BLOB    NOT NULL,
  created_at    INTEGER NOT NULL,
  CONSTRAINT platform_legacy_id_map_target_id_uuid_length  CHECK (length(target_id) = 16),
  CONSTRAINT platform_legacy_id_map_target_id_uuid_version CHECK (hex(substr(target_id, 7, 1)) GLOB '7?'),
  CONSTRAINT platform_legacy_id_map_target_id_uuid_variant CHECK (hex(substr(target_id, 9, 1)) GLOB '[89AB]?'),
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
  CONSTRAINT access_attribute_value_type_closed CHECK (value_type IN ('text', 'integer', 'blob')),
  CONSTRAINT access_attribute_source_closed     CHECK (source IN ('assigned', 'derived', 'supplied'))
) STRICT;

-- One row gives one actor one value of one assigned subject attribute. Never deleted.
-- Only revoked_at and revoked_by may change. The type of value is checked by the trigger
-- access_subject_attribute_type_check against the attribute's value_type. A CHECK on typeof(value)
-- was removed: RC/DC showed that the trigger always refuses a wrong type first, so it decided nothing.
CREATE TABLE access_subject_attribute (
  id           BLOB    PRIMARY KEY NOT NULL,
  actor_id     BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  attribute    TEXT    NOT NULL REFERENCES access_attribute (code) ON DELETE RESTRICT,
  value        ANY     NOT NULL,
  valid_from   INTEGER,
  valid_until  INTEGER,
  granted_by   BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  granted_at   INTEGER NOT NULL,
  revoked_by   BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revoked_at   INTEGER,
  CONSTRAINT access_subject_attribute_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT access_subject_attribute_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT access_subject_attribute_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT access_subject_attribute_valid_from_ms   CHECK (valid_from > 0),
  CONSTRAINT access_subject_attribute_valid_window    CHECK (valid_until > valid_from),
  CONSTRAINT access_subject_attribute_granted_ms      CHECK (granted_at > 0),
  CONSTRAINT access_subject_attribute_revoked_after   CHECK (revoked_at >= granted_at),
  CONSTRAINT access_subject_attribute_revoked_by_pair CHECK ((revoked_at IS NULL) = (revoked_by IS NULL))
) STRICT;

-- Why the attribute was given or taken. Deletable free text that may name a person.
CREATE TABLE access_subject_attribute_note (
  attribute_row_id  BLOB    PRIMARY KEY NOT NULL REFERENCES access_subject_attribute (id) ON DELETE RESTRICT,
  reason            TEXT    NOT NULL,
  CONSTRAINT access_subject_attribute_note_reason_not_blank CHECK (length(trim(reason)) > 0)
) STRICT;
CREATE UNIQUE INDEX access_subject_attribute_one_active_uq
  ON access_subject_attribute (actor_id, attribute, value) WHERE revoked_at IS NULL;
CREATE INDEX access_subject_attribute_actor_ix      ON access_subject_attribute (actor_id, attribute);
CREATE INDEX access_subject_attribute_attribute_ix  ON access_subject_attribute (attribute);
CREATE INDEX access_subject_attribute_granted_by_ix ON access_subject_attribute (granted_by);
CREATE INDEX access_subject_attribute_revoked_by_ix ON access_subject_attribute (revoked_by);

-- The same for a resource, for attributes that no domain column holds.
CREATE TABLE access_resource_attribute (
  id             BLOB    PRIMARY KEY NOT NULL,
  resource_type  TEXT    NOT NULL REFERENCES access_resource_type (code) ON DELETE RESTRICT,
  resource_id    BLOB    NOT NULL,
  attribute      TEXT    NOT NULL REFERENCES access_attribute (code) ON DELETE RESTRICT,
  value          ANY     NOT NULL,
  valid_from     INTEGER,
  valid_until    INTEGER,
  granted_by     BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  granted_at     INTEGER NOT NULL,
  revoked_by     BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revoked_at     INTEGER,
  CONSTRAINT access_resource_attribute_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT access_resource_attribute_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT access_resource_attribute_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT access_resource_attribute_resource_id_uuid_length  CHECK (length(resource_id) = 16),
  CONSTRAINT access_resource_attribute_resource_id_uuid_version CHECK (hex(substr(resource_id, 7, 1)) GLOB '7?'),
  CONSTRAINT access_resource_attribute_resource_id_uuid_variant CHECK (hex(substr(resource_id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT access_resource_attribute_valid_from_ms   CHECK (valid_from > 0),
  CONSTRAINT access_resource_attribute_valid_window    CHECK (valid_until > valid_from),
  CONSTRAINT access_resource_attribute_granted_ms      CHECK (granted_at > 0),
  CONSTRAINT access_resource_attribute_revoked_after   CHECK (revoked_at >= granted_at),
  CONSTRAINT access_resource_attribute_revoked_by_pair CHECK ((revoked_at IS NULL) = (revoked_by IS NULL))
) STRICT;

-- Why the attribute was given or taken. Deletable free text that may name a person.
CREATE TABLE access_resource_attribute_note (
  attribute_row_id  BLOB    PRIMARY KEY NOT NULL REFERENCES access_resource_attribute (id) ON DELETE RESTRICT,
  reason            TEXT    NOT NULL,
  CONSTRAINT access_resource_attribute_note_reason_not_blank CHECK (length(trim(reason)) > 0)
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
  id             BLOB    PRIMARY KEY NOT NULL,
  code           TEXT    NOT NULL,
  version        INTEGER NOT NULL,
  effect         TEXT    NOT NULL,
  all_actions    INTEGER NOT NULL DEFAULT 0,
  description    TEXT    NOT NULL,
  valid_from     INTEGER,
  valid_until    INTEGER,
  supersedes_id  BLOB    REFERENCES access_policy (id) ON DELETE RESTRICT,
  created_by     BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  created_at     INTEGER NOT NULL,
  CONSTRAINT access_policy_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT access_policy_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT access_policy_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  policy_id  BLOB    NOT NULL REFERENCES access_policy (id) ON DELETE RESTRICT,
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
  policy_id        BLOB    NOT NULL REFERENCES access_policy (id) ON DELETE RESTRICT,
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
  policy_id   BLOB    PRIMARY KEY REFERENCES access_policy (id) ON DELETE RESTRICT,
  retired_at  INTEGER NOT NULL,
  retired_by  BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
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
  actor_id       BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  action         TEXT    NOT NULL REFERENCES access_action (code) ON DELETE RESTRICT,
  resource_type  TEXT    NOT NULL REFERENCES access_resource_type (code) ON DELETE RESTRICT,
  resource_id    BLOB,
  reason         TEXT    NOT NULL,
  policy_id      BLOB    REFERENCES access_policy (id) ON DELETE RESTRICT,
  request_id     BLOB    NOT NULL,
  CONSTRAINT access_decision_log_resource_id_uuid_length  CHECK (length(resource_id) = 16),
  CONSTRAINT access_decision_log_resource_id_uuid_version CHECK (nullif(hex(substr(resource_id, 7, 1)), '') GLOB '7?'),
  CONSTRAINT access_decision_log_resource_id_uuid_variant CHECK (nullif(hex(substr(resource_id, 9, 1)), '') GLOB '[89AB]?'),
  CONSTRAINT access_decision_log_request_id_uuid_length  CHECK (length(request_id) = 16),
  CONSTRAINT access_decision_log_request_id_uuid_version CHECK (hex(substr(request_id, 7, 1)) GLOB '7?'),
  CONSTRAINT access_decision_log_request_id_uuid_variant CHECK (hex(substr(request_id, 9, 1)) GLOB '[89AB]?'),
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
  id                   BLOB    PRIMARY KEY NOT NULL,
  client_id            TEXT    NOT NULL,
  registration         TEXT    NOT NULL,
  metadata_url         TEXT,
  metadata_fetched_at  INTEGER,
  first_seen_at        INTEGER NOT NULL,
  blocked_at           INTEGER,
  CONSTRAINT mcp_client_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT mcp_client_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT mcp_client_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT mcp_client_client_id_length   CHECK (length(client_id) BETWEEN 1 AND 2048),
  CONSTRAINT mcp_client_registration_closed CHECK (registration IN ('metadata_document', 'pre_registered', 'dynamic')),
  CONSTRAINT mcp_client_fetched_ms         CHECK (metadata_fetched_at > 0),
  CONSTRAINT mcp_client_first_seen_ms      CHECK (first_seen_at > 0),
  CONSTRAINT mcp_client_blocked_after      CHECK (blocked_at >= first_seen_at)
) STRICT;
CREATE UNIQUE INDEX mcp_client_client_id_uq ON mcp_client (client_id);

-- What a client says about itself, and why it was blocked. Deletable: a client's name and its
-- metadata document may name the person who made it.
CREATE TABLE mcp_client_profile (
  client          BLOB    PRIMARY KEY NOT NULL REFERENCES mcp_client (id) ON DELETE RESTRICT,
  name            TEXT,
  metadata_json   TEXT,
  blocked_reason  TEXT,
  CONSTRAINT mcp_client_profile_name_not_blank CHECK (length(trim(name)) > 0),
  CONSTRAINT mcp_client_profile_metadata_json  CHECK (json_valid(metadata_json))
) STRICT;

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
  id          BLOB    PRIMARY KEY NOT NULL,
  client      BLOB    NOT NULL REFERENCES mcp_client (id) ON DELETE RESTRICT,
  actor_id    BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  resource    TEXT    NOT NULL,
  granted_at  INTEGER NOT NULL,
  revoked_by  BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  revoked_at  INTEGER,
  CONSTRAINT mcp_grant_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT mcp_grant_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT mcp_grant_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  grant_id  BLOB    NOT NULL REFERENCES mcp_grant (id) ON DELETE RESTRICT,
  scope     TEXT    NOT NULL REFERENCES mcp_scope (code) ON DELETE RESTRICT
) STRICT;
CREATE UNIQUE INDEX mcp_grant_scope_grant_scope_uq ON mcp_grant_scope (grant_id, scope);
CREATE INDEX mcp_grant_scope_scope_ix ON mcp_grant_scope (scope);

-- Only if this server issues OAuth tokens itself (an open decision). Never the token: only its
-- SHA-256.
CREATE TABLE mcp_token (
  id             BLOB    PRIMARY KEY NOT NULL,
  grant_id       BLOB    NOT NULL REFERENCES mcp_grant (id) ON DELETE RESTRICT,
  kind           TEXT    NOT NULL,
  token_sha256   TEXT    NOT NULL,
  issued_at      INTEGER NOT NULL,
  expires_at     INTEGER NOT NULL,
  revoked_at     INTEGER,
  rotated_from   BLOB    REFERENCES mcp_token (id) ON DELETE RESTRICT,
  CONSTRAINT mcp_token_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT mcp_token_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT mcp_token_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  code        TEXT    PRIMARY KEY NOT NULL,
  kind        TEXT    NOT NULL,
  name        TEXT    NOT NULL,
  action      TEXT    NOT NULL REFERENCES access_action (code) ON DELETE RESTRICT,
  retired_at  INTEGER,
  CONSTRAINT mcp_primitive_kind_closed  CHECK (kind IN ('tool', 'resource', 'prompt')),
  CONSTRAINT mcp_primitive_name_length  CHECK (length(name) BETWEEN 1 AND 255),
  CONSTRAINT mcp_primitive_code_parts   CHECK (code = kind || '/' || name)
) STRICT;
CREATE UNIQUE INDEX mcp_primitive_kind_name_uq ON mcp_primitive (kind, name);
CREATE INDEX mcp_primitive_action_ix ON mcp_primitive (action);

CREATE TABLE mcp_primitive_translation (
  id            INTEGER PRIMARY KEY,
  primitive     TEXT    NOT NULL REFERENCES mcp_primitive (code) ON DELETE RESTRICT,
  locale        TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  title         TEXT    NOT NULL,
  description   TEXT,
  CONSTRAINT mcp_primitive_translation_title_not_blank CHECK (length(trim(title)) > 0)
) STRICT;
CREATE UNIQUE INDEX mcp_primitive_translation_primitive_locale_uq ON mcp_primitive_translation (primitive, locale);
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
  id                BLOB    PRIMARY KEY NOT NULL,
  occurred_at       INTEGER NOT NULL,
  client            BLOB    REFERENCES mcp_client (id) ON DELETE RESTRICT,
  actor_id          BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  grant_id          BLOB    REFERENCES mcp_grant (id) ON DELETE RESTRICT,
  protocol_version  TEXT    NOT NULL REFERENCES mcp_protocol_version (code) ON DELETE RESTRICT,
  method            TEXT    NOT NULL,
  primitive         TEXT    REFERENCES mcp_primitive (code) ON DELETE RESTRICT,
  jsonrpc_id        TEXT,
  outcome           TEXT    NOT NULL,
  error_code        INTEGER,
  task_id           BLOB    REFERENCES mcp_task (id) ON DELETE RESTRICT,
  CONSTRAINT mcp_call_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT mcp_call_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT mcp_call_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT mcp_call_occurred_ms    CHECK (occurred_at > 0),
  CONSTRAINT mcp_call_method_start   CHECK (method GLOB '[a-z]*'),
  CONSTRAINT mcp_call_method_chars   CHECK (method NOT GLOB '*[^A-Za-z0-9_/]*'),
  CONSTRAINT mcp_call_outcome_closed CHECK (outcome IN ('result', 'error', 'input_required', 'task'))
) STRICT;
CREATE INDEX mcp_call_client_ix    ON mcp_call (client, id);
CREATE INDEX mcp_call_actor_ix     ON mcp_call (actor_id, id);
CREATE INDEX mcp_call_grant_ix     ON mcp_call (grant_id);
CREATE INDEX mcp_call_version_ix   ON mcp_call (protocol_version);
CREATE INDEX mcp_call_primitive_ix ON mcp_call (primitive);
CREATE INDEX mcp_call_task_ix      ON mcp_call (task_id);
CREATE INDEX mcp_call_occurred_ix  ON mcp_call (occurred_at);

-- One row for each input the server asked for and waits on (Elicitation). It is bound to one
-- client and one actor, taken from the authorization credentials. input_key is the key of the
-- request in the inputRequests map. origin_sha256 is the SHA-256 of the original method and
-- arguments, so a retry is matched to its request. A request that left 'pending' never changes
-- status again. response_content is stored only when a command needs it.
CREATE TABLE mcp_input_request (
  id                BLOB    PRIMARY KEY NOT NULL,
  call_id           BLOB    NOT NULL REFERENCES mcp_call (id) ON DELETE RESTRICT,
  task_id           BLOB    REFERENCES mcp_task (id) ON DELETE RESTRICT,
  client            BLOB    NOT NULL REFERENCES mcp_client (id) ON DELETE RESTRICT,
  actor_id          BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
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
  url_opened_by     BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  CONSTRAINT mcp_input_request_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT mcp_input_request_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT mcp_input_request_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
  id                BLOB    PRIMARY KEY NOT NULL,
  client            BLOB    NOT NULL REFERENCES mcp_client (id) ON DELETE RESTRICT,
  actor_id          BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  grant_id          BLOB    REFERENCES mcp_grant (id) ON DELETE RESTRICT,
  call_id           BLOB    NOT NULL REFERENCES mcp_call (id) ON DELETE RESTRICT,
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
  CONSTRAINT mcp_task_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT mcp_task_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT mcp_task_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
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
BEFORE UPDATE OF id, attribute, value, valid_from, valid_until, granted_at ON access_subject_attribute
BEGIN SELECT RAISE(ABORT, 'only revoked_at and revoked_by of access_subject_attribute may change, and an actor column only by its release'); END;
CREATE TRIGGER access_subject_attribute_granted_by_release BEFORE UPDATE OF granted_by ON access_subject_attribute
WHEN NEW.granted_by IS NOT OLD.granted_by
     AND (NEW.granted_by IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.granted_by) IS NULL)
BEGIN SELECT RAISE(ABORT, 'access_subject_attribute.granted_by: only a release of an erased actor may change it'); END;
CREATE TRIGGER access_subject_attribute_actor_id_release BEFORE UPDATE OF actor_id ON access_subject_attribute
WHEN NEW.actor_id IS NOT OLD.actor_id
     AND (NEW.actor_id IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.actor_id) IS NULL)
BEGIN SELECT RAISE(ABORT, 'access_subject_attribute.actor_id: only a release of an erased actor may change it'); END;
CREATE TRIGGER access_subject_attribute_kind_check BEFORE INSERT ON access_subject_attribute
WHEN (SELECT holder || '/' || source FROM access_attribute WHERE code = NEW.attribute) IS NOT 'subject/assigned'
BEGIN SELECT RAISE(ABORT, 'access_subject_attribute holds assigned subject attributes only'); END;
CREATE TRIGGER access_subject_attribute_type_check BEFORE INSERT ON access_subject_attribute
WHEN (SELECT value_type FROM access_attribute WHERE code = NEW.attribute) IS NOT typeof(NEW.value)
BEGIN SELECT RAISE(ABORT, 'the value does not have the type of the attribute'); END;

CREATE TRIGGER access_resource_attribute_no_delete BEFORE DELETE ON access_resource_attribute
BEGIN SELECT RAISE(ABORT, 'access_resource_attribute rows are never deleted; set revoked_at'); END;
CREATE TRIGGER access_resource_attribute_fixed
BEFORE UPDATE OF id, resource_type, attribute, value, valid_from, valid_until, granted_at ON access_resource_attribute
BEGIN SELECT RAISE(ABORT, 'only revoked_at and revoked_by of access_resource_attribute may change, and an actor column only by its release'); END;
CREATE TRIGGER access_resource_attribute_resource_id_release BEFORE UPDATE OF resource_id ON access_resource_attribute
WHEN NEW.resource_id IS NOT OLD.resource_id
     AND (NEW.resource_id IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.resource_id) IS NULL)
BEGIN SELECT RAISE(ABORT, 'access_resource_attribute.resource_id: only a release of an erased actor named as the resource may change it'); END;
CREATE TRIGGER access_resource_attribute_granted_by_release BEFORE UPDATE OF granted_by ON access_resource_attribute
WHEN NEW.granted_by IS NOT OLD.granted_by
     AND (NEW.granted_by IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.granted_by) IS NULL)
BEGIN SELECT RAISE(ABORT, 'access_resource_attribute.granted_by: only a release of an erased actor may change it'); END;
CREATE TRIGGER access_resource_attribute_kind_check BEFORE INSERT ON access_resource_attribute
WHEN (SELECT holder || '/' || source FROM access_attribute WHERE code = NEW.attribute) IS NOT 'resource/assigned'
BEGIN SELECT RAISE(ABORT, 'access_resource_attribute holds assigned resource attributes only'); END;
CREATE TRIGGER access_resource_attribute_type_check BEFORE INSERT ON access_resource_attribute
WHEN (SELECT value_type FROM access_attribute WHERE code = NEW.attribute) IS NOT typeof(NEW.value)
BEGIN SELECT RAISE(ABORT, 'the value does not have the type of the attribute'); END;

CREATE TRIGGER access_policy_fixed BEFORE UPDATE OF id, code, version, effect, all_actions, description, valid_from, valid_until, supersedes_id, created_at ON access_policy
BEGIN SELECT RAISE(ABORT, 'access_policy is permanent; insert a new version'); END;
CREATE TRIGGER access_policy_created_by_release BEFORE UPDATE OF created_by ON access_policy
WHEN NEW.created_by IS NOT OLD.created_by
     AND (NEW.created_by IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.created_by) IS NULL)
BEGIN SELECT RAISE(ABORT, 'access_policy.created_by: only a release of an erased actor may change it'); END;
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
CREATE TRIGGER access_policy_retirement_fixed BEFORE UPDATE OF policy_id, retired_at, reason ON access_policy_retirement
BEGIN SELECT RAISE(ABORT, 'access_policy_retirement is permanent'); END;
CREATE TRIGGER access_policy_retirement_retired_by_release BEFORE UPDATE OF retired_by ON access_policy_retirement
WHEN NEW.retired_by IS NOT OLD.retired_by
     AND (NEW.retired_by IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.retired_by) IS NULL)
BEGIN SELECT RAISE(ABORT, 'access_policy_retirement.retired_by: only a release of an erased actor may change it'); END;
CREATE TRIGGER access_policy_retirement_no_delete BEFORE DELETE ON access_policy_retirement
BEGIN SELECT RAISE(ABORT, 'access_policy_retirement is permanent'); END;
CREATE TRIGGER access_decision_log_fixed BEFORE UPDATE OF id, occurred_at, actor_id, action, resource_type, reason, policy_id, request_id ON access_decision_log
BEGIN SELECT RAISE(ABORT, 'access_decision_log is append-only; only a release of resource_id may change a row'); END;
CREATE TRIGGER access_decision_log_resource_id_release BEFORE UPDATE OF resource_id ON access_decision_log
WHEN NEW.resource_id IS NOT OLD.resource_id
     AND (NEW.resource_id IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.resource_id) IS NULL)
BEGIN SELECT RAISE(ABORT, 'access_decision_log.resource_id: only a release of an erased actor named as the resource may change it'); END;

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
CREATE TRIGGER mcp_grant_fixed BEFORE UPDATE OF id, client, resource, granted_at ON mcp_grant
BEGIN SELECT RAISE(ABORT, 'only revoked_at and revoked_by of mcp_grant may change, and an actor column only by its release'); END;
CREATE TRIGGER mcp_grant_actor_id_release BEFORE UPDATE OF actor_id ON mcp_grant
WHEN NEW.actor_id IS NOT OLD.actor_id
     AND (NEW.actor_id IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.actor_id) IS NULL)
BEGIN SELECT RAISE(ABORT, 'mcp_grant.actor_id: only a release of an erased actor may change it'); END;
CREATE TRIGGER mcp_grant_scope_no_update BEFORE UPDATE ON mcp_grant_scope
BEGIN SELECT RAISE(ABORT, 'mcp_grant_scope is permanent; a change of scopes is a new grant'); END;
CREATE TRIGGER mcp_grant_scope_no_delete BEFORE DELETE ON mcp_grant_scope
BEGIN SELECT RAISE(ABORT, 'mcp_grant_scope is permanent; a change of scopes is a new grant'); END;
CREATE TRIGGER mcp_token_fixed BEFORE UPDATE OF id, grant_id, kind, token_sha256, issued_at, expires_at, rotated_from ON mcp_token
BEGIN SELECT RAISE(ABORT, 'only revoked_at of mcp_token may change'); END;
CREATE TRIGGER mcp_primitive_no_delete BEFORE DELETE ON mcp_primitive
BEGIN SELECT RAISE(ABORT, 'mcp_primitive rows are never deleted; set retired_at'); END;
CREATE TRIGGER mcp_primitive_fixed BEFORE UPDATE OF code, kind, name, action ON mcp_primitive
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
-- Context: platform (regions and cells)
-- ====================================================================================

-- One database per region (a cell). Every cell runs the same migrations and holds the same
-- ledger. No table is shared between cells and no foreign key crosses a file. A mosque and
-- everything under it lives only in the cell of its region.

-- A region that has its own cell. Which regions exist is the owner's decision.
CREATE TABLE platform_region (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT platform_region_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT platform_region_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

-- Which region each country belongs to, as rows with history: one current row per country.
-- Written only by migrations, so it is the same in every cell. A country with no current row
-- has no cell, and a mosque there is refused.
CREATE TABLE platform_region_country (
  id            INTEGER PRIMARY KEY,
  country_code  TEXT    NOT NULL,
  -- '' is the whole country; otherwise the part of an ISO 3166-2 code after the hyphen. A
  -- row for a subdivision wins over the country's row for the mosques in that subdivision.
  subdivision   TEXT    NOT NULL DEFAULT '',
  region        TEXT    NOT NULL REFERENCES platform_region (code) ON DELETE RESTRICT,
  since         INTEGER NOT NULL,
  until         INTEGER,
  CONSTRAINT platform_region_country_country_length CHECK (length(country_code) = 2),
  CONSTRAINT platform_region_country_country_upper  CHECK (country_code = upper(country_code)),
  CONSTRAINT platform_region_country_subdivision_length CHECK (length(subdivision) <= 3),
  CONSTRAINT platform_region_country_subdivision_chars  CHECK (subdivision NOT GLOB '*[^A-Z0-9]*'),
  CONSTRAINT platform_region_country_since_ms       CHECK (since > 0),
  CONSTRAINT platform_region_country_until_after    CHECK (until > since)
) STRICT;
CREATE UNIQUE INDEX platform_region_country_current_uq ON platform_region_country (country_code, subdivision) WHERE until IS NULL;
CREATE INDEX platform_region_country_country_ix ON platform_region_country (country_code, since);
CREATE INDEX platform_region_country_region_ix ON platform_region_country (region);

-- Which region this database is. One row, written once by the migration runner
-- (`migrate --region <code>`), never by a migration, because every cell runs the same files.
-- A database with no row is not provisioned: every residency rule then refuses.
CREATE TABLE platform_cell (
  id              INTEGER PRIMARY KEY,
  region          TEXT    NOT NULL REFERENCES platform_region (code) ON DELETE RESTRICT,
  provisioned_at  INTEGER NOT NULL,
  CONSTRAINT platform_cell_one_row         CHECK (id = 1),
  CONSTRAINT platform_cell_provisioned_ms  CHECK (provisioned_at > 0)
) STRICT;
CREATE INDEX platform_cell_region_ix ON platform_cell (region);

-- The home region of an actor, as rows with one current row per actor. In the home cell it
-- says "here"; in another cell the same row makes the actor a stub there: the actor row exists
-- only so that local rows (a review, a follow, a grant) can name it.
CREATE TABLE identity_actor_residency (
  id        INTEGER PRIMARY KEY,
  actor_id  BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  region    TEXT    NOT NULL REFERENCES platform_region (code) ON DELETE RESTRICT,
  since     INTEGER NOT NULL,
  until     INTEGER,
  CONSTRAINT identity_actor_residency_since_ms    CHECK (since > 0),
  CONSTRAINT identity_actor_residency_until_after CHECK (until > since)
) STRICT;
CREATE UNIQUE INDEX identity_actor_residency_current_uq ON identity_actor_residency (actor_id) WHERE until IS NULL;
CREATE INDEX identity_actor_residency_actor_ix ON identity_actor_residency (actor_id, since);
CREATE INDEX identity_actor_residency_region_ix ON identity_actor_residency (region);

-- Home cell only: the other cells that hold a stub of this actor, and the basis on which the
-- person's rows went there. The home cell writes this row before the other cell creates the
-- stub; erasure, suspension and "my rows everywhere" walk these rows. No database can enforce
-- an order across two files: database-design.md states the protocol and its proof.
CREATE TABLE identity_actor_presence (
  id          INTEGER PRIMARY KEY,
  actor_id    BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  region      TEXT    NOT NULL REFERENCES platform_region (code) ON DELETE RESTRICT,
  first_at    INTEGER NOT NULL,
  mechanism   TEXT    NOT NULL REFERENCES privacy_transfer_mechanism (code) ON DELETE RESTRICT,
  consent_id  BLOB    REFERENCES privacy_consent (id) ON DELETE RESTRICT,
  CONSTRAINT identity_actor_presence_first_ms CHECK (first_at > 0)
) STRICT;
CREATE UNIQUE INDEX identity_actor_presence_actor_region_uq ON identity_actor_presence (actor_id, region);
CREATE INDEX identity_actor_presence_region_ix ON identity_actor_presence (region);
CREATE INDEX identity_actor_presence_mechanism_ix ON identity_actor_presence (mechanism);
CREATE INDEX identity_actor_presence_consent_ix ON identity_actor_presence (consent_id);

-- ====================================================================================
-- Context: privacy (data protection)
-- ====================================================================================

-- Values that a law owns (classes, bases, grounds, mechanisms, deadlines) are lookup rows, never
-- a CHECK list, because regulations will set and change them. Seeded rows are marked with the
-- text they come from; the owner and a lawyer confirm them.

-- The data classes of the law (Bangladesh, Personal Data Protection Act 2026, s. 29(1)).
CREATE TABLE privacy_legal_class (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT privacy_legal_class_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT privacy_legal_class_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

-- Why data is processed.
CREATE TABLE privacy_purpose (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT privacy_purpose_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT privacy_purpose_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

-- A lawful basis for processing. Seeded by the owner after a lawyer reads the texts.
CREATE TABLE privacy_lawful_basis (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT privacy_lawful_basis_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT privacy_lawful_basis_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

-- A ground on which a request may be refused, as a law lists them.
CREATE TABLE privacy_refusal_ground (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT privacy_refusal_ground_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT privacy_refusal_ground_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

-- What a data subject asks for.
CREATE TABLE privacy_request_kind (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT privacy_request_kind_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT privacy_request_kind_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;

-- The basis on which personal data leaves a cell.
CREATE TABLE privacy_transfer_mechanism (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  needs_consent  INTEGER NOT NULL DEFAULT 0,
  retired_at  INTEGER,
  CONSTRAINT privacy_transfer_mechanism_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT privacy_transfer_mechanism_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*'),
  CONSTRAINT privacy_transfer_mechanism_needs_consent_bool CHECK (needs_consent IN (0, 1))
) STRICT;

-- A legal system whose requests are answered, with its response time in days (NULL until confirmed).
CREATE TABLE privacy_jurisdiction (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  response_days  INTEGER,
  retired_at  INTEGER,
  CONSTRAINT privacy_jurisdiction_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT privacy_jurisdiction_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*'),
  CONSTRAINT privacy_jurisdiction_response_days_min CHECK (response_days >= 1)
) STRICT;

-- One row for each table: how it is held, with history (one current row for each table). residency: home_only (about a person only), local
-- (about a mosque or a call served here; may name a stub), same_everywhere (written only by
-- migrations; names no actor but a seeded one), cell_log (per-cell sequences and logs).
-- erasure: what erasure does to the table's rows of a subject: delete_row, release (re-point the
-- actor columns to the erased actor), set_null (null the personal columns), keep (no personal
-- data), tombstone (identity_actor only). content_owner: whose content a row is.
CREATE TABLE platform_data_table (
  id             INTEGER PRIMARY KEY,
  table_name     TEXT    NOT NULL,
  residency      TEXT    NOT NULL,
  erasure        TEXT    NOT NULL,
  content_owner  TEXT    NOT NULL,
  purpose        TEXT    REFERENCES privacy_purpose (code) ON DELETE RESTRICT,
  since          INTEGER NOT NULL,
  until          INTEGER,
  CONSTRAINT platform_data_table_residency_closed CHECK (residency IN ('home_only', 'local', 'same_everywhere', 'cell_log')),
  CONSTRAINT platform_data_table_erasure_closed   CHECK (erasure IN ('delete_row', 'release', 'set_null', 'keep', 'tombstone', 'ledger')),
  CONSTRAINT platform_data_table_owner_closed     CHECK (content_owner IN ('person', 'mosque', 'platform')),
  CONSTRAINT platform_data_table_since_ms         CHECK (since > 0),
  CONSTRAINT platform_data_table_until_after      CHECK (until > since)
) STRICT;
CREATE UNIQUE INDEX platform_data_table_current_uq ON platform_data_table (table_name) WHERE until IS NULL;
CREATE INDEX platform_data_table_name_ix ON platform_data_table (table_name, since);
CREATE INDEX platform_data_table_purpose_ix ON platform_data_table (purpose);

-- One row for each column of each table (the data dictionary), with history: a correction (a
-- lawyer's class, a new category) ends the current row and adds a new one. category: none,
-- pseudonym (an identifier that is or may be an actor's), attached (personal only through an
-- actor column of the same row, which a release re-points), personal, sensitive, secret_hash.
-- legal_class is our working assignment: under s. 29 of the Act the Government classifies, and
-- its schedule has not been read. is_published: the column is
-- shown in the public directory or the public feed. A migration that adds a column must add its
-- row in the same file, or the migration runner refuses the file.
-- actor_role says what an erasure of an actor does through the column:
--   owner     the row is the person's own: erasure revokes it and, in a delete_row table, deletes it;
--   agent     the person acted on a row that is someone else's or the mosque's: only released;
--   reference an id that may be an actor's, with no foreign key: only released;
--   part_of   a foreign key to a row of the same owner: the row goes with its parent.
-- NULL for every other column. Erasure follows no other foreign key.
CREATE TABLE platform_data_dictionary (
  id            INTEGER PRIMARY KEY,
  table_name    TEXT    NOT NULL,
  column_name   TEXT    NOT NULL,
  category      TEXT    NOT NULL,
  subject       TEXT    NOT NULL,
  legal_class   TEXT    NOT NULL REFERENCES privacy_legal_class (code) ON DELETE RESTRICT,
  is_published  INTEGER NOT NULL DEFAULT 0,
  actor_role    TEXT,
  note          TEXT,
  since         INTEGER NOT NULL,
  until         INTEGER,
  CONSTRAINT platform_data_dictionary_role_closed     CHECK (actor_role IN ('owner', 'agent', 'reference', 'part_of')),
  CONSTRAINT platform_data_dictionary_category_closed CHECK (category IN ('none', 'pseudonym', 'attached', 'personal', 'sensitive', 'secret_hash')),
  CONSTRAINT platform_data_dictionary_subject_closed  CHECK (subject IN ('none', 'actor', 'non_actor', 'any')),
  CONSTRAINT platform_data_dictionary_published_bool  CHECK (is_published IN (0, 1)),
  CONSTRAINT platform_data_dictionary_since_ms        CHECK (since > 0),
  CONSTRAINT platform_data_dictionary_until_after     CHECK (until > since)
) STRICT;
CREATE UNIQUE INDEX platform_data_dictionary_current_uq ON platform_data_dictionary (table_name, column_name) WHERE until IS NULL;
CREATE INDEX platform_data_dictionary_column_ix ON platform_data_dictionary (table_name, column_name, since);
CREATE INDEX platform_data_dictionary_class_ix ON platform_data_dictionary (legal_class);

-- How long each table keeps a row, in days. Rows with history; the owner sets the values. A row
-- with no jurisdiction is the default; a row for a jurisdiction wins over it where that law holds.
CREATE TABLE privacy_retention (
  id            INTEGER PRIMARY KEY,
  table_name    TEXT    NOT NULL,
  jurisdiction  TEXT    REFERENCES privacy_jurisdiction (code) ON DELETE RESTRICT,
  days          INTEGER NOT NULL,
  since       INTEGER NOT NULL,
  until       INTEGER,
  CONSTRAINT privacy_retention_days_min    CHECK (days >= 1),
  CONSTRAINT privacy_retention_since_ms    CHECK (since > 0),
  CONSTRAINT privacy_retention_until_after CHECK (until > since)
) STRICT;
CREATE UNIQUE INDEX privacy_retention_default_uq ON privacy_retention (table_name) WHERE until IS NULL AND jurisdiction IS NULL;
CREATE UNIQUE INDEX privacy_retention_law_uq ON privacy_retention (table_name, jurisdiction) WHERE until IS NULL AND jurisdiction IS NOT NULL;
CREATE INDEX privacy_retention_jurisdiction_ix ON privacy_retention (jurisdiction);
CREATE INDEX privacy_retention_table_ix ON privacy_retention (table_name, since);

-- The register of processing (Act s. 19; GDPR Article 30 to be checked). Permanent; a change is
-- a new row that supersedes the old one.
CREATE TABLE privacy_processing_record (
  id             BLOB    PRIMARY KEY NOT NULL,
  purpose        TEXT    NOT NULL REFERENCES privacy_purpose (code) ON DELETE RESTRICT,
  lawful_basis   TEXT    NOT NULL REFERENCES privacy_lawful_basis (code) ON DELETE RESTRICT,
  categories     TEXT    NOT NULL,
  recipients     TEXT,
  retention      TEXT,
  transfers      TEXT,
  supersedes_id  BLOB    REFERENCES privacy_processing_record (id) ON DELETE RESTRICT,
  created_by     BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  created_at     INTEGER NOT NULL,
  CONSTRAINT privacy_processing_record_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT privacy_processing_record_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT privacy_processing_record_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT privacy_processing_record_categories_not_blank CHECK (length(trim(categories)) > 0),
  CONSTRAINT privacy_processing_record_created_ms CHECK (created_at > 0)
) STRICT;
CREATE INDEX privacy_processing_record_purpose_ix ON privacy_processing_record (purpose);
CREATE INDEX privacy_processing_record_basis_ix ON privacy_processing_record (lawful_basis);
CREATE INDEX privacy_processing_record_supersedes_ix ON privacy_processing_record (supersedes_id);
CREATE INDEX privacy_processing_record_created_by_ix ON privacy_processing_record (created_by);

-- A consent given by an actor for a purpose. Home only. One active row per (actor, purpose).
CREATE TABLE privacy_consent (
  id              BLOB    PRIMARY KEY NOT NULL,
  actor_id        BLOB    NOT NULL REFERENCES identity_actor (id) ON DELETE RESTRICT,
  purpose         TEXT    NOT NULL REFERENCES privacy_purpose (code) ON DELETE RESTRICT,
  notice_version  TEXT    NOT NULL,
  notice_locale   TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  is_explicit     INTEGER NOT NULL,
  given_at        INTEGER NOT NULL,
  withdrawn_at    INTEGER,
  CONSTRAINT privacy_consent_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT privacy_consent_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT privacy_consent_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT privacy_consent_notice_not_blank CHECK (length(trim(notice_version)) > 0),
  CONSTRAINT privacy_consent_explicit_bool    CHECK (is_explicit IN (0, 1)),
  CONSTRAINT privacy_consent_given_ms         CHECK (given_at > 0),
  CONSTRAINT privacy_consent_withdrawn_after  CHECK (withdrawn_at >= given_at)
) STRICT;
CREATE UNIQUE INDEX privacy_consent_one_active_uq ON privacy_consent (actor_id, purpose) WHERE withdrawn_at IS NULL;
CREATE INDEX privacy_consent_actor_ix ON privacy_consent (actor_id, purpose);
CREATE INDEX privacy_consent_purpose_ix ON privacy_consent (purpose);
CREATE INDEX privacy_consent_locale_ix ON privacy_consent (notice_locale);

-- A data subject request. The subject is an actor (home cell only), or a person who is not an
-- actor named by a row (subject_table and subject_row_id): a staff member, a person named in a
-- program, a contact. The dead are data subjects too (Act s. 2(3)).
CREATE TABLE privacy_request (
  id              BLOB    PRIMARY KEY NOT NULL,
  kind            TEXT    NOT NULL REFERENCES privacy_request_kind (code) ON DELETE RESTRICT,
  jurisdiction    TEXT    NOT NULL REFERENCES privacy_jurisdiction (code) ON DELETE RESTRICT,
  actor_id        BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  subject_table   TEXT,
  subject_row_id  BLOB,
  status          TEXT    NOT NULL DEFAULT 'received',
  received_at     INTEGER NOT NULL,
  due_at          INTEGER,
  extended_until  INTEGER,
  refusal_ground  TEXT    REFERENCES privacy_refusal_ground (code) ON DELETE RESTRICT,
  revision        INTEGER NOT NULL DEFAULT 1,
  updated_at      INTEGER NOT NULL,
  CONSTRAINT privacy_request_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT privacy_request_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT privacy_request_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT privacy_request_status_closed  CHECK (status IN ('received', 'verified', 'in_progress', 'completed', 'refused', 'withdrawn')),
  CONSTRAINT privacy_request_one_subject    CHECK ((actor_id IS NULL) <> (subject_table IS NULL)),
  CONSTRAINT privacy_request_subject_pair   CHECK ((subject_table IS NULL) = (subject_row_id IS NULL)),
  CONSTRAINT privacy_request_received_ms    CHECK (received_at > 0),
  CONSTRAINT privacy_request_due_after      CHECK (due_at >= received_at),
  CONSTRAINT privacy_request_extended_after CHECK (extended_until >= due_at),
  CONSTRAINT privacy_request_refused_ground CHECK ((status IS 'refused') = (refusal_ground IS NOT NULL)),
  CONSTRAINT privacy_request_revision_min   CHECK (revision >= 1),
  CONSTRAINT privacy_request_updated_ms     CHECK (updated_at >= received_at)
) STRICT;
CREATE INDEX privacy_request_kind_ix ON privacy_request (kind);
CREATE INDEX privacy_request_jurisdiction_ix ON privacy_request (jurisdiction);
CREATE INDEX privacy_request_actor_ix ON privacy_request (actor_id);
CREATE INDEX privacy_request_ground_ix ON privacy_request (refusal_ground);
CREATE INDEX privacy_request_open_ix ON privacy_request (due_at, id) WHERE status IN ('received', 'verified', 'in_progress');

-- What the person wrote with a request. Deletable.
CREATE TABLE privacy_request_text (
  request_id   BLOB    PRIMARY KEY NOT NULL REFERENCES privacy_request (id) ON DELETE RESTRICT,
  description  TEXT    NOT NULL,
  CONSTRAINT privacy_request_text_description_not_blank CHECK (length(trim(description)) > 0)
) STRICT;

-- One row for each place a request must reach. Permanent.
CREATE TABLE privacy_request_step (
  id          INTEGER PRIMARY KEY,
  request_id  BLOB    NOT NULL REFERENCES privacy_request (id) ON DELETE RESTRICT,
  target      TEXT    NOT NULL,
  target_ref  TEXT    NOT NULL,
  state       TEXT    NOT NULL DEFAULT 'pending',
  updated_at  INTEGER NOT NULL,
  CONSTRAINT privacy_request_step_target_closed CHECK (target IN ('tables', 'cell', 'sign_in_provider', 'file_storage', 'projection', 'backup_set', 'processor')),
  CONSTRAINT privacy_request_step_ref_not_blank CHECK (length(trim(target_ref)) > 0),
  CONSTRAINT privacy_request_step_state_closed  CHECK (state IN ('pending', 'done', 'failed', 'not_applicable')),
  CONSTRAINT privacy_request_step_updated_ms    CHECK (updated_at > 0)
) STRICT;
CREATE UNIQUE INDEX privacy_request_step_target_uq ON privacy_request_step (request_id, target, target_ref);

-- Every erasure done in this cell. Permanent. After a restore from a backup the ledger is
-- replayed before the database serves a request, so an erasure reaches the restored copy.
-- It names the tombstone of an erased actor (no personal data), or the row of a person who is
-- not an actor.
CREATE TABLE privacy_erasure_ledger (
  seq             INTEGER PRIMARY KEY AUTOINCREMENT,
  actor_id        BLOB    REFERENCES identity_actor (id) ON DELETE RESTRICT,
  subject_table   TEXT,
  subject_row_id  BLOB,
  request_id      BLOB    REFERENCES privacy_request (id) ON DELETE RESTRICT,
  erased_at       INTEGER NOT NULL,
  CONSTRAINT privacy_erasure_ledger_one_subject  CHECK ((actor_id IS NULL) <> (subject_table IS NULL)),
  CONSTRAINT privacy_erasure_ledger_subject_pair CHECK ((subject_table IS NULL) = (subject_row_id IS NULL)),
  CONSTRAINT privacy_erasure_ledger_erased_ms    CHECK (erased_at > 0)
) STRICT;
CREATE INDEX privacy_erasure_ledger_actor_ix ON privacy_erasure_ledger (actor_id);
CREATE INDEX privacy_erasure_ledger_request_ix ON privacy_erasure_ledger (request_id);

-- Flows that leave this cell: to another cell, an event consumer, an MCP client, a processor.
CREATE TABLE privacy_transfer (
  id                BLOB    PRIMARY KEY NOT NULL,
  destination_kind  TEXT    NOT NULL,
  destination       TEXT    NOT NULL,
  categories        TEXT    NOT NULL,
  mechanism         TEXT    NOT NULL REFERENCES privacy_transfer_mechanism (code) ON DELETE RESTRICT,
  started_at        INTEGER NOT NULL,
  ended_at          INTEGER,
  CONSTRAINT privacy_transfer_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT privacy_transfer_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT privacy_transfer_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT privacy_transfer_kind_closed          CHECK (destination_kind IN ('cell', 'event_consumer', 'mcp_client', 'processor')),
  CONSTRAINT privacy_transfer_destination_not_blank CHECK (length(trim(destination)) > 0),
  CONSTRAINT privacy_transfer_categories_not_blank CHECK (length(trim(categories)) > 0),
  CONSTRAINT privacy_transfer_started_ms           CHECK (started_at > 0),
  CONSTRAINT privacy_transfer_ended_after          CHECK (ended_at >= started_at)
) STRICT;
CREATE INDEX privacy_transfer_mechanism_ix ON privacy_transfer (mechanism);

-- A personal data breach, from detection to closing.
CREATE TABLE privacy_breach (
  id                     BLOB    PRIMARY KEY NOT NULL,
  status                 TEXT    NOT NULL DEFAULT 'detected',
  detected_at            INTEGER NOT NULL,
  notified_authority_at  INTEGER,
  notified_subjects_at   INTEGER,
  revision               INTEGER NOT NULL DEFAULT 1,
  updated_at             INTEGER NOT NULL,
  CONSTRAINT privacy_breach_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT privacy_breach_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT privacy_breach_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT privacy_breach_status_closed      CHECK (status IN ('detected', 'assessed', 'notified', 'closed')),
  CONSTRAINT privacy_breach_detected_ms        CHECK (detected_at > 0),
  CONSTRAINT privacy_breach_authority_after    CHECK (notified_authority_at >= detected_at),
  CONSTRAINT privacy_breach_subjects_after     CHECK (notified_subjects_at >= detected_at),
  CONSTRAINT privacy_breach_revision_min       CHECK (revision >= 1),
  CONSTRAINT privacy_breach_updated_ms         CHECK (updated_at >= detected_at)
) STRICT;

-- What happened. Deletable: it may name the people affected; the breach row stays.
CREATE TABLE privacy_breach_text (
  breach_id    BLOB    PRIMARY KEY NOT NULL REFERENCES privacy_breach (id) ON DELETE RESTRICT,
  description  TEXT    NOT NULL,
  CONSTRAINT privacy_breach_text_description_not_blank CHECK (length(trim(description)) > 0)
) STRICT;

CREATE TABLE platform_region_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES platform_region (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT platform_region_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX platform_region_label_code_locale_uq ON platform_region_label (code, locale);
CREATE INDEX platform_region_label_locale_ix ON platform_region_label (locale);
CREATE TABLE privacy_legal_class_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES privacy_legal_class (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT privacy_legal_class_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX privacy_legal_class_label_code_locale_uq ON privacy_legal_class_label (code, locale);
CREATE INDEX privacy_legal_class_label_locale_ix ON privacy_legal_class_label (locale);
CREATE TABLE privacy_purpose_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES privacy_purpose (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT privacy_purpose_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX privacy_purpose_label_code_locale_uq ON privacy_purpose_label (code, locale);
CREATE INDEX privacy_purpose_label_locale_ix ON privacy_purpose_label (locale);
CREATE TABLE privacy_lawful_basis_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES privacy_lawful_basis (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT privacy_lawful_basis_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX privacy_lawful_basis_label_code_locale_uq ON privacy_lawful_basis_label (code, locale);
CREATE INDEX privacy_lawful_basis_label_locale_ix ON privacy_lawful_basis_label (locale);
CREATE TABLE privacy_refusal_ground_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES privacy_refusal_ground (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT privacy_refusal_ground_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX privacy_refusal_ground_label_code_locale_uq ON privacy_refusal_ground_label (code, locale);
CREATE INDEX privacy_refusal_ground_label_locale_ix ON privacy_refusal_ground_label (locale);
CREATE TABLE privacy_request_kind_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES privacy_request_kind (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT privacy_request_kind_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX privacy_request_kind_label_code_locale_uq ON privacy_request_kind_label (code, locale);
CREATE INDEX privacy_request_kind_label_locale_ix ON privacy_request_kind_label (locale);
CREATE TABLE privacy_transfer_mechanism_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES privacy_transfer_mechanism (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT privacy_transfer_mechanism_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX privacy_transfer_mechanism_label_code_locale_uq ON privacy_transfer_mechanism_label (code, locale);
CREATE INDEX privacy_transfer_mechanism_label_locale_ix ON privacy_transfer_mechanism_label (locale);
CREATE TABLE privacy_jurisdiction_label (
  id      INTEGER PRIMARY KEY,
  code    TEXT    NOT NULL REFERENCES privacy_jurisdiction (code) ON DELETE RESTRICT,
  locale  TEXT    NOT NULL REFERENCES platform_locale (code) ON DELETE RESTRICT,
  label   TEXT    NOT NULL,
  CONSTRAINT privacy_jurisdiction_label_label_not_blank CHECK (length(trim(label)) > 0)
) STRICT;
CREATE UNIQUE INDEX privacy_jurisdiction_label_code_locale_uq ON privacy_jurisdiction_label (code, locale);
CREATE INDEX privacy_jurisdiction_label_locale_ix ON privacy_jurisdiction_label (locale);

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

CREATE TRIGGER identity_actor_fixed BEFORE UPDATE OF id, kind ON identity_actor
BEGIN SELECT RAISE(ABORT, 'identity_actor: id and kind never change'); END;
CREATE TRIGGER identity_actor_erased_once BEFORE UPDATE OF erased_at ON identity_actor
WHEN OLD.erased_at IS NOT NULL AND NEW.erased_at IS NOT OLD.erased_at
BEGIN SELECT RAISE(ABORT, 'identity_actor: an erased actor stays erased'); END;
CREATE TRIGGER identity_actor_no_delete BEFORE DELETE ON identity_actor
BEGIN SELECT RAISE(ABORT, 'identity_actor rows are never deleted; set erased_at'); END;

CREATE TRIGGER schedule_mosque_schedule_no_delete BEFORE DELETE ON schedule_mosque_schedule
BEGIN SELECT RAISE(ABORT, 'schedule_mosque_schedule rows are never deleted'); END;

CREATE TRIGGER stewardship_grant_no_delete BEFORE DELETE ON stewardship_grant
BEGIN SELECT RAISE(ABORT, 'stewardship_grant rows are never deleted; set revoked_at'); END;
CREATE TRIGGER stewardship_grant_fixed BEFORE UPDATE OF id, mosque_id, request_id, granted_at ON stewardship_grant
BEGIN SELECT RAISE(ABORT, 'only revoked_at and revoked_by of stewardship_grant may change, and an actor column only by its release'); END;
CREATE TRIGGER stewardship_grant_actor_id_release BEFORE UPDATE OF actor_id ON stewardship_grant
WHEN NEW.actor_id IS NOT OLD.actor_id
     AND (NEW.actor_id IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.actor_id) IS NULL)
BEGIN SELECT RAISE(ABORT, 'stewardship_grant.actor_id: only a release of an erased actor may change it'); END;
CREATE TRIGGER stewardship_grant_granted_by_release BEFORE UPDATE OF granted_by ON stewardship_grant
WHEN NEW.granted_by IS NOT OLD.granted_by
     AND (NEW.granted_by IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.granted_by) IS NULL)
BEGIN SELECT RAISE(ABORT, 'stewardship_grant.granted_by: only a release of an erased actor may change it'); END;

-- Permanent records: no update and no delete.
CREATE TRIGGER schedule_revision_fixed BEFORE UPDATE OF seq, id, slot_id, kind, predecessor_id, end_date, origin, recorded_at ON schedule_revision
BEGIN SELECT RAISE(ABORT, 'schedule_revision is permanent; add a new revision'); END;
CREATE TRIGGER schedule_revision_author_actor_id_release BEFORE UPDATE OF author_actor_id ON schedule_revision
WHEN NEW.author_actor_id IS NOT OLD.author_actor_id
     AND (NEW.author_actor_id IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.author_actor_id) IS NULL)
BEGIN SELECT RAISE(ABORT, 'schedule_revision.author_actor_id: only a release of an erased actor may change it'); END;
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

CREATE TRIGGER platform_audit_log_fixed BEFORE UPDATE OF id, occurred_at, channel, client_id, action, resource_type, old_revision, new_revision, request_id ON platform_audit_log
BEGIN SELECT RAISE(ABORT, 'platform_audit_log is permanent'); END;
CREATE TRIGGER platform_audit_log_resource_id_release BEFORE UPDATE OF resource_id ON platform_audit_log
WHEN NEW.resource_id IS NOT OLD.resource_id
     AND (NEW.resource_id IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.resource_id) IS NULL)
BEGIN SELECT RAISE(ABORT, 'platform_audit_log.resource_id: only a release of an erased actor named as the resource may change it'); END;
CREATE TRIGGER platform_audit_log_actor_id_release BEFORE UPDATE OF actor_id ON platform_audit_log
WHEN NEW.actor_id IS NOT OLD.actor_id
     AND (NEW.actor_id IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.actor_id) IS NULL)
BEGIN SELECT RAISE(ABORT, 'platform_audit_log.actor_id: only a release of an erased actor may change it'); END;
CREATE TRIGGER platform_audit_log_no_delete BEFORE DELETE ON platform_audit_log
BEGIN SELECT RAISE(ABORT, 'platform_audit_log is permanent'); END;

CREATE TRIGGER platform_domain_event_fixed BEFORE UPDATE OF position, id, aggregate_type, sequence, type, payload_version, payload, occurred_at ON platform_domain_event
BEGIN SELECT RAISE(ABORT, 'platform_domain_event is permanent'); END;
CREATE TRIGGER platform_domain_event_aggregate_id_release BEFORE UPDATE OF aggregate_id ON platform_domain_event
WHEN NEW.aggregate_id IS NOT OLD.aggregate_id
     AND (NEW.aggregate_id IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.aggregate_id) IS NULL)
BEGIN SELECT RAISE(ABORT, 'platform_domain_event.aggregate_id: only a release of an erased actor named as the aggregate may change it'); END;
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
-- Region rules. A mosque lives in the cell of its country's region. The country code of a mosque
-- has no CHECK of its own: it must equal a current platform_region_country row, whose CHECKs
-- give it two upper-case letters. A home-only row lives in
-- the cell where its actor lives. With no platform_cell row or no current residency row, every
-- one of these refuses (fail closed). None of them holds a region name.
-- ====================================================================================

CREATE TRIGGER platform_event_type_no_delete BEFORE DELETE ON platform_event_type
BEGIN SELECT RAISE(ABORT, 'platform_event_type rows are never deleted; set retired_at'); END;
CREATE TRIGGER platform_cell_no_update BEFORE UPDATE ON platform_cell
BEGIN SELECT RAISE(ABORT, 'platform_cell is written once by the migration runner'); END;
CREATE TRIGGER platform_cell_no_delete BEFORE DELETE ON platform_cell
BEGIN SELECT RAISE(ABORT, 'platform_cell is written once by the migration runner'); END;
CREATE TRIGGER platform_region_no_delete BEFORE DELETE ON platform_region
BEGIN SELECT RAISE(ABORT, 'platform_region rows are never deleted; set retired_at'); END;
CREATE TRIGGER platform_region_country_no_delete BEFORE DELETE ON platform_region_country
BEGIN SELECT RAISE(ABORT, 'platform_region_country rows are never deleted; set until'); END;
CREATE TRIGGER platform_region_country_fixed BEFORE UPDATE OF id, country_code, subdivision, region, since ON platform_region_country
BEGIN SELECT RAISE(ABORT, 'only until of platform_region_country may change'); END;
-- After any change to the map, every mosque this cell holds must still resolve to this cell's
-- region: the most specific current row of its place, as the mosque triggers read it, on the map
-- as it will be (the NEW row counts when it is current; the row being changed is left out by its
-- id). Moving mosques between cells is not built, so a change that would leave one behind is
-- refused. A change touches one country, so only the mosques of NEW.country_code are read; the
-- others keep their rows (region.rs, theorem_change_keeps_other_countries).
CREATE TRIGGER platform_region_country_keeps_held_insert BEFORE INSERT ON platform_region_country
WHEN EXISTS (SELECT 1 FROM platform_cell AS c JOIN directory_mosque AS m ON m.country_code = NEW.country_code
            WHERE c.region IS NOT COALESCE(
               CASE WHEN NEW.until IS NULL AND NEW.subdivision = m.subdivision THEN NEW.region END,
               (SELECT rc.region FROM platform_region_country AS rc
                WHERE rc.id IS NOT NEW.id AND rc.country_code = m.country_code AND rc.subdivision = m.subdivision AND rc.until IS NULL),
               CASE WHEN NEW.until IS NULL AND NEW.subdivision = '' THEN NEW.region END,
               (SELECT rc.region FROM platform_region_country AS rc
                WHERE rc.id IS NOT NEW.id AND rc.country_code = m.country_code AND rc.subdivision = '' AND rc.until IS NULL)))
BEGIN SELECT RAISE(ABORT, 'platform_region_country: this cell holds mosques of the place; moving them is not built'); END;
CREATE TRIGGER platform_region_country_keeps_held_until BEFORE UPDATE OF until ON platform_region_country
WHEN EXISTS (SELECT 1 FROM platform_cell AS c JOIN directory_mosque AS m ON m.country_code = NEW.country_code
            WHERE c.region IS NOT COALESCE(
               CASE WHEN NEW.until IS NULL AND NEW.subdivision = m.subdivision THEN NEW.region END,
               (SELECT rc.region FROM platform_region_country AS rc
                WHERE rc.id IS NOT NEW.id AND rc.country_code = m.country_code AND rc.subdivision = m.subdivision AND rc.until IS NULL),
               CASE WHEN NEW.until IS NULL AND NEW.subdivision = '' THEN NEW.region END,
               (SELECT rc.region FROM platform_region_country AS rc
                WHERE rc.id IS NOT NEW.id AND rc.country_code = m.country_code AND rc.subdivision = '' AND rc.until IS NULL)))
BEGIN SELECT RAISE(ABORT, 'platform_region_country: this cell holds mosques of the place; moving them is not built'); END;
CREATE TRIGGER identity_actor_residency_fixed BEFORE UPDATE OF id, actor_id, region, since ON identity_actor_residency
BEGIN SELECT RAISE(ABORT, 'only until of identity_actor_residency may change'); END;

-- The region of a mosque's place is the current row of its (country, subdivision), or else of
-- its country as a whole (subdivision ''). The mosque is refused unless that region is this
-- cell's: also when the place has no row, and in a database with no cell row.
CREATE TRIGGER directory_mosque_region_insert BEFORE INSERT ON directory_mosque
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c WHERE c.region = COALESCE(
                   (SELECT rc.region FROM platform_region_country AS rc
                    WHERE rc.country_code = NEW.country_code AND rc.subdivision = NEW.subdivision AND rc.until IS NULL),
                   (SELECT rc.region FROM platform_region_country AS rc
                    WHERE rc.country_code = NEW.country_code AND rc.subdivision = '' AND rc.until IS NULL)))
BEGIN SELECT RAISE(ABORT, 'directory_mosque: the country does not belong to this cell'); END;
CREATE TRIGGER directory_mosque_region_country BEFORE UPDATE OF country_code, subdivision ON directory_mosque
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c WHERE c.region = COALESCE(
                   (SELECT rc.region FROM platform_region_country AS rc
                    WHERE rc.country_code = NEW.country_code AND rc.subdivision = NEW.subdivision AND rc.until IS NULL),
                   (SELECT rc.region FROM platform_region_country AS rc
                    WHERE rc.country_code = NEW.country_code AND rc.subdivision = '' AND rc.until IS NULL)))
BEGIN SELECT RAISE(ABORT, 'directory_mosque: the country does not belong to this cell'); END;

CREATE TRIGGER identity_profile_home BEFORE INSERT ON identity_profile
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = NEW.actor_id AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'identity_profile: the actor does not live in this cell'); END;
CREATE TRIGGER identity_profile_private_home BEFORE INSERT ON identity_profile_private
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = NEW.actor_id AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'identity_profile_private: the actor does not live in this cell'); END;
CREATE TRIGGER identity_notification_preference_home BEFORE INSERT ON identity_notification_preference
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = NEW.actor_id AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'identity_notification_preference: the actor does not live in this cell'); END;
CREATE TRIGGER identity_actor_account_home BEFORE INSERT ON identity_actor_account
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = NEW.actor_id AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'identity_actor_account: the actor does not live in this cell'); END;
CREATE TRIGGER identity_actor_login_home BEFORE INSERT ON identity_actor_login
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = NEW.actor_id AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'identity_actor_login: the actor does not live in this cell'); END;
CREATE TRIGGER identity_actor_presence_home BEFORE INSERT ON identity_actor_presence
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = NEW.actor_id AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'identity_actor_presence: the actor does not live in this cell'); END;
CREATE TRIGGER privacy_consent_home BEFORE INSERT ON privacy_consent
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = NEW.actor_id AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'privacy_consent: the actor does not live in this cell'); END;
CREATE TRIGGER mcp_grant_home BEFORE INSERT ON mcp_grant
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = NEW.actor_id AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'mcp_grant: the actor does not live in this cell'); END;
CREATE TRIGGER mcp_input_request_home BEFORE INSERT ON mcp_input_request
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = NEW.actor_id AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'mcp_input_request: the actor does not live in this cell'); END;
-- Passes in a provisioned cell when the row has no actor or its actor lives here. Refused when
-- the actor lives elsewhere, has no residency, or has no row, and refused in a cell that is not
-- provisioned.
CREATE TRIGGER mcp_task_home BEFORE INSERT ON mcp_task
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c
                 LEFT JOIN identity_actor_residency AS r ON r.region = c.region AND r.actor_id = NEW.actor_id AND r.until IS NULL
                 WHERE NEW.actor_id IS NULL OR r.id IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'mcp_task: the actor does not live in this cell'); END;
-- Passes in a provisioned cell when the row has no actor or its actor lives here. Refused when
-- the actor lives elsewhere, has no residency, or has no row, and refused in a cell that is not
-- provisioned.
CREATE TRIGGER mcp_call_home BEFORE INSERT ON mcp_call
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c
                 LEFT JOIN identity_actor_residency AS r ON r.region = c.region AND r.actor_id = NEW.actor_id AND r.until IS NULL
                 WHERE NEW.actor_id IS NULL OR r.id IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'mcp_call: the actor does not live in this cell'); END;
-- Passes in a provisioned cell when the row has no actor or its actor lives here. Refused when
-- the actor lives elsewhere, has no residency, or has no row, and refused in a cell that is not
-- provisioned.
CREATE TRIGGER privacy_request_home BEFORE INSERT ON privacy_request
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c
                 LEFT JOIN identity_actor_residency AS r ON r.region = c.region AND r.actor_id = NEW.actor_id AND r.until IS NULL
                 WHERE NEW.actor_id IS NULL OR r.id IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'privacy_request: the actor does not live in this cell'); END;
CREATE TRIGGER mcp_grant_scope_home BEFORE INSERT ON mcp_grant_scope
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = (SELECT actor_id FROM mcp_grant WHERE id = NEW.grant_id) AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'mcp_grant_scope: the actor does not live in this cell'); END;
CREATE TRIGGER mcp_token_home BEFORE INSERT ON mcp_token
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c JOIN identity_actor_residency AS r ON r.region = c.region
                WHERE r.actor_id = (SELECT actor_id FROM mcp_grant WHERE id = NEW.grant_id) AND r.until IS NULL)
BEGIN SELECT RAISE(ABORT, 'mcp_token: the actor does not live in this cell'); END;

CREATE TRIGGER privacy_request_text_home BEFORE INSERT ON privacy_request_text
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c
                 LEFT JOIN identity_actor_residency AS r ON r.region = c.region AND r.until IS NULL
                      AND r.actor_id = (SELECT actor_id FROM privacy_request WHERE id = NEW.request_id)
                 WHERE (SELECT actor_id FROM privacy_request WHERE id = NEW.request_id) IS NULL OR r.id IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'privacy_request_text: the actor does not live in this cell'); END;
CREATE TRIGGER privacy_request_step_home BEFORE INSERT ON privacy_request_step
WHEN NOT EXISTS (SELECT 1 FROM platform_cell AS c
                 LEFT JOIN identity_actor_residency AS r ON r.region = c.region AND r.until IS NULL
                      AND r.actor_id = (SELECT actor_id FROM privacy_request WHERE id = NEW.request_id)
                 WHERE (SELECT actor_id FROM privacy_request WHERE id = NEW.request_id) IS NULL OR r.id IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'privacy_request_step: the actor does not live in this cell'); END;
CREATE TRIGGER identity_actor_presence_needs_consent BEFORE INSERT ON identity_actor_presence
WHEN NEW.consent_id IS NULL AND (SELECT needs_consent FROM privacy_transfer_mechanism WHERE code = NEW.mechanism) = 1
BEGIN SELECT RAISE(ABORT, 'identity_actor_presence: this mechanism needs a consent'); END;
CREATE TRIGGER identity_actor_presence_fixed BEFORE UPDATE ON identity_actor_presence
BEGIN SELECT RAISE(ABORT, 'identity_actor_presence rows do not change; delete them at erasure'); END;

CREATE TRIGGER platform_data_table_fixed BEFORE UPDATE OF id, table_name, residency, erasure, content_owner, purpose, since ON platform_data_table
BEGIN SELECT RAISE(ABORT, 'only until of platform_data_table may change; add a new row'); END;
CREATE TRIGGER platform_data_table_no_delete BEFORE DELETE ON platform_data_table
BEGIN SELECT RAISE(ABORT, 'platform_data_table rows are never deleted; set until'); END;
CREATE TRIGGER platform_data_dictionary_fixed BEFORE UPDATE OF id, table_name, column_name, category, subject, legal_class, is_published, note, since ON platform_data_dictionary
BEGIN SELECT RAISE(ABORT, 'only until of platform_data_dictionary may change; add a new row'); END;
CREATE TRIGGER platform_data_dictionary_no_delete BEFORE DELETE ON platform_data_dictionary
BEGIN SELECT RAISE(ABORT, 'platform_data_dictionary rows are never deleted; set until'); END;
CREATE TRIGGER privacy_retention_no_delete BEFORE DELETE ON privacy_retention
BEGIN SELECT RAISE(ABORT, 'privacy_retention rows are never deleted; set until'); END;
CREATE TRIGGER privacy_retention_fixed BEFORE UPDATE OF id, table_name, jurisdiction, days, since ON privacy_retention
BEGIN SELECT RAISE(ABORT, 'only until of privacy_retention may change'); END;
CREATE TRIGGER privacy_processing_record_no_delete BEFORE DELETE ON privacy_processing_record
BEGIN SELECT RAISE(ABORT, 'privacy_processing_record is permanent; insert a new version'); END;
CREATE TRIGGER privacy_processing_record_fixed BEFORE UPDATE OF id, purpose, lawful_basis, categories, recipients, retention, transfers, supersedes_id, created_at ON privacy_processing_record
BEGIN SELECT RAISE(ABORT, 'privacy_processing_record is permanent; insert a new version'); END;
CREATE TRIGGER privacy_processing_record_created_by_release BEFORE UPDATE OF created_by ON privacy_processing_record
WHEN NEW.created_by IS NOT OLD.created_by
     AND (NEW.created_by IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.created_by) IS NULL)
BEGIN SELECT RAISE(ABORT, 'privacy_processing_record.created_by: only a release of an erased actor may change it'); END;
CREATE TRIGGER privacy_consent_fixed BEFORE UPDATE OF id, actor_id, purpose, notice_version, notice_locale, is_explicit, given_at ON privacy_consent
BEGIN SELECT RAISE(ABORT, 'only withdrawn_at of privacy_consent may change'); END;
CREATE TRIGGER privacy_request_fixed BEFORE UPDATE OF id, kind, jurisdiction, subject_table, subject_row_id, received_at ON privacy_request
BEGIN SELECT RAISE(ABORT, 'a privacy request keeps its kind, jurisdiction, subject and receipt time'); END;
CREATE TRIGGER privacy_request_actor_id_release BEFORE UPDATE OF actor_id ON privacy_request
WHEN NEW.actor_id IS NOT OLD.actor_id
     AND (NEW.actor_id IS NOT X'00000000000070008000000000000001' OR (SELECT erased_at FROM identity_actor WHERE id = OLD.actor_id) IS NULL)
BEGIN SELECT RAISE(ABORT, 'privacy_request.actor_id: only a release of an erased actor may change it'); END;
CREATE TRIGGER privacy_request_no_delete BEFORE DELETE ON privacy_request
BEGIN SELECT RAISE(ABORT, 'privacy_request rows are never deleted'); END;
CREATE TRIGGER privacy_request_step_no_delete BEFORE DELETE ON privacy_request_step
BEGIN SELECT RAISE(ABORT, 'privacy_request_step rows are never deleted'); END;
CREATE TRIGGER privacy_request_step_fixed BEFORE UPDATE OF id, request_id, target, target_ref ON privacy_request_step
BEGIN SELECT RAISE(ABORT, 'only state and updated_at of privacy_request_step may change'); END;
CREATE TRIGGER privacy_erasure_ledger_no_update BEFORE UPDATE ON privacy_erasure_ledger
BEGIN SELECT RAISE(ABORT, 'privacy_erasure_ledger is permanent'); END;
CREATE TRIGGER privacy_erasure_ledger_no_delete BEFORE DELETE ON privacy_erasure_ledger
BEGIN SELECT RAISE(ABORT, 'privacy_erasure_ledger is permanent'); END;
CREATE TRIGGER privacy_transfer_no_delete BEFORE DELETE ON privacy_transfer
BEGIN SELECT RAISE(ABORT, 'privacy_transfer rows are never deleted; set ended_at'); END;
CREATE TRIGGER privacy_transfer_fixed BEFORE UPDATE OF id, destination_kind, destination, categories, mechanism, started_at ON privacy_transfer
BEGIN SELECT RAISE(ABORT, 'only ended_at of privacy_transfer may change'); END;
CREATE TRIGGER privacy_breach_no_delete BEFORE DELETE ON privacy_breach
BEGIN SELECT RAISE(ABORT, 'privacy_breach rows are never deleted'); END;
CREATE TRIGGER privacy_legal_class_no_delete BEFORE DELETE ON privacy_legal_class
BEGIN SELECT RAISE(ABORT, 'privacy_legal_class rows are never deleted; set retired_at'); END;
CREATE TRIGGER privacy_purpose_no_delete BEFORE DELETE ON privacy_purpose
BEGIN SELECT RAISE(ABORT, 'privacy_purpose rows are never deleted; set retired_at'); END;
CREATE TRIGGER privacy_lawful_basis_no_delete BEFORE DELETE ON privacy_lawful_basis
BEGIN SELECT RAISE(ABORT, 'privacy_lawful_basis rows are never deleted; set retired_at'); END;
CREATE TRIGGER privacy_refusal_ground_no_delete BEFORE DELETE ON privacy_refusal_ground
BEGIN SELECT RAISE(ABORT, 'privacy_refusal_ground rows are never deleted; set retired_at'); END;
CREATE TRIGGER privacy_request_kind_no_delete BEFORE DELETE ON privacy_request_kind
BEGIN SELECT RAISE(ABORT, 'privacy_request_kind rows are never deleted; set retired_at'); END;
CREATE TRIGGER privacy_transfer_mechanism_no_delete BEFORE DELETE ON privacy_transfer_mechanism
BEGIN SELECT RAISE(ABORT, 'privacy_transfer_mechanism rows are never deleted; set retired_at'); END;
CREATE TRIGGER privacy_jurisdiction_no_delete BEFORE DELETE ON privacy_jurisdiction
BEGIN SELECT RAISE(ABORT, 'privacy_jurisdiction rows are never deleted; set retired_at'); END;

CREATE TRIGGER privacy_request_status_start BEFORE INSERT ON privacy_request
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'privacy_request' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'privacy_request.status: a new row starts in the initial state'); END;
CREATE TRIGGER privacy_request_status_move BEFORE UPDATE OF status ON privacy_request
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'privacy_request' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'privacy_request' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'privacy_request.status: this move is not in the lifecycle'); END;
CREATE TRIGGER privacy_request_step_state_start BEFORE INSERT ON privacy_request_step
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'privacy_request_step' AND state = NEW.state) = 0
BEGIN SELECT RAISE(ABORT, 'privacy_request_step.state: a new row starts in the initial state'); END;
CREATE TRIGGER privacy_request_step_state_move BEFORE UPDATE OF state ON privacy_request_step
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'privacy_request_step' AND s.state = NEW.state
      AND s.state IS NOT OLD.state AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'privacy_request_step' AND t.from_state = OLD.state AND t.to_state = NEW.state)) = 1
BEGIN SELECT RAISE(ABORT, 'privacy_request_step.state: this move is not in the lifecycle'); END;
CREATE TRIGGER privacy_breach_status_start BEFORE INSERT ON privacy_breach
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'privacy_breach' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'privacy_breach.status: a new row starts in the initial state'); END;
CREATE TRIGGER privacy_breach_status_move BEFORE UPDATE OF status ON privacy_breach
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'privacy_breach' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'privacy_breach' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'privacy_breach.status: this move is not in the lifecycle'); END;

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
  ('actor_id',          'subject',     'blob',    'supplied', 'Actor'),
  ('actor_kind',        'subject',     'text',    'derived',  'Kind of actor'),
  ('platform_role',     'subject',     'text',    'assigned', 'Platform role'),
  ('steward_of_mosque', 'subject',     'blob',    'derived',  'Steward of mosque'),
  ('suspended',         'subject',     'integer', 'assigned', 'Suspended'),
  ('good_standing',     'subject',     'integer', 'assigned', 'Confirmed by the home cell'),
  ('verified',          'subject',     'integer', 'supplied', 'Verified account'),
  ('mosque_id',         'resource',    'blob',    'derived',  'Mosque'),
  ('owner_actor_id',    'resource',    'blob',    'derived',  'Owner'),
  ('country_code',      'resource',    'text',    'derived',  'Country'),
  ('status',            'resource',    'text',    'derived',  'Status'),
  ('required_scope',    'action',      'text',    'derived',  'Required scope'),
  ('actor_erased',      'subject',     'integer', 'derived',  'Erased actor'),
  ('home_region',       'subject',     'text',    'derived',  'Home region'),
  ('region',            'resource',    'text',    'supplied', 'Region of the resource'),
  ('cell_region',       'environment', 'text',    'derived',  'Region of the cell that decides'),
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

-- Regions and cells. Which regions exist and which country maps where is the owner's
-- decision; the user named Bangladesh and the European Union. Only Bangladesh is mapped.
INSERT INTO platform_region (code, label) VALUES ('bd', 'Bangladesh'), ('eu', 'European Union'), ('world', 'Rest of the world');
-- Every ISO 3166-1 alpha-2 code, 249 of them (the iso-codes data of the Debian project, read
-- 2026-11-28, checked against the Wikipedia list of officially assigned codes on the same day).
-- BD to bd; the 27 EU member states and Iceland, Liechtenstein and Norway (the EEA) to eu; every
-- other code to world. A code is valid only as a key of this table, so there is no default
-- region. The United Kingdom, Switzerland, the territories of EU states that have their own code,
-- and user-assigned codes such as XK are open decisions (database-design.md, section 13).
INSERT INTO platform_region_country (country_code, region, since) VALUES
  ('AD', 'world', 1764288000000),
  ('AE', 'world', 1764288000000),
  ('AF', 'world', 1764288000000),
  ('AG', 'world', 1764288000000),
  ('AI', 'world', 1764288000000),
  ('AL', 'world', 1764288000000),
  ('AM', 'world', 1764288000000),
  ('AO', 'world', 1764288000000),
  ('AQ', 'world', 1764288000000),
  ('AR', 'world', 1764288000000),
  ('AS', 'world', 1764288000000),
  ('AT', 'eu', 1764288000000),
  ('AU', 'world', 1764288000000),
  ('AW', 'world', 1764288000000),
  ('AX', 'world', 1764288000000),
  ('AZ', 'world', 1764288000000),
  ('BA', 'world', 1764288000000),
  ('BB', 'world', 1764288000000),
  ('BD', 'bd', 1764288000000),
  ('BE', 'eu', 1764288000000),
  ('BF', 'world', 1764288000000),
  ('BG', 'eu', 1764288000000),
  ('BH', 'world', 1764288000000),
  ('BI', 'world', 1764288000000),
  ('BJ', 'world', 1764288000000),
  ('BL', 'world', 1764288000000),
  ('BM', 'world', 1764288000000),
  ('BN', 'world', 1764288000000),
  ('BO', 'world', 1764288000000),
  ('BQ', 'world', 1764288000000),
  ('BR', 'world', 1764288000000),
  ('BS', 'world', 1764288000000),
  ('BT', 'world', 1764288000000),
  ('BV', 'world', 1764288000000),
  ('BW', 'world', 1764288000000),
  ('BY', 'world', 1764288000000),
  ('BZ', 'world', 1764288000000),
  ('CA', 'world', 1764288000000),
  ('CC', 'world', 1764288000000),
  ('CD', 'world', 1764288000000),
  ('CF', 'world', 1764288000000),
  ('CG', 'world', 1764288000000),
  ('CH', 'world', 1764288000000),
  ('CI', 'world', 1764288000000),
  ('CK', 'world', 1764288000000),
  ('CL', 'world', 1764288000000),
  ('CM', 'world', 1764288000000),
  ('CN', 'world', 1764288000000),
  ('CO', 'world', 1764288000000),
  ('CR', 'world', 1764288000000),
  ('CU', 'world', 1764288000000),
  ('CV', 'world', 1764288000000),
  ('CW', 'world', 1764288000000),
  ('CX', 'world', 1764288000000),
  ('CY', 'eu', 1764288000000),
  ('CZ', 'eu', 1764288000000),
  ('DE', 'eu', 1764288000000),
  ('DJ', 'world', 1764288000000),
  ('DK', 'eu', 1764288000000),
  ('DM', 'world', 1764288000000),
  ('DO', 'world', 1764288000000),
  ('DZ', 'world', 1764288000000),
  ('EC', 'world', 1764288000000),
  ('EE', 'eu', 1764288000000),
  ('EG', 'world', 1764288000000),
  ('EH', 'world', 1764288000000),
  ('ER', 'world', 1764288000000),
  ('ES', 'eu', 1764288000000),
  ('ET', 'world', 1764288000000),
  ('FI', 'eu', 1764288000000),
  ('FJ', 'world', 1764288000000),
  ('FK', 'world', 1764288000000),
  ('FM', 'world', 1764288000000),
  ('FO', 'world', 1764288000000),
  ('FR', 'eu', 1764288000000),
  ('GA', 'world', 1764288000000),
  ('GB', 'world', 1764288000000),
  ('GD', 'world', 1764288000000),
  ('GE', 'world', 1764288000000),
  ('GF', 'world', 1764288000000),
  ('GG', 'world', 1764288000000),
  ('GH', 'world', 1764288000000),
  ('GI', 'world', 1764288000000),
  ('GL', 'world', 1764288000000),
  ('GM', 'world', 1764288000000),
  ('GN', 'world', 1764288000000),
  ('GP', 'world', 1764288000000),
  ('GQ', 'world', 1764288000000),
  ('GR', 'eu', 1764288000000),
  ('GS', 'world', 1764288000000),
  ('GT', 'world', 1764288000000),
  ('GU', 'world', 1764288000000),
  ('GW', 'world', 1764288000000),
  ('GY', 'world', 1764288000000),
  ('HK', 'world', 1764288000000),
  ('HM', 'world', 1764288000000),
  ('HN', 'world', 1764288000000),
  ('HR', 'eu', 1764288000000),
  ('HT', 'world', 1764288000000),
  ('HU', 'eu', 1764288000000),
  ('ID', 'world', 1764288000000),
  ('IE', 'eu', 1764288000000),
  ('IL', 'world', 1764288000000),
  ('IM', 'world', 1764288000000),
  ('IN', 'world', 1764288000000),
  ('IO', 'world', 1764288000000),
  ('IQ', 'world', 1764288000000),
  ('IR', 'world', 1764288000000),
  ('IS', 'eu', 1764288000000),
  ('IT', 'eu', 1764288000000),
  ('JE', 'world', 1764288000000),
  ('JM', 'world', 1764288000000),
  ('JO', 'world', 1764288000000),
  ('JP', 'world', 1764288000000),
  ('KE', 'world', 1764288000000),
  ('KG', 'world', 1764288000000),
  ('KH', 'world', 1764288000000),
  ('KI', 'world', 1764288000000),
  ('KM', 'world', 1764288000000),
  ('KN', 'world', 1764288000000),
  ('KP', 'world', 1764288000000),
  ('KR', 'world', 1764288000000),
  ('KW', 'world', 1764288000000),
  ('KY', 'world', 1764288000000),
  ('KZ', 'world', 1764288000000),
  ('LA', 'world', 1764288000000),
  ('LB', 'world', 1764288000000),
  ('LC', 'world', 1764288000000),
  ('LI', 'eu', 1764288000000),
  ('LK', 'world', 1764288000000),
  ('LR', 'world', 1764288000000),
  ('LS', 'world', 1764288000000),
  ('LT', 'eu', 1764288000000),
  ('LU', 'eu', 1764288000000),
  ('LV', 'eu', 1764288000000),
  ('LY', 'world', 1764288000000),
  ('MA', 'world', 1764288000000),
  ('MC', 'world', 1764288000000),
  ('MD', 'world', 1764288000000),
  ('ME', 'world', 1764288000000),
  ('MF', 'world', 1764288000000),
  ('MG', 'world', 1764288000000),
  ('MH', 'world', 1764288000000),
  ('MK', 'world', 1764288000000),
  ('ML', 'world', 1764288000000),
  ('MM', 'world', 1764288000000),
  ('MN', 'world', 1764288000000),
  ('MO', 'world', 1764288000000),
  ('MP', 'world', 1764288000000),
  ('MQ', 'world', 1764288000000),
  ('MR', 'world', 1764288000000),
  ('MS', 'world', 1764288000000),
  ('MT', 'eu', 1764288000000),
  ('MU', 'world', 1764288000000),
  ('MV', 'world', 1764288000000),
  ('MW', 'world', 1764288000000),
  ('MX', 'world', 1764288000000),
  ('MY', 'world', 1764288000000),
  ('MZ', 'world', 1764288000000),
  ('NA', 'world', 1764288000000),
  ('NC', 'world', 1764288000000),
  ('NE', 'world', 1764288000000),
  ('NF', 'world', 1764288000000),
  ('NG', 'world', 1764288000000),
  ('NI', 'world', 1764288000000),
  ('NL', 'eu', 1764288000000),
  ('NO', 'eu', 1764288000000),
  ('NP', 'world', 1764288000000),
  ('NR', 'world', 1764288000000),
  ('NU', 'world', 1764288000000),
  ('NZ', 'world', 1764288000000),
  ('OM', 'world', 1764288000000),
  ('PA', 'world', 1764288000000),
  ('PE', 'world', 1764288000000),
  ('PF', 'world', 1764288000000),
  ('PG', 'world', 1764288000000),
  ('PH', 'world', 1764288000000),
  ('PK', 'world', 1764288000000),
  ('PL', 'eu', 1764288000000),
  ('PM', 'world', 1764288000000),
  ('PN', 'world', 1764288000000),
  ('PR', 'world', 1764288000000),
  ('PS', 'world', 1764288000000),
  ('PT', 'eu', 1764288000000),
  ('PW', 'world', 1764288000000),
  ('PY', 'world', 1764288000000),
  ('QA', 'world', 1764288000000),
  ('RE', 'world', 1764288000000),
  ('RO', 'eu', 1764288000000),
  ('RS', 'world', 1764288000000),
  ('RU', 'world', 1764288000000),
  ('RW', 'world', 1764288000000),
  ('SA', 'world', 1764288000000),
  ('SB', 'world', 1764288000000),
  ('SC', 'world', 1764288000000),
  ('SD', 'world', 1764288000000),
  ('SE', 'eu', 1764288000000),
  ('SG', 'world', 1764288000000),
  ('SH', 'world', 1764288000000),
  ('SI', 'eu', 1764288000000),
  ('SJ', 'world', 1764288000000),
  ('SK', 'eu', 1764288000000),
  ('SL', 'world', 1764288000000),
  ('SM', 'world', 1764288000000),
  ('SN', 'world', 1764288000000),
  ('SO', 'world', 1764288000000),
  ('SR', 'world', 1764288000000),
  ('SS', 'world', 1764288000000),
  ('ST', 'world', 1764288000000),
  ('SV', 'world', 1764288000000),
  ('SX', 'world', 1764288000000),
  ('SY', 'world', 1764288000000),
  ('SZ', 'world', 1764288000000),
  ('TC', 'world', 1764288000000),
  ('TD', 'world', 1764288000000),
  ('TF', 'world', 1764288000000),
  ('TG', 'world', 1764288000000),
  ('TH', 'world', 1764288000000),
  ('TJ', 'world', 1764288000000),
  ('TK', 'world', 1764288000000),
  ('TL', 'world', 1764288000000),
  ('TM', 'world', 1764288000000),
  ('TN', 'world', 1764288000000),
  ('TO', 'world', 1764288000000),
  ('TR', 'world', 1764288000000),
  ('TT', 'world', 1764288000000),
  ('TV', 'world', 1764288000000),
  ('TW', 'world', 1764288000000),
  ('TZ', 'world', 1764288000000),
  ('UA', 'world', 1764288000000),
  ('UG', 'world', 1764288000000),
  ('UM', 'world', 1764288000000),
  ('US', 'world', 1764288000000),
  ('UY', 'world', 1764288000000),
  ('UZ', 'world', 1764288000000),
  ('VA', 'world', 1764288000000),
  ('VC', 'world', 1764288000000),
  ('VE', 'world', 1764288000000),
  ('VG', 'world', 1764288000000),
  ('VI', 'world', 1764288000000),
  ('VN', 'world', 1764288000000),
  ('VU', 'world', 1764288000000),
  ('WF', 'world', 1764288000000),
  ('WS', 'world', 1764288000000),
  ('YE', 'world', 1764288000000),
  ('YT', 'world', 1764288000000),
  ('ZA', 'world', 1764288000000),
  ('ZM', 'world', 1764288000000),
  ('ZW', 'world', 1764288000000);

-- The two seeded actors, the same in every cell. Neither has a residency row.
INSERT INTO identity_actor (id, kind, erased_at) VALUES
  (X'00000000000070008000000000000001', 'erased', 1764288000000),
  (X'00000000000070008000000000000002', 'system', NULL);

-- Data protection lookups. The classes are those of the Personal Data Protection Act 2026 of
-- Bangladesh, s. 29(1), in our translation of the Bengali text. The transfer bases are those of
-- s. 29(3) as read: the data subject's consent, or a contract for goods or services. A lawyer
-- confirms every seeded value; the lawful bases, refusal grounds and response times are left to
-- the owner.
INSERT INTO privacy_legal_class (code, label) VALUES
  ('public', 'Public or open'), ('internal', 'Internal'), ('confidential', 'Confidential'), ('restricted', 'Restricted');
INSERT INTO privacy_transfer_mechanism (code, label, needs_consent) VALUES
  ('consent', 'The data subject''s consent', 1),
  ('contract', 'A contract for goods or services with the data subject', 0);
INSERT INTO privacy_jurisdiction (code, label) VALUES ('bd', 'Bangladesh'), ('eu', 'European Union');
INSERT INTO privacy_request_kind (code, label) VALUES
  ('access', 'Access'), ('rectification', 'Correction'), ('erasure', 'Erasure'), ('restriction', 'Restriction'),
  ('portability', 'Portability'), ('objection', 'Objection'), ('consent_withdrawal', 'Withdrawal of consent');
INSERT INTO privacy_purpose (code, label) VALUES
  ('directory', 'Running the mosque directory'), ('notifications', 'Notifications'),
  ('community', 'Follows, reviews and events'), ('mcp_access', 'Access by AI clients'), ('security', 'Security and audit'),
  ('account', 'Running the account'), ('data_protection', 'Answering data protection duties');

-- The lifecycles of the privacy context (proposals).
INSERT INTO platform_lifecycle (code, table_name, column_name) VALUES
  ('privacy_request', 'privacy_request', 'status'),
  ('privacy_breach', 'privacy_breach', 'status'),
  ('privacy_request_step', 'privacy_request_step', 'state');
INSERT INTO platform_lifecycle_state (id, lifecycle, state, is_initial, is_final, label) VALUES
  (47, 'privacy_request', 'received', 1, 0, 'Received'),
  (48, 'privacy_request', 'verified', 0, 0, 'Verified'),
  (49, 'privacy_request', 'in_progress', 0, 0, 'In progress'),
  (50, 'privacy_request', 'completed', 0, 1, 'Completed'),
  (51, 'privacy_request', 'refused', 0, 1, 'Refused'),
  (52, 'privacy_request', 'withdrawn', 0, 1, 'Withdrawn'),
  (53, 'privacy_breach', 'detected', 1, 0, 'Detected'),
  (54, 'privacy_breach', 'assessed', 0, 0, 'Assessed'),
  (55, 'privacy_breach', 'notified', 0, 0, 'Notified'),
  (56, 'privacy_breach', 'closed', 0, 1, 'Closed'),
  (57, 'privacy_request_step', 'pending', 1, 0, 'Pending'),
  (58, 'privacy_request_step', 'done', 0, 1, 'Done'),
  (59, 'privacy_request_step', 'failed', 0, 0, 'Failed'),
  (60, 'privacy_request_step', 'not_applicable', 0, 1, 'Not applicable');
INSERT INTO platform_lifecycle_transition (lifecycle, from_state, event, to_state) VALUES
  ('privacy_request', 'received', 'verify', 'verified'),
  ('privacy_request', 'received', 'refuse', 'refused'),
  ('privacy_request', 'received', 'withdraw', 'withdrawn'),
  ('privacy_request', 'verified', 'start', 'in_progress'),
  ('privacy_request', 'verified', 'refuse', 'refused'),
  ('privacy_request', 'verified', 'withdraw', 'withdrawn'),
  ('privacy_request', 'in_progress', 'complete', 'completed'),
  ('privacy_request', 'in_progress', 'refuse', 'refused'),
  ('privacy_breach', 'detected', 'assess', 'assessed'),
  ('privacy_breach', 'assessed', 'notify', 'notified'),
  ('privacy_breach', 'assessed', 'close', 'closed'),
  ('privacy_breach', 'notified', 'close', 'closed'),
  ('privacy_request_step', 'pending', 'finish', 'done'),
  ('privacy_request_step', 'pending', 'fail', 'failed'),
  ('privacy_request_step', 'failed', 'retry', 'pending'),
  ('privacy_request_step', 'pending', 'skip', 'not_applicable');

-- BEGIN data dictionary (generated; one row for each table and each column)
INSERT INTO platform_data_table (table_name, residency, erasure, content_owner, purpose, since) VALUES
  ('platform_locale', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_lifecycle', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_lifecycle_state', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_lifecycle_state_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_lifecycle_transition', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('identity_actor', 'local', 'tombstone', 'person', 'account', 1764288000000),
  ('identity_actor_account', 'home_only', 'delete_row', 'person', 'account', 1764288000000),
  ('identity_actor_login', 'home_only', 'delete_row', 'person', 'account', 1764288000000),
  ('identity_profile', 'home_only', 'delete_row', 'person', 'account', 1764288000000),
  ('identity_profile_private', 'home_only', 'delete_row', 'person', 'account', 1764288000000),
  ('identity_notification_channel', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('identity_notification_preference', 'home_only', 'delete_row', 'person', 'notifications', 1764288000000),
  ('directory_admin_level', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('directory_admin_area', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('directory_admin_area_name', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('directory_mosque', 'local', 'release', 'mosque', 'directory', 1764288000000),
  ('directory_mosque_translation', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('directory_mosque_slug', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('directory_mosque_contact_private', 'local', 'set_null', 'mosque', 'directory', 1764288000000),
  ('directory_facility_kind', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('directory_mosque_facility', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('directory_staff_role', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('directory_mosque_staff', 'local', 'delete_row', 'mosque', 'directory', 1764288000000),
  ('directory_mosque_staff_translation', 'local', 'delete_row', 'mosque', 'directory', 1764288000000),
  ('directory_staff_contact_private', 'local', 'delete_row', 'mosque', 'directory', 1764288000000),
  ('media_asset', 'local', 'release', 'mosque', 'directory', 1764288000000),
  ('media_variant', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('media_job', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('directory_mosque_media', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('schedule_time_kind', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('schedule_policy', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('schedule_mosque_schedule', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('schedule_slot', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('schedule_revision', 'local', 'release', 'mosque', 'directory', 1764288000000),
  ('schedule_revision_note', 'local', 'delete_row', 'mosque', 'directory', 1764288000000),
  ('schedule_revision_time', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('schedule_validation_state', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('schedule_validation_issue', 'local', 'release', 'mosque', 'directory', 1764288000000),
  ('schedule_exception', 'local', 'release', 'mosque', 'directory', 1764288000000),
  ('schedule_publication', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('season_program_kind', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('season_season', 'local', 'release', 'mosque', 'directory', 1764288000000),
  ('season_program', 'local', 'release', 'mosque', 'directory', 1764288000000),
  ('season_session_kind', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('season_program_session', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('season_session_person', 'local', 'delete_row', 'mosque', 'directory', 1764288000000),
  ('stewardship_request', 'local', 'release', 'person', 'directory', 1764288000000),
  ('stewardship_request_text', 'local', 'delete_row', 'person', 'directory', 1764288000000),
  ('stewardship_grant', 'local', 'release', 'mosque', 'directory', 1764288000000),
  ('community_follow', 'local', 'delete_row', 'person', 'community', 1764288000000),
  ('community_review', 'local', 'delete_row', 'person', 'community', 1764288000000),
  ('community_event', 'local', 'release', 'mosque', 'community', 1764288000000),
  ('community_event_translation', 'local', 'keep', 'mosque', 'community', 1764288000000),
  ('platform_audit_log', 'cell_log', 'release', 'platform', 'security', 1764288000000),
  ('platform_event_type', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_domain_event', 'cell_log', 'keep', 'platform', NULL, 1764288000000),
  ('platform_event_consumer', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_event_delivery', 'cell_log', 'keep', 'platform', NULL, 1764288000000),
  ('platform_consumer_position', 'cell_log', 'keep', 'platform', NULL, 1764288000000),
  ('platform_idempotency_record', 'cell_log', 'delete_row', 'person', 'security', 1764288000000),
  ('platform_feed_epoch', 'cell_log', 'keep', 'platform', NULL, 1764288000000),
  ('platform_public_change', 'cell_log', 'keep', 'platform', NULL, 1764288000000),
  ('platform_legacy_id_map', 'cell_log', 'delete_row', 'platform', NULL, 1764288000000),
  ('platform_etl_quarantine', 'cell_log', 'delete_row', 'platform', NULL, 1764288000000),
  ('platform_schema_migration', 'cell_log', 'keep', 'platform', NULL, 1764288000000),
  ('platform_schema_deprecation', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('access_resource_type', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('access_action', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('access_attribute', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('access_subject_attribute', 'local', 'release', 'platform', 'security', 1764288000000),
  ('access_subject_attribute_note', 'local', 'delete_row', 'platform', 'security', 1764288000000),
  ('access_resource_attribute', 'local', 'release', 'platform', 'security', 1764288000000),
  ('access_resource_attribute_note', 'local', 'delete_row', 'platform', 'security', 1764288000000),
  ('access_policy', 'local', 'release', 'platform', 'security', 1764288000000),
  ('access_policy_action', 'local', 'keep', 'platform', 'security', 1764288000000),
  ('access_policy_condition', 'local', 'keep', 'platform', 'security', 1764288000000),
  ('access_policy_retirement', 'local', 'release', 'platform', 'security', 1764288000000),
  ('access_decision_log', 'cell_log', 'delete_row', 'platform', 'security', 1764288000000),
  ('mcp_protocol_version', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('mcp_client', 'local', 'keep', 'platform', 'mcp_access', 1764288000000),
  ('mcp_client_profile', 'local', 'delete_row', 'platform', 'mcp_access', 1764288000000),
  ('mcp_scope', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('mcp_scope_action', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('mcp_grant', 'home_only', 'release', 'person', 'mcp_access', 1764288000000),
  ('mcp_grant_scope', 'home_only', 'keep', 'person', 'mcp_access', 1764288000000),
  ('mcp_token', 'home_only', 'delete_row', 'person', 'mcp_access', 1764288000000),
  ('mcp_primitive', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('mcp_primitive_translation', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('mcp_input_kind', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('mcp_call', 'home_only', 'delete_row', 'person', 'mcp_access', 1764288000000),
  ('mcp_input_request', 'home_only', 'delete_row', 'person', 'mcp_access', 1764288000000),
  ('mcp_task', 'home_only', 'delete_row', 'person', 'mcp_access', 1764288000000),
  ('access_resource_type_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('access_action_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('access_attribute_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('mcp_scope_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_region', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_region_country', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_cell', 'cell_log', 'keep', 'platform', NULL, 1764288000000),
  ('identity_actor_residency', 'local', 'delete_row', 'person', 'account', 1764288000000),
  ('identity_actor_presence', 'home_only', 'delete_row', 'person', 'account', 1764288000000),
  ('privacy_legal_class', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_purpose', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_lawful_basis', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_refusal_ground', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_request_kind', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_transfer_mechanism', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_jurisdiction', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_data_table', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_data_dictionary', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_retention', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_processing_record', 'local', 'release', 'platform', 'data_protection', 1764288000000),
  ('privacy_consent', 'home_only', 'delete_row', 'person', 'data_protection', 1764288000000),
  ('privacy_request', 'home_only', 'release', 'person', 'data_protection', 1764288000000),
  ('privacy_request_text', 'home_only', 'delete_row', 'person', 'data_protection', 1764288000000),
  ('privacy_request_step', 'home_only', 'keep', 'platform', 'data_protection', 1764288000000),
  ('privacy_erasure_ledger', 'cell_log', 'ledger', 'platform', 'data_protection', 1764288000000),
  ('privacy_transfer', 'local', 'keep', 'platform', 'data_protection', 1764288000000),
  ('privacy_breach', 'local', 'keep', 'platform', 'data_protection', 1764288000000),
  ('privacy_breach_text', 'local', 'delete_row', 'platform', 'data_protection', 1764288000000),
  ('platform_region_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_legal_class_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_purpose_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_lawful_basis_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_refusal_ground_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_request_kind_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_transfer_mechanism_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('privacy_jurisdiction_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('identity_notification_channel_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('directory_admin_level_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('directory_facility_kind_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('directory_staff_role_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('schedule_time_kind_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('season_program_kind_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('season_session_kind_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('platform_event_consumer_label', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000);
INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, is_published, actor_role, note, since) VALUES
  ('platform_locale', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_locale', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_locale', 'native_label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_locale', 'direction', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_locale', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle', 'table_name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle', 'column_name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_state', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_state', 'lifecycle', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_state', 'state', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_state', 'is_initial', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_state', 'is_final', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_state', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_state_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_state_label', 'state_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_state_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_state_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_transition', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_transition', 'lifecycle', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_transition', 'from_state', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_transition', 'event', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_lifecycle_transition', 'to_state', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_actor', 'id', 'pseudonym', 'actor', 'confidential', 0, 'owner', 'our own UUIDv7; holds the account creation time to the millisecond (accepted by the owner)', 1764288000000),
  ('identity_actor', 'kind', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_actor', 'erased_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_actor_account', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('identity_actor_account', 'created_at', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_actor_login', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('identity_actor_login', 'provider', 'personal', 'actor', 'confidential', 0, NULL, 'which sign-in service the person uses', 1764288000000),
  ('identity_actor_login', 'subject', 'personal', 'actor', 'confidential', 0, NULL, 'the sign-in provider user id', 1764288000000),
  ('identity_actor_login', 'created_at', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_profile', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('identity_profile', 'display_name', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_profile', 'locale', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_profile', 'revision', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_profile', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_profile', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_profile_private', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('identity_profile_private', 'whatsapp_number', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_profile_private', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_notification_channel', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_notification_channel', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_notification_channel', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_notification_preference', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_notification_preference', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('identity_notification_preference', 'channel', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_notification_preference', 'enabled', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_notification_preference', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_admin_level', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_admin_level', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_admin_level', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_admin_area', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area', 'parent_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area', 'level', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area', 'country_code', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area', 'name', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area', 'local_type', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area', 'dataset_version', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area_name', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area_name', 'area_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area_name', 'locale', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_admin_area_name', 'name', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'name', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'address', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'admin_area_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'legacy_city', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'postal_code', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'country_code', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'subdivision', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'timezone', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'name_locale', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'lat', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'lng', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'facility_note', 'personal', 'any', 'confidential', 0, NULL, 'free text that may name a person', 1764288000000),
  ('directory_mosque', 'status', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'submitted_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('directory_mosque', 'decided_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('directory_mosque', 'decided_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'content_updated_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('directory_mosque', 'content_updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'revision', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_translation', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_translation', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_translation', 'locale', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_translation', 'name', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_translation', 'address', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_translation', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_slug', 'slug', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_slug', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_slug', 'is_canonical', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_slug', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_contact_private', 'mosque_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_mosque_contact_private', 'phone', 'personal', 'non_actor', 'confidential', 0, NULL, 'the mosque contact person', 1764288000000),
  ('directory_mosque_contact_private', 'email', 'personal', 'non_actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('directory_mosque_contact_private', 'volunteer_name', 'sensitive', 'non_actor', 'restricted', 0, NULL, 'a name tied to a mosque role', 1764288000000),
  ('directory_mosque_contact_private', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_facility_kind', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_facility_kind', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_facility_kind', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_mosque_facility', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_facility', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_facility', 'kind', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_facility', 'audience', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_facility', 'note', 'personal', 'any', 'confidential', 0, NULL, 'free text that may name a person', 1764288000000),
  ('directory_staff_role', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_staff_role', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_staff_role', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_mosque_staff', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_staff', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_staff', 'role', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_staff', 'name', 'sensitive', 'non_actor', 'public', 1, NULL, 'a name tied to a religious role; published; whether it needs the person''s consent is open', 1764288000000),
  ('directory_mosque_staff', 'details', 'sensitive', 'non_actor', 'public', 1, NULL, 'published; whether it needs the person''s consent is open', 1764288000000),
  ('directory_mosque_staff', 'position', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_staff', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_staff', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_staff_translation', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_staff_translation', 'staff_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_staff_translation', 'locale', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_staff_translation', 'name', 'sensitive', 'non_actor', 'public', 1, NULL, 'published; whether it needs the person''s consent is open', 1764288000000),
  ('directory_mosque_staff_translation', 'details', 'sensitive', 'non_actor', 'public', 1, NULL, 'published; whether it needs the person''s consent is open', 1764288000000),
  ('directory_staff_contact_private', 'staff_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_staff_contact_private', 'phone', 'personal', 'non_actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('directory_staff_contact_private', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('media_asset', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_asset', 'state', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_asset', 'original_key', 'none', 'none', 'public', 1, NULL, 'a storage key: random or a content hash, never a file name or a person''s name; the file is outside the schema', 1764288000000),
  ('media_asset', 'original_sha256', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_asset', 'original_bytes', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_asset', 'mime', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_asset', 'width', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_asset', 'height', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_asset', 'placeholder_data_url', 'none', 'none', 'public', 1, NULL, 'a blurred preview of a file; the file itself is outside the schema', 1764288000000),
  ('media_asset', 'offsite_verified_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_asset', 'uploaded_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('media_asset', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_asset', 'ready_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_asset', 'expires_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_variant', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_variant', 'asset_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_variant', 'width', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_variant', 'format', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_variant', 'object_key', 'none', 'none', 'public', 1, NULL, 'a storage key: random or a content hash, never a file name or a person''s name; the file is outside the schema', 1764288000000),
  ('media_variant', 'sha256', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_variant', 'bytes', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('media_job', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('media_job', 'asset_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('media_job', 'status', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('media_job', 'attempts', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('media_job', 'lease_expires_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('media_job', 'next_attempt_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('media_job', 'bun_version', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('media_job', 'settings', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('media_job', 'last_error', 'personal', 'any', 'confidential', 0, NULL, 'an error text echoes its input; erased by NULL', 1764288000000),
  ('media_job', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('media_job', 'finished_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_mosque_media', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_media', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_media', 'asset_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_media', 'position', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_media', 'status', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_media', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_time_kind', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_time_kind', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_time_kind', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_policy', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_policy', 'name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_policy', 'parameters', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_policy', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_mosque_schedule', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_mosque_schedule', 'revision', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_mosque_schedule', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_mosque_schedule', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_slot', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_slot', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_slot', 'effective_date', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_slot', 'effective_date_is_estimate', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_slot', 'end_date', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_slot', 'status', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_slot', 'current_revision_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_slot', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_slot', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision', 'seq', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision', 'slot_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision', 'kind', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision', 'predecessor_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision', 'end_date', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision', 'author_actor_id', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('schedule_revision', 'origin', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision', 'recorded_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision_note', 'revision_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_revision_note', 'reason', 'personal', 'any', 'confidential', 0, NULL, 'free text by the author about the mosque''s schedule; the revision is the mosque''s, so an erasure of the author releases it and leaves the note', 1764288000000),
  ('schedule_revision_time', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision_time', 'revision_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision_time', 'kind', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision_time', 'ordinal', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision_time', 'minute', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_revision_time', 'day_offset', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_validation_state', 'mosque_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_state', 'policy_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_state', 'validated_through', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_state', 'last_validated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_issue', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_issue', 'revision_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_issue', 'local_date', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_issue', 'policy_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_issue', 'result', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_issue', 'detail', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_issue', 'found_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_issue', 'resolved_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_validation_issue', 'resolved_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('schedule_exception', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_exception', 'mosque_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_exception', 'starts_on', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_exception', 'ends_on', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_exception', 'reason', 'personal', 'any', 'confidential', 0, NULL, 'free text', 1764288000000),
  ('schedule_exception', 'approved_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('schedule_exception', 'approved_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_exception', 'revoked_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_publication', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_publication', 'published_identity', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('schedule_publication', 'published_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program_kind', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_program_kind', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_program_kind', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_season', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_season', 'kind', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_season', 'hijri_year', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_season', 'country_code', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_season', 'starts_on', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_season', 'ends_on', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_season', 'is_visible', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_season', 'updated_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('season_season', 'revision', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_season', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_season', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'kind', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'hijri_year', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'starts_on', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'ends_on', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'status', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'confirmed_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('season_program', 'confirmed_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'revision', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_session_kind', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_session_kind', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_session_kind', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_program_session', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program_session', 'program_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program_session', 'kind', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program_session', 'ordinal', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program_session', 'minute', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program_session', 'day_offset', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program_session', 'location', 'personal', 'any', 'confidential', 0, NULL, 'free text that may name a person', 1764288000000),
  ('season_program_session', 'rakats', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program_session', 'khatam_night', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program_session', 'start_night', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_program_session', 'note', 'personal', 'any', 'confidential', 0, NULL, 'free text that may name a person', 1764288000000),
  ('season_session_person', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_session_person', 'session_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_session_person', 'ordinal', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('season_session_person', 'name', 'sensitive', 'non_actor', 'public', 1, NULL, 'a person named in a program; published; whether it needs the person''s consent is open', 1764288000000),
  ('season_session_person', 'details', 'sensitive', 'non_actor', 'public', 1, NULL, 'published; whether it needs the person''s consent is open', 1764288000000),
  ('stewardship_request', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_request', 'mosque_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_request', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('stewardship_request', 'status', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_request', 'decided_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('stewardship_request', 'decided_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_request', 'revision', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_request', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_request', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_request_text', 'request_id', 'none', 'none', 'internal', 0, 'part_of', NULL, 1764288000000),
  ('stewardship_request_text', 'reason', 'sensitive', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('stewardship_request_text', 'involvement', 'sensitive', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('stewardship_request_text', 'decision_note', 'sensitive', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('stewardship_grant', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_grant', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('stewardship_grant', 'mosque_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_grant', 'request_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_grant', 'granted_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('stewardship_grant', 'granted_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('stewardship_grant', 'revoked_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('stewardship_grant', 'revoked_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('community_follow', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('community_follow', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('community_follow', 'mosque_id', 'sensitive', 'actor', 'restricted', 0, NULL, 'which mosque the person follows', 1764288000000),
  ('community_follow', 'created_at', 'sensitive', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('community_review', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_review', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_review', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('community_review', 'benefited_by_jamaat', 'sensitive', 'actor', 'public', 1, NULL, 'published; whether it needs the person''s consent is open', 1764288000000),
  ('community_review', 'comment', 'sensitive', 'actor', 'public', 1, NULL, 'published; whether it needs the person''s consent is open', 1764288000000),
  ('community_review', 'comment_locale', 'personal', 'actor', 'public', 1, NULL, 'published; whether it needs the person''s consent is open', 1764288000000),
  ('community_review', 'status', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_review', 'decided_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('community_review', 'decided_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_review', 'revision', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_review', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_review', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event', 'title', 'personal', 'any', 'public', 1, NULL, 'may name a speaker; published; whether it needs the person''s consent is open', 1764288000000),
  ('community_event', 'description', 'personal', 'any', 'public', 1, NULL, 'published; whether it needs the person''s consent is open', 1764288000000),
  ('community_event', 'locale', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event', 'starts_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event', 'ends_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event', 'status', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event', 'created_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('community_event', 'revision', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event_translation', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event_translation', 'event_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event_translation', 'locale', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event_translation', 'title', 'personal', 'any', 'public', 1, NULL, 'published; whether it needs the person''s consent is open', 1764288000000),
  ('community_event_translation', 'description', 'personal', 'any', 'public', 1, NULL, 'published; whether it needs the person''s consent is open', 1764288000000),
  ('platform_audit_log', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_audit_log', 'occurred_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_audit_log', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('platform_audit_log', 'channel', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_audit_log', 'client_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_audit_log', 'action', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_audit_log', 'resource_type', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_audit_log', 'resource_id', 'pseudonym', 'any', 'confidential', 0, 'reference', 'an actor when the resource is a profile', 1764288000000),
  ('platform_audit_log', 'old_revision', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_audit_log', 'new_revision', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_audit_log', 'request_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_type', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_type', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_type', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_domain_event', 'position', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_domain_event', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_domain_event', 'aggregate_type', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_domain_event', 'aggregate_id', 'pseudonym', 'any', 'confidential', 0, 'reference', NULL, 1764288000000),
  ('platform_domain_event', 'sequence', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_domain_event', 'type', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_domain_event', 'payload_version', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_domain_event', 'payload', 'none', 'none', 'internal', 0, NULL, 'identifiers and public values only; the application keeps this rule', 1764288000000),
  ('platform_domain_event', 'occurred_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_consumer', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_consumer', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_consumer', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_delivery', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_delivery', 'event_position', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_delivery', 'consumer', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_delivery', 'status', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_delivery', 'attempts', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_delivery', 'lease_expires_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_delivery', 'next_attempt_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_delivery', 'last_error', 'personal', 'any', 'confidential', 0, NULL, 'an error text echoes its input; erased by NULL', 1764288000000),
  ('platform_event_delivery', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_consumer_position', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_consumer_position', 'consumer', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_consumer_position', 'aggregate_type', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_consumer_position', 'aggregate_id', 'pseudonym', 'any', 'confidential', 0, 'reference', NULL, 1764288000000),
  ('platform_consumer_position', 'last_sequence', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_idempotency_record', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_idempotency_record', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('platform_idempotency_record', 'operation', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_idempotency_record', 'key', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_idempotency_record', 'request_hash', 'secret_hash', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('platform_idempotency_record', 'response_status', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_idempotency_record', 'response_body', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('platform_idempotency_record', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_idempotency_record', 'expires_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_feed_epoch', 'epoch', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_feed_epoch', 'started_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_feed_epoch', 'reason', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_public_change', 'seq', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_public_change', 'epoch', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_public_change', 'resource_type', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_public_change', 'resource_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_public_change', 'public_revision', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_public_change', 'operation', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_public_change', 'routes_current', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_public_change', 'routes_previous', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_public_change', 'activation_key', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_public_change', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('platform_legacy_id_map', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_legacy_id_map', 'source_table', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_legacy_id_map', 'source_id', 'pseudonym', 'any', 'confidential', 0, 'owner', 'an old user id', 1764288000000),
  ('platform_legacy_id_map', 'target_table', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_legacy_id_map', 'target_id', 'pseudonym', 'any', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('platform_legacy_id_map', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_etl_quarantine', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_etl_quarantine', 'source_table', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_etl_quarantine', 'source_id', 'pseudonym', 'any', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('platform_etl_quarantine', 'reason', 'personal', 'any', 'confidential', 0, NULL, 'free text that may name a person', 1764288000000),
  ('platform_etl_quarantine', 'payload', 'personal', 'any', 'confidential', 0, NULL, NULL, 1764288000000),
  ('platform_etl_quarantine', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_etl_quarantine', 'resolved_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_etl_quarantine', 'resolution', 'personal', 'any', 'confidential', 0, NULL, 'free text that may name a person', 1764288000000),
  ('platform_schema_migration', 'version', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_schema_migration', 'name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_schema_migration', 'checksum', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_schema_migration', 'applied_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_schema_deprecation', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_schema_deprecation', 'table_name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_schema_deprecation', 'column_name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_schema_deprecation', 'deprecated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_schema_deprecation', 'reason', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_schema_deprecation', 'replaced_by', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_type', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_type', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_type', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_action', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_action', 'resource_type', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_action', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_action', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_action', 'account_required', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_attribute', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_attribute', 'holder', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_attribute', 'value_type', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_attribute', 'source', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_attribute', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_attribute', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_subject_attribute', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_subject_attribute', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('access_subject_attribute', 'attribute', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_subject_attribute', 'value', 'attached', 'actor', 'confidential', 0, NULL, 'a role or a suspension of the actor beside it; a release detaches it', 1764288000000),
  ('access_subject_attribute', 'valid_from', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_subject_attribute', 'valid_until', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_subject_attribute', 'granted_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('access_subject_attribute', 'granted_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_subject_attribute', 'revoked_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('access_subject_attribute', 'revoked_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_subject_attribute_note', 'attribute_row_id', 'none', 'none', 'internal', 0, 'part_of', NULL, 1764288000000),
  ('access_subject_attribute_note', 'reason', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('access_resource_attribute', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_attribute', 'resource_type', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_attribute', 'resource_id', 'pseudonym', 'any', 'confidential', 0, 'reference', 'an actor when the resource is a profile', 1764288000000),
  ('access_resource_attribute', 'attribute', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_attribute', 'value', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_attribute', 'valid_from', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_attribute', 'valid_until', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_attribute', 'granted_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('access_resource_attribute', 'granted_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_attribute', 'revoked_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('access_resource_attribute', 'revoked_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_attribute_note', 'attribute_row_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_attribute_note', 'reason', 'personal', 'any', 'confidential', 0, NULL, NULL, 1764288000000),
  ('access_policy', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy', 'version', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy', 'effect', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy', 'all_actions', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy', 'description', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy', 'valid_from', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy', 'valid_until', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy', 'supersedes_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy', 'created_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('access_policy', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_action', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_action', 'policy_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_action', 'action', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_condition', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_condition', 'policy_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_condition', 'position', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_condition', 'left_attribute', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_condition', 'operator', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_condition', 'right_attribute', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_condition', 'right_value', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_retirement', 'policy_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_retirement', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_policy_retirement', 'retired_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('access_policy_retirement', 'reason', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_decision_log', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_decision_log', 'occurred_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_decision_log', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('access_decision_log', 'action', 'sensitive', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('access_decision_log', 'resource_type', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_decision_log', 'resource_id', 'pseudonym', 'any', 'confidential', 0, 'reference', 'an actor when the resource is a profile', 1764288000000),
  ('access_decision_log', 'reason', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_decision_log', 'policy_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_decision_log', 'request_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_protocol_version', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_protocol_version', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_client', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_client', 'client_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_client', 'registration', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_client', 'metadata_url', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_client', 'metadata_fetched_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_client', 'first_seen_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_client', 'blocked_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_client_profile', 'client', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_client_profile', 'name', 'personal', 'non_actor', 'confidential', 0, NULL, 'the developer may be a person', 1764288000000),
  ('mcp_client_profile', 'metadata_json', 'personal', 'non_actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('mcp_client_profile', 'blocked_reason', 'personal', 'any', 'confidential', 0, NULL, 'free text that may name a person', 1764288000000),
  ('mcp_scope', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_scope', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_scope', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_scope_action', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_scope_action', 'scope', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_scope_action', 'action', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_scope_action', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_grant', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_grant', 'client', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_grant', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('mcp_grant', 'resource', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_grant', 'granted_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_grant', 'revoked_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('mcp_grant', 'revoked_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_grant_scope', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_grant_scope', 'grant_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_grant_scope', 'scope', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_token', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_token', 'grant_id', 'none', 'none', 'internal', 0, 'part_of', NULL, 1764288000000),
  ('mcp_token', 'kind', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_token', 'token_sha256', 'secret_hash', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('mcp_token', 'issued_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_token', 'expires_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_token', 'revoked_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_token', 'rotated_from', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_primitive', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_primitive', 'kind', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_primitive', 'name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_primitive', 'action', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_primitive', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_primitive_translation', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_primitive_translation', 'primitive', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_primitive_translation', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_primitive_translation', 'title', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_primitive_translation', 'description', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_kind', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_kind', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'occurred_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'client', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('mcp_call', 'grant_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'protocol_version', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'method', 'sensitive', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'primitive', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'jsonrpc_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'outcome', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'error_code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_call', 'task_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'call_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'task_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'client', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('mcp_input_request', 'input_key', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'kind', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'mode', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'message', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'requested_schema', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'url', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'origin_sha256', 'secret_hash', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'status', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'response_content', 'sensitive', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'expires_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'responded_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_input_request', 'url_opened_by', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('mcp_task', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'client', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('mcp_task', 'grant_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'call_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'status', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'status_message', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'ttl_ms', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'poll_interval_ms', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'result_json', 'sensitive', 'actor', 'restricted', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'error_code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'error_message', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'revision', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_task', 'expires_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_type_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_type_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_type_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_resource_type_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_action_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_action_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_action_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_action_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_attribute_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_attribute_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_attribute_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('access_attribute_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_scope_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_scope_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_scope_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('mcp_scope_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region_country', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region_country', 'country_code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region_country', 'subdivision', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region_country', 'region', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region_country', 'since', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region_country', 'until', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_cell', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_cell', 'region', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_cell', 'provisioned_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_actor_residency', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_actor_residency', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('identity_actor_residency', 'region', 'personal', 'actor', 'confidential', 0, NULL, 'where the person lives', 1764288000000),
  ('identity_actor_residency', 'since', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_actor_residency', 'until', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_actor_presence', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_actor_presence', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('identity_actor_presence', 'region', 'personal', 'actor', 'confidential', 0, NULL, 'a cell that holds a stub of the person', 1764288000000),
  ('identity_actor_presence', 'first_at', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_actor_presence', 'mechanism', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('identity_actor_presence', 'consent_id', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('privacy_legal_class', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_legal_class', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_legal_class', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_purpose', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_purpose', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_purpose', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_lawful_basis', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_lawful_basis', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_lawful_basis', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_refusal_ground', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_refusal_ground', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_refusal_ground', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_kind', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_kind', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_kind', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer_mechanism', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer_mechanism', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer_mechanism', 'needs_consent', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer_mechanism', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_jurisdiction', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_jurisdiction', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_jurisdiction', 'response_days', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_jurisdiction', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_table', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_table', 'table_name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_table', 'residency', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_table', 'erasure', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_table', 'content_owner', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_table', 'purpose', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_table', 'since', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_table', 'until', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'table_name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'column_name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'category', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'subject', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'legal_class', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'is_published', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'actor_role', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'note', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'since', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_data_dictionary', 'until', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_retention', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_retention', 'table_name', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_retention', 'jurisdiction', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_retention', 'days', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_retention', 'since', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_retention', 'until', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_processing_record', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_processing_record', 'purpose', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_processing_record', 'lawful_basis', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_processing_record', 'categories', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_processing_record', 'recipients', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_processing_record', 'retention', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_processing_record', 'transfers', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_processing_record', 'supersedes_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_processing_record', 'created_by', 'pseudonym', 'actor', 'confidential', 0, 'agent', NULL, 1764288000000),
  ('privacy_processing_record', 'created_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_consent', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_consent', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('privacy_consent', 'purpose', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('privacy_consent', 'notice_version', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('privacy_consent', 'notice_locale', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('privacy_consent', 'is_explicit', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('privacy_consent', 'given_at', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('privacy_consent', 'withdrawn_at', 'personal', 'actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'kind', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'jurisdiction', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', NULL, 1764288000000),
  ('privacy_request', 'subject_table', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'subject_row_id', 'pseudonym', 'non_actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'status', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'received_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'due_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'extended_until', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'refusal_ground', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'revision', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_text', 'request_id', 'none', 'none', 'internal', 0, 'part_of', NULL, 1764288000000),
  ('privacy_request_text', 'description', 'sensitive', 'any', 'restricted', 0, NULL, NULL, 1764288000000),
  ('privacy_request_step', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_step', 'request_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_step', 'target', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_step', 'target_ref', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_step', 'state', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_step', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_erasure_ledger', 'seq', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_erasure_ledger', 'actor_id', 'pseudonym', 'actor', 'confidential', 0, 'owner', 'the tombstone of an erased actor', 1764288000000),
  ('privacy_erasure_ledger', 'subject_table', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_erasure_ledger', 'subject_row_id', 'pseudonym', 'non_actor', 'confidential', 0, NULL, NULL, 1764288000000),
  ('privacy_erasure_ledger', 'request_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_erasure_ledger', 'erased_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer', 'destination_kind', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer', 'destination', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer', 'categories', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer', 'mechanism', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer', 'started_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer', 'ended_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_breach', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_breach', 'status', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_breach', 'detected_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_breach', 'notified_authority_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_breach', 'notified_subjects_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_breach', 'revision', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_breach', 'updated_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_breach_text', 'breach_id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_breach_text', 'description', 'sensitive', 'any', 'restricted', 0, NULL, 'may describe the people affected', 1764288000000),
  ('platform_region_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_region_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_legal_class_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_legal_class_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_legal_class_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_legal_class_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_purpose_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_purpose_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_purpose_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_purpose_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_lawful_basis_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_lawful_basis_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_lawful_basis_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_lawful_basis_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_refusal_ground_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_refusal_ground_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_refusal_ground_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_refusal_ground_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_kind_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_kind_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_kind_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_request_kind_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer_mechanism_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer_mechanism_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer_mechanism_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_transfer_mechanism_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_jurisdiction_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_jurisdiction_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_jurisdiction_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('privacy_jurisdiction_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_notification_channel_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_notification_channel_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_notification_channel_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('identity_notification_channel_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_admin_level_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_admin_level_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_admin_level_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_admin_level_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_facility_kind_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_facility_kind_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_facility_kind_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_facility_kind_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_staff_role_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_staff_role_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_staff_role_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('directory_staff_role_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_time_kind_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_time_kind_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_time_kind_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('schedule_time_kind_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_program_kind_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_program_kind_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_program_kind_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_program_kind_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_session_kind_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_session_kind_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_session_kind_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('season_session_kind_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_consumer_label', 'id', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_consumer_label', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_consumer_label', 'locale', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('platform_event_consumer_label', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000);
-- END data dictionary
