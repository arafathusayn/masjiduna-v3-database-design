-- Example only. It is not part of the launch schema and it is not in migrations/.
--
-- These are six features that nobody has asked for yet. Each one is added with operations
-- that the additive-only policy allows. The test applies this file to a database that already
-- holds rows, and checks that no existing row or constraint changes.

-- 1. A new facility kind: one INSERT, no schema change.
INSERT INTO directory_facility_kind (code, label) VALUES ('parking', 'Parking');

-- 2. A second Jummah jamaat: no statement at all.
--    schedule_revision_time already has an ordinal, so the second jamaat is ordinal 2.

-- 3. Website and social links: a new table that points at the root.
CREATE TABLE directory_mosque_link (
  id          INTEGER PRIMARY KEY,
  mosque_id   BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  kind        TEXT    NOT NULL,
  url         TEXT    NOT NULL,
  created_at  INTEGER NOT NULL,
  CONSTRAINT directory_mosque_link_kind_not_blank CHECK (length(trim(kind)) > 0),
  CONSTRAINT directory_mosque_link_url_not_blank  CHECK (length(trim(url)) > 0),
  CONSTRAINT directory_mosque_link_created_ms     CHECK (created_at > 0)
) STRICT;
CREATE UNIQUE INDEX directory_mosque_link_mosque_kind_uq ON directory_mosque_link (mosque_id, kind);

-- 4. Event categories: a new lookup table and one nullable column on an existing table.
CREATE TABLE community_event_category (
  code        TEXT    PRIMARY KEY NOT NULL,
  label       TEXT    NOT NULL,
  retired_at  INTEGER,
  CONSTRAINT community_event_category_code_start CHECK (code GLOB '[a-z]*'),
  CONSTRAINT community_event_category_code_chars CHECK (code NOT GLOB '*[^a-z0-9_]*')
) STRICT;
INSERT INTO community_event_category (code, label) VALUES ('lecture', 'Lecture'), ('iftar', 'Iftar');
ALTER TABLE community_event ADD COLUMN category TEXT REFERENCES community_event_category (code) ON DELETE RESTRICT;
CREATE INDEX community_event_category_ix ON community_event (category);

-- 5. A whole new context (donations) with its own lifecycle: new tables, new triggers on them,
--    and rows in the lifecycle tables. Nothing existing is touched.
CREATE TABLE giving_campaign (
  id            BLOB    PRIMARY KEY NOT NULL,
  mosque_id     BLOB    NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  title         TEXT    NOT NULL,
  goal_minor    INTEGER,
  currency      TEXT    NOT NULL,
  status        TEXT    NOT NULL DEFAULT 'draft',
  revision      INTEGER NOT NULL DEFAULT 1,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  CONSTRAINT giving_campaign_id_uuid_length  CHECK (length(id) = 16),
  CONSTRAINT giving_campaign_id_uuid_version CHECK (hex(substr(id, 7, 1)) GLOB '7?'),
  CONSTRAINT giving_campaign_id_uuid_variant CHECK (hex(substr(id, 9, 1)) GLOB '[89AB]?'),
  CONSTRAINT giving_campaign_title_not_blank CHECK (length(trim(title)) > 0),
  CONSTRAINT giving_campaign_goal_min        CHECK (goal_minor > 0),
  CONSTRAINT giving_campaign_currency_length CHECK (length(currency) = 3),
  CONSTRAINT giving_campaign_currency_upper  CHECK (currency = upper(currency)),
  CONSTRAINT giving_campaign_status_closed   CHECK (status IN ('draft', 'published', 'closed')),
  CONSTRAINT giving_campaign_revision_min    CHECK (revision >= 1),
  CONSTRAINT giving_campaign_created_ms      CHECK (created_at > 0),
  CONSTRAINT giving_campaign_updated_ms      CHECK (updated_at >= created_at)
) STRICT;
CREATE INDEX giving_campaign_mosque_ix ON giving_campaign (mosque_id, status, id);

-- The new status column gets its lifecycle the way every status column does: rows in the
-- lifecycle tables (INSERTs only) and the two lookup triggers on the new table.
INSERT INTO platform_lifecycle (code, table_name, column_name) VALUES ('giving_campaign', 'giving_campaign', 'status');
INSERT INTO platform_lifecycle_state (lifecycle, state, is_initial, is_final, label) VALUES
  ('giving_campaign', 'draft', 1, 0, 'Draft'),
  ('giving_campaign', 'published', 0, 0, 'Published'),
  ('giving_campaign', 'closed', 0, 1, 'Closed');
INSERT INTO platform_lifecycle_transition (lifecycle, from_state, event, to_state) VALUES
  ('giving_campaign', 'draft', 'publish', 'published'),
  ('giving_campaign', 'published', 'close', 'closed');
CREATE TRIGGER giving_campaign_status_start BEFORE INSERT ON giving_campaign
WHEN (SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'giving_campaign' AND state = NEW.status) = 0
BEGIN SELECT RAISE(ABORT, 'giving_campaign.status: a new row starts in the initial state'); END;
CREATE TRIGGER giving_campaign_status_move BEFORE UPDATE OF status ON giving_campaign
WHEN (SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'giving_campaign' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'giving_campaign' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1
BEGIN SELECT RAISE(ABORT, 'giving_campaign.status: this move is not in the lifecycle'); END;

-- 6. A new rule on old data. The gate refuses a new CHECK, unique index or trigger on an
--    existing table, so the rule lives in a new side table keyed by the owner row.
--    Here: a mosque may record its prayer-hall capacity, which must be at least 1.
CREATE TABLE directory_mosque_capacity (
  mosque_id   BLOB    PRIMARY KEY NOT NULL REFERENCES directory_mosque (id) ON DELETE RESTRICT,
  capacity    INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  CONSTRAINT directory_mosque_capacity_min        CHECK (capacity >= 1),
  CONSTRAINT directory_mosque_capacity_updated_ms CHECK (updated_at > 0)
) STRICT;

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.

-- The example's own rows of the data dictionary: a migration that adds a table or a column
-- adds its rows in the same file, or the runner refuses it.
-- BEGIN data dictionary (generated; one row for each table and each column)
INSERT INTO platform_data_table (table_name, residency, erasure, content_owner, purpose, since) VALUES
  ('directory_mosque_link', 'local', 'keep', 'mosque', 'directory', 1764288000000),
  ('community_event_category', 'same_everywhere', 'keep', 'platform', NULL, 1764288000000),
  ('giving_campaign', 'local', 'release', 'mosque', 'directory', 1764288000000),
  ('directory_mosque_capacity', 'local', 'keep', 'mosque', 'directory', 1764288000000);
INSERT INTO platform_data_dictionary (table_name, column_name, category, subject, legal_class, is_published, actor_role, note, since) VALUES
  ('directory_mosque_link', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_link', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_link', 'kind', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_link', 'url', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_link', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event_category', 'code', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('community_event_category', 'label', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('community_event_category', 'retired_at', 'none', 'none', 'internal', 0, NULL, NULL, 1764288000000),
  ('giving_campaign', 'id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('giving_campaign', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('giving_campaign', 'title', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('giving_campaign', 'goal_minor', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('giving_campaign', 'currency', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('giving_campaign', 'status', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('giving_campaign', 'revision', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('giving_campaign', 'created_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('giving_campaign', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_capacity', 'mosque_id', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_capacity', 'capacity', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('directory_mosque_capacity', 'updated_at', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000),
  ('community_event', 'category', 'none', 'none', 'public', 1, NULL, NULL, 1764288000000);
-- END data dictionary
